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
        {
            let mut fh = File::create(&tmp)?;
            fh.write_all(text.as_bytes())?;
            fh.write_all(b"\n")?;
            fh.sync_all()?;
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
}
