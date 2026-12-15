use gpui::*;
use crate::constants::DISABLED_OPACITY;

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

pub fn use_pointer_state(
    id: impl Into<ElementId>,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<PointerState>, PointerState) {
    let state = window.use_keyed_state(id.into(), cx, |_, _| PointerState::default());
    let snapshot = if disabled {
        state.update(cx, |s, _| {
            s.hovered = false;
            s.pressed = false;
        });
        PointerState::default()
    } else {
        *state.read(cx)
    };
    (state, snapshot)
}

pub trait StatefulInteractiveExt: StatefulInteractiveElement + Sized {
    fn track_pointer(self, state: &Entity<PointerState>) -> Self {
        let hover_s = state.clone();
        let down_s = state.clone();
        let up_s = state.clone();
        let up_out_s = state.clone();

        self.on_hover(move |&hovered, _window, cx| {
            hover_s.update(cx, |s, cx| {
                if s.hovered != hovered {
                    s.hovered = hovered;
                    cx.notify();
                }
            });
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

pub trait KeystrokeExt {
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