//! Delayed hover tooltip configuration and [`TooltipExt`] attachment trait.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::button::PleasantButton;
//! use pleasant_gpui::controls::tool_tip::TooltipExt;
//!
//! let btn = PleasantButton::new("refresh")
//!     .label("Refresh")
//!     .with_tooltip("refresh-tip", "Reload data (F5)", false);
//! # let _ = btn;
//! ```

use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{CONTROL_CORNER_RADIUS, TOOLTIP_FADE_DURATION};
use crate::controls::popup::{PopupAlign, PopupPlacement, PleasantPopup, use_anchor_bounds};
use crate::effects::shadow::ShadowPreset;
use crate::{impl_corner_radius, impl_styled};
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::elements::ElementIdExt;
use crate::utils::rem_scale::spx;

const DEFAULT_SHOW_DELAY: Duration = Duration::from_millis(400);
const DEFAULT_MAX_WIDTH: Rems = spx(450.0);
const TOOLTIP_PRIORITY: usize = 10;

/// Visual configuration for a tooltip popup attached via [`TooltipHost`] or [`TooltipExt`].
pub struct PleasantToolTip {
    content: Option<AnyElement>,
    placement: PopupPlacement,
    align: PopupAlign,
    gap: AbsoluteLength,
    show_delay: Duration,
    max_width: Length,
    corner_radius: AbsoluteLength,
    shadow: ShadowPreset
}

impl Default for PleasantToolTip {
    fn default() -> Self {
        Self {
            content: None,
            placement: PopupPlacement::PointerFixed,
            align: PopupAlign::Center,
            gap: spx(6.0).into(),
            show_delay: DEFAULT_SHOW_DELAY,
            max_width: DEFAULT_MAX_WIDTH.into(),
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            shadow: ShadowPreset::SMALL
        }
    }
}

impl PleasantToolTip {
    /// Creates a tooltip displaying plain text `text`.
    pub fn text(text: impl Into<SharedString>) -> Self {
        Self::default().content(text.into())
    }

    /// Sets custom element content inside the tooltip popup.
    pub fn content(mut self, element: impl IntoElement) -> Self {
        self.content = Some(element.into_any_element());
        self
    }

    /// Sets popup placement relative to the host element or cursor.
    pub fn placement(mut self, placement: PopupPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Sets cross-axis alignment relative to the host bounds.
    pub fn align(mut self, align: PopupAlign) -> Self {
        self.align = align;
        self
    }

    /// Sets pixel spacing between anchor/cursor and the tooltip surface.
    pub fn gap(mut self, gap: impl Into<AbsoluteLength>) -> Self {
        self.gap = gap.into();
        self
    }

    /// Sets the hover delay before displaying the tooltip (default `400ms`).
    pub fn show_delay(mut self, delay: Duration) -> Self {
        self.show_delay = delay;
        self
    }

    /// Caps the maximum tooltip width (`450px` at `1.0x` scale by default).
    pub fn max_width(mut self, width: impl Into<Length>) -> Self {
        self.max_width = width.into();
        self
    }

    /// Sets the elevation shadow preset used by the tooltip popup.
    pub fn shadow(mut self, shadow: ShadowPreset) -> Self {
        self.shadow = shadow;
        self
    }
}

impl_corner_radius!(PleasantToolTip);

#[derive(Default)]
struct TooltipState {
    hovered: bool,
    open: bool,
    generation: u64,
    pointer_pos: Option<Point<Pixels>>,
}

impl TooltipState {
    fn dismiss(&mut self, clear_hover: bool, cx: &mut Context<Self>) {
        if clear_hover {
            self.hovered = false;
        }
        self.generation = self.generation.wrapping_add(1);
        if std::mem::replace(&mut self.open, false) {
            cx.notify();
        }
    }
}

/// Wrapper element returned by [`TooltipExt`] that manages hover timing and popup visibility.
#[derive(IntoElement)]
pub struct TooltipHost {
    id: ElementId,
    child: AnyElement,
    tooltip: PleasantToolTip,
    style: StyleRefinement,
    disable: bool,
}

impl_styled!(TooltipHost);

impl RenderOnce for TooltipHost {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.with_suffix("state"), cx, |_, _| {
            TooltipState::default()
        });

        if self.disable {
            let needs_reset = {
                let s = state.read(cx);
                s.open || s.hovered
            };
            if needs_reset {
                state.update(cx, |s, _| {
                    s.hovered = false;
                    s.open = false;
                    s.generation = s.generation.wrapping_add(1);
                });
            }
            let mut wrapper = div().child(self.child);
            wrapper.style().refine(&self.style);
            return wrapper.into_any_element();
        }

