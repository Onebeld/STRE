//! Pleasant-styled UI controls, themes, effects, and utilities for GPUI.
//!
//! Call [`apply`] during application startup to initialize settings persistence,
//! apply the active [`theme::AppTheme`], and synchronize [`system_accent::SystemAccent`].
//!
//! # Example
//!
//! ```rust,no_run
//! use std::path::PathBuf;
//! # use gpui::App;
//!
//! # fn init(cx: &mut App) {
//! pleasant_gpui::apply(cx, PathBuf::from("settings.json"));
//! # }
//! ```

use std::path::PathBuf;
use gpui::App;
use crate::settings::PleasantSettingsManager;
use crate::storage::JsonFileStorage;
use crate::system_accent::SystemAccent;

/// Core Fluent-inspired UI controls and layout panels.
pub mod controls;
/// Visual effects such as ripples, elevation shadows, smooth collapse, and inertial scrolling.
pub mod effects;
/// SVG icon registry, tint/cache management, and custom icon macro.
pub mod icons;
/// High-quality raster image loading, caching, and scaled rendering.
pub mod images;
/// Native OS window chrome and menu helpers.
mod native;
/// Persistent application settings and theme selection state.
pub mod settings;
/// Adaptive interaction State Layers for control surfaces.
pub mod state_layer;
/// Config storage traits and JSON file persistence backend.
pub mod storage;
/// System accent color detection and derived palette shades.
pub mod system_accent;
/// Theme color tokens, preset palettes, and custom theme definitions.
pub mod theme;
/// Shared design constants (radii, font sizes, opacities, and transitions).
pub mod constants;
/// Reusable utilities for colors, dates/times, transitions, scaling, and layouts.
pub mod utils;
pub mod helpers;
/// Semantic typographic scale ([`typography::TextRole`]) and [`typography::TypographyExt`] helper.
pub mod typography;

rust_i18n::i18n!();

/// Initializes [`PleasantSettingsManager`] from `settings_path`, applies the resolved
/// [`theme::AppTheme`], and synchronizes [`SystemAccent`] with the operating system.
///
/// Returns `true` if the global [`SystemAccent`] changed or was initialized for the first time.
///
/// # Example
///
/// ```rust,no_run
/// use std::path::PathBuf;
/// # use gpui::App;
/// # fn setup(cx: &mut App) {
/// let changed = pleasant_gpui::apply(cx, PathBuf::from("config/pleasant.json"));
/// # let _ = changed;
/// # }
/// ```
pub fn apply(cx: &mut App, settings_path: PathBuf) -> bool {
    let storage = JsonFileStorage::new(settings_path);
    PleasantSettingsManager::init(storage, cx);

    SystemAccent::sync(cx)
}