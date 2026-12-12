use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use crate::controls::popup::{track_bounds, PopupAlign, PopupPlacement, PleasantPopup};
use crate::effects::shadow::ShadowPreset;
use crate::theme::AppTheme;

const TOOLTIP_FADE_DURATION: Duration = Duration::from_millis(200);
const DEFAULT_SHOW_DELAY: Duration = Duration::from_millis(400);
const DEFAULT_MAX_WIDTH: Pixels = px(450.0);
const DEFAULT_CORNER_RADIUS: Pixels = px(8.0);
const TOOLTIP_PRIORITY: usize = 10;

pub struct PleasantToolTip {
    content: Option<AnyElement>,
    placement: PopupPlacement,
    align: PopupAlign,
    gap: Pixels,
    show_delay: Duration,
    max_width: Pixels,
    corner_radius: Pixels,
    shadow: ShadowPreset,
}

impl Default for PleasantToolTip {
    fn default() -> Self {
        Self {
            content: None,
            placement: PopupPlacement::Pointer,
            align: PopupAlign::Center,
            gap: px(6.0),
            show_delay: DEFAULT_SHOW_DELAY,
            max_width: DEFAULT_MAX_WIDTH,
            corner_radius: DEFAULT_CORNER_RADIUS,
            shadow: ShadowPreset::SMALL,
        }
    }
}

impl PleasantToolTip {
    pub fn text(text: impl Into<SharedString>) -> Self {
        Self::default().content(text.into())
    }

    pub fn content(mut self, element: impl IntoElement) -> Self {
        self.content = Some(element.into_any_element());
        self
    }

    pub fn placement(mut self, placement: PopupPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn align(mut self, align: PopupAlign) -> Self {
        self.align = align;
        self
    }

    pub fn gap(mut self, gap: Pixels) -> Self {
        self.gap = gap;
        self
    }

    pub fn show_delay(mut self, delay: Duration) -> Self {
        self.show_delay = delay;
        self
    }

    pub fn max_width(mut self, width: Pixels) -> Self {
        self.max_width = width;
        self
    }

    pub fn corner_radius(mut self, radius: Pixels) -> Self {
        self.corner_radius = radius;
        self
    }

    pub fn shadow(mut self, shadow: ShadowPreset) -> Self {
        self.shadow = shadow;
        self
    }
}

struct TooltipState {
    hovered: bool,
    open: bool,
    generation: u64,
    anchor_bounds: Option<Bounds<Pixels>>,
    pointer_pos: Option<Point<Pixels>>,
}

#[derive(IntoElement)]
pub struct TooltipHost {
    id: ElementId,
    child: AnyElement,
    tooltip: PleasantToolTip,
    style: StyleRefinement,
}

impl Styled for TooltipHost {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for TooltipHost {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(
            (self.id.clone(), "tooltip-state"),
            cx,
            |_, _| TooltipState {
                hovered: false,
                open: false,
                generation: 0,
                anchor_bounds: None,
                pointer_pos: None,
            },
        );

        let (is_open, anchor_bounds, pointer_pos) = {
            let s = state.read(cx);
            (s.open, s.anchor_bounds, s.pointer_pos)
        };

        let theme = cx.global::<AppTheme>();
        let text_color = theme.colors.text_color_1();

        let show_delay = self.tooltip.show_delay;
        let track_pointer = self.tooltip.placement == PopupPlacement::Pointer;

        let bounds_tracker = track_bounds({
            let state = state.clone();
            move |bounds, _, cx| {
                if state.read(cx).anchor_bounds != Some(bounds) {
                    state.update(cx, |s, _| s.anchor_bounds = Some(bounds));
                }
            }
        });

        let popup = PleasantPopup::new((self.id.clone(), "tooltip-popup"))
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
            .px(px(8.0))
            .py(px(6.0))
            .max_w(self.tooltip.max_width)
            .text_size(px(12.0))
            .font_weight(FontWeight::NORMAL)
            .text_color(text_color)
            .when_some(self.tooltip.content, |this, content| this.child(content));

        let mut host = div()
            .id(self.id)
            .relative()
            .on_hover({
                let state = state.clone();
                move |hovered, window, cx| {
                    if *hovered {
                        let generation = state.update(cx, |s, cx| {
                            s.hovered = true;
                            s.generation = s.generation.wrapping_add(1);
                            if show_delay.is_zero() {
                                s.open = true;
                                cx.notify();
                            }
                            s.generation
                        });

                        if !show_delay.is_zero() {
                            let state = state.clone();
                            window
                                .spawn(cx, async move |cx| {
                                    cx.background_executor().timer(show_delay).await;
                                    let _ = cx.update(|window, cx| {
                                        state.update(cx, |s, cx| {
                                            if s.hovered && s.generation == generation {
                                                s.open = true;
                                                cx.notify();
                                                true
                                            } else {
                                                false
                                            }
                                        });
                                    });
                                })
                                .detach();
                        }
                    } else {
                        state.update(cx, |s, cx| {
                            s.hovered = false;
                            s.generation = s.generation.wrapping_add(1);
                            cx.notify();
                            std::mem::replace(&mut s.open, false)
                        });
                    }
                }
            })
            .on_mouse_down(MouseButton::Left, {
                let state = state.clone();
                move |_, window, cx| {
                    state.update(cx, |s, cx| {
                        s.generation = s.generation.wrapping_add(1);
                        cx.notify();
                        std::mem::replace(&mut s.open, false)
                    });
                }
            })
            .when(track_pointer, |this| {
                let state = state.clone();
                this.on_mouse_move(move |event, window, cx| {
                    state.update(cx, |s, cx| {
                        s.pointer_pos = Some(event.position);
                        cx.notify();
                        s.open
                    });
                })
            })
            .child(self.child)
            .child(bounds_tracker)
            .child(popup);

        host.style().refine(&self.style);
        host
    }
}

pub trait TooltipExt: IntoElement + Sized {
    fn with_tooltip(
        self,
        id: impl Into<ElementId>,
        tip: impl Into<SharedString>,
    ) -> TooltipHost {
        TooltipHost {
            id: id.into(),
            child: self.into_any_element(),
            tooltip: PleasantToolTip::text(tip),
            style: StyleRefinement::default(),
        }
    }

    fn with_tooltip_config(
        self,
        id: impl Into<ElementId>,
        configure: impl FnOnce(PleasantToolTip) -> PleasantToolTip,
    ) -> TooltipHost {
        TooltipHost {
            id: id.into(),
            child: self.into_any_element(),
            tooltip: configure(PleasantToolTip::default()),
            style: StyleRefinement::default(),
        }
    }
}

impl<E: IntoElement> TooltipExt for E {}