        let (anchor_bounds, bounds_tracker) =
            use_anchor_bounds(self.id.with_suffix("bounds"), window, cx);

        let (is_open, pointer_pos) = {
            let s = state.read(cx);
            (s.open, s.pointer_pos)
        };

        let text_color = cx.global::<AppTheme>().colors.text_color_1();
        let show_delay = self.tooltip.show_delay;

        let follow_pointer = self.tooltip.placement == PopupPlacement::Pointer;
        let capture_pointer_on_open = matches!(self.tooltip.placement, PopupPlacement::Pointer | PopupPlacement::PointerFixed);

        let popup = PleasantPopup::new(self.id.with_suffix("popup"))
            .open(is_open)
            .anchor_bounds(anchor_bounds)
            .pointer_position(pointer_pos)
            .placement(self.tooltip.placement)
            .align(self.tooltip.align)
            .gap(self.tooltip.gap)
            .match_anchor_width(false)
            .corner_radius(self.tooltip.corner_radius)
            .shadow(self.tooltip.shadow)
            .animation_duration(TOOLTIP_FADE_DURATION)
            .slide_distance(0.0)
            .interactive(false)
            .priority(TOOLTIP_PRIORITY)
            .px(spx(8.0))
            .py(spx(6.0))
            .when_some(
                match self.tooltip.max_width {
                    Length::Definite(DefiniteLength::Absolute(abs)) => Some(abs),
                    _ => None,
                },
                PleasantPopup::max_width,
            )
            .text_role(TextRole::Caption)
            .text_color(text_color)
            .when_some(self.tooltip.content, |this, content| this.child(content));

        let hover_state = state.clone();
        let down_state = state.clone();

        let mut host = div()
            .id(self.id)
            .relative()
            .on_hover(move |&hovered, window, cx| {
                if hovered {
                    let cursor_pos = capture_pointer_on_open.then(|| window.mouse_position());
                    let generation = hover_state.update(cx, |s, cx| {
                        s.hovered = true;
                        s.generation = s.generation.wrapping_add(1);
                        if show_delay.is_zero() && !s.open {
                            if let Some(pos) = cursor_pos {
                                s.pointer_pos = Some(pos);
                            }
                            s.open = true;
                            cx.notify();
                        }
                        s.generation
                    });

                    if !show_delay.is_zero() {
                        let timer_state = hover_state.clone();
                        window
                            .spawn(cx, async move |cx| {
                                cx.background_executor().timer(show_delay).await;
                                let _ = cx.update(|window, cx| {
                                    let pos = capture_pointer_on_open.then(|| window.mouse_position());
                                    timer_state.update(cx, |s, cx| {
                                        if s.hovered && s.generation == generation && !s.open {
                                            if let Some(pos) = pos {
                                                s.pointer_pos = Some(pos);
                                            }
                                            s.open = true;
                                            cx.notify();
                                        }
                                    });
                                });
                            })
                            .detach();
                    }
                } else {
                    hover_state.update(cx, |s, cx| s.dismiss(true, cx));
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                down_state.update(cx, |s, cx| s.dismiss(false, cx));
            })
            .when(follow_pointer, |this| {
                this.on_mouse_move(move |event, _window, cx| {
                    state.update(cx, |s, cx| {
                        s.pointer_pos = Some(event.position);
                        if s.open {
                            cx.notify();
                        }
                    });
                })
            })
            .child(self.child)
            .child(bounds_tracker)
            .child(popup);

        host.style().refine(&self.style);
        host.into_any_element()
    }
}

/// Extension trait allowing any GPUI element to attach a [`PleasantToolTip`].
pub trait TooltipExt: IntoElement + Sized {
    /// Wraps `self` with a plain-text tooltip shown on hover unless `disable` is `true`.
    fn with_tooltip(
        self,
        id: impl Into<ElementId>,
        tip: impl Into<SharedString>,
        disable: bool,
    ) -> TooltipHost {
        TooltipHost {
            id: id.into(),
            child: self.into_any_element(),
            tooltip: PleasantToolTip::text(tip),
            style: StyleRefinement::default(),
            disable
        }
    }

    /// Wraps `self` with a customized [`PleasantToolTip`] builder closure.
    fn with_tooltip_config(
        self,
        id: impl Into<ElementId>,
        configure: impl FnOnce(PleasantToolTip) -> PleasantToolTip,
        disable: bool,
    ) -> TooltipHost {
        TooltipHost {
            id: id.into(),
            child: self.into_any_element(),
            tooltip: configure(PleasantToolTip::default()),
            style: StyleRefinement::default(),
            disable
        }
    }
}

impl<E: IntoElement> TooltipExt for E {}
