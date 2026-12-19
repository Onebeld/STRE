//! Persistent UI configuration and global settings manager.
//!
//! # Example
//!
//! ```rust
//! use pleasant_gpui::settings::PleasantSettings;
//! use pleasant_gpui::theme::ThemeId;
//!
//! let settings = PleasantSettings::default();
//! assert_eq!(settings.active_theme_id, ThemeId::System);
//! assert!(settings.use_system_accent);
//! ```

use gpui::{App, BorrowAppContext, Global, Rgba, SharedString};
use log::error;
use serde::{Deserialize, Serialize};
use crate::storage::ConfigStorage;
use crate::theme::{AppTheme, ThemeId};

/// Window decoration and translucency preferences.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WindowSettings {
    /// Whether to draw the custom Pleasant title bar.
    pub enable_custom_title_bar: bool,
    /// Whether backdrop blur is requested when supported by the OS.
    pub enable_blur: bool,
    /// Translucent window surface opacity level (`0.0..=1.0`).
    pub opacity_level: f32,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            enable_custom_title_bar: true,
            enable_blur: true,
            opacity_level: 0.85
        }
    }
}

/// Top-level persisted PleasantUI appearance and window configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PleasantSettings {
    /// Selected theme identifier.
    pub active_theme_id: ThemeId,
    /// Whether to follow the OS accent color instead of `custom_accent`.
    pub use_system_accent: bool,
    /// Optional explicit user accent color.
    pub custom_accent: Option<Rgba>,
    /// User-defined themes persisted alongside the configuration.
    pub custom_themes: Vec<AppTheme>,
    /// Window appearance settings.
    #[serde(default)]
    pub window: WindowSettings,
    #[serde(default)]
    /// Optional explicit font.
    pub font_family: Option<SharedString>,
}

impl Default for PleasantSettings {
    fn default() -> Self {
        Self {
            active_theme_id: ThemeId::System,
            use_system_accent: true,
            custom_accent: None,
            custom_themes: Vec::new(),
            window: WindowSettings::default(),
            font_family: None,
        }
    }
}

impl PleasantSettings {
    /// Returns all built-in preset themes followed by any persisted custom themes.
    pub fn all_themes(&self) -> Vec<AppTheme> {
        let mut themes = AppTheme::presets();
        themes.extend(self.custom_themes.clone());
        themes
    }

    /// Resolves [`PleasantSettings::active_theme_id`] against available presets and custom themes.
    pub fn resolve_active_theme(&self) -> AppTheme {
        self.all_themes()
            .into_iter()
            .find(|t| t.id == self.active_theme_id)
            .unwrap_or_else(AppTheme::light)
    }
}

/// Global manager that loads, updates, and persists [`PleasantSettings`].
///
/// # Example
///
/// ```rust,no_run
/// # use gpui::App;
/// use pleasant_gpui::settings::PleasantSettingsManager;
/// use pleasant_gpui::theme::ThemeId;
///
/// # fn toggle_dark(cx: &mut App) {
/// PleasantSettingsManager::update(cx, |s| {
///     s.active_theme_id = ThemeId::Dark;
/// });
/// # }
/// ```
pub struct PleasantSettingsManager {
    settings: PleasantSettings,
    storage: Box<dyn ConfigStorage<PleasantSettings>>,
}

impl Global for PleasantSettingsManager {}

impl PleasantSettingsManager {
    /// Initializes the global settings manager using `storage` and applies the resolved theme.
    pub fn init(storage: impl ConfigStorage<PleasantSettings>, cx: &mut App) {
        let settings = storage.load().unwrap_or_default();
        let active_theme = settings.resolve_active_theme();

        AppTheme::apply(active_theme, cx);

        cx.set_global(Self {
            settings,
            storage: Box::new(storage),
        });
    }

    /// Returns a read-only reference to the current settings snapshot.
    pub fn current(&self) -> &PleasantSettings {
        &self.settings
    }

    /// Mutates the settings in-place, persists them to storage, and reapplies the active theme.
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