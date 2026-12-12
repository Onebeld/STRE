use gpui_kit::{App, BorrowAppContext, Global, Rgba};
use log::error;
use serde::{Deserialize, Serialize};
use crate::storage::ConfigStorage;
use crate::theme::{AppTheme, ThemeId};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WindowSettings {
    pub enable_custom_title_bar: bool,
    pub enable_blur: bool,
    pub opacity_level: f32,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            enable_custom_title_bar: true,
            enable_blur: false,
            opacity_level: 0.85
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PleasantSettings {
    pub active_theme_id: ThemeId,
    pub use_system_accent: bool,
    pub custom_accent: Option<Rgba>,
    pub custom_themes: Vec<AppTheme>,
    #[serde(default)]
    pub window: WindowSettings,
}

impl Default for PleasantSettings {
    fn default() -> Self {
        Self {
            active_theme_id: ThemeId::System,
            use_system_accent: true,
            custom_accent: None,
            custom_themes: Vec::new(),
            window: WindowSettings::default(),
        }
    }
}

impl PleasantSettings {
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

pub struct PleasantSettingsManager {
    settings: PleasantSettings,
    storage: Box<dyn ConfigStorage<PleasantSettings>>,
}

impl Global for PleasantSettingsManager {}

impl PleasantSettingsManager {
    pub fn init(storage: impl ConfigStorage<PleasantSettings>, cx: &mut App) {
        let settings = storage.load().unwrap_or_default();
        let active_theme = settings.resolve_active_theme();

        AppTheme::apply(active_theme, cx);

        cx.set_global(Self {
            settings,
            storage: Box::new(storage),
        });
    }

    pub fn current(&self) -> &PleasantSettings {
        &self.settings
    }

    pub fn update(cx: &mut App, f: impl FnOnce(&mut PleasantSettings)) {
        let active_theme = cx.update_global::<Self, _>(|manager, _| {
            f(&mut manager.settings);
            if let Err(err) = manager.storage.save(&manager.settings) {
                error!("Failed to save PleasantSettings: {err}")
            }
            manager.settings.resolve_active_theme()
        });

        AppTheme::apply(active_theme, cx);

        cx.refresh_windows();
    }
}