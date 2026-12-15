use std::time::Duration;

use gpui_base::motion::{transition, Easing, Transition};
use gpui_base::Disableable;
use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::constants::CONTROL_CORNER_RADIUS;
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::callbacks::SelectHandler;
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::rem_scale::spx;
use crate::utils::style::SurfaceStyle;

const BG_DURATION: Duration = Duration::from_millis(100);
const INDICATOR_DURATION: Duration = Duration::from_millis(75);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ListItemOrientation {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ListItemPreset {
    #[default]
    ListBox,
    HorizontalListBox,
    ComboBox,
}

struct ListItemIds {
    bg: ElementId,
    indicator: ElementId,
    surface: ElementId,
    ripple: ElementId,
}

struct ListItemState {
    ids: ListItemIds,
    is_hovered: bool,
    is_pressed: bool,
}

impl ListItemState {
    fn new(root_id: &ElementId) -> Self {
        Self {
            ids: ListItemIds {
                bg: root_id.with_suffix("bg"),
                indicator: root_id.with_suffix("indicator"),
                surface: root_id.with_suffix("surface"),
                ripple: root_id.with_suffix("ripple"),
            },
            is_hovered: false,
            is_pressed: false,
        }
    }
}

#[derive(IntoElement)]
pub struct PleasantListItem {
    id: ElementId,
    preset: ListItemPreset,
    orientation: ListItemOrientation,
    selected: bool,
    disabled: bool,
    select_on_mouse_down: bool,
    corner_radius: Pixels,
    content: Option<AnyElement>,
    on_select: Option<SelectHandler>,
    style: StyleRefinement,
}

impl PleasantListItem {
    pub fn list_box(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            preset: ListItemPreset::ListBox,
            orientation: ListItemOrientation::Vertical,
            selected: false,
            disabled: false,
            select_on_mouse_down: false,
            corner_radius: CONTROL_CORNER_RADIUS,
            content: None,
            on_select: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn horizontal_list_box(id: impl Into<ElementId>) -> Self {
        Self {
            preset: ListItemPreset::HorizontalListBox,
            orientation: ListItemOrientation::Horizontal,
            ..Self::list_box(id)
        }
    }

    pub fn combo_box(id: impl Into<ElementId>) -> Self {
        Self {
            preset: ListItemPreset::ComboBox,
            orientation: ListItemOrientation::Vertical,
            select_on_mouse_down: true,
            ..Self::list_box(id)
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn orientation(mut self, orientation: ListItemOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn corner_radius(mut self, radius: Pixels) -> Self {
        self.corner_radius = radius;
        self
    }

    pub fn select_on_mouse_down(mut self, enabled: bool) -> Self {
        self.select_on_mouse_down = enabled;
        self
    }

    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.content = Some(element.into_any_element());
        self
    }

    pub fn on_select(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Box::new(handler));
        self
    }
}

impl Disableable for PleasantListItem {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for PleasantListItem {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PleasantListItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let bg_level_1: Hsla = theme.colors.control_color_2().into();
        let bg_level_2: Hsla = theme.colors.control_color_3().into();
        let bg_transparent = bg_level_1.opacity(0.0);
        let text_primary: Hsla = theme.colors.text_color_1().into();
        let accent_indicator: Hsla = cx.global::<SystemAccent>().color.into();

        let mut root_style = self.style;
        let surface_style = SurfaceStyle::take_from(&mut root_style, self.corner_radius);

        let root_id = self.id;
        let state = window.use_keyed_state(root_id.clone(), cx, |_, _| {
            ListItemState::new(&root_id)
        });

        if self.disabled {
            let needs_reset = {
                let s = state.read(cx);
                s.is_hovered || s.is_pressed
            };
            if needs_reset {
                state.update(cx, |s, _| {
                    s.is_hovered = false;
                    s.is_pressed = false;
                });
            }
        }

        let (is_hovered, is_pressed, bg_id, indicator_id, surface_id, ripple_id) = {
            let s = state.read(cx);
            (
                !self.disabled && s.is_hovered,
                !self.disabled && s.is_pressed,
                s.ids.bg.clone(),
                s.ids.indicator.clone(),
                s.ids.surface.clone(),
                s.ids.ripple.clone(),
            )
        };

        let target_bg_level = match (self.selected, is_hovered || is_pressed) {
            (false, false) => 0.0_f32,
            (false, true) | (true, false) => 1.0_f32,
            (true, true) => 2.0_f32,
        };
        let bg_level = transition(
            bg_id,
            target_bg_level,
            Transition::new(BG_DURATION).easing(Easing::EaseInOut),
            window,
            cx,
        );
        let bg_color = if bg_level <= 1.0 {
            lerp_color(bg_transparent, bg_level_1, bg_level)
        } else {
            lerp_color(bg_level_1, bg_level_2, bg_level - 1.0)
        };

        let target_scale = if !self.selected {
            0.0_f32
        } else if is_pressed {
            0.8_f32
        } else if is_hovered {
            1.2_f32
        } else {
            1.0_f32
        };
        let indicator_scale = transition(
            indicator_id,
            target_scale,
            Transition::new(INDICATOR_DURATION).easing(Easing::EaseOut),
            window,
            cx,
        );

        let ripple_color = if self.selected {
            bg_level_1
        } else {
            bg_level_2
        };

        let mut surface = div()
            .id(surface_id)
            .flex()
            .items_center()
            .size_full()
            .bg(bg_color)
            .map(|this| match self.preset {
                ListItemPreset::ListBox => this.px(spx(12.0)),
                ListItemPreset::HorizontalListBox => this.justify_center().p(spx(5.0)),
                ListItemPreset::ComboBox => this.px(spx(10.0)),
            })
            .children(self.content);

        surface_style.apply_to(&mut surface);

        if !self.disabled {
            let hover_state = state.clone();
            let down_state = state.clone();
            let up_state = state.clone();
            let up_out_state = state.clone();
            let on_select = self.on_select;

            surface = surface
                .cursor_pointer()
                .on_hover(move |&hovered, _window, cx| {
                    hover_state.update(cx, |s, cx| {
                        if s.is_hovered != hovered {
                            s.is_hovered = hovered;
                            cx.notify();
                        }
                    });
                })
                .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                    up_state.update(cx, |s, cx| {
                        if s.is_pressed {
                            s.is_pressed = false;
                            cx.notify();
                        }
                    });
                })
                .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                    up_out_state.update(cx, |s, cx| {
                        if s.is_pressed {
                            s.is_pressed = false;
                            cx.notify();
                        }
                    });
                });

            if self.select_on_mouse_down {
                surface = surface.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    down_state.update(cx, |s, cx| {
                        if !s.is_pressed {
                            s.is_pressed = true;
                            cx.notify();
                        }
                    });
                    if let Some(ref cb) = on_select {
                        cb(window, cx);
                    }
                });
            } else {
                surface = surface
                    .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                        down_state.update(cx, |s, cx| {
                            if !s.is_pressed {
                                s.is_pressed = true;
                                cx.notify();
                            }
                        });
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(ref cb) = on_select {
                            cb(window, cx);
                        }
                    });
            }

            surface = surface.with_ripple(
                ripple_id,
                RippleConfig::new(ripple_color),
                window,
                cx,
            );
        }

        let indicator = if indicator_scale > 0.01 {
            match self.orientation {
                ListItemOrientation::Vertical => {
                    let left_offset = match self.preset {
                        ListItemPreset::ComboBox => px(6.0),
                        _ => px(2.0),
                    };
                    Some(
                        div()
                            .absolute()
                            .left(left_offset)
                            .top_0()
                            .h_full()
                            .w(spx(3.0))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .w(spx(3.0))
                                    .h(spx(16.0 * indicator_scale))
                                    .rounded(spx(4.0))
                                    .bg(accent_indicator),
                            )
                            .into_any_element(),
                    )
                }
                ListItemOrientation::Horizontal => Some(
                    div()
                        .absolute()
                        .top(spx(0.0))
                        .left(spx(20.0))
                        .right(spx(20.0))
                        .h(spx(3.0))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .h(spx(3.0))
                                .w(relative(indicator_scale))
                                .rounded(spx(4.0))
                                .bg(accent_indicator),
                        )
                        .into_any_element(),
                ),
            }
        } else {
            None
        };

        let mut root = div()
            .relative()
            .flex()
            .items_center()
            .text_size(spx(14.0))
            .text_color(text_primary)
            .map(|this| match self.preset {
                ListItemPreset::ListBox => this.min_w(spx(88.0)).min_h(spx(40.0)).p(spx(2.0)),
                ListItemPreset::HorizontalListBox => this.min_h(spx(32.0)),
                ListItemPreset::ComboBox => this.w_full().min_h(spx(32.0)).px(spx(4.0)).py(spx(1.0)),
            })
            .when(self.disabled, |this| {
                this.opacity(0.5).cursor_not_allowed()
            })
            .child(surface)
            .children(indicator);

        root.style().refine(&root_style);
        root
    }
}