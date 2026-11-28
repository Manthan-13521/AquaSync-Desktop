use crate::auth::DEFAULT_BOOTSTRAP_ARGON2_HASH;
use crate::backup;
use crate::db::{open_connection, run_migrations, seed_defaults, verify_db_integrity, DbPaths};
use crate::error::{AppError, AppResult};
use crate::storage::reconcile_attachments;
use chrono::{DateTime, Duration, Utc};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct AppState {
    pub paths: DbPaths,
    pub conn: Mutex<Option<Connection>>,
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

        match open_connection(&paths.db_path) {
            Ok(mut conn) => {
                run_migrations(&mut conn, &paths.db_path, &paths.backups_dir)?;
                seed_defaults(&conn, DEFAULT_BOOTSTRAP_ARGON2_HASH)?;

                match reconcile_attachments(&conn, &paths) {
                    Ok(mut warns) => startup_warnings.append(&mut warns),
                    Err(e) => startup_warnings.push(format!("Attachment reconciliation warning: {e}")),
                }

                // Trigger automatic daily backup if enabled and >= 24h elapsed
                let auto_cfg: Option<(i64, String, i64, Option<String>)> = conn
                    .query_row(
                        "SELECT auto_backup_enabled, backup_dir, backup_retention_days, last_auto_backup_at
                         FROM business_profile WHERE id = 1",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .ok();

                if let Some((enabled, dir_str, retention_days, last_at)) = auto_cfg {
                    if enabled != 0 {
                        let due = match last_at {
                            None => true,
                            Some(ref s) => DateTime::parse_from_rfc3339(s)
                                .map(|dt| Utc::now() - dt.with_timezone(&Utc) >= Duration::hours(24))
                                .unwrap_or(true),
                        };
                        if due {
                            let custom = if dir_str.trim().is_empty() {
                                None
                            } else {
                                Some(PathBuf::from(dir_str.trim()))
                            };
                            match backup::create_backup(&conn, &paths, custom.as_deref(), "daily") {
                                Ok(_) => {
                                    let _ = conn.execute(
                                        "UPDATE business_profile SET last_auto_backup_at = ?1 WHERE id = 1",
                                        [Utc::now().to_rfc3339()],
                                    );
                                    let target_dir = custom.unwrap_or_else(|| paths.backups_dir.clone());
                                    let _ = backup::apply_retention(&target_dir, retention_days);
                                }
                                Err(e) => {
                                    startup_warnings.push(format!("Auto daily backup failed: {e}"));
                                }
                            }
                        }
                    }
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
            db_integrity_ok: Mutex::new(db_integrity_ok),
            db_integrity_error: Mutex::new(db_integrity_error),
            startup_warnings: Mutex::new(startup_warnings),
        })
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
                if let Ok(conn) = open_connection(&self.paths.db_path) {
                    *guard = Some(conn);
                }
                return Err(e);
            }
        };

        let mut conn = open_connection(&self.paths.db_path)?;
        verify_db_integrity(&conn)?;
        run_migrations(&mut conn, &self.paths.db_path, &self.paths.backups_dir)?;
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

        let mut conn = open_connection(&self.paths.db_path)?;
        verify_db_integrity(&conn)?;
        run_migrations(&mut conn, &self.paths.db_path, &self.paths.backups_dir)?;
        *guard = Some(conn);

        if let Ok(mut ok) = self.db_integrity_ok.lock() {
            *ok = true;
        }
        if let Ok(mut err) = self.db_integrity_error.lock() {
            *err = None;
        }
        Ok(())
    }
}
