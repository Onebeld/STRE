use std::range::Range;
use std::rc::Rc;
use std::time::Duration;
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder;
use crate::icons::PleasantIcon;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::transition::{Lerp, PleasantTransition};

const TRANSITION_DURATION: Duration = Duration::from_millis(100);
const CONTROL_CORNER_RADIUS: Pixels = px(8.0);
const CHECK_GLYPH_SIZE: f32 = 16.0;
const INDET_GLYPH_W: f32 = 10.0;
const INDET_GLYPH_H: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct CheckBoxVisual {
    bg: Rgba,
    border: Rgba,
    box_opacity: f32,
    check_progress: f32, // 0.0 -> 1.0
    indet_progress: f32, // 0.0 -> 1.0
    glyph_opacity: f32
}

impl Lerp for CheckBoxVisual {
    fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            bg: self.bg.lerp(target.bg, t),
            border: self.border.lerp(target.border, t),
            box_opacity: self.box_opacity.lerp(target.box_opacity, t),
            check_progress: self.check_progress.lerp(target.check_progress, t),
            indet_progress: self.indet_progress.lerp(target.indet_progress, t),
            glyph_opacity: self.glyph_opacity.lerp(target.glyph_opacity, t),
        }
    }
}

impl CheckBoxVisual {
    fn target(
        checked: Option<bool>,
        hovered: bool,
        pressed: bool,
        theme: &AppTheme,
        accent: &SystemAccent,
    ) -> Self {
        let is_active = !matches!(checked, Some(false));

        let (bg, border, box_opacity, glyph_opacity) = if is_active {
            let bg = if pressed || hovered {
                accent.light_1
            } else {
                accent.light_2
            };
            let opacity = if pressed { 0.6 } else { 1.0 };
            (bg, accent.color, opacity, opacity)
        } else {
            let bg = if pressed {
                theme.colors.control_color_3()
            } else if hovered {
                theme.colors.control_color_2()
            } else {
                theme.colors.control_color_1()
            };
            (bg, theme.colors.control_border_color(), 1.0, 1.0)
        };

        Self {
            bg,
            border,
            box_opacity,
            check_progress: if checked == Some(true) { 1.0 } else { 0.0 },
            indet_progress: if checked.is_none() { 1.0 } else { 0.0 },
            glyph_opacity,
        }
    }
}

struct CheckBoxState {
    hovered: bool,
    pressed: bool,
    transition: PleasantTransition<CheckBoxVisual>,
}

type ChangeHandler = Rc<dyn Fn(&Option<bool>, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct PleasantCheckBox {
    id: ElementId,
    checked: Option<bool>,
    three_state: bool,
    disabled: bool,
    corner_radius: Pixels,
    content: Option<AnyElement>,
    on_change: Option<ChangeHandler>,
}

impl PleasantCheckBox {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            checked: Some(false),
            three_state: false,
            disabled: false,
            corner_radius: CONTROL_CORNER_RADIUS,
            content: None,
            on_change: None,
        }
    }

    pub fn checked(mut self, checked: impl Into<Option<bool>>) -> Self {
        self.checked = checked.into();
        self
    }

    pub fn three_state(mut self, enabled: bool) -> Self {
        self.three_state = enabled;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn corner_radius(mut self, radius: Pixels) -> Self {
        self.corner_radius = radius;
        self
    }

    pub fn label(self, label: impl Into<SharedString>) -> Self {
        self.content(label.into())
    }

    pub fn content(mut self, element: impl IntoElement) -> Self {
        self.content = Some(element.into_any_element());
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(&Option<bool>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    fn next_state(current: Option<bool>, three_state: bool) -> Option<bool> {
        match (current, three_state) {
            (Some(false), _) => Some(true),
            (Some(true), true) => None,
            (Some(true), false) | (None, _) => Some(false),
        }
    }
}

impl RenderOnce for PleasantCheckBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let accent = *cx.global::<SystemAccent>();

        let initial_target = CheckBoxVisual::target(self.checked, false, false, &theme, &accent);

        let state = window.use_keyed_state(
            self.id.clone(),
            cx,
            |_, _| CheckBoxState {
                hovered: false,
                pressed: false,
                transition: PleasantTransition::new(initial_target, TRANSITION_DURATION),
            },
        );

        let visual = state.update(cx, |s, _| {
            if self.disabled {
                s.hovered = false;
                s.pressed = false;
            }
            let target =
                CheckBoxVisual::target(self.checked, s.hovered, s.pressed, &theme, &accent);
            s.transition.evaluate(target, window)
        });

        let glyph_color = accent.light_2_foreground;

        let indicator = div()
            .w(px(24.0))
            .h(px(32.0))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .child(
                div()
                    .relative()
                    .size(px(24.0))
                    .rounded(self.corner_radius)
                    .border_1()
                    .bg(visual.bg)
                    .border_color(visual.border)
                    .opacity(visual.box_opacity)
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(visual.check_progress > 0.001, |this| {
                        let scale = 0.7 + 0.3 * visual.check_progress;
                        let size = px(CHECK_GLYPH_SIZE * scale);
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .opacity(visual.check_progress * visual.glyph_opacity)
                                .child(
                                    PleasantIcon::CHECK
                                        .into_icon()
                                        .size(size)
                                        .text_color(glyph_color),
                                ),
                        )
                    })
                    .when(visual.indet_progress > 0.001, |this| {
                        let scale = 0.7 + 0.3 * visual.indet_progress;
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .opacity(visual.indet_progress * visual.glyph_opacity)
                                .child(
                                    div()
                                        .w(px(INDET_GLYPH_W * scale))
                                        .h(px(INDET_GLYPH_H * scale))
                                        .bg(glyph_color),
                                ),
                        )
                    }),
            );

        let mut root = div()
            .id(self.id)
            .min_w(px(120.0))
            .flex()
            .flex_row()
            .items_center()
            .text_color(theme.colors.text_color_1())
            .when(self.disabled, |this| this.opacity(0.5))
            .when(!self.disabled, |this| {
                let state_hover = state.clone();
                let state_down = state.clone();
                let state_up = state.clone();
                let state_up_out = state.clone();
                let on_change = self.on_change;
                let next = Self::next_state(self.checked, self.three_state);

                this.cursor_pointer()
                    .on_hover(move |hovered, window, cx| {
                        state_hover.update(cx, |s, cx| {
                            if s.hovered != *hovered {
                                s.hovered = *hovered;
                                cx.notify();
                            }
                        });
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        state_down.update(cx, |s, cx| {
                            s.pressed = true;
                            cx.notify();
                        });
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        state_up.update(cx, |s, cx| {
                            s.pressed = false;
                            cx.notify();
                        });
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                        state_up_out.update(cx, |s, cx| {
                            s.pressed = false;
                            cx.notify();
                        });
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &on_change {
                            handler(&next, window, cx);
                        }
                    })
            })
            .child(indicator);

        if let Some(content) = self.content {
            root = root.child(
                div()
                    .flex_1()
                    .pl(px(8.0))
                    .flex()
                    .items_center()
                    .child(content),
            );
        }

        root
    }
}