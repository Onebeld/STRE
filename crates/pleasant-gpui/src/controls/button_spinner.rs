//! Container pairing arbitrary child content with up/down [`PleasantRepeatButton`] spinner arrows.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::button_spinner::{PleasantButtonSpinner, SpinDirection};
//!
//! let spinner = PleasantButtonSpinner::new("qty-spinner")
//!     .child("42")
//!     .on_spin(|dir, _window, _cx| {
//!         let _ = matches!(dir, SpinDirection::Increase);
//!     });
//! # let _ = spinner;
//! ```

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::Disableable;
use crate::constants::{CONTROL_CORNER_RADIUS, DISABLED_OPACITY, ROUNDED_CONTROL_CORNER_RADIUS};
use crate::controls::button::PleasantButtonSize;
use crate::controls::repeat_button::PleasantRepeatButton;
use crate::icons::PleasantIcon;
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::theme::AppTheme;
use crate::utils::color::ColorExt;
use crate::utils::elements::ElementIdExt;
use crate::utils::layout::{h_stack, v_stack};
use crate::utils::rem_scale::spx;

/// Side of [`PleasantButtonSpinner`] where the increment/decrement buttons appear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonSpinnerLocation {
    #[default]
    Right,
    Left,
}

/// Direction emitted by [`PleasantButtonSpinner`] repeat buttons and wheel events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinDirection {
    Increase,
    Decrease,
}

/// Shared callback type invoked when a [`PleasantButtonSpinner`] steps up or down.
pub type SpinHandler = Rc<dyn Fn(SpinDirection, &mut Window, &mut App) + 'static>;

/// Content wrapper adding stacked repeating up/down spin buttons and mouse-wheel stepping.
#[derive(IntoElement)]
pub struct PleasantButtonSpinner {
    id: ElementId,
    location: ButtonSpinnerLocation,
    allow_spin: bool,
    show_spinner: bool,
    can_increase: bool,
    can_decrease: bool,
    disabled: bool,
    error: bool,
    corner_radius: AbsoluteLength,
    child: Option<AnyElement>,
    on_spin: Option<SpinHandler>,
    style: StyleRefinement,
}

impl PleasantButtonSpinner {
    /// Creates a [`PleasantButtonSpinner`] with buttons on the right.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            location: ButtonSpinnerLocation::Right,
            allow_spin: true,
            show_spinner: true,
            can_increase: true,
            can_decrease: true,
            disabled: false,
            error: false,
            corner_radius: ROUNDED_CONTROL_CORNER_RADIUS.into(),
            child: None,
            on_spin: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn location(mut self, location: ButtonSpinnerLocation) -> Self {
        self.location = location;
        self
    }

    pub fn left(self) -> Self {
        self.location(ButtonSpinnerLocation::Left)
    }

    pub fn right(self) -> Self {
        self.location(ButtonSpinnerLocation::Right)
    }

    pub fn allow_spin(mut self, allow: bool) -> Self {
        self.allow_spin = allow;
        self
    }

    pub fn show_spinner(mut self, show: bool) -> Self {
        self.show_spinner = show;
        self
    }

    pub fn can_increase(mut self, can: bool) -> Self {
        self.can_increase = can;
        self
    }

    pub fn can_decrease(mut self, can: bool) -> Self {
        self.can_decrease = can;
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.child = Some(element.into_any_element());
        self
    }

    pub fn on_spin(
        mut self,
        handler: impl Fn(SpinDirection, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_spin = Some(Rc::new(handler));
        self
    }
}

impl_disableable!(PleasantButtonSpinner);
impl_styled!(PleasantButtonSpinner);
impl_corner_radius!(PleasantButtonSpinner);

impl RenderOnce for PleasantButtonSpinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let bg = theme.colors.control_color();
        let fg = theme.colors.text_color_1();
        let icon_color = theme.colors.text_color_2();
        let border_color = if self.error {
            theme.colors.critical_color()
        } else {
            theme.colors.control_color().with_alpha(0.0)
        };

        let is_left = self.location == ButtonSpinnerLocation::Left;
        let can_spin = !self.disabled && self.allow_spin;

        let make_spin_btn = |suffix: &'static str,
                             angle_deg: f32,
                             enabled: bool,
                             dir: SpinDirection| {
            let on_spin = self.on_spin.clone();
            PleasantRepeatButton::new(self.id.with_suffix(suffix))
                .app_bar()
                .with_size(PleasantButtonSize::XSmall)
                .min_w(spx(20.0))
                .h(spx(14.0))
                .px_0()
                .rounded(CONTROL_CORNER_RADIUS)
                .disabled(!enabled)
                .icon(
                    PleasantIcon::CHEVRON_DOWN
                        .view()
                        .size(spx(14.0))
                        .rotate_deg(angle_deg)
                        .text_color(icon_color),
                )
                .on_click(move |window, cx| {
                    if let Some(ref cb) = on_spin {
                        cb(dir, window, cx);
                    }
                })
        };

        let spinner_panel = self.show_spinner.then(|| {
            v_stack()
                .justify_center()
                .flex_shrink_0()
                .when(is_left, |this| this.ml(spx(10.0)))
                .when(!is_left, |this| this.mr(spx(10.0)))
                .child(make_spin_btn(
                    "inc",
                    180.0,
                    can_spin && self.can_increase,
                    SpinDirection::Increase,
                ))
                .child(make_spin_btn(
                    "dec",
                    0.0,
                    can_spin && self.can_decrease,
                    SpinDirection::Decrease,
                ))
        });

        let content_slot = h_stack()
            .flex_1()
            .min_w_0()
            .px(spx(10.0))
            .children(self.child);

        let root = h_stack()
            .id(self.id.clone())
            .min_w(spx(64.0))
            .min_h(spx(32.0))
            .rounded(self.corner_radius)
            .border_1()
            .border_color(border_color)
            .bg(bg)
            .text_color(fg)
            .when(self.disabled, |this| this.opacity(DISABLED_OPACITY))
            .when(can_spin, |this| {
                let on_spin = self.on_spin.clone();
                this.on_scroll(move |event, window, cx| {
                    let ScrollDelta::Lines(delta) = event.delta else {
                        return;
                    };
                    if delta.y.abs() <= f32::EPSILON {
                        return;
                    }
                    let dir = if delta.y > 0.0 {
                        SpinDirection::Increase
                    } else {
                        SpinDirection::Decrease
                    };
                    if let Some(ref cb) = on_spin {
                        cb(dir, window, cx);
                        cx.stop_propagation();
                    }
                })
            });

        let mut root = if is_left {
            root.children(spinner_panel).child(content_slot)
        } else {
            root.child(content_slot).children(spinner_panel)
        };

        root.style().refine(&self.style);
        root
    }
}
