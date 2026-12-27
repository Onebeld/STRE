//! Pointer hover/press tracking hooks and concise keyboard/mouse event extensions.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::utils::interactive::{use_pointer_state, InteractiveExt, StatefulInteractiveExt};
//!
//! # fn interactive_box(window: &mut Window, cx: &mut App) -> Stateful<Div> {
//! let (ptr_state, ptr) = use_pointer_state("box-ptr", false, window, cx);
//! let _hot = ptr.is_hot();
//! div()
//!     .id("box")
//!     .track_pointer(&ptr_state)
//!     .on_enter(|_window, _cx| {})
//! # }
//! ```

use gpui::*;
use crate::constants::NORMAL_TRANSITION;
use crate::state_layer::ControlState;
use crate::theme::AppTheme;
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::transition::{use_bool_transition, PleasantEasing};

/// Snapshot of pointer hover and left-button press state.
#[derive(Debug, Clone, Copy, Default)]
pub struct PointerState {
    pub hovered: bool,
    pub pressed: bool,
}

impl PointerState {
    pub fn is_hot(self) -> bool {
        self.hovered || self.pressed
    }
}

/// Keyed state hook returning the reactive [`PointerState`] entity and current snapshot.
pub fn use_pointer_state(
    id: impl Into<ElementId>,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<PointerState>, PointerState) {
    let state = window.use_keyed_state(id.into(), cx, |_, _| PointerState::default());
    let snapshot = if disabled {
        let current = *state.read(cx);
        if current.hovered || current.pressed {
            state.update(cx, |s, _| {
                s.hovered = false;
                s.pressed = false;
            });
        }
        PointerState::default()
    } else {
        *state.read(cx)
    };
    (state, snapshot)
}

/// Keyed pointer + animated hover/press background color helper for standard controls.
pub fn use_control_bg(
    id: &ElementId,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<PointerState>, PointerState, Hsla) {
    let (ptr_state, ptr) = use_pointer_state(id.with_suffix("ptr"), disabled, window, cx);
    let hover_p = use_bool_transition(
        id.with_suffix("hover"),
        ptr.is_hot(),
        (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
        window,
        cx,
    );
    let colors = &cx.global::<AppTheme>().colors;
    let base = colors.control_color();
    let bg = if ptr.pressed {
        colors.apply_state(base, ControlState::Pressed).into()
    } else {
        lerp_color(
            base.into(),
            colors.apply_state(base, ControlState::Hover).into(),
            hover_p,
        )
    };
    (ptr_state, ptr, bg)
}

/// Registers window-level bubble `MouseMoveEvent` and left-button `MouseUpEvent` drag listeners.
pub fn register_window_drag(
    is_dragging: impl Fn(&App) -> bool + Clone + 'static,
    on_move: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    on_end: impl Fn(Option<&MouseUpEvent>, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
) {
    let move_check = is_dragging.clone();
    let move_end = on_end.clone();
    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !move_check(cx) {
            return;
        }
        if ev.pressed_button != Some(MouseButton::Left) {
            move_end(None, window, cx);
            return;
        }
        on_move(ev, window, cx);
    });

    window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left && is_dragging(cx) {
            on_end(Some(ev), window, cx);
        }
    });
}

/// Attaches hover and left mouse press listeners synced into a [`PointerState`] entity.
pub trait StatefulInteractiveExt: StatefulInteractiveElement + Sized {
    /// Registers hover and left-mouse down/up handlers updating `state`.
    fn track_pointer(self, state: &Entity<PointerState>) -> Self {
        self.track_pointer_with_hover(state, |_, _, _| {})
    }

    /// Registers hover and left-mouse down/up handlers updating `state`, forwarding hover changes
    /// to `on_hover` so callers avoid registering a second `.on_hover` listener on the element.
    fn track_pointer_with_hover(
        self,
        state: &Entity<PointerState>,
        on_hover: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        let hover_s = state.clone();
        let down_s = state.clone();
        let up_s = state.clone();
        let up_out_s = state.clone();

        self.on_hover(move |&hovered, window, cx| {
            hover_s.update(cx, |s, cx| {
                if s.hovered != hovered {
                    s.hovered = hovered;
                    cx.notify();
                }
            });
            on_hover(hovered, window, cx);
        })
            .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                down_s.update(cx, |s, cx| {
                    if !s.pressed {
                        s.pressed = true;
                        cx.notify();
                    }
                });
            })
            .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                up_s.update(cx, |s, cx| {
                    if s.pressed || !s.hovered {
                        s.pressed = false;
                        s.hovered = true;
                        cx.notify();
                    }
                });
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                up_out_s.update(cx, |s, cx| {
                    if s.pressed || s.hovered {
                        s.pressed = false;
                        s.hovered = false;
                        cx.notify();
                    }
                });
            })
    }
}

impl<E: StatefulInteractiveElement> StatefulInteractiveExt for E {}

/// Shorthand click-stop, double-click, and key-handling extensions on [`InteractiveElement`].
pub trait InteractiveExt: InteractiveElement + Sized {
    fn stop_click_propagation(self) -> Self {
        self.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
    }

    fn on_double_click(
        self,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            if ev.click_count == 2 {
                handler(ev, window, cx);
            }
        })
    }

    fn on_key(
        self,
        key: &'static str,
        handler: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_key_down(move |ev, window, cx| {
            if ev.keystroke.key.as_str() == key {
                cx.stop_propagation();
                handler(ev, window, cx);
            }
        })
    }

    fn on_enter(self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_key("enter", move |_, window, cx| handler(window, cx))
    }

    fn on_escape(self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_key("escape", move |_, window, cx| handler(window, cx))
    }
}

impl<E: InteractiveElement> InteractiveExt for E {}

/// Platform-aware command/control modifier check on GPUI [`Keystroke`]s.
pub trait KeystrokeExt {
    /// Returns `true` when Cmd (macOS) or Ctrl (other platforms) is held.
    fn is_primary(&self) -> bool;
}

impl KeystrokeExt for Keystroke {
    #[inline]
    fn is_primary(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.modifiers.platform
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.modifiers.control
        }
    }
}