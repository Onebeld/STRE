//! Push button with hover transitions, ripple feedback, and size/kind presets.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::button::{PleasantButton, PleasantButtonKind};
//! use pleasant_gpui::icons::PleasantIcon;
//!
//! let btn = PleasantButton::new("apply")
//!     .kind(PleasantButtonKind::Accent)
//!     .icon(PleasantIcon::CHECK)
//!     .label("Apply")
//!     .on_click(|_, _window, _cx| {});
//! # let _ = btn;
//! ```

use std::time::Duration;

use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::constants::{CONTROL_CORNER_RADIUS, ROUNDED_CONTROL_CORNER_RADIUS};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIconView;
use crate::{impl_button_size, impl_disableable, impl_on_click, impl_styled};
use crate::state_layer::ControlState;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::typography::TextRole;
use crate::utils::callbacks::ClickHandler;
use crate::utils::color::{lerp_color, ColorExt};
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::center;
use crate::utils::rem_scale::spx;
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_bool_transition, PleasantEasing};

const HOVER_DURATION: Duration = Duration::from_millis(150);

/// Preset vertical height, horizontal padding, and text scale metrics for [`PleasantButton`]
/// and related button-based controls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PleasantButtonSize {
    XSmall,
    #[default]
    Small,
    Medium,
    Large,
}

impl PleasantButtonSize {
    pub(crate) fn metrics(self) -> (Rems, Rems, Rems) {
        match self {
            Self::XSmall => (spx(24.0), spx(10.0), TextRole::Caption.size()),
            Self::Small => (spx(28.0), spx(12.0), spx(13.0)),
            Self::Medium => (spx(36.0), spx(16.0), TextRole::Body.size()),
            Self::Large => (spx(44.0), spx(20.0), spx(16.0)),
        }
    }
}

/// Visual role and palette preset for [`PleasantButton`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PleasantButtonKind {
    /// Default neutral control fill.
    #[default]
    Primary,
    /// Highlighted system-accent action button.
    Accent,
    /// Transparent surface button used in toolbars and icon strips.
    AppBar,
    /// Destructive action button using theme danger colors.
    Danger,
    /// Caption/close button with red hover highlight.
    Close,
}

pub(crate) struct ButtonSpec {
    pub bg_base: Hsla,
    pub bg_hover: Hsla,
    pub fg_base: Hsla,
    pub fg_hover: Hsla,
    pub ripple_color: Hsla,
    pub font_weight: FontWeight,
    pub pill: bool,
}

impl PleasantButtonKind {
    pub(crate) fn resolve_spec(self, cx: &App) -> ButtonSpec {
        let theme = cx.global::<AppTheme>();
        let colors = &theme.colors;

        match self {
            Self::Primary => {
                let base = colors.control_color();
                let fg: Hsla = colors.text_color_1().into();
                ButtonSpec {
                    bg_base: base.into(),
                    bg_hover: colors.apply_state(base, ControlState::Hover).into(),
                    fg_base: fg,
                    fg_hover: fg,
                    ripple_color: colors.state_overlay(base, ControlState::Pressed).into(),
                    font_weight: FontWeight::NORMAL,
                    pill: true,
                }
            }
            Self::AppBar => {
                let base = colors.control_color().with_alpha(0.0);
                let fg: Hsla = colors.text_color_1().into();
                ButtonSpec {
                    bg_base: base.into(),
                    bg_hover: colors.apply_state(base, ControlState::Hover).into(),
                    fg_base: fg,
                    fg_hover: fg,
                    ripple_color: colors.state_overlay(base, ControlState::Pressed).into(),
                    font_weight: FontWeight::NORMAL,
                    pill: false,
                }
            }
            Self::Accent => {
                let accent = cx.global::<SystemAccent>();
                let fg: Hsla = accent.light_2_foreground.into();
                ButtonSpec {
                    bg_base: accent.light_2.into(),
                    bg_hover: accent.hover.into(),
                    fg_base: fg,
                    fg_hover: fg,
                    ripple_color: colors.state_tint(accent.light_2).into(),
                    font_weight: FontWeight::SEMIBOLD,
                    pill: true,
                }
            }
            Self::Danger => {
                let danger = colors.danger_color();
                let fg = danger.contrast_foreground();
                ButtonSpec {
                    bg_base: danger.into(),
                    bg_hover: colors.apply_state(danger, ControlState::Hover).into(),
                    fg_base: fg,
                    fg_hover: fg,
                    ripple_color: colors.state_tint(danger).into(),
                    font_weight: FontWeight::SEMIBOLD,
                    pill: true,
                }
            }
            Self::Close => {
                let danger = colors.danger_color();
                let danger_hsla: Hsla = danger.into();
                ButtonSpec {
                    bg_base: danger_hsla.with_alpha(0.0),
                    bg_hover: danger_hsla,
                    fg_base: colors.text_color_1().into(),
                    fg_hover: danger.contrast_foreground(),
                    ripple_color: colors.state_tint(danger).into(),
                    font_weight: FontWeight::NORMAL,
                    pill: false,
                }
            }
        }
    }
}

