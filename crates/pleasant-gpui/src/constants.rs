use std::time::Duration;
use gpui::{px, Pixels};

pub const CONTROL_CORNER_RADIUS: Pixels = px(8.0);
pub const FONT_SIZE: Pixels = px(14.0);
pub const ROUNDED_CONTROL_CORNER_RADIUS: Pixels = px(f32::MAX);

pub const DISABLED_OPACITY: f32 = 0.5;

pub const FAST_TRANSITION: Duration = Duration::from_millis(50);
pub const NORMAL_TRANSITION: Duration = Duration::from_millis(100);
pub const POPUP_OPEN_DURATION: Duration = Duration::from_millis(140);
pub const TOOLTIP_FADE_DURATION: Duration = Duration::from_millis(200);

pub const TEXTAREA_SCROLL_STEP: f64 = 15.0;