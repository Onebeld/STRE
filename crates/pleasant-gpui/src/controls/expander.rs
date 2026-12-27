//! Collapsible container with animated chevron badge, directional docking, and smooth content reveal.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::expander::{ExpandDirection, PleasantExpander};
//!
//! let expander = PleasantExpander::new("advanced-section")
//!     .direction(ExpandDirection::Down)
//!     .default_expanded(true)
//!     .header_text("Advanced options")
//!     .content("Additional configuration fields go here.");
//! # let _ = expander;
//! ```

use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{CONTROL_CORNER_RADIUS, NORMAL_TRANSITION};
use crate::controls::panels::dock_panel::{Dock, DockPanel};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::effects::smooth::SmoothCollapse;
use crate::icons::PleasantIcon;
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::state_layer::ControlState;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::callbacks::ToggleHandler;
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack};
use crate::utils::rem_scale::spx;
use crate::utils::style::{PleasantStyledExt, ResolvedCorners, SurfaceStyle};
use crate::utils::transition::{use_bool_transition, PleasantEasing};

const EXPAND_DURATION: Duration = Duration::from_millis(200);
const HORIZONTAL_SLIDE_DISTANCE: f32 = 50.0;
const WIDTH_EPSILON: f32 = 0.5;

/// Direction in which [`PleasantExpander`] expands its body relative to the header button.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExpandDirection {
    #[default]
    Down,
    Up,
    Left,
    Right,
}

impl ExpandDirection {
    fn collapsed_chevron_deg(self) -> f32 {
        match self {
            Self::Down => 0.0,
            Self::Up => 180.0,
            Self::Left => 90.0,
            Self::Right => -90.0,
        }
    }

    fn header_dock(self) -> Dock {
        match self {
            Self::Down => Dock::Top,
            Self::Up => Dock::Bottom,
            Self::Left => Dock::Right,
            Self::Right => Dock::Left,
        }
    }

    fn is_vertical(self) -> bool {
        matches!(self, Self::Down | Self::Up)
    }

    fn header_corners(self, base: ResolvedCorners, expanded: bool) -> ResolvedCorners {
        if !expanded {
            return base;
        }
        match self {
            Self::Down => base.top_only(),
            Self::Up => base.bottom_only(),
            Self::Left => base.right_only(),
            Self::Right => base.left_only(),
        }
    }

    fn content_corners(self, base: ResolvedCorners) -> ResolvedCorners {
        match self {
            Self::Down => base.bottom_only(),
            Self::Up => base.top_only(),
            Self::Left => base.left_only(),
            Self::Right => base.right_only(),
        }
    }
}

/// Collapsible disclosure container supporting four expand directions and smooth animations.
#[derive(IntoElement)]
pub struct PleasantExpander {
    id: ElementId,
    direction: ExpandDirection,
    expanded: Option<bool>,
    default_expanded: bool,
    header: Option<AnyElement>,
    header_text: Option<SharedString>,
    content: Option<AnyElement>,
    corner_radius: AbsoluteLength,
    disabled: bool,
    on_expanded_change: Option<ToggleHandler>,
    style: StyleRefinement,
}

