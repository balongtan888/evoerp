use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{EvoError, Result};
use crate::model::{Database, SCHEMA_VERSION};

/// A database file plus its in-memory copy. Every mutating operation is
/// followed by `save()`, which writes atomically (temp file + rename).
#[derive(Debug, Clone)]
pub struct Store {
    pub path: PathBuf,
    pub db: Database,
}

impl Store {
    /// Open an existing database, or start an empty one when the file does
    /// not exist yet (call `save()` to materialise it).
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let db = if path.exists() {
            let text = fs::read_to_string(&path)?;
            if text.trim().is_empty() {
                Database::default()
            } else {
                serde_json::from_str(&text)?
            }
        } else {
            Database::default()
        };
        let mut store = Store { path, db };
        if store.db.schema_version == 0 {
            store.db.schema_version = SCHEMA_VERSION;
        }
        if store.db.schema_version > SCHEMA_VERSION {
            return Err(EvoError::Validation(format!(
                "database schema_version {} is newer than supported {}",
                store.db.schema_version, SCHEMA_VERSION
            )));
        }
        store.db.reconcile_seq();
        Ok(store)
    }

    /// Write the database to disk atomically.
    pub fn save(&self) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            if !dir.as_os_str().is_empty() {
                fs::create_dir_all(dir)?;
            }
        }
        let tmp = tmp_path(&self.path);
        let text = serde_json::to_string_pretty(&self.db)?;
        let existing_permissions = fs::metadata(&self.path).ok().map(|m| m.permissions());
        let write_result: Result<()> = (|| {
            let mut fh = create_temp_file(&tmp, existing_permissions.as_ref())?;
            fh.write_all(text.as_bytes())?;
            fh.write_all(b"\n")?;
            fh.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        if let Err(primary_err) = fs::rename(&tmp, &self.path) {
            // Only Windows needs the remove-then-rename fallback. On Unix a
            // failed rename must never delete the existing database.
            #[cfg(windows)]
            {
                if self.path.exists() {
                    fs::remove_file(&self.path)?;
                    if let Err(second_err) = fs::rename(&tmp, &self.path) {
                        let _ = fs::remove_file(&tmp);
                        return Err(second_err.into());
                    }
                    return Ok(());
                }
            }
            let _ = fs::remove_file(&tmp);
            return Err(primary_err.into());
        }
        // On Unix fsync the containing directory so the rename itself is
        // durable after a crash. Best-effort: some filesystems reject fsync
        // on directory handles.
        #[cfg(unix)]
        if let Some(dir) = self.path.parent() {
            let dir = if dir.as_os_str().is_empty() {
                Path::new(".")
            } else {
                dir
            };
            if let Ok(handle) = File::open(dir) {
                let _ = handle.sync_all();
            }
        }
        Ok(())
    }
}

/// Create the temp file with `create_new` (never follows a pre-planted
/// symlink) and keep the existing database's permission bits. New database
/// files default to owner-only `0600` on Unix.
fn create_temp_file(tmp: &Path, permissions: Option<&fs::Permissions>) -> std::io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mode = permissions
            .map(|p| p.mode() & 0o777)
            .unwrap_or(0o600);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(tmp)
    }
    #[cfg(not(unix))]
    {
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(tmp)?;
        if let Some(p) = permissions {
            file.set_permissions(p.clone())?;
        }
        Ok(file)
    }
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    name.push(format!(".{}.{}.tmp", std::process::id(), seq));
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Database;

    #[test]
    fn save_is_atomic_and_leaves_no_temp_files() {
        let dir = std::env::temp_dir().join(format!("evoerp-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("db.json");
        let store = Store {
            path: path.clone(),
            db: Database::default(),
        };
        store.save().unwrap();
        store.save().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.trim_end().ends_with('}'));
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["db.json".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_reconciles_sequence_counters_for_existing_rows() {
        let dir = std::env::temp_dir().join(format!("evoerp-reconcile-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.json");
        fs::write(
            &path,
            r#"{
              "schema_version": 1,
              "seq": {"customer": 0, "supplier": 0, "item": 0, "warehouse": 0, "stock_move": 0, "sales_order": 0},
              "customers": [{"id": "CUST-0007", "name": "Legacy", "created_at": "2026-01-01T00:00:00Z"}],
              "items": [{"id": "ITEM-0003", "sku": "SKU-1", "name": "Bolt", "created_at": "2026-01-01T00:00:00Z"}],
              "sales_orders": [{"id": "SO-0002", "customer_id": "CUST-0007", "status": "draft", "lines": [], "total": 0.0, "created_at": "2026-01-01T00:00:00Z"}]
            }"#,
        )
        .unwrap();
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.db.seq.customer, 7);
        assert_eq!(store.db.seq.item, 3);
        assert_eq!(store.db.seq.sales_order, 2);
        let customer = crate::ops::create_customer(&mut store.db, "New", "", "", "", 0.0).unwrap();
        assert_eq!(customer.id, "CUST-0008");
        let item = crate::ops::create_item(&mut store.db, "SKU-2", "Nut", "pcs", 1.0, 0.0).unwrap();
        assert_eq!(item.id, "ITEM-0004");
        let order = crate::ops::create_sales_order(
            &mut store.db,
            "CUST-0007",
            &[("SKU-1".to_string(), 1.0, Some(1.0))],
            "",
        )
        .unwrap();
        assert_eq!(order.id, "SO-0003");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn save_defaults_to_owner_only_and_preserves_existing_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("evoerp-perms-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("db.json");
        let store = Store {
            path: path.clone(),
            db: Database::default(),
        };
        store.save().unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        store.save().unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        let _ = fs::remove_dir_all(&dir);
    }
}
