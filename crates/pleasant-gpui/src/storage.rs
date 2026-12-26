//! Pluggable persistence traits and JSON file storage implementation.
//!
//! # Example
//!
//! ```rust,no_run
//! use pleasant_gpui::settings::PleasantSettings;
//! use pleasant_gpui::storage::{ConfigStorage, JsonFileStorage};
//!
//! let storage = JsonFileStorage::new("settings.json");
//! let settings: PleasantSettings = storage.load().unwrap_or_default();
//! let _ = storage.save(&settings);
//! ```

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use serde::de::DeserializeOwned;
use serde::Serialize;

/// Convenience result alias returned by [`ConfigStorage`] operations.
pub type StorageResult<T> = Result<T, Box<dyn std::error::Error>>;

/// Persistence backend abstraction for loading and saving configuration values `T`.
pub trait ConfigStorage<T>: 'static {
    /// Loads the configuration or returns an error.
    fn load(&self) -> StorageResult<T>;
    /// Persists `config` to backing storage.
    fn save(&self, config: &T) -> StorageResult<()>;
}

/// JSON-serialized file storage backend that creates parent directories as needed.
pub struct JsonFileStorage {
    path: PathBuf,
}

impl JsonFileStorage {
    /// Creates a JSON storage backend targeting `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl<T> ConfigStorage<T> for JsonFileStorage
where
    T: Serialize + DeserializeOwned + Default,
{
    fn load(&self) -> StorageResult<T> {
        match fs::read_to_string(&self.path) {
            Ok(content) => Ok(serde_json::from_str(&content)?),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(T::default()),
            Err(err) => Err(err.into()),
        }
    }

    fn save(&self, config: &T) -> StorageResult<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(config)?;
        let tmp_name = format!(
            ".{}.tmp.{}",
            self.path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config"),
            std::process::id()
        );
        let tmp_path = self.path.with_file_name(tmp_name);
        if let Err(err) = fs::write(&tmp_path, json) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
        if let Err(err) = fs::rename(&tmp_path, &self.path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
        Ok(())
    }
}