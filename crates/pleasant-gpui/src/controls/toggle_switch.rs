use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::Disableable;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::constants::NORMAL_TRANSITION;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::elements::ElementIdExt;
use crate::utils::transition::{Lerp, PleasantTransition};

const KNOB_TRANSITION_DURATION: Duration = Duration::from_millis(200);
const TRACK_WIDTH: f32 = 40.0;
const TRACK_HEIGHT: f32 = 20.0;
const KNOB_SLOT_SIZE: f32 = 20.0;
const KNOB_SIZE: f32 = 12.0;
const KNOB_TRAVEL: f32 = TRACK_WIDTH - KNOB_SLOT_SIZE;

#[derive(Debug, Clone, Copy, PartialEq)]
struct ToggleVisual {
    track_bg: Rgba,
    track_border: Rgba,
    track_opacity: f32,
    knob_fill: Rgba,
}

impl Lerp for ToggleVisual {
    fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            track_bg: self.track_bg.lerp(target.track_bg, t),
            track_border: self.track_border.lerp(target.track_border, t),
            track_opacity: self.track_opacity.lerp(target.track_opacity, t),
            knob_fill: self.knob_fill.lerp(target.knob_fill, t),
        }
    }
}

impl ToggleVisual {
    fn target(
        checked: bool,
        hovered: bool,
        pressed: bool,
        theme: &AppTheme,
        accent: &SystemAccent,
    ) -> Self {
        if checked {
            let (track_bg, track_opacity) = if pressed {
                (accent.color, 0.8)
            } else if hovered {
                (accent.light_1, 1.0)
            } else {
                (accent.light_2, 1.0)
            };

            Self {
                track_bg,
                track_border: accent.color,
                track_opacity,
                knob_fill: accent.light_2_foreground,
            }
        } else {
            let track_bg = if pressed {
                theme.colors.control_color_3()
            } else if hovered {
                theme.colors.control_color_2()
            } else {
                theme.colors.control_color_1()
            };

            Self {
                track_bg,
                track_border: theme.colors.control_dark_color_1(),
                track_opacity: 1.0,
                knob_fill: theme.colors.control_border_color(),
            }
        }
    }
}

struct ToggleSwitchState {
    hovered: bool,
    pressed: bool,
    color_transition: PleasantTransition<ToggleVisual>,
    knob_transition: PleasantTransition<f32>,
}

type ChangeHandler = Rc<dyn Fn(&bool, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct PleasantToggleSwitch {
    id: ElementId,
    checked: bool,
    disabled: bool,
    right_toggle: bool,
    header: Option<AnyElement>,
    on_content: Option<AnyElement>,
    off_content: Option<AnyElement>,
    show_state_content: bool,
    on_change: Option<ChangeHandler>,
    style: StyleRefinement,
}

impl PleasantToggleSwitch {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            checked: false,
            disabled: false,
            right_toggle: false,
            header: None,
            on_content: Some(SharedString::from("On").into_any_element()),
            off_content: Some(SharedString::from("Off").into_any_element()),
            show_state_content: true,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn right_toggle(mut self, enabled: bool) -> Self {
        self.right_toggle = enabled;
        self
    }

    pub fn label(self, label: impl Into<SharedString>) -> Self {
        self.header(label.into())
    }

    pub fn header(mut self, element: impl IntoElement) -> Self {
        self.header = Some(element.into_any_element());
        self
    }

    pub fn on_content(mut self, element: impl IntoElement) -> Self {
        self.on_content = Some(element.into_any_element());
        self
    }

    pub fn off_content(mut self, element: impl IntoElement) -> Self {
        self.off_content = Some(element.into_any_element());
        self
    }

    pub fn hide_state_content(mut self) -> Self {
        self.show_state_content = false;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Disableable for PleasantToggleSwitch {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for PleasantToggleSwitch {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PleasantToggleSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let accent = *cx.global::<SystemAccent>();

        let initial_visual = ToggleVisual::target(self.checked, false, false, &theme, &accent);
        let initial_knob = if self.checked { 1.0_f32 } else { 0.0_f32 };

        let state = window.use_keyed_state(
            self.id.with_suffix("toggle-state"),
            cx,
            |_, _| ToggleSwitchState {
                hovered: false,
                pressed: false,
                color_transition: PleasantTransition::new(initial_visual, NORMAL_TRANSITION),
                knob_transition: PleasantTransition::new(initial_knob, KNOB_TRANSITION_DURATION),
            },
        );

        let (visual, knob_progress) = state.update(cx, |s, _| {
            if self.disabled {
                s.hovered = false;
                s.pressed = false;
            }
            let target_visual =
                ToggleVisual::target(self.checked, s.hovered, s.pressed, &theme, &accent);
            let target_knob = if self.checked { 1.0_f32 } else { 0.0_f32 };
            (
                s.color_transition.evaluate(target_visual, window),
                s.knob_transition.evaluate(target_knob, window),
            )
        });

        let knob_left = px(KNOB_TRAVEL * knob_progress);

        let switch_track = div()
            .py(px(6.0))
            .flex_shrink_0()
            .child(
                div()
                    .relative()
                    .w(px(TRACK_WIDTH))
                    .h(px(TRACK_HEIGHT))
                    .child(
                        div()
                            .size_full()
                            .rounded(px(10.0))
                            .border_1()
                            .bg(visual.track_bg)
                            .border_color(visual.track_border)
                            .opacity(visual.track_opacity),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left(knob_left)
                            .size(px(KNOB_SLOT_SIZE))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(KNOB_SIZE))
                                    .rounded_full()
                                    .bg(visual.knob_fill),
                            ),
                    ),
            );

        let state_content = if self.show_state_content {
            if self.checked {
                self.on_content
            } else {
                self.off_content
            }
        } else {
            None
        };

        let mut row = div()
            .flex()
            .items_center()
            .when(self.right_toggle, |this| this.flex_row_reverse())
            .when(!self.right_toggle, |this| this.flex_row())
            .when(state_content.is_some(), |this| this.gap(px(12.0)))
            .child(switch_track);

        if let Some(content) = state_content {
            row = row.child(div().flex().items_center().child(content));
        }

        let mut root = div()
            .id(self.id)
            .flex()
            .flex_col()
            .items_start()
            .text_color(theme.colors.text_color_1())
            .when(self.disabled, |this| {
                this.opacity(0.5).cursor_not_allowed()
            })
            .when(!self.disabled, |this| {
                let s_hover = state.clone();
                let s_down = state.clone();
                let s_up = state.clone();
                let s_up_out = state.clone();
                let on_change = self.on_change;
                let next = !self.checked;

                this.cursor_pointer()
                    .on_hover(move |&hovered, _window, cx| {
                        s_hover.update(cx, |s, cx| {
                            if s.hovered != hovered {
                                s.hovered = hovered;
                                cx.notify();
                            }
                        });
                    })
                    .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                        s_down.update(cx, |s, cx| {
                            if !s.pressed {
                                s.pressed = true;
                                cx.notify();
                            }
                        });
                    })
                    .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                        s_up.update(cx, |s, cx| {
                            if s.pressed {
                                s.pressed = false;
                                cx.notify();
                            }
                        });
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                        s_up_out.update(cx, |s, cx| {
                            if s.pressed {
                                s.pressed = false;
                                cx.notify();
                            }
                        });
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &on_change {
                            handler(&next, window, cx);
                        }
                    })
            })
            .when_some(self.header, |this, header| {
                this.child(div().mb(px(4.0)).child(header))
            })
            .child(row);

        root.style().refine(&self.style);
        root
    }
}