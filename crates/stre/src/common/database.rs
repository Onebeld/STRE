use std::path::PathBuf;
use engine::database::{DatabaseStats, ResourceDatabase};
use gpui::Global;
use crate::common::define_path::{get_database_path, get_game_version, locate_sims4};

#[derive(Debug, Clone)]
pub enum DatabaseStatus {
    NotFound,
    OpenError {
        path: PathBuf,
        error: String,
    },
    Ready {
        path: PathBuf,
        stats: DatabaseStats,
        base_path: Option<PathBuf>,
        db_game_version: Option<String>,
        current_game_version: Option<String>,
        version_mismatch: bool,
    },
}

impl Global for DatabaseStatus {}

impl DatabaseStatus {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }

    pub fn base_path(&self) -> Option<PathBuf> {
        match self {
            Self::Ready { base_path, .. } => base_path.clone(),
            _ => None,
        }
    }
}

pub fn open_database() -> Result<ResourceDatabase, String> {
    let db_path = get_database_path()
        .ok_or_else(|| "Could not resolve the Documents/STRE directory".to_string())?;
    ResourceDatabase::open(&db_path).map_err(|e| e.to_string())
}

pub fn check_database_status() -> DatabaseStatus {
    let Some(db_path) = get_database_path() else {
        return DatabaseStatus::NotFound;
    };

    if !db_path.is_file() {
        return DatabaseStatus::NotFound;
    }

    match ResourceDatabase::open(&db_path) {
        Ok(db) => {
            let stats = match db.get_stats() {
                Ok(stats) => stats,
                Err(err) => {
                    log::warn!("Failed to read database stats from '{}': {}", db_path.display(), err);
                    return DatabaseStatus::OpenError {
                        path: db_path,
                        error: err.to_string(),
                    };
                }
            };

            if stats.packages_count == 0 && stats.resources_count == 0 {
                return DatabaseStatus::NotFound;
            }

            // Ensure newer schema tables (e.g. `addons`) exist on pre-existing databases.
            if let Err(err) = db.get_addons() {
                log::warn!("Database '{}' is missing expected tables: {}", db_path.display(), err);
                return DatabaseStatus::OpenError {
                    path: db_path,
                    error: err.to_string(),
                };
            }

            let base_path = db.get_base_path().ok().flatten();
            let db_game_version = db.get_game_version().ok().flatten();

            let game_dir = base_path
                .as_ref()
                .filter(|p| p.is_dir())
                .cloned()
                .or_else(locate_sims4);

            let current_game_version = game_dir.as_deref().and_then(get_game_version);
            let version_mismatch = match (&db_game_version, &current_game_version) {
                (Some(db_ver), Some(cur_ver)) => db_ver != cur_ver,
                (None, Some(_)) => true,
                _ => false,
            };

            DatabaseStatus::Ready {
                path: db_path,
                stats,
                base_path,
                db_game_version,
                current_game_version,
                version_mismatch,
            }
        }
        Err(err) => {
            log::warn!("Failed to open existing database '{}': {}", db_path.display(), err);
            DatabaseStatus::OpenError {
                path: db_path,
                error: err.to_string(),
            }
        }
    }
}
