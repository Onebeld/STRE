//! Button that fires once on press and repeats after an initial hold delay.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use std::time::Duration;
//! use pleasant_gpui::controls::repeat_button::PleasantRepeatButton;
//!
//! let btn = PleasantRepeatButton::new("hold-step")
//!     .delay(Duration::from_millis(300))
//!     .interval(Duration::from_millis(50))
//!     .label("+1")
//!     .on_click(|_window, _cx| {});
//! # let _ = btn;
//! ```

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{CONTROL_CORNER_RADIUS, ROUNDED_CONTROL_CORNER_RADIUS};
use crate::controls::button::{sized_button_icon, PleasantButtonKind, PleasantButtonSize};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIconView;
use crate::{impl_disableable, impl_styled};
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::center;

use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_bool_transition, PleasantEasing};

const HOVER_DURATION: Duration = Duration::from_millis(150);
const DEFAULT_DELAY: Duration = Duration::from_millis(300);
const DEFAULT_INTERVAL: Duration = Duration::from_millis(50);

type RepeatHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

#[derive(Default)]
struct RepeatState {
    active: bool,
    generation: u64,
}

impl RepeatState {
    fn cancel(&mut self) {
        self.active = false;
        self.generation = self.generation.wrapping_add(1);
    }
}

/// Push button that continuously triggers its click callback while held down.
#[derive(IntoElement)]
pub struct PleasantRepeatButton {
    id: ElementId,
    kind: PleasantButtonKind,
    size: PleasantButtonSize,
    label: Option<SharedString>,
    icon: Option<PleasantIconView>,
    child: Option<AnyElement>,
    delay: Duration,
    interval: Duration,
    disabled: bool,
    on_click: Option<RepeatHandler>,
    style: StyleRefinement,
}

impl PleasantRepeatButton {
    /// Creates a [`PleasantRepeatButton`] with `300ms` delay and `50ms` repeat interval.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            kind: PleasantButtonKind::Primary,
            size: PleasantButtonSize::Small,
            label: None,
            icon: None,
            child: None,
            delay: DEFAULT_DELAY,
            interval: DEFAULT_INTERVAL,
            disabled: false,
            on_click: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn kind(mut self, kind: PleasantButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn app_bar(self) -> Self {
        self.kind(PleasantButtonKind::AppBar)
    }

    pub fn accent(self) -> Self {
        self.kind(PleasantButtonKind::Accent)
    }

    pub fn danger(self) -> Self {
        self.kind(PleasantButtonKind::Danger)
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<PleasantIconView>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.child = Some(element.into_any_element());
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

    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn interval(mut self, interval: Duration) -> Self {
        self.interval = interval.max(Duration::from_millis(10));
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl_disableable!(PleasantRepeatButton);
impl_styled!(PleasantRepeatButton);

impl RenderOnce for PleasantRepeatButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let spec = self.kind.resolve_spec(cx);
        let (height, pad_x, text_size) = self.size.metrics();

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);

        let repeat_state =
            window.use_keyed_state(self.id.with_suffix("repeat"), cx, |_, _| RepeatState::default());

        if self.disabled && repeat_state.read(cx).active {
            repeat_state.update(cx, |s, _| s.cancel());
        }
        let is_active = repeat_state.read(cx).active;

        let progress = use_bool_transition(
            self.id.with_suffix("hover"),
            pointer.is_hot(),
            (HOVER_DURATION, PleasantEasing::EaseInOut),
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
            ROUNDED_CONTROL_CORNER_RADIUS
        } else {
            CONTROL_CORNER_RADIUS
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
            .disabled_style(self.disabled)
            .when_some(self.icon, |this, icon| this.child(sized_button_icon(icon)))
            .when_some(self.label, |this, label| this.child(label))
            .when_some(self.child, |this, child| this.child(child))
            .when(!self.disabled, |this| {
                let down_state = repeat_state.clone();
                let up_state = repeat_state.clone();
                let up_out_state = repeat_state.clone();
                let hover_cancel_state = repeat_state.clone();
                let on_click = self.on_click;
                let delay = self.delay;
                let interval = self.interval;

                this.cursor_pointer()
                    .track_pointer_with_hover(&pointer_state, move |hovered, _window, cx| {
                        if !hovered {
                            hover_cancel_state.update(cx, |s, _| s.cancel());
                        }
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        let generation = down_state.update(cx, |s, _| {
                            s.active = true;
                            s.generation = s.generation.wrapping_add(1);
                            s.generation
                        });

                        if let Some(ref handler) = on_click {
                            handler(window, cx);
                            let handler = handler.clone();
                            let task_state = down_state.clone();

                            window
                                .spawn(cx, async move |cx| {
                                    cx.background_executor().timer(delay).await;
                                    loop {
                                        let keep_going = cx
                                            .update(|window, cx| {
                                                let active = {
                                                    let s = task_state.read(cx);
                                                    s.active && s.generation == generation
                                                };
                                                if active {
                                                    handler(window, cx);
                                                    true
                                                } else {
                                                    false
                                                }
                                            })
                                            .unwrap_or(false);
                                        if !keep_going {
                                            break;
                                        }
                                        cx.background_executor().timer(interval).await;
                                    }
                                })
                                .detach();
                        }
                    })
                    .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                        up_state.update(cx, |s, _| s.cancel());
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                        up_out_state.update(cx, |s, _| s.cancel());
                    })
            })
            .when(!self.disabled && is_active, |this| {
                let win_up_state = repeat_state.clone();
                this.child(
                    canvas(
                        |_, _, _| {},
                        move |_, _, window, _cx| {
                            let up_state = win_up_state.clone();
                            window.on_mouse_event(move |ev: &MouseUpEvent, phase, _window, cx| {
                                if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                                    up_state.update(cx, |s, _| s.cancel());
                                }
                            });
                        },
                    )
                    .absolute()
                    .inset_0()
                    .size_full(),
                )
            });

        root.style().refine(&self.style);

        if !self.disabled {
            root = root.with_ripple(self.id, RippleConfig::new(spec.ripple_color), window, cx);
        }

        root
    }
}
