use crate::db::{apply_pragmas, verify_db_integrity, verify_foreign_keys, DbPaths};
use crate::error::{AppError, AppResult};
use crate::models::BackupEntry;
use crate::storage::sha256_file;
use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};

fn validate_safe_rel_path(rel: &str) -> AppResult<&Path> {
    let p = Path::new(rel);
    if rel.trim().is_empty() || p.is_absolute() {
        return Err(AppError::Validation(
            "Invalid attachment path in backup manifest (absolute or empty path)".into(),
        ));
    }
    for comp in p.components() {
        match comp {
            Component::Normal(_) => {}
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::Validation(format!(
                    "Path traversal rejected in backup manifest: {}",
                    rel
                )));
            }
        }
    }
    Ok(p)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupAttachmentEntry {
    pub id: String,
    pub sha256: String,
    pub relative_path: String,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub format_version: u32,
    pub backup_id: String,
    pub label: String,
    pub created_at: String,
    pub db_sha256: String,
    pub db_size_bytes: u64,
    pub attachments: Vec<BackupAttachmentEntry>,
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> AppResult<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        return Err(AppError::Validation(format!(
            "Symlinks are not permitted inside backups: {}",
            src.display()
        )));
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let entry_meta = fs::symlink_metadata(&src_path)?;
        if entry_meta.file_type().is_symlink() {
            return Err(AppError::Validation(format!(
                "Symlinks are not permitted inside backups: {}",
                src_path.display()
            )));
        }
        let dst_path = dst.join(entry.file_name());
        if entry_meta.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn committed_backup_attachments(conn: &Connection) -> AppResult<Vec<BackupAttachmentEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, sha256, relative_path, size_bytes FROM attachments
         WHERE status = 'COMMITTED' ORDER BY id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(BackupAttachmentEntry {
            id: r.get(0)?,
            sha256: r.get(1)?,
            relative_path: r.get(2)?,
            size_bytes: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn create_backup(
    conn: &Connection,
    paths: &DbPaths,
    dest_dir_override: Option<&Path>,
    label: &str,
) -> AppResult<BackupEntry> {
    let base_dir = dest_dir_override.unwrap_or(&paths.backups_dir);
    fs::create_dir_all(base_dir)?;

    let ts = Utc::now();
    let safe_label: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let backup_id = format!("backup_{}_{}", ts.format("%Y%m%dT%H%M%SZ"), safe_label);
    let temp_dir = base_dir.join(format!(".staging_{}_{}", backup_id, uuid::Uuid::new_v4()));
    let final_dir = base_dir.join(&backup_id);

    fs::create_dir_all(&temp_dir)?;
    let cleanup = |dir: &Path| {
        let _ = fs::remove_dir_all(dir);
    };

    let result = (|| -> AppResult<BackupEntry> {
        let db_dst_path = temp_dir.join("aquasync.db");
        let attachments = {
            let mut dst_conn = Connection::open(&db_dst_path)?;
            {
                let backup = rusqlite::backup::Backup::new(conn, &mut dst_conn)?;
                backup.run_to_completion(200, std::time::Duration::from_millis(2), None)?;
            }
            verify_db_integrity(&dst_conn)?;
            committed_backup_attachments(&dst_conn)?
        };

        let db_size_bytes = fs::metadata(&db_dst_path)?.len();
        let db_sha256 = sha256_file(&db_dst_path)?;

        let mut copied_paths = std::collections::HashSet::new();
        for att in &attachments {
            let safe_rel = validate_safe_rel_path(&att.relative_path)?;
            let src_file = paths.attachments_dir.join(safe_rel);
            let src_meta = fs::symlink_metadata(&src_file).map_err(|e| {
                AppError::Storage(format!("Cannot back up attachment {}: {e}", att.id))
            })?;
            if src_meta.file_type().is_symlink() || !src_meta.is_file() {
                return Err(AppError::Storage(format!(
                    "Refusing to back up symlink or non-regular attachment: {}",
                    att.relative_path
                )));
            }
            let dst_file = temp_dir.join("attachments").join(safe_rel);
            if copied_paths.insert(&att.relative_path) {
                if let Some(parent) = dst_file.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&src_file, &dst_file)?;
            }
            if sha256_file(&dst_file)? != att.sha256 {
                return Err(AppError::Storage(format!(
                    "Attachment checksum mismatch during backup copy: {}",
                    att.relative_path
                )));
            }
        }

        let manifest = BackupManifest {
            format_version: 1,
            backup_id: backup_id.clone(),
            label: safe_label.clone(),
            created_at: ts.to_rfc3339(),
            db_sha256,
            db_size_bytes,
            attachments,
        };
        let manifest_path = temp_dir.join("manifest.json");
        fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).map_err(|e| AppError::Internal(e.to_string()))?)?;

        fs::rename(&temp_dir, &final_dir)?;

        Ok(BackupEntry {
            backup_id,
            path: final_dir.to_string_lossy().to_string(),
            created_at: ts.to_rfc3339(),
            db_size_bytes,
            attachment_count: manifest.attachments.len(),
            manifest_valid: true,
        })
    })();

    if result.is_err() {
        cleanup(&temp_dir);
    }
    result
}

