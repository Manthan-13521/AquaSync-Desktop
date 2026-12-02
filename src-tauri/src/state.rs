use crate::auth::DEFAULT_BOOTSTRAP_ARGON2_HASH;
use crate::backup;
use crate::db::{open_connection, open_existing_connection, run_migrations, seed_defaults, verify_db_integrity, DbPaths};
use crate::error::{AppError, AppResult};
use crate::storage::reconcile_attachments;
use chrono::{DateTime, Duration, Utc};
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

fn has_recovery_artifacts(paths: &DbPaths, initialized_marker: &Path) -> AppResult<bool> {
    if initialized_marker.try_exists()?
        || paths.db_dir.join("aquasync.db-wal").try_exists()?
        || paths.db_dir.join("aquasync.db-shm").try_exists()?
        || paths.db_dir.join(".aquasync.db.restoring").try_exists()?
        || fs::read_dir(&paths.objects_dir)?.next().transpose()?.is_some()
    {
        return Ok(true);
    }
    for entry in fs::read_dir(&paths.backups_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("backup_") || name.starts_with("pre_migration_") || name.starts_with("pre_restore_") {
            return Ok(true);
        }
    }
    Ok(false)
}

fn mark_initialized(path: &Path) -> AppResult<()> {
    match fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(marker) => marker.sync_all()?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

pub struct AppState {
    pub paths: DbPaths,
    pub conn: Mutex<Option<Connection>>,
    pub backup_lock: Mutex<()>,
    pub db_integrity_ok: Mutex<bool>,
    pub db_integrity_error: Mutex<Option<String>>,
    pub startup_warnings: Mutex<Vec<String>>,
}

impl AppState {
    pub fn initialize(data_dir: PathBuf) -> AppResult<Self> {
        let paths = DbPaths::from_data_dir(data_dir)?;
        let mut db_integrity_ok = true;
        let mut db_integrity_error = None;
        let mut startup_warnings = Vec::new();
        let mut active_conn = None;

        let initialized_marker = paths.data_dir.join(".aquasync-initialized");
        let opened = if paths.db_path.try_exists()? {
            open_existing_connection(&paths.db_path)
        } else {
            if has_recovery_artifacts(&paths, &initialized_marker)? {
                return Err(AppError::Storage(format!(
                    "Existing AquaSync database is missing at {}. Restore the database file or choose the original data directory before restarting. No replacement database was created.",
                    paths.db_path.display()
                )));
            }
            open_connection(&paths.db_path)
        };
        match opened {
            Ok(mut conn) => {
                run_migrations(&mut conn, &paths.db_path, &paths.backups_dir)?;
                seed_defaults(&conn, DEFAULT_BOOTSTRAP_ARGON2_HASH)?;
                mark_initialized(&initialized_marker)?;

                match reconcile_attachments(&conn, &paths) {
                    Ok(mut warns) => startup_warnings.append(&mut warns),
                    Err(e) => startup_warnings.push(format!("Attachment reconciliation warning: {e}")),
                }

                active_conn = Some(conn);
            }
            Err(AppError::DatabaseCorrupted(msg)) => {
                // Never delete or recreate a damaged database automatically!
                db_integrity_ok = false;
                db_integrity_error = Some(msg.clone());
                startup_warnings.push(format!(
                    "CRITICAL: Database integrity check failed ({}). Use Backup Restore to recover safely.",
                    msg
                ));
            }
            Err(e) => return Err(e),
        }

        Ok(Self {
            paths,
            conn: Mutex::new(active_conn),
            backup_lock: Mutex::new(()),
            db_integrity_ok: Mutex::new(db_integrity_ok),
            db_integrity_error: Mutex::new(db_integrity_error),
            startup_warnings: Mutex::new(startup_warnings),
        })
    }

    /// Runs automatic daily backup off the UI startup path so multi-GB databases launch instantaneously.
    pub fn run_auto_backup_if_due(&self) {
        let Ok(_bkp_guard) = self.backup_lock.lock() else {
            return;
        };
        if !self.db_integrity_ok.lock().map(|g| *g).unwrap_or(false) {
            return;
        }
        let cfg = self.with_conn(|conn| {
            let row: Option<(i64, String, i64, Option<String>)> = conn
                .query_row(
                    "SELECT auto_backup_enabled, backup_dir, backup_retention_days, last_auto_backup_at
                     FROM business_profile WHERE id = 1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .ok();
            Ok(row)
        });
        let Ok(Some((enabled, dir_str, retention_days, last_at))) = cfg else {
            return;
        };
        if enabled == 0 {
            return;
        }
        let due = match last_at {
            None => true,
            Some(ref s) => DateTime::parse_from_rfc3339(s)
                .map(|dt| Utc::now() - dt.with_timezone(&Utc) >= Duration::hours(24))
                .unwrap_or(true),
        };
        if !due {
            return;
        }
        let custom = if dir_str.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(dir_str.trim()))
        };
        let src_conn = match rusqlite::Connection::open_with_flags(
            &self.paths.db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) {
            Ok(c) => {
                let _ = c.busy_timeout(std::time::Duration::from_millis(5000));
                c
            }
            Err(_) => return,
        };
        let bkp_res = backup::create_backup(&src_conn, &self.paths, custom.as_deref(), "daily");
        drop(src_conn);
        match bkp_res {
            Ok(_) => {
                let _ = self.with_conn(|conn| {
                    conn.execute(
                        "UPDATE business_profile SET last_auto_backup_at = ?1 WHERE id = 1",
                        [Utc::now().to_rfc3339()],
                    )?;
                    Ok(())
                });
                let target_dir = custom.unwrap_or_else(|| self.paths.backups_dir.clone());
                let _ = backup::apply_retention(&target_dir, retention_days);
            }
            Err(e) => {
                if let Ok(mut warns) = self.startup_warnings.lock() {
                    warns.push(format!("Auto daily backup failed: {e}"));
                }
            }
        }
    }

    pub fn with_conn<F, T>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&mut Connection) -> AppResult<T>,
    {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".into()))?;
        let Some(ref mut conn) = *guard else {
            let err_msg = self
                .db_integrity_error
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or_else(|| "Database unavailable or corrupted".into());
            return Err(AppError::DatabaseCorrupted(err_msg));
        };
        f(conn)
    }

    pub fn restore_from_backup_folder(&self, backup_folder: &std::path::Path) -> AppResult<PathBuf> {
        let _bkp_guard = self
            .backup_lock
            .lock()
            .map_err(|_| AppError::Internal("Backup lock poisoned".into()))?;
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".into()))?;
        // Close active SQLite handle FIRST so WAL/SHM files are released (critical on Windows)
        *guard = None;

        let pre_dir = match backup::validate_and_restore_backup(&self.paths, backup_folder) {
            Ok(p) => p,
            Err(e) => {
                // Best-effort reopen previous DB if validation failed before swap
                if let Ok(conn) = open_existing_connection(&self.paths.db_path) {
                    *guard = Some(conn);
                }
                return Err(e);
            }
        };

        let conn = match (|| -> AppResult<Connection> {
            let mut c = open_existing_connection(&self.paths.db_path)?;
            verify_db_integrity(&c)?;
            run_migrations(&mut c, &self.paths.db_path, &self.paths.backups_dir)?;
            Ok(c)
        })() {
            Ok(c) => c,
            Err(e) => {
                let _ = backup::rollback_failed_restore(&self.paths, &pre_dir);
                if let Ok(prev) = open_existing_connection(&self.paths.db_path) {
                    *guard = Some(prev);
                }
                return Err(e);
            }
        };
        *guard = Some(conn);

        if let Ok(mut ok) = self.db_integrity_ok.lock() {
            *ok = true;
        }
        if let Ok(mut err) = self.db_integrity_error.lock() {
            *err = None;
        }
        Ok(pre_dir)
    }

    pub fn reload_after_restore(&self) -> AppResult<()> {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".into()))?;
        *guard = None; // Drop old connection handle before opening restored DB

        let conn = match (|| -> AppResult<Connection> {
            let mut c = open_existing_connection(&self.paths.db_path)?;
            verify_db_integrity(&c)?;
            run_migrations(&mut c, &self.paths.db_path, &self.paths.backups_dir)?;
            Ok(c)
        })() {
            Ok(c) => c,
            Err(e) => {
                if let Ok(prev) = open_existing_connection(&self.paths.db_path) {
                    *guard = Some(prev);
                }
                return Err(e);
            }
        };
        *guard = Some(conn);

        if let Ok(mut ok) = self.db_integrity_ok.lock() {
            *ok = true;
        }
        if let Ok(mut err) = self.db_integrity_error.lock() {
            *err = None;
        }
        Ok(())
    }

    /// Checkpoints and truncates the SQLite WAL file cleanly when idle or shutting down.
    pub fn checkpoint_wal_truncate(&self) {
        if let Ok(guard) = self.conn.lock() {
            if let Some(ref conn) = *guard {
                let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
            }
        }
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.checkpoint_wal_truncate();
    }
}
