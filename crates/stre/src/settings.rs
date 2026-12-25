use engine::dbpf::converter::NamingConvention;
use gpui::Global;
use pleasant_gpui::storage::{ConfigStorage, JsonFileStorage};
use serde::{Deserialize, Serialize};
use crate::get_settings_dir;
use crate::localization::detect_system_locale;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub locale: String,
    pub naming_convention: Option<NamingConvention>,
}

impl Global for AppSettings {}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            locale: detect_system_locale(),
            naming_convention: None,
        }
    }
}

impl AppSettings {
    pub fn save(&self) {
        if let Ok(settings_dir) = get_settings_dir() {
            let storage = JsonFileStorage::new(settings_dir.join("app.json"));
            let _ = storage.save(self);
        }
    }
}
