//! Shared design tokens, animation durations, and geometry constants.
//!
//! Geometry constants are expressed in [`Rems`] via [`spx`] so they scale automatically
//! with [`crate::utils::rem_scale::RemScale`].
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::constants::{CONTROL_CORNER_RADIUS, FONT_SIZE};
//!
//! let card = div()
//!     .rounded(CONTROL_CORNER_RADIUS)
//!     .text_size(FONT_SIZE);
//! # let _ = card;
//! ```

use std::time::Duration;
use gpui::Rems;
use crate::typography::TextRole;
use crate::utils::rem_scale::spx;

/// Standard rounded corner radius (`8px` at `1.0x` scale) used by input and popup surfaces.
pub const CONTROL_CORNER_RADIUS: Rems = spx(8.0);
/// Default body font size (`14px` at `1.0x` scale).
pub const FONT_SIZE: Rems = TextRole::Body.size();
/// Pill/capsule corner radius constant clamped by GPUI to half the element height.
pub const ROUNDED_CONTROL_CORNER_RADIUS: Rems = spx(f32::MAX);

/// Opacity applied to disabled controls (`0.5`).
pub const DISABLED_OPACITY: f32 = 0.5;

/// Quick micro-interaction transition duration (`50ms`).
pub const FAST_TRANSITION: Duration = Duration::from_millis(50);
/// Standard pointer hover/press transition duration (`100ms`).
pub const NORMAL_TRANSITION: Duration = Duration::from_millis(100);
/// Default popup open transition duration (`140ms`).
pub const POPUP_OPEN_DURATION: Duration = Duration::from_millis(140);
/// Tooltip fade transition duration (`200ms`).
pub const TOOLTIP_FADE_DURATION: Duration = Duration::from_millis(200);

/// Scroll step in pixels for multi-line text inputs (`15.0`).
pub const TEXTAREA_SCROLL_STEP: f64 = 15.0;