//! Convenience builders and extension trait for `gpui_base` text input entities.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::utils::input::{input_state, InputEntityExt};
//!
//! # fn init_field(window: &mut Window, cx: &mut App) {
//! let state = input_state("Enter name...", "", window, cx);
//! assert!(state.is_blank(cx));
//! # }
//! ```

use gpui_base::input::{InputState, TextareaState};
use gpui::*;

/// Creates a single-line `InputState` entity initialized with `placeholder` and `initial` text.
pub fn input_state(
    placeholder: impl Into<SharedString>,
    initial: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let placeholder = placeholder.into();
    let initial = initial.into();
    let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    if !initial.is_empty() {
        state.update(cx, |s, cx| s.set_value(initial, window, cx));
    }
    state
}

/// Creates a multi-line `TextareaState` entity initialized with `placeholder` and `initial` text.
pub fn textarea_state(
    placeholder: impl Into<SharedString>,
    initial: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TextareaState> {
    let placeholder = placeholder.into();
    let initial = initial.into();
    let state = cx.new(|cx| TextareaState::new(window, cx).placeholder(placeholder));
    if !initial.is_empty() {
        state.update(cx, |s, cx| s.set_value(initial, window, cx));
    }
    state
}

/// Ergonomic text reading and mutation helpers for `Entity<InputState>`.
pub trait InputEntityExt {
    /// Returns the current text value.
    fn text(&self, cx: &App) -> SharedString;
    /// Returns the whitespace-trimmed text as an owned `String`.
    fn trimmed(&self, cx: &App) -> String;
    /// Returns `true` when the trimmed text is empty.
    fn is_blank(&self, cx: &App) -> bool;
    /// Replaces the text contents with `value`.
    fn set_text(&self, value: impl Into<SharedString>, window: &mut Window, cx: &mut App);
    /// Clears all text contents.
    fn clear(&self, window: &mut Window, cx: &mut App);
    /// Focuses the input element in `window`.
    fn focus_in(&self, window: &mut Window, cx: &mut App);
}

impl InputEntityExt for Entity<InputState> {
    fn text(&self, cx: &App) -> SharedString {
        self.read(cx).value().clone()
    }

    fn trimmed(&self, cx: &App) -> String {
        self.read(cx).value().trim().to_string()
    }

    fn is_blank(&self, cx: &App) -> bool {
        self.read(cx).value().trim().is_empty()
    }

    fn set_text(&self, value: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        let value = value.into();
        self.update(cx, |s, cx| s.set_value(value, window, cx));
    }

    fn clear(&self, window: &mut Window, cx: &mut App) {
        self.set_text("", window, cx);
    }

    fn focus_in(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle(cx).focus(window, cx);
    }
}

pub fn use_input_state(
    id: impl Into<ElementId>,
    placeholder: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let placeholder = placeholder.into();
    window.use_keyed_state(id.into(), cx, |window, cx| {
        InputState::new(window, cx).placeholder(placeholder)
    })
}