pub fn list_backups(paths: &DbPaths, custom_dir: Option<&Path>) -> AppResult<Vec<BackupEntry>> {
    let mut dirs_to_scan = vec![paths.backups_dir.clone()];
    if let Some(cd) = custom_dir {
        if !cd.as_os_str().is_empty() && cd != paths.backups_dir {
            dirs_to_scan.push(cd.to_path_buf());
        }
    }

    let mut out = Vec::new();
    for dir in dirs_to_scan {
        if !dir.exists() {
            continue;
        }
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("backup_") {
                continue;
            }
            let manifest_path = path.join("manifest.json");
            if let Ok(raw) = fs::read_to_string(&manifest_path) {
                if let Ok(manifest) = serde_json::from_str::<BackupManifest>(&raw) {
                    let db_ok = sha256_file(&path.join("aquasync.db"))
                        .map(|h| h == manifest.db_sha256)
                        .unwrap_or(false);
                    out.push(BackupEntry {
                        backup_id: manifest.backup_id,
                        path: path.to_string_lossy().to_string(),
                        created_at: manifest.created_at,
                        db_size_bytes: manifest.db_size_bytes,
                        attachment_count: manifest.attachments.len(),
                        manifest_valid: db_ok,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(out)
}

pub fn apply_retention(backup_dir: &Path, retention_days: i64) -> AppResult<usize> {
    if !backup_dir.exists() {
        return Ok(0);
    }
    let cutoff = Utc::now() - Duration::days(retention_days.max(1));
    let mut candidates = Vec::new();
    for entry in fs::read_dir(backup_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() && entry.file_name().to_string_lossy().starts_with("backup_") {
            if let Ok(raw) = fs::read_to_string(p.join("manifest.json")) {
                if let Ok(m) = serde_json::from_str::<BackupManifest>(&raw) {
                    if let Ok(dt) = DateTime::parse_from_rfc3339(&m.created_at) {
                        candidates.push((dt.with_timezone(&Utc), p));
                    }
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    let mut removed = 0;
    // Always preserve at least the 3 newest backups regardless of retention age
    for (idx, (dt, p)) in candidates.into_iter().enumerate() {
        if idx >= 3 && dt < cutoff {
            if fs::remove_dir_all(&p).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

pub fn validate_and_restore_backup(paths: &DbPaths, backup_folder: &Path) -> AppResult<PathBuf> {
    let folder_meta = fs::symlink_metadata(backup_folder)
        .map_err(|_| AppError::Validation("Selected backup folder does not exist".into()))?;
    if folder_meta.file_type().is_symlink() || !folder_meta.is_dir() {
        return Err(AppError::Validation(
            "Selected backup folder must be a regular directory (symlinks rejected)".into(),
        ));
    }

    let manifest_path = backup_folder.join("manifest.json");
    let man_meta = fs::symlink_metadata(&manifest_path)
        .map_err(|_| AppError::Validation("Backup manifest.json is missing or unreadable".into()))?;
    if man_meta.file_type().is_symlink() || !man_meta.is_file() {
        return Err(AppError::Validation(
            "Backup manifest.json must be a regular non-symlink file".into(),
        ));
    }
    if man_meta.len() > 5 * 1024 * 1024 {
        return Err(AppError::Validation(
            "Backup manifest.json exceeds maximum allowed size (5 MB)".into(),
        ));
    }
    let manifest_raw = fs::read_to_string(&manifest_path)
        .map_err(|_| AppError::Validation("Backup manifest.json is missing or unreadable".into()))?;
    let mut manifest: BackupManifest = serde_json::from_str(&manifest_raw)
        .map_err(|e| AppError::Validation(format!("Invalid backup manifest.json: {e}")))?;

    let backup_db = backup_folder.join("aquasync.db");
    let db_meta = fs::symlink_metadata(&backup_db)
        .map_err(|_| AppError::Validation("Backup aquasync.db is missing".into()))?;
    if db_meta.file_type().is_symlink() || !db_meta.is_file() {
        return Err(AppError::Validation(
            "Backup aquasync.db must be a regular non-symlink file".into(),
        ));
    }
    let actual_db_sha = sha256_file(&backup_db)?;
    if actual_db_sha != manifest.db_sha256 {
        return Err(AppError::Validation(
            "Backup database checksum verification failed (file modified or corrupted)".into(),
        ));
    }

    // Stage into temporary verification directory before touching live data
    let verify_dir = paths
        .data_dir
        .join(format!(".restore_verify_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&verify_dir)?;
    let cleanup = |d: &Path| {
        let _ = fs::remove_dir_all(d);
    };

    let staged_res = (|| -> AppResult<PathBuf> {
        let staged_db = verify_dir.join("aquasync.db");
        fs::copy(&backup_db, &staged_db)?;

        {
            let conn = Connection::open_with_flags(
                &staged_db,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            apply_pragmas(&conn)?;
            verify_db_integrity(&conn)?;
            if !verify_foreign_keys(&conn)? {
                return Err(AppError::Validation(
                    "Backup failed foreign-key integrity check".into(),
                ));
            }
            manifest.attachments.sort_unstable_by(|a, b| a.id.cmp(&b.id));
            if committed_backup_attachments(&conn)? != manifest.attachments {
                return Err(AppError::Validation(
                    "Backup manifest does not match the database attachment records".into(),
                ));
            }
        }

        let staged_att = verify_dir.join("attachments");
        fs::create_dir_all(staged_att.join("objects"))?;
        fs::create_dir_all(staged_att.join("thumbs"))?;
        fs::create_dir_all(staged_att.join("staging"))?;
        fs::create_dir_all(staged_att.join("quarantine"))?;

        for att in &manifest.attachments {
            let safe_rel = validate_safe_rel_path(&att.relative_path)?;
            let src = backup_folder.join("attachments").join(safe_rel);
            let meta = fs::symlink_metadata(&src).map_err(|_| {
                AppError::Validation(format!(
                    "Backup missing attachment file: {}",
                    att.relative_path
                ))
            })?;
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(AppError::Validation(format!(
                    "Backup attachment must be a regular non-symlink file: {}",
                    att.relative_path
                )));
            }
            let actual = sha256_file(&src)?;
            if actual != att.sha256 {
                return Err(AppError::Validation(format!(
                    "Backup attachment checksum mismatch: {}",
                    att.relative_path
                )));
            }
            let dst = staged_att.join(safe_rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src, &dst)?;
        }

        let had_objects = match fs::symlink_metadata(&paths.objects_dir) {
            Ok(meta) if meta.file_type().is_dir() => true,
            Ok(_) => {
                return Err(AppError::Storage(
                    "Active attachment storage is not a regular directory".into(),
                ));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
            Err(err) => return Err(err.into()),
        };

        // Preserve previous active dataset safely before swapping
        let pre_restore_dir = paths.backups_dir.join(format!(
            "pre_restore_{}",
            Utc::now().format("%Y%m%dT%H%M%SZ")
        ));
        fs::create_dir_all(&pre_restore_dir)?;
        if paths.db_path.exists() {
            fs::copy(&paths.db_path, pre_restore_dir.join("aquasync.db"))?;
        }
        let wal = paths.db_dir.join("aquasync.db-wal");
        let shm = paths.db_dir.join("aquasync.db-shm");
        if wal.try_exists()? {
            fs::copy(&wal, pre_restore_dir.join("aquasync.db-wal"))?;
        }
        if shm.try_exists()? {
            fs::copy(&shm, pre_restore_dir.join("aquasync.db-shm"))?;
        }
        if had_objects {
            copy_dir_recursive(&paths.objects_dir, &pre_restore_dir.join("objects"))?;
        }

        // Stage DB onto target filesystem with write handle so FlushFileBuffers (sync_all) works on Windows too
        let restoring_tmp = paths.db_dir.join(".aquasync.db.restoring");
        if let Err(e) = (|| -> AppResult<()> {
            let mut src = File::open(&staged_db)?;
            let mut dst = File::create(&restoring_tmp)?;
            std::io::copy(&mut src, &mut dst)?;
            dst.sync_all()?;
            Ok(())
        })() {
            let _ = fs::remove_file(&restoring_tmp);
            return Err(e);
        }

        // Finish attachment I/O before replacing the live database. The displaced
        // objects can be renamed back if either replacement fails.
        let staged_objects = staged_att.join("objects");
        let previous_objects = verify_dir.join("previous_objects");
        let rollback_objects = |replacement_installed| -> AppResult<()> {
            if replacement_installed {
                fs::rename(&paths.objects_dir, &staged_objects)?;
            }
            if had_objects {
                fs::rename(&previous_objects, &paths.objects_dir)?;
            }
            Ok(())
        };
        let rollback_error = |original: std::io::Error, rollback: AppResult<()>| {
            let _ = fs::remove_file(&restoring_tmp);
            match rollback {
                Ok(()) => original.into(),
                Err(err) => AppError::Storage(format!(
                    "Restore failed: {original}. Rollback failed: {err}. Previous data remains in {}",
                    pre_restore_dir.display(),
                )),
            }
        };
        if had_objects {
            if let Err(err) = fs::rename(&paths.objects_dir, &previous_objects) {
                let _ = fs::remove_file(&restoring_tmp);
                return Err(err.into());
            }
        }
        if let Err(err) = fs::rename(&staged_objects, &paths.objects_dir) {
            return Err(rollback_error(err, rollback_objects(false)));
        }

        let sidecars = [
            (wal, verify_dir.join("previous_wal")),
            (shm, verify_dir.join("previous_shm")),
        ];
        let mut moved_sidecars = [false; 2];
        let replace_db = (|| -> std::io::Result<()> {
            for (index, (live, previous)) in sidecars.iter().enumerate() {
                match fs::rename(live, previous) {
                    Ok(()) => moved_sidecars[index] = true,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
                    Err(err) => return Err(err),
                }
            }
            fs::rename(&restoring_tmp, &paths.db_path)
        })();
        if let Err(err) = replace_db {
            let mut sidecar_rollback = Ok(());
            for ((live, previous), moved) in sidecars.iter().zip(moved_sidecars) {
                if moved {
                    sidecar_rollback = sidecar_rollback.and(fs::rename(previous, live).map_err(AppError::from));
                }
            }
            return Err(rollback_error(err, sidecar_rollback.and(rollback_objects(true))));
        }
        if paths.thumbs_dir.exists() {
            let _ = fs::remove_dir_all(&paths.thumbs_dir);
        }
        let _ = fs::create_dir_all(&paths.thumbs_dir);

        Ok(pre_restore_dir)
    })();

    cleanup(&verify_dir);
    staged_res
}

/// Rolls back the active database and attachment store from a `pre_restore_*` directory
/// when post-swap integrity verification or schema migration fails.
pub fn rollback_failed_restore(paths: &DbPaths, pre_restore_dir: &Path) -> AppResult<()> {
    let wal = paths.db_dir.join("aquasync.db-wal");
    let shm = paths.db_dir.join("aquasync.db-shm");
    if wal.exists() {
        let _ = fs::remove_file(&wal);
    }
    if shm.exists() {
        let _ = fs::remove_file(&shm);
    }
    let pre_db = pre_restore_dir.join("aquasync.db");
    if pre_db.exists() {
        fs::copy(&pre_db, &paths.db_path)?;
        let pre_wal = pre_restore_dir.join("aquasync.db-wal");
        let pre_shm = pre_restore_dir.join("aquasync.db-shm");
        if pre_wal.exists() {
            let _ = fs::copy(&pre_wal, &wal);
        }
        if pre_shm.exists() {
            let _ = fs::copy(&pre_shm, &shm);
        }
    }
    if paths.objects_dir.exists() {
        let _ = fs::remove_dir_all(&paths.objects_dir);
    }
    let pre_objects = pre_restore_dir.join("objects");
    if pre_objects.exists() {
        copy_dir_recursive(&pre_objects, &paths.objects_dir)?;
    } else {
        let _ = fs::create_dir_all(&paths.objects_dir);
    }
    if paths.thumbs_dir.exists() {
        let _ = fs::remove_dir_all(&paths.thumbs_dir);
    }
    let _ = fs::create_dir_all(&paths.thumbs_dir);
    Ok(())
}
