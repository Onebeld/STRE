//! Shared UI, geometry, color, transition, date/time, and macro utilities.

/// Color contrast, interpolation, and RGB packing helpers.
pub mod color;
/// `ElementId` suffix and index helpers.
pub mod elements;
/// Easing functions, `PleasantTransition`, and keyed animation hooks.
pub mod transition;
/// Surface corners, disabled styling, and extracted style helpers.
pub mod style;
/// `RemSize`-based proportional scaling (`spx`, `px_to_spx`, `RemScale`).
pub mod rem_scale;
/// Angle quantization and device-pixel alignment helpers for rotated views.
pub mod rotation;
/// Padding/border-adjusted inner content bounds helper.
pub mod bounds;
/// Concise flex container builders (`v_stack`, `h_stack`, `center`, `spacer`).
pub mod layout;
/// Pre-styled structural helpers (`divider_h`, `divider_v`, `surface_card`, `form_row`).
pub mod ui;
/// Grouping helpers for segmented/stacked controls.
pub mod controls;
/// High-level modal confirmation and dialog footer builders.
pub mod dialogs;
/// Single/multiline text input state builders and extension methods.
pub mod input;
/// Pointer hover/press tracking hooks and keyboard keystroke helpers.
pub mod interactive;
/// Shared callback type aliases for UI event handlers.
pub mod callbacks;
/// Declarative `impl_styled!`, `impl_disableable!`, `impl_corner_radius!`, etc. macros.
pub mod macros;
/// List/combo item renderer builders.
pub mod items;
/// UTF-8 boundary, word selection, and text run slicing helpers.
pub mod text;
/// Pure-Rust civil date, date range, and wall-clock time types.
pub mod date_time;
pub(crate) mod media;
pub(crate) mod progress;
pub mod formatting;