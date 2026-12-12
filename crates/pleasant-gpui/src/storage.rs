use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use serde::de::DeserializeOwned;
use serde::Serialize;

pub type StorageResult<T> = Result<T, Box<dyn std::error::Error>>;

pub trait ConfigStorage<T>: 'static {
    fn load(&self) -> StorageResult<T>;
    fn save(&self, config: &T) -> StorageResult<()>;
}

pub struct JsonFileStorage {
    path: PathBuf,
}

impl JsonFileStorage {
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
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(config)?;
        fs::write(&self.path, json)?;
        Ok(())
    }
}