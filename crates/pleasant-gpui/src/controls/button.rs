use std::time::Duration;

use gpui_kit::base::motion::{transition, Easing, Transition};
use gpui_kit::component::{Disableable, Icon, Sizable, Size};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder;
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::color::lerp_color;

const HOVER_DURATION: Duration = Duration::from_millis(150);
const CONTROL_CORNER_RADIUS: Pixels = px(8.0);

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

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
    icon: Option<Icon>,
    size: Size,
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
            size: Size::Small,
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

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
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

    fn size_metrics(&self) -> (Pixels, Pixels, Pixels) {
        match self.size {
            Size::XSmall => (px(24.0), px(10.0), px(12.0)),
            Size::Small => (px(28.0), px(12.0), px(13.0)),
            Size::Medium => (px(36.0), px(16.0), px(14.0)),
            Size::Large => (px(44.0), px(20.0), px(16.0)),
            _ => (px(36.0), px(16.0), px(14.0)),
        }
    }
}

impl Sizable for PleasantButton {
    fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }
}

impl Disableable for PleasantButton {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for PleasantButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PleasantButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let spec = self.resolve_spec(cx);
        let (height, pad_x, text_size) = self.size_metrics();

        let hover_state = window.use_keyed_state(
            (self.id.clone(), "pleasant-hover-state"),
            cx,
            |_, _| false,
        );
        let is_hovered = !self.disabled && *hover_state.read(cx);

        let progress = transition(
            (self.id.clone(), "pleasant-hover"),
            if is_hovered { 1.0_f32 } else { 0.0_f32 },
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
            px(f32::MAX)
        } else {
            CONTROL_CORNER_RADIUS
        };

        let mut root = div()
            .id(self.id.clone())
            .flex()
            .items_center()
            .justify_center()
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
                let has_size = icon.style().size.width.is_some() || icon.style().size.height.is_some();

                if !has_size {
                    icon = icon.size(px(16.0));
                }

                this.child(icon)
            })
            .when_some(self.label, |this, label| this.child(label))
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .on_hover(move |&hovered, _window, cx| {
                        hover_state.update(cx, |s, cx| {
                            if *s != hovered {
                                *s = hovered;
                                cx.notify();
                            }
                        });
                    })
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