pub(crate) fn checked_accent_fill(accent: &SystemAccent, progress: f32) -> Background {
    let start = lerp_color(accent.color.into(), accent.light_1.into(), progress);
    let end = lerp_color(accent.light_2.into(), accent.light_1.into(), progress);
    if progress >= 0.999 {
        Background::from(end)
    } else {
        linear_gradient(
            90.0,
            linear_color_stop(start, 0.0),
            linear_color_stop(end, 1.0),
        )
    }
}

pub(crate) fn app_bar_icon_button(
    id: ElementId,
    icon: PleasantIconView,
    disabled: bool,
    pill: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let (ptr_state, ptr) = use_pointer_state(id.with_suffix("ptr"), disabled, window, cx);
    let spec = PleasantButtonKind::AppBar.resolve_spec(cx);
    let hover_p = use_bool_transition(
        id.with_suffix("hover"),
        ptr.is_hot(),
        (HOVER_DURATION, PleasantEasing::EaseInOut),
        window,
        cx,
    );
    let bg = if ptr.pressed {
        spec.bg_hover
    } else {
        lerp_color(spec.bg_base, spec.bg_hover, hover_p)
    };
    let fg: Hsla = if disabled {
        cx.global::<AppTheme>().colors.text_color_3().into()
    } else {
        spec.fg_base
    };

    let btn = center()
        .id(id.clone())
        .bg(bg)
        .when(pill, Styled::rounded_full)
        .when(!pill, |d| d.rounded(CONTROL_CORNER_RADIUS))
        .child(icon.color(fg));

    if disabled {
        btn.cursor_not_allowed()
    } else {
        let ripple = if pill {
            RippleConfig::new(spec.ripple_color).pill()
        } else {
            RippleConfig::new(spec.ripple_color)
        };
        btn.cursor_pointer()
            .track_pointer(&ptr_state)
            .with_ripple(id.with_suffix("ripple"), ripple, window, cx)
            .on_click(move |_, window, cx| on_click(window, cx))
    }
}

pub(crate) fn sized_button_icon(mut icon: PleasantIconView) -> PleasantIconView {
    let s = icon.style();
    let has_size = s.size.width.is_some()
        || s.size.height.is_some()
        || s.max_size.width.is_some()
        || s.max_size.height.is_some();
    if !has_size {
        icon = icon.size(spx(16.0));
    }
    icon
}

pub(crate) struct ButtonChromeConfig {
    pub id: ElementId,
    pub height: Rems,
    pub pad_x: Rems,
    pub text_size: Rems,
    pub corner_radius: Rems,
    pub bg: Background,
    pub fg_color: Hsla,
    pub font_weight: FontWeight,
    pub disabled: bool,
    pub icon: Option<PleasantIconView>,
    pub label: Option<SharedString>,
    pub child: Option<AnyElement>,
}

