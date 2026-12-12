use std::time::Duration;

use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder;
use crate::effects::shadow::ShadowPreset;
use crate::theme::AppTheme;
use crate::utils::transition::PleasantTransition;

const DEFAULT_OPEN_DURATION: Duration = Duration::from_millis(150);
const DEFAULT_CLOSE_DURATION: Duration = Duration::from_millis(55);
const DEFAULT_SLIDE_DISTANCE: f32 = 15.0;
const DEFAULT_CORNER_RADIUS: f32 = 8.0;
const POINTER_CURSOR_OFFSET: f32 = 16.0;

type DismissHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;
type PopupContent = Box<dyn FnOnce(Pixels, &mut Window, &mut App) -> AnyElement>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PopupPlacement {
    #[default]
    Auto,
    Bottom,
    Top,
    Left,
    Right,
    Pointer,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PopupAlign {
    #[default]
    Start,
    Center,
    End,
}

struct PopupState {
    open_transition: PleasantTransition<f32>,
    bounds: Option<Bounds<Pixels>>,
}

#[derive(IntoElement)]
pub struct PleasantPopup {
    id: ElementId,
    open: bool,
    anchor_bounds: Option<Bounds<Pixels>>,
    pointer_position: Option<Point<Pixels>>,
    placement: PopupPlacement,
    align: PopupAlign,
    gap: Pixels,
    window_margin: Pixels,
    max_height: Option<Pixels>,
    preferred_height: Option<Pixels>,
    match_anchor_width: bool,
    corner_radius: Pixels,
    shadow: ShadowPreset,
    open_duration: Duration,
    close_duration: Duration,
    slide_distance: f32,
    interactive: bool,
    priority: usize,
    on_dismiss: Option<DismissHandler>,
    content: Option<PopupContent>,
    style: StyleRefinement,
}

impl PleasantPopup {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            open: false,
            anchor_bounds: None,
            pointer_position: None,
            placement: PopupPlacement::Auto,
            align: PopupAlign::Start,
            gap: px(4.0),
            window_margin: px(8.0),
            max_height: None,
            preferred_height: None,
            match_anchor_width: true,
            corner_radius: px(DEFAULT_CORNER_RADIUS),
            shadow: ShadowPreset::MEDIUM,
            open_duration: DEFAULT_OPEN_DURATION,
            close_duration: DEFAULT_CLOSE_DURATION,
            slide_distance: DEFAULT_SLIDE_DISTANCE,
            interactive: true,
            priority: 1,
            on_dismiss: None,
            content: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn anchor_bounds(mut self, bounds: Option<Bounds<Pixels>>) -> Self {
        self.anchor_bounds = bounds;
        self
    }

    pub fn pointer_position(mut self, pos: Option<Point<Pixels>>) -> Self {
        self.pointer_position = pos;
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

    pub fn window_margin(mut self, margin: Pixels) -> Self {
        self.window_margin = margin;
        self
    }

    pub fn max_height(mut self, height: Pixels) -> Self {
        self.max_height = Some(height);
        self
    }

    pub fn preferred_height(mut self, height: Pixels) -> Self {
        self.preferred_height = Some(height);
        self
    }

    pub fn match_anchor_width(mut self, enabled: bool) -> Self {
        self.match_anchor_width = enabled;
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

    pub fn open_duration(mut self, duration: Duration) -> Self {
        self.open_duration = duration;
        self
    }

    pub fn close_duration(mut self, duration: Duration) -> Self {
        self.close_duration = duration;
        self
    }

    pub fn animation_duration(self, duration: Duration) -> Self {
        self.open_duration(duration)
    }

    pub fn slide_distance(mut self, distance: f32) -> Self {
        self.slide_distance = distance;
        self
    }

    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = priority;
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }

    pub fn child(mut self, element: impl IntoElement + 'static) -> Self {
        self.content = Some(Box::new(move |_, _, _| element.into_any_element()));
        self
    }

    pub fn content_with_height<E: IntoElement>(
        mut self,
        render: impl FnOnce(Pixels, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Box::new(move |available_height, window, cx| {
            render(available_height, window, cx).into_any_element()
        }));
        self
    }

    fn align_axis(start: Pixels, anchor_span: Pixels, popup_span: Pixels, align: PopupAlign) -> Pixels {
        match align {
            PopupAlign::Start => start,
            PopupAlign::Center => start + (anchor_span - popup_span) * 0.5,
            PopupAlign::End => start + anchor_span - popup_span,
        }
    }
}

impl Styled for PleasantPopup {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PleasantPopup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let popup_state = window.use_keyed_state(
            (self.id.clone(), "popup-state"),
            cx,
            |_, _| PopupState {
                open_transition: PleasantTransition::new(0.0_f32, self.open_duration),
                bounds: None,
            },
        );

        let (target, duration) = if self.open {
            (1.0_f32, self.open_duration)
        } else {
            (0.0_f32, self.close_duration)
        };

        let (progress, measured) = popup_state.update(cx, |s, _| {
            let p = s.open_transition.evaluate_with_duration(target, duration, window);
            (p, s.bounds)
        });

        let Some(anchor) = self.anchor_bounds else {
            return Empty.into_any_element();
        };

        if !self.open && progress <= 0.01 {
            return Empty.into_any_element();
        }

        let theme = cx.global::<AppTheme>();
        let popup_bg: Hsla = theme.colors.background_color_1().into();
        let border_color: Hsla = theme.colors.control_color_2().into();

        let viewport = window.viewport_size();
        let border_chrome = px(2.0);
        let max_window_space = (viewport.height - self.window_margin * 2.0).max(px(32.0));

        let space_below =
            (viewport.height - anchor.bottom() - self.gap - self.window_margin).max(px(0.0));
        let space_above = (anchor.top() - self.gap - self.window_margin).max(px(0.0));

        let resolved_placement = match self.placement {
            PopupPlacement::Auto => {
                let needed = self
                    .preferred_height
                    .or(self.max_height)
                    .unwrap_or(px(200.0))
                    .min(px(240.0));
                if space_below < needed + border_chrome && space_above > space_below {
                    PopupPlacement::Top
                } else {
                    PopupPlacement::Bottom
                }
            }
            other => other,
        };

        let usable_space = match resolved_placement {
            PopupPlacement::Top if space_above >= px(64.0) => space_above,
            PopupPlacement::Bottom if space_below >= px(64.0) => space_below,
            _ => max_window_space,
        };

        let mut available_height = (usable_space - border_chrome).max(px(32.0));
        if let Some(max_h) = self.max_height {
            available_height = available_height.min(max_h);
        }

        let popup_width = measured.map(|b| b.size.width).unwrap_or(anchor.size.width);
        let popup_height = measured.map(|b| b.size.height).unwrap_or_else(|| {
            self.preferred_height
                .map(|h| h.min(available_height) + border_chrome)
                .unwrap_or(available_height + border_chrome)
        });

        let slide = self.slide_distance * (1.0 - progress);

        let (anchor_pos, slide_x, slide_y) = match resolved_placement {
            PopupPlacement::Top => {
                let x = Self::align_axis(anchor.left(), anchor.size.width, popup_width, self.align);
                let y = (anchor.top() - self.gap - popup_height).max(self.window_margin);
                (point(x, y), px(0.0), px(slide))
            }
            PopupPlacement::Bottom | PopupPlacement::Auto => {
                let x = Self::align_axis(anchor.left(), anchor.size.width, popup_width, self.align);
                let y = anchor.bottom() + self.gap;
                (point(x, y), px(0.0), px(-slide))
            }
            PopupPlacement::Left => {
                let x = (anchor.left() - self.gap - popup_width).max(self.window_margin);
                let y =
                    Self::align_axis(anchor.top(), anchor.size.height, popup_height, self.align);
                (point(x, y), px(slide), px(0.0))
            }
            PopupPlacement::Right => {
                let x = anchor.right() + self.gap;
                let y =
                    Self::align_axis(anchor.top(), anchor.size.height, popup_height, self.align);
                (point(x, y), px(-slide), px(0.0))
            }
            PopupPlacement::Pointer => {
                let pos = self
                    .pointer_position
                    .unwrap_or_else(|| point(anchor.center().x, anchor.bottom()));
                (
                    point(pos.x, pos.y + px(POINTER_CURSOR_OFFSET) + self.gap),
                    px(0.0),
                    px(0.0),
                )
            }
        };

        let bounds_tracker = track_bounds({
            let state = popup_state.clone();
            move |bounds, window, cx| {
                let prev = state.read(cx).bounds;
                if prev != Some(bounds) {
                    let size_changed = prev.map(|b| b.size) != Some(bounds.size);
                    state.update(cx, |s, _| s.bounds = Some(bounds));
                    if size_changed {
                        window.refresh();
                    }
                }
            }
        });

        let body = self
            .content
            .map(|render| render(available_height, window, cx));

        let on_dismiss = self.on_dismiss;
        let dismiss_state = popup_state.clone();

        let mut surface = div()
            .id((self.id.clone(), "popup-surface"))
            .relative()
            .left(slide_x)
            .top(slide_y)
            .opacity(progress)
            .when(self.match_anchor_width, |this| {
                this.min_w(anchor.size.width)
            })
            .rounded(self.corner_radius)
            .bg(popup_bg)
            .border_1()
            .border_color(border_color)
            .shadow(self.shadow.into_box_shadows(progress))
            .child(bounds_tracker)
            .when(self.interactive, |this| {
                this.on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                    .when(self.open, |this| {
                        this.on_mouse_down_out(move |event, window, cx| {
                            let inside_anchor = anchor.contains(&event.position);
                            let inside_popup = dismiss_state
                                .read(cx)
                                .bounds
                                .is_some_and(|pb| pb.contains(&event.position));

                            if !inside_anchor && !inside_popup {
                                if let Some(ref cb) = on_dismiss {
                                    cb(window, cx);
                                }
                                window.refresh();
                            }
                        })
                    })
            })
            .children(body);

        surface.style().refine(&self.style);

        deferred(
            anchored()
                .position(anchor_pos)
                .snap_to_window_with_margin(self.window_margin)
                .child(surface),
        )
            .with_priority(self.priority)
            .into_any_element()
    }
}

pub fn track_bounds(
    on_bounds: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(on_bounds, |_, _, _, _| {})
        .absolute()
        .inset_0()
        .size_full()
}