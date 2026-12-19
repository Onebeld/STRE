//! Animated on/off toggle switch control with optional header and state labels.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::toggle_switch::PleasantToggleSwitch;
//!
//! let switch = PleasantToggleSwitch::new("dark-mode")
//!     .checked(true)
//!     .label("Dark theme")
//!     .on_change(|enabled, _window, _cx| {
//!         let _ = enabled;
//!     });
//! # let _ = switch;
//! ```

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::constants::NORMAL_TRANSITION;
use crate::{impl_disableable, impl_styled};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, PointerState, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack, v_stack};
use crate::utils::rem_scale::spx;
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_transition, Lerp, use_bool_transition, PleasantEasing};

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
        pointer: PointerState,
        theme: &AppTheme,
        accent: &SystemAccent,
    ) -> Self {
        if checked {
            let (track_bg, track_opacity) = if pointer.pressed {
                (accent.color, 0.8)
            } else if pointer.hovered {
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
            Self {
                track_bg: theme.colors.control_bg(pointer),
                track_border: theme.colors.control_dark_color_1(),
                track_opacity: 1.0,
                knob_fill: theme.colors.control_border_color(),
            }
        }
    }
}

type ChangeHandler = Rc<dyn Fn(&bool, &mut Window, &mut App) + 'static>;

/// Pill-shaped boolean toggle switch with smooth knob slide and press expansion.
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
    /// Creates an off-state [`PleasantToggleSwitch`] with the given `id`.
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

    /// Sets whether the switch is on (`true`) or off (`false`).
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Places the switch pill to the right of its label/state content.
    pub fn right_toggle(mut self, enabled: bool) -> Self {
        self.right_toggle = enabled;
        self
    }

    /// Sets a plain text header label for the switch.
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

impl_disableable!(PleasantToggleSwitch);
impl_styled!(PleasantToggleSwitch);

impl RenderOnce for PleasantToggleSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);

        let (target_visual, text_color) = {
            let theme = cx.global::<AppTheme>();
            let accent = cx.global::<SystemAccent>();
            (
                ToggleVisual::target(self.checked, pointer, theme, accent),
                theme.colors.text_color_1(),
            )
        };

        let visual = use_transition(
            self.id.with_suffix("visual"),
            target_visual,
            NORMAL_TRANSITION,
            window,
            cx,
        );

        let knob_progress = use_bool_transition(
            self.id.with_suffix("knob"),
            self.checked,
            (KNOB_TRANSITION_DURATION, PleasantEasing::EaseOutCubic),
            window,
            cx,
        );

        let switch_track = div()
            .py(spx(6.0))
            .flex_shrink_0()
            .child(
                div()
                    .relative()
                    .w(spx(TRACK_WIDTH))
                    .h(spx(TRACK_HEIGHT))
                    .child(
                        div()
                            .size_full()
                            .rounded(spx(10.0))
                            .border_1()
                            .bg(visual.track_bg)
                            .border_color(visual.track_border)
                            .opacity(visual.track_opacity),
                    )
                    .child(
                        center()
                            .absolute()
                            .top_0()
                            .left(spx(KNOB_TRAVEL * knob_progress))
                            .size(spx(KNOB_SLOT_SIZE))
                            .child(
                                div()
                                    .size(spx(KNOB_SIZE))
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

        let row = h_stack()
            .when(self.right_toggle, |this| this.flex_row_reverse())
            .when(state_content.is_some(), |this| this.gap(spx(12.0)))
            .child(switch_track)
            .when_some(state_content, |this, content| {
                this.child(h_stack().child(content))
            });

        let mut root = v_stack()
            .id(self.id)
            .items_start()
            .text_color(text_color)
            .disabled_style(self.disabled)
            .when(!self.disabled, |this| {
                let on_change = self.on_change;
                let next = !self.checked;

                this.cursor_pointer()
                    .track_pointer(&pointer_state)
                    .on_click(move |_, window, cx| {
                        if let Some(ref handler) = on_change {
                            handler(&next, window, cx);
                        }
                    })
            })
            .when_some(self.header, |this, header| {
                this.child(div().mb(spx(4.0)).child(header))
            })
            .child(row);

        root.style().refine(&self.style);
        root
    }
}