pub(crate) fn render_button_chrome(cfg: ButtonChromeConfig) -> Stateful<Div> {
    center()
        .id(cfg.id)
        .gap_2()
        .h(cfg.height)
        .px(cfg.pad_x)
        .rounded(cfg.corner_radius)
        .bg(cfg.bg)
        .text_color(cfg.fg_color)
        .text_size(cfg.text_size)
        .font_weight(cfg.font_weight)
        .disabled_style(cfg.disabled)
        .when_some(cfg.icon, |this, icon| this.child(sized_button_icon(icon)))
        .when_some(cfg.label, |this, label| this.child(label))
        .when_some(cfg.child, |this, child| this.child(child))
}

/// Interactive push button supporting text, icons, sizes, visual kinds, and ripple effects.
///
/// # Example
///
/// ```rust,no_run
/// # use gpui::*;
/// # use gpui_base::Disableable;
/// use pleasant_gpui::controls::button::PleasantButton;
///
/// let btn = PleasantButton::new("confirm")
///     .accent()
///     .medium()
///     .label("Confirm")
///     .disabled(false)
///     .on_click(|_, _, _| {});
/// # let _ = btn;
/// ```
#[derive(IntoElement)]
pub struct PleasantButton {
    id: ElementId,
    kind: PleasantButtonKind,
    label: Option<SharedString>,
    icon: Option<PleasantIconView>,
    size: PleasantButtonSize,
    disabled: bool,
    on_click: Option<ClickHandler>,
    style: StyleRefinement,
}

impl PleasantButton {
    /// Creates a new primary [`PleasantButtonSize::Small`] button with the given `id`.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            kind: PleasantButtonKind::Primary,
            label: None,
            icon: None,
            size: PleasantButtonSize::Small,
            disabled: false,
            on_click: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn kind(mut self, kind: PleasantButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn accent(self) -> Self {
        self.kind(PleasantButtonKind::Accent)
    }

    pub fn app_bar(self) -> Self {
        self.kind(PleasantButtonKind::AppBar)
    }

    pub fn danger(self) -> Self {
        self.kind(PleasantButtonKind::Danger)
    }

    pub fn close(self) -> Self {
        self.kind(PleasantButtonKind::Close)
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<PleasantIconView>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

impl_button_size!(PleasantButton);
impl_disableable!(PleasantButton);
impl_on_click!(PleasantButton);
impl_styled!(PleasantButton);

impl RenderOnce for PleasantButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let spec = self.kind.resolve_spec(cx);
        let (height, pad_x, text_size) = self.size.metrics();

        let (pointer_state, pointer) = use_pointer_state(
            self.id.with_suffix("pleasant-pointer"),
            self.disabled,
            window,
            cx,
        );

        let progress = use_bool_transition(
            self.id.with_suffix("pleasant-hover"),
            pointer.is_hot(),
            (HOVER_DURATION, PleasantEasing::EaseInOut),
            window,
            cx,
        );

        let bg_color = lerp_color(spec.bg_base, spec.bg_hover, progress);
        let fg_color = if spec.fg_base == spec.fg_hover {
            spec.fg_base
        } else {
            lerp_color(spec.fg_base, spec.fg_hover, progress)
        };

        let corner_radius = if spec.pill {
            ROUNDED_CONTROL_CORNER_RADIUS
        } else {
            CONTROL_CORNER_RADIUS
        };

        let mut root = render_button_chrome(ButtonChromeConfig {
            id: self.id.clone(),
            height,
            pad_x,
            text_size,
            corner_radius,
            bg: Background::from(bg_color),
            fg_color,
            font_weight: spec.font_weight,
            disabled: self.disabled,
            icon: self.icon,
            label: self.label,
            child: None,
        })
        .when(!self.disabled, |this| {
            this.cursor_pointer()
                .track_pointer(&pointer_state)
                .when_some(self.on_click, |this, handler| {
                    this.on_click(move |ev, window, cx| handler(ev, window, cx))
                })
        });

        root.style().refine(&self.style);

        if !self.disabled {
            root = root.with_ripple(self.id, RippleConfig::new(spec.ripple_color), window, cx);
        }

        root
    }
}