impl PleasantExpander {
    /// Creates a collapsed [`PleasantExpander`] expanding downward by default.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            direction: ExpandDirection::Down,
            expanded: None,
            default_expanded: false,
            header: None,
            header_text: None,
            content: None,
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            disabled: false,
            on_expanded_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn direction(mut self, direction: ExpandDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn expanded(mut self, expanded: impl Into<Option<bool>>) -> Self {
        self.expanded = expanded.into();
        self
    }

    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    pub fn header_text(mut self, text: impl Into<SharedString>) -> Self {
        self.header_text = Some(text.into());
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn child(self, child: impl IntoElement) -> Self {
        self.content(child)
    }

    pub fn on_expanded_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_expanded_change = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantExpander);
impl_corner_radius!(PleasantExpander);
impl_styled!(PleasantExpander);

impl RenderOnce for PleasantExpander {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let default_expanded = self.default_expanded;
        let expanded_state = window.use_keyed_state(self.id.with_suffix("expanded"), cx, |_, _| {
            default_expanded
        });
        let is_expanded = self.expanded.unwrap_or_else(|| *expanded_state.read(cx));

        let expand_progress = use_bool_transition(
            self.id.with_suffix("expand-anim"),
            is_expanded,
            (EXPAND_DURATION, PleasantEasing::EaseOutCubic),
            window,
            cx,
        );

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("header-ptr"), self.disabled, window, cx);
        let hover_progress = use_bool_transition(
            self.id.with_suffix("header-hover"),
            pointer.is_hot(),
            (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
            window,
            cx,
        );

        let base_surface = SurfaceStyle::take_from(&mut self.style, self.corner_radius);
        let theme = cx.global::<AppTheme>();
        let accent = *cx.global::<SystemAccent>();
        let c1_rgba = theme.colors.control_color();
        let c1: Hsla = c1_rgba.into();
        let c2: Hsla = theme.colors.apply_state(c1_rgba, ControlState::Hover).into();
        let c3: Hsla = theme.colors.apply_state(c1_rgba, ControlState::Pressed).into();
        let border_color = base_surface
            .border_color
            .unwrap_or_else(|| theme.colors.control_border_color().into());
        let text_color: Hsla = theme.colors.text_color_1().into();

        let header_bg = if pointer.pressed {
            Background::from(c3)
        } else {
            Background::from(lerp_color(c1, c2, hover_progress))
        };

        let header_corners = self
            .direction
            .header_corners(base_surface.corners, is_expanded || expand_progress > 0.05);

        let badge_start = lerp_color(
            Hsla::transparent_black(),
            Hsla::from(accent.color),
            expand_progress,
        );
        let badge_end = lerp_color(
            Hsla::transparent_black(),
            Hsla::from(accent.light_2),
            expand_progress,
        );
        let badge_bg = linear_gradient(
            90.0,
            linear_color_stop(badge_start, 0.0),
            linear_color_stop(badge_end, 1.0),
        );
        let icon_color = lerp_color(
            text_color,
            Hsla::from(accent.light_2_foreground),
            expand_progress,
        );
        let chevron_deg = self.direction.collapsed_chevron_deg() + 180.0 * expand_progress;

        let chevron_badge = center()
            .size(spx(28.0))
            .ml(spx(20.0))
            .mr(spx(8.0))
            .flex_shrink_0()
            .rounded_full()
            .bg(badge_bg)
            .child(
                PleasantIcon::CHEVRON_DOWN
                    .view()
                    .size(spx(12.0))
                    .color(icon_color)
                    .rotate_deg(chevron_deg),
            );

        let header_inner = h_stack()
            .flex_1()
            .min_w_0()
            .when_some(self.header, |this, header| this.child(header))
            .when_some(self.header_text, |this, text| {
                this.child(div().text_color(text_color).child(text))
            });

        let controlled = self.expanded.is_some();
        let state_for_click = expanded_state.clone();
        let on_change = self.on_expanded_change;
        let disabled = self.disabled;

        let mut header_el = div()
            .id(self.id.with_suffix("header"))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .min_w_0()
            .min_h(spx(40.0))
            .pl(spx(16.0))
            .pt(spx(15.0))
            .pb(spx(15.0))
            .pr_0()
            .bg(header_bg)
            .border_1()
            .border_color(border_color)
            .cursor(if disabled {
                CursorStyle::OperationNotAllowed
            } else {
                CursorStyle::PointingHand
            })
            .disabled_style(disabled)
            .child(header_inner)
            .child(chevron_badge);

        header_corners.apply_to(&mut header_el);

        let header_el = if !disabled {
            header_el
                .track_pointer(&pointer_state)
                .with_ripple(
                    self.id.with_suffix("header-ripple"),
                    RippleConfig::new(c3),
                    window,
                    cx,
                )
                .on_click(move |_, window, cx| {
                    let next = !is_expanded;
                    if !controlled {
                        state_for_click.update(cx, |s, cx| {
                            *s = next;
                            cx.notify();
                        });
                    }
                    if let Some(cb) = &on_change {
                        cb(next, window, cx);
                    }
                })
        } else {
            header_el
        };

        let content_node = if let Some(content) = self.content {
            let mut panel = div()
                .p(spx(16.0))
                .bg(base_surface
                    .background
                    .unwrap_or_else(|| Fill::Color(Background::from(c1))))
                .border_color(border_color)
                .text_color(text_color)
                .child(content);

            self.direction.content_corners(base_surface.corners).apply_to(&mut panel);
            apply_three_sided_border(&mut panel, self.direction);

            if self.direction.is_vertical() {
                SmoothCollapse::new(self.id.with_suffix("collapse"), is_expanded)
                    .duration(EXPAND_DURATION, EXPAND_DURATION)
                    .easing(PleasantEasing::EaseOutCubic)
                    .child(panel)
                    .into_any_element()
            } else {
                render_horizontal_collapse(
                    self.id.with_suffix("h-collapse"),
                    self.direction,
                    is_expanded,
                    expand_progress,
                    panel.into_any_element(),
                    window,
                    cx,
                )
            }
        } else {
            Empty.into_any_element()
        };

        let mut root = DockPanel::new()
            .dock(self.direction.header_dock(), header_el)
            .fill(content_node);
        root.style().refine(&self.style);
        root
    }
}

fn apply_three_sided_border(panel: &mut Div, direction: ExpandDirection) {
    let one = AbsoluteLength::Pixels(px(1.0));
    let zero = AbsoluteLength::Pixels(px(0.0));
    let s = panel.style();
    s.border_widths.top = Some(if direction == ExpandDirection::Down { zero } else { one });
    s.border_widths.bottom = Some(if direction == ExpandDirection::Up { zero } else { one });
    s.border_widths.right = Some(if direction == ExpandDirection::Left { zero } else { one });
    s.border_widths.left = Some(if direction == ExpandDirection::Right { zero } else { one });

    match direction {
        ExpandDirection::Down => s.margin.top = Some(Length::Definite(spx(2.0).into())),
        ExpandDirection::Up => s.margin.bottom = Some(Length::Definite(spx(2.0).into())),
        ExpandDirection::Left => s.margin.right = Some(Length::Definite(spx(2.0).into())),
        ExpandDirection::Right => s.margin.left = Some(Length::Definite(spx(2.0).into())),
    }
}

fn render_horizontal_collapse(
    id: ElementId,
    direction: ExpandDirection,
    open: bool,
    progress: f32,
    child: AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if !open && progress <= 0.005 {
        return Empty.into_any_element();
    }

    let measured = window.use_keyed_state(id, cx, |_, _| 0.0_f32);
    let measured_width = *measured.read(cx);
    let is_fully_open = open && progress >= 0.995;

    let measure_state = measured.clone();
    let probe = canvas(
        move |bounds, _window, cx| {
            let w = f32::from(bounds.size.width);
            let prev = *measure_state.read(cx);
            if (w - prev).abs() > WIDTH_EPSILON {
                measure_state.update(cx, |s, cx| {
                    *s = w;
                    cx.notify();
                });
            }
        },
        |_, _, _, _| {},
    )
    .w_full()
    .h_full()
    .absolute()
    .inset_0();

    let slide_offset = (1.0 - progress) * HORIZONTAL_SLIDE_DISTANCE;
    let slide = if direction == ExpandDirection::Left {
        div().ml(spx(slide_offset))
    } else {
        div().ml(spx(-slide_offset))
    };

    let content = div()
        .relative()
        .flex_shrink_0()
        .when(measured_width > WIDTH_EPSILON && !is_fully_open, |this| {
            this.w(px(measured_width))
        })
        .opacity(progress)
        .child(slide.child(child))
        .child(probe);

    if is_fully_open || measured_width <= WIDTH_EPSILON {
        content.into_any_element()
    } else {
        div()
            .flex()
            .flex_row()
            .overflow_hidden()
            .w(px(measured_width * progress))
            .child(content)
            .into_any_element()
    }
}
