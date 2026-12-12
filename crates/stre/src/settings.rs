use gpui_kit::Global;
use pleasant_gpui::theme::{AppTheme, ThemeId};
use serde::{Deserialize, Serialize};
use crate::localization::detect_system_locale;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub locale: String
}

impl Global for AppSettings {}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            locale: detect_system_locale()
        }
    }
}

impl AppSettings {
    
}