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
use crate::system_accent::SystemAccent;
use crate::theme::{AppTheme, ThemeId};
use crate::utils::color::pack_rgb;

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
#[serde(default)]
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
        self.resolve_active_theme_with_dark(false)
    }

    /// Resolves [`PleasantSettings::active_theme_id`], using `system_is_dark` when
    /// [`ThemeId::System`] is selected.
    pub fn resolve_active_theme_with_dark(&self, system_is_dark: bool) -> AppTheme {
        if self.active_theme_id == ThemeId::System {
            let mut theme = if system_is_dark {
                AppTheme::dark()
            } else {
                AppTheme::light()
            };
            theme.id = ThemeId::System;
            return theme;
        }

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
        apply_accent_settings(&settings, cx);

        cx.set_global(Self {
            settings,
            storage: Box::new(storage),
        });
    }

    /// Returns a read-only reference to the current settings snapshot.
    pub fn current(&self) -> &PleasantSettings {
        &self.settings
    }

    /// Mutates the settings in-place, persists them to storage, and applies any theme or accent changes.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut PleasantSettings)) {
        let current_is_dark = cx.try_global::<AppTheme>().is_some_and(|t| t.is_dark);

        let (theme_update, accent_snapshot) = cx.update_global::<Self, _>(|manager, _| {
            let prev_theme_id = manager.settings.active_theme_id.clone();
            let prev_custom_themes = manager.settings.custom_themes.clone();
            let prev_use_sys_accent = manager.settings.use_system_accent;
            let prev_custom_accent = manager.settings.custom_accent;

            f(&mut manager.settings);
            if let Err(err) = manager.storage.save(&manager.settings) {
                error!("Failed to save PleasantSettings: {err}")
            }

            let theme_changed = manager.settings.active_theme_id != prev_theme_id
                || manager.settings.custom_themes != prev_custom_themes;
            let accent_changed = manager.settings.use_system_accent != prev_use_sys_accent
                || manager.settings.custom_accent != prev_custom_accent;

            let next_theme = theme_changed.then(|| {
                manager
                    .settings
                    .resolve_active_theme_with_dark(current_is_dark)
            });
            let next_accent = accent_changed.then_some((
                manager.settings.use_system_accent,
                manager.settings.custom_accent,
            ));

            (next_theme, next_accent)
        });

        if let Some(active_theme) = theme_update {
            AppTheme::apply(active_theme, cx);
        }

        if let Some((use_system, custom)) = accent_snapshot {
            apply_accent_values(use_system, custom, cx);
        }

        cx.refresh_windows();
    }
}

fn apply_accent_settings(settings: &PleasantSettings, cx: &mut App) {
    apply_accent_values(settings.use_system_accent, settings.custom_accent, cx);
}

fn apply_accent_values(use_system: bool, custom: Option<Rgba>, cx: &mut App) {
    if !use_system
        && let Some(rgba) = custom
    {
        let hex = pack_rgb(rgba.r * 255.0, rgba.g * 255.0, rgba.b * 255.0);
        cx.set_global(SystemAccent::from_hex(hex));
    } else {
        SystemAccent::sync(cx);
    }
}