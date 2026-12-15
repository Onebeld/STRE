use std::time::Duration;

use gpui_base::motion::{transition, Easing, Transition};
use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::{PleasantIconView};
use crate::{impl_disableable, impl_on_click, impl_styled};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::callbacks::ClickHandler;
use crate::utils::color::lerp_color;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::center;
use crate::utils::rem_scale::{px_to_spx, spx};

const HOVER_DURATION: Duration = Duration::from_millis(150);
const CONTROL_CORNER_RADIUS: Pixels = px(8.0);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PleasantButtonSize {
    XSmall,
    #[default]
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PleasantButtonKind {
    #[default]
    Primary,
    Accent,
    AppBar,
    Danger,
    Close,
}

struct ButtonSpec {
    bg_base: Hsla,
    bg_hover: Hsla,
    fg_base: Hsla,
    fg_hover: Hsla,
    ripple_color: Hsla,
    font_weight: FontWeight,
    pill: bool,
}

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

    fn resolve_spec(&self, cx: &App) -> ButtonSpec {
        let theme = cx.global::<AppTheme>();
        let dark_ripple = hsla(0.0, 0.0, 0.0, 1.0);

        match self.kind {
            PleasantButtonKind::Primary => {
                let fg: Hsla = theme.colors.text_color_1().into();
                ButtonSpec {
                    bg_base: theme.colors.control_color_1().into(),
                    bg_hover: theme.colors.control_color_2().into(),
                    fg_base: fg,
                    fg_hover: fg,
                    ripple_color: theme.colors.control_color_3().into(),
                    font_weight: FontWeight::NORMAL,
                    pill: true,
                }
            }
            PleasantButtonKind::AppBar => {
                let hover_bg: Hsla = theme.colors.control_color_2().into();
                let fg: Hsla = theme.colors.text_color_1().into();
                ButtonSpec {
                    bg_base: with_alpha(hover_bg, 0.0),
                    bg_hover: hover_bg,
                    fg_base: fg,
                    fg_hover: fg,
                    ripple_color: theme.colors.control_color_3().into(),
                    font_weight: FontWeight::NORMAL,
                    pill: false,
                }
            }
            PleasantButtonKind::Accent => {
                let accent = cx.global::<SystemAccent>();
                let fg: Hsla = accent.foreground.into();
                ButtonSpec {
                    bg_base: accent.color.into(),
                    bg_hover: accent.hover.into(),
                    fg_base: fg,
                    fg_hover: fg,
                    ripple_color: dark_ripple,
                    font_weight: FontWeight::SEMIBOLD,
                    pill: true,
                }
            }
            PleasantButtonKind::Danger => {
                let danger = theme.colors.danger_color();
                let fg = contrast_foreground(danger);
                ButtonSpec {
                    bg_base: danger.into(),
                    bg_hover: theme.colors.danger_selected_color().into(),
                    fg_base: fg,
                    fg_hover: fg,
                    ripple_color: dark_ripple,
                    font_weight: FontWeight::SEMIBOLD,
                    pill: true,
                }
            }
            PleasantButtonKind::Close => {
                let danger = theme.colors.danger_color();
                let danger_hsla: Hsla = danger.into();
                ButtonSpec {
                    bg_base: with_alpha(danger_hsla, 0.0),
                    bg_hover: danger_hsla,
                    fg_base: theme.colors.text_color_1().into(),
                    fg_hover: contrast_foreground(danger),
                    ripple_color: dark_ripple,
                    font_weight: FontWeight::NORMAL,
                    pill: false,
                }
            }
        }
    }

    fn size_metrics(&self) -> (Rems, Rems, Rems) {
        match self.size {
            PleasantButtonSize::XSmall => (spx(24.0), spx(10.0), spx(12.0)),
            PleasantButtonSize::Small => (spx(28.0), spx(12.0), spx(13.0)),
            PleasantButtonSize::Medium => (spx(36.0), spx(16.0), spx(14.0)),
            PleasantButtonSize::Large => (spx(44.0), spx(20.0), spx(16.0)),
        }
    }
}

impl_disableable!(PleasantButton);
impl_on_click!(PleasantButton);
impl_styled!(PleasantButton);

impl RenderOnce for PleasantButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let spec = self.resolve_spec(cx);
        let (height, pad_x, text_size) = self.size_metrics();

        let (pointer_state, pointer) = use_pointer_state(
            (self.id.clone(), "pleasant-pointer"),
            self.disabled,
            window,
            cx,
        );

        let progress = transition(
            (self.id.clone(), "pleasant-hover"),
            if pointer.is_hot() { 1.0_f32 } else { 0.0_f32 },
            Transition::new(HOVER_DURATION).easing(Easing::EaseInOut),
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
            spx(f32::MAX)
        } else {
            px_to_spx(CONTROL_CORNER_RADIUS)
        };

        let mut root = center()
            .id(self.id.clone())
            .gap_2()
            .h(height)
            .px(pad_x)
            .rounded(corner_radius)
            .bg(bg_color)
            .text_color(fg_color)
            .text_size(text_size)
            .font_weight(spec.font_weight)
            .when(self.disabled, |this| {
                this.opacity(0.5).cursor_not_allowed()
            })
            .when_some(self.icon, |this, mut icon| {
                let s = icon.style();
                let has_size = s.size.width.is_some()
                    || s.size.height.is_some()
                    || s.max_size.width.is_some()
                    || s.max_size.height.is_some();

                if !has_size {
                    icon = icon.size(spx(16.0));
                }

                this.child(icon)
            })
            .when_some(self.label, |this, label| this.child(label))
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

#[inline]
fn with_alpha(mut color: Hsla, alpha: f32) -> Hsla {
    color.a = alpha;
    color
}

#[inline]
fn contrast_foreground(bg: Rgba) -> Hsla {
    let luminance = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if luminance > 155.0 / 255.0 {
        rgb(0x111827).into()
    } else {
        rgb(0xffffff).into()
    }
}