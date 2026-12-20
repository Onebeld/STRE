//! Resolved border/corner extraction and common disabled surface styling helpers.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::utils::rem_scale::spx;
//! use pleasant_gpui::utils::style::{PleasantStyledExt, ResolvedCorners};
//!
//! let mut s = StyleRefinement::default();
//! let top_rounded = ResolvedCorners::from_style(&s, spx(8.0)).top_only();
//! let _ = (top_rounded, div().disabled_style(true));
//! ```

use gpui::*;
use crate::constants::DISABLED_OPACITY;

/// Per-corner [`AbsoluteLength`] values resolved from a [`StyleRefinement`].
#[derive(Debug, Clone, Copy)]
pub struct ResolvedCorners {
    pub top_left: AbsoluteLength,
    pub top_right: AbsoluteLength,
    pub bottom_right: AbsoluteLength,
    pub bottom_left: AbsoluteLength,
}

impl ResolvedCorners {
    const ZERO: AbsoluteLength = AbsoluteLength::Pixels(px(0.0));

    pub fn from_style(style: &StyleRefinement, default_radius: impl Into<AbsoluteLength>) -> Self {
        let fallback = default_radius.into();
        Self {
            top_left: style.corner_radii.top_left.unwrap_or(fallback),
            top_right: style.corner_radii.top_right.unwrap_or(fallback),
            bottom_right: style.corner_radii.bottom_right.unwrap_or(fallback),
            bottom_left: style.corner_radii.bottom_left.unwrap_or(fallback),
        }
    }

    pub fn take_from(style: &mut StyleRefinement, default_radius: impl Into<AbsoluteLength>) -> Self {
        let fallback = default_radius.into();
        Self {
            top_left: style.corner_radii.top_left.take().unwrap_or(fallback),
            top_right: style.corner_radii.top_right.take().unwrap_or(fallback),
            bottom_right: style.corner_radii.bottom_right.take().unwrap_or(fallback),
            bottom_left: style.corner_radii.bottom_left.take().unwrap_or(fallback),
        }
    }

    pub fn top_only(self) -> Self {
        Self {
            bottom_right: Self::ZERO,
            bottom_left: Self::ZERO,
            ..self
        }
    }

    pub fn bottom_only(self) -> Self {
        Self {
            top_left: Self::ZERO,
            top_right: Self::ZERO,
            ..self
        }
    }

    pub fn left_only(self) -> Self {
        Self {
            top_right: Self::ZERO,
            bottom_right: Self::ZERO,
            ..self
        }
    }

    pub fn right_only(self) -> Self {
        Self {
            top_left: Self::ZERO,
            bottom_left: Self::ZERO,
            ..self
        }
    }

    pub fn apply_to<E: Styled>(self, element: &mut E) {
        let cr = &mut element.style().corner_radii;
        cr.top_left = Some(self.top_left);
        cr.top_right = Some(self.top_right);
        cr.bottom_right = Some(self.bottom_right);
        cr.bottom_left = Some(self.bottom_left);
    }
}

/// Extracted surface corners, background fill, and border stroke widths from a root [`StyleRefinement`].
#[derive(Clone)]
pub struct SurfaceStyle {
    pub corners: ResolvedCorners,
    pub background: Option<Fill>,
    pub border_color: Option<Hsla>,
    pub border_top: Option<AbsoluteLength>,
    pub border_right: Option<AbsoluteLength>,
    pub border_bottom: Option<AbsoluteLength>,
    pub border_left: Option<AbsoluteLength>,
}

impl SurfaceStyle {
    pub fn take_from(
        root_style: &mut StyleRefinement,
        default_radius: impl Into<AbsoluteLength>,
    ) -> Self {
        Self {
            corners: ResolvedCorners::take_from(root_style, default_radius),
            background: root_style.background.take(),
            border_color: root_style.border_color.take(),
            border_top: root_style.border_widths.top.take(),
            border_right: root_style.border_widths.right.take(),
            border_bottom: root_style.border_widths.bottom.take(),
            border_left: root_style.border_widths.left.take(),
        }
    }

    pub fn take_keeping_root_corners(
        root_style: &mut StyleRefinement,
        default_radius: impl Into<AbsoluteLength>,
    ) -> Self {
        Self {
            corners: ResolvedCorners::from_style(root_style, default_radius),
            background: root_style.background.take(),
            border_color: root_style.border_color.take(),
            border_top: root_style.border_widths.top.take(),
            border_right: root_style.border_widths.right.take(),
            border_bottom: root_style.border_widths.bottom.take(),
            border_left: root_style.border_widths.left.take(),
        }
    }

    pub fn apply_to<E: Styled>(&self, element: &mut E) {
        self.apply_with_corners(element, self.corners);
    }

    pub fn apply_with_corners<E: Styled>(&self, element: &mut E, corners: ResolvedCorners) {
        corners.apply_to(element);
        let s = element.style();

        if let Some(bg) = self.background.clone() {
            s.background = Some(bg);
        }
        if let Some(bc) = self.border_color {
            s.border_color = Some(bc);
        }
        if self.border_top.is_some() {
            s.border_widths.top = self.border_top;
        }
        if self.border_right.is_some() {
            s.border_widths.right = self.border_right;
        }
        if self.border_bottom.is_some() {
            s.border_widths.bottom = self.border_bottom;
        }
        if self.border_left.is_some() {
            s.border_widths.left = self.border_left;
        }
    }
}

/// Extension trait providing disabled opacity and cursor styling on any [`Styled`] element.
pub trait PleasantStyledExt: Styled + Sized {
    /// Applies disabled opacity (`0.5`) and `not-allowed` cursor when `disabled` is `true`.
    fn disabled_style(self, disabled: bool) -> Self {
        if disabled {
            self.opacity(DISABLED_OPACITY).cursor_not_allowed()
        } else {
            self
        }
    }
}

impl<E: Styled> PleasantStyledExt for E {}