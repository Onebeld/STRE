use gpui_kit::Global;
use pleasant_gpui::theme::{AppTheme, ThemeId};
use serde::{Deserialize, Serialize};
use crate::localization::detect_system_locale;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub locale: String,
    pub active_theme_id: ThemeId,
    pub use_system_accent: bool,
    pub custom_themes: Vec<AppTheme>
}

impl Global for AppConfig {}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            locale: detect_system_locale(),
            active_theme_id: ThemeId::System,
            use_system_accent: true,
            custom_themes: Vec::new()
        }
    }
}

impl AppConfig {
    pub fn all_themes(&self) -> Vec<AppTheme> {
        let mut themes = AppTheme::presets();
        themes.extend(self.custom_themes.clone());
        themes
    }

    pub fn resolve_active_theme(&self) -> AppTheme {
        self.all_themes()
            .into_iter()
            .find(|t| t.id == self.active_theme_id)
            .unwrap_or_else(AppTheme::light)
    }
}