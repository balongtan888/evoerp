use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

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
        if fs::rename(&tmp, &self.path).is_err() {
            // Windows does not replace an existing destination with rename.
            if self.path.exists() {
                fs::remove_file(&self.path)?;
                fs::rename(&tmp, &self.path)?;
            } else {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        Ok(())
    }
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}
