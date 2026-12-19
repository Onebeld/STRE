//! Latching toggle button with default accent-gradient checked appearance and AppBar mode.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::toggle_button::PleasantToggleButton;
//!
//! let pin_btn = PleasantToggleButton::new("pin-panel")
//!     .default_checked(true)
//!     .label("Pinned")
//!     .on_change(|checked, _window, _cx| {
//!         let _ = checked;
//!     });
//! # let _ = pin_btn;
//! ```

use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{CONTROL_CORNER_RADIUS, ROUNDED_CONTROL_CORNER_RADIUS};
use crate::controls::button::{sized_button_icon, PleasantButtonKind, PleasantButtonSize};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIconView;
use crate::{impl_disableable, impl_styled};
use crate::system_accent::SystemAccent;
use crate::utils::callbacks::ToggleHandler;
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::center;
use crate::utils::rem_scale::px_to_spx;
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_bool_transition, PleasantEasing};

const HOVER_DURATION: Duration = Duration::from_millis(150);

/// Visual variant for [`PleasantToggleButton`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PleasantToggleButtonKind {
    #[default]
    Default,
    AppBar,
}

/// Interactive button that toggles between checked and unchecked states on click.
#[derive(IntoElement)]
pub struct PleasantToggleButton {
    id: ElementId,
    kind: PleasantToggleButtonKind,
    size: PleasantButtonSize,
    checked: Option<bool>,
    default_checked: bool,
    label: Option<SharedString>,
    icon: Option<PleasantIconView>,
    child: Option<AnyElement>,
    disabled: bool,
    on_change: Option<ToggleHandler>,
    style: StyleRefinement,
}

impl PleasantToggleButton {
    /// Creates an unchecked [`PleasantToggleButton`] with the given `id`.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            kind: PleasantToggleButtonKind::Default,
            size: PleasantButtonSize::Small,
            checked: None,
            default_checked: false,
            label: None,
            icon: None,
            child: None,
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn kind(mut self, kind: PleasantToggleButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn app_bar(self) -> Self {
        self.kind(PleasantToggleButtonKind::AppBar)
    }

    pub fn checked(mut self, checked: impl Into<Option<bool>>) -> Self {
        self.checked = checked.into();
        self
    }

    pub fn default_checked(mut self, checked: bool) -> Self {
        self.default_checked = checked;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<PleasantIconView>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.child = Some(element.into_any_element());
        self
    }

    pub fn with_size(mut self, size: PleasantButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn xsmall(self) -> Self {
        self.with_size(PleasantButtonSize::XSmall)
    }

    pub fn small(self) -> Self {
        self.with_size(PleasantButtonSize::Small)
    }

    pub fn medium(self) -> Self {
        self.with_size(PleasantButtonSize::Medium)
    }

    pub fn large(self) -> Self {
        self.with_size(PleasantButtonSize::Large)
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantToggleButton);
impl_styled!(PleasantToggleButton);

impl RenderOnce for PleasantToggleButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let default_checked = self.default_checked;
        let state = window.use_keyed_state(self.id.with_suffix("checked"), cx, |_, _| {
            default_checked
        });
        let is_checked = self.checked.unwrap_or_else(|| *state.read(cx));

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);

        let progress = use_bool_transition(
            self.id.with_suffix("hover"),
            pointer.is_hot(),
            (HOVER_DURATION, PleasantEasing::EaseInOut),
            window,
            cx,
        );

        let base_kind = match self.kind {
            PleasantToggleButtonKind::Default => PleasantButtonKind::Primary,
            PleasantToggleButtonKind::AppBar => PleasantButtonKind::AppBar,
        };
        let spec = base_kind.resolve_spec(cx);
        let accent = *cx.global::<SystemAccent>();
        let (height, pad_x, text_size) = self.size.metrics();

        let (bg, fg_color, border_color, ripple_color, font_weight) = if is_checked {
            let start = lerp_color(accent.color.into(), accent.light_1.into(), progress);
            let end = lerp_color(accent.light_2.into(), accent.light_1.into(), progress);
            let bg = if progress >= 0.999 {
                Background::from(end)
            } else {
                linear_gradient(
                    90.0,
                    linear_color_stop(start, 0.0),
                    linear_color_stop(end, 1.0),
                )
            };
            (
                bg,
                Hsla::from(accent.light_2_foreground),
                Some(Hsla::from(accent.light_1)),
                hsla(0.0, 0.0, 0.0, 0.2),
                FontWeight::SEMIBOLD,
            )
        } else {
            (
                Background::from(lerp_color(spec.bg_base, spec.bg_hover, progress)),
                spec.fg_base,
                None,
                spec.ripple_color,
                spec.font_weight,
            )
        };

        let corner_radius = match self.kind {
            PleasantToggleButtonKind::Default => px_to_spx(ROUNDED_CONTROL_CORNER_RADIUS),
            PleasantToggleButtonKind::AppBar => px_to_spx(CONTROL_CORNER_RADIUS),
        };

        let controlled = self.checked.is_some();

        let mut root = center()
            .id(self.id.clone())
            .gap_2()
            .h(height)
            .px(pad_x)
            .rounded(corner_radius)
            .bg(bg)
            .when_some(border_color, |this, bc| this.border_1().border_color(bc))
            .text_color(fg_color)
            .text_size(text_size)
            .font_weight(font_weight)
            .disabled_style(self.disabled)
            .when_some(self.icon, |this, icon| this.child(sized_button_icon(icon)))
            .when_some(self.label, |this, label| this.child(label))
            .when_some(self.child, |this, child| this.child(child))
            .when(!self.disabled, |this| {
                let click_state = state.clone();
                let on_change = self.on_change;
                let next = !is_checked;

                this.cursor_pointer()
                    .track_pointer(&pointer_state)
                    .on_click(move |_, window, cx| {
                        if !controlled {
                            click_state.update(cx, |checked, cx| {
                                *checked = next;
                                cx.notify();
                            });
                        }
                        if let Some(ref cb) = on_change {
                            cb(next, window, cx);
                        }
                    })
            });

        root.style().refine(&self.style);

        if !self.disabled {
            root = root.with_ripple(self.id, RippleConfig::new(ripple_color), window, cx);
        }

        root
    }
}
