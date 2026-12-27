//! Text input with live suggestion filtering and a keyboard-navigable drop-down popup.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::auto_complete_box::{AutoCompleteFilterMode, PleasantAutoCompleteBox};
//!
//! let ac = PleasantAutoCompleteBox::new("country")
//!     .placeholder("Search country...")
//!     .filter_mode(AutoCompleteFilterMode::StartsWith)
//!     .items(["United States", "United Kingdom", "Canada", "Germany"])
//!     .on_select(|chosen, _window, _cx| {
//!         let _ = chosen;
//!     });
//! # let _ = ac;
//! ```

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::input::InputState;
use gpui_base::Disableable;
use crate::constants::CONTROL_CORNER_RADIUS;
use crate::controls::list_box::PleasantListBox;
use crate::controls::list_item::ListItemPreset;
use crate::controls::popup::{use_anchor_bounds, PleasantPopup, PopupPlacement};
use crate::controls::scroll_bar::{VirtualScrollAlign, VirtualScrollHandle};
use crate::controls::text_box::PleasantTextBox;
use crate::effects::shadow::ShadowPreset;
use crate::{impl_disableable, impl_styled};
use crate::utils::elements::ElementIdExt;
use crate::utils::rem_scale::{spx, window_rem_scale};

const DEFAULT_MAX_DROP_DOWN_HEIGHT: Rems = spx(300.0);
const ITEM_HEIGHT: f32 = 34.0;

type TextHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>;

/// Matching strategy applied by [`PleasantAutoCompleteBox`] when filtering candidates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AutoCompleteFilterMode {
    #[default]
    Contains,
    StartsWith,
    Equals,
}

struct AutoCompleteState {
    input: Entity<InputState>,
    _input_sub: Subscription,
    is_open: bool,
    highlighted: Option<usize>,
    last_query: SharedString,
    scroll_handle: VirtualScrollHandle,
}

/// Autocomplete text field backed by [`PleasantTextBox`] and a filtered [`PleasantListBox`] popup.
#[derive(IntoElement)]
pub struct PleasantAutoCompleteBox {
    id: ElementId,
    external_input: Option<Entity<InputState>>,
    text: Option<SharedString>,
    placeholder: SharedString,
    items: Vec<SharedString>,
    filter_mode: AutoCompleteFilterMode,
    case_sensitive: bool,
    minimum_prefix_length: usize,
    max_drop_down_height: AbsoluteLength,
    disabled: bool,
    error: Option<SharedString>,
    on_change: Option<TextHandler>,
    on_select: Option<TextHandler>,
    style: StyleRefinement,
}

impl PleasantAutoCompleteBox {
    /// Creates a [`PleasantAutoCompleteBox`] filtering with [`AutoCompleteFilterMode::Contains`].
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            external_input: None,
            text: None,
            placeholder: SharedString::default(),
            items: Vec::new(),
            filter_mode: AutoCompleteFilterMode::Contains,
            case_sensitive: false,
            minimum_prefix_length: 1,
            max_drop_down_height: DEFAULT_MAX_DROP_DOWN_HEIGHT.into(),
            disabled: false,
            error: None,
            on_change: None,
            on_select: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn with_input_state(mut self, state: &Entity<InputState>) -> Self {
        self.external_input = Some(state.clone());
        self
    }

    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.items = items.into_iter().map(Into::into).collect();
        self
    }

    pub fn filter_mode(mut self, mode: AutoCompleteFilterMode) -> Self {
        self.filter_mode = mode;
        self
    }

    pub fn case_sensitive(mut self, sensitive: bool) -> Self {
        self.case_sensitive = sensitive;
        self
    }

    pub fn minimum_prefix_length(mut self, len: usize) -> Self {
        self.minimum_prefix_length = len;
        self
    }

    pub fn max_drop_down_height(mut self, height: impl Into<AbsoluteLength>) -> Self {
        self.max_drop_down_height = height.into();
        self
    }

    pub fn error(mut self, message: impl Into<SharedString>) -> Self {
        self.error = Some(message.into());
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl_disableable!(PleasantAutoCompleteBox);
impl_styled!(PleasantAutoCompleteBox);

impl RenderOnce for PleasantAutoCompleteBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let placeholder = self.placeholder.clone();
        let initial_text = self.text.clone();
        let external = self.external_input.clone();

        let state = window.use_keyed_state(self.id.with_suffix("ac-state"), cx, |window, cx| {
            let input = external.unwrap_or_else(|| {
                let st = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
                if let Some(ref txt) = initial_text
                    && !txt.is_empty()
                {
                    let val = txt.clone();
                    st.update(cx, |s, cx| s.set_value(val, window, cx));
                }
                st
            });
            let initial_query = input.read(cx).value().clone();
            let _input_sub = cx.observe(&input, |_, _, cx| cx.notify());
            AutoCompleteState {
                input,
                _input_sub,
                is_open: false,
                highlighted: None,
                last_query: initial_query,
                scroll_handle: VirtualScrollHandle::new(),
            }
        });

        let input_entity = state.read(cx).input.clone();
        let is_focused = !self.disabled && input_entity.focus_handle(cx).is_focused(window);

        if let Some(ref controlled_text) = self.text
            && !is_focused
            && input_entity.read(cx).value() != *controlled_text
        {
            let next = controlled_text.clone();
            input_entity.update(cx, |s, cx| s.set_value(next, window, cx));
            state.update(cx, |s, _| {
                s.last_query = controlled_text.clone();
                s.is_open = false;
            });
        }

        let query_changed = input_entity.read(cx).value() != state.read(cx).last_query.as_ref();
        let query = input_entity.read(cx).value().clone();
        if query_changed {
            state.update(cx, |s, _| {
                s.last_query = query.clone();
                s.is_open = is_focused;
                s.highlighted = Some(0);
            });
            if let Some(ref cb) = self.on_change {
                let cb = cb.clone();
                let next_q = query.clone();
                window
                    .spawn(cx, async move |cx| {
                        let _ = cx.update(|window, cx| cb(next_q, window, cx));
                    })
                    .detach();
            }
        } else if !is_focused && state.read(cx).is_open {
            state.update(cx, |s, _| s.is_open = false);
        } else if is_focused
            && self.minimum_prefix_length == 0
            && !state.read(cx).is_open
            && state.read(cx).highlighted.is_none()
        {
            state.update(cx, |s, _| {
                s.is_open = true;
                s.highlighted = Some(0);
            });
        }

        let filtered = filter_suggestions(
            &self.items,
            &query,
            self.filter_mode,
            self.case_sensitive,
            self.minimum_prefix_length,
        );

        let (is_open, highlighted, scroll_handle) = {
            let s = state.read(cx);
            (
                !self.disabled && is_focused && s.is_open && !filtered.is_empty(),
                s.highlighted.filter(|&i| i < filtered.len()),
                s.scroll_handle.clone(),
            )
        };

        let (anchor_bounds, bounds_tracker) =
            use_anchor_bounds(self.id.with_suffix("bounds"), window, cx);

        let commit_choice = {
            let state = state.clone();
            let input_entity = input_entity.clone();
            let on_change = self.on_change.clone();
            let on_select = self.on_select.clone();
            move |chosen: SharedString, window: &mut Window, cx: &mut App| {
                input_entity.update(cx, |s, cx| s.set_value(chosen.clone(), window, cx));
                state.update(cx, |s, cx| {
                    s.last_query = chosen.clone();
                    s.is_open = false;
                    s.highlighted = None;
                    cx.notify();
                });
                if let Some(ref cb) = on_select {
                    cb(chosen.clone(), window, cx);
                }
                if let Some(ref cb) = on_change {
                    cb(chosen, window, cx);
                }
            }
        };

        let mut text_box = PleasantTextBox::new(self.id.with_suffix("textbox"), &input_entity)
            .disabled(self.disabled);
        if let Some(err) = self.error {
            text_box = text_box.error(err);
        }

        let key_state = state.clone();
        let key_filtered = filtered.clone();
        let key_commit = commit_choice.clone();

        let mut field_wrap = div()
            .relative()
            .w_full()
            .when(!self.disabled, |this| {
                this.on_key_down(move |ev, window, cx| match ev.keystroke.key.as_str() {
                    "down" if !key_filtered.is_empty() => {
                        cx.stop_propagation();
                        key_state.update(cx, |s, cx| {
                            s.is_open = true;
                            let next = match s.highlighted {
                                Some(idx) => (idx + 1) % key_filtered.len(),
                                None => 0,
                            };
                            s.highlighted = Some(next);
                            s.scroll_handle.scroll_to_item(next, VirtualScrollAlign::Nearest);
                            cx.notify();
                        });
                    }
                    "up" if !key_filtered.is_empty() => {
                        cx.stop_propagation();
                        key_state.update(cx, |s, cx| {
                            s.is_open = true;
                            let next = match s.highlighted {
                                Some(0) | None => key_filtered.len() - 1,
                                Some(idx) => idx - 1,
                            };
                            s.highlighted = Some(next);
                            s.scroll_handle.scroll_to_item(next, VirtualScrollAlign::Nearest);
                            cx.notify();
                        });
                    }
                    "enter" => {
                        if key_state.read(cx).is_open
                            && let Some(idx) = key_state.read(cx).highlighted
                            && let Some(chosen) = key_filtered.get(idx).cloned()
                        {
                            cx.stop_propagation();
                            key_commit(chosen, window, cx);
                        }
                    }
                    "escape" => {
                        key_state.update(cx, |s, cx| {
                            if s.is_open {
                                s.is_open = false;
                                cx.notify();
                            }
                        });
                    }
                    _ => {}
                })
            })
            .child(bounds_tracker)
            .child(text_box);

        let scale = window_rem_scale(window);
        let scaled_item_h = ITEM_HEIGHT * scale;
        let scaled_pad = 10.0 * scale;
        let dismiss_state = state.clone();
        let list_id = self.id.with_suffix("list");
        let item_count = filtered.len();
        let preferred_h = px(item_count as f32 * scaled_item_h + scaled_pad);

        let popup = PleasantPopup::new(self.id.with_suffix("popup"))
            .open(is_open)
            .anchor_bounds(anchor_bounds)
            .placement(PopupPlacement::Bottom)
            .match_anchor_width(true)
            .max_height(self.max_drop_down_height)
            .preferred_height(preferred_h)
            .corner_radius(CONTROL_CORNER_RADIUS)
            .shadow(ShadowPreset::SMALL)
            .on_dismiss(move |_window, cx| {
                dismiss_state.update(cx, |s, cx| {
                    if s.is_open {
                        s.is_open = false;
                        cx.notify();
                    }
                });
            })
            .content_with_height(move |available_height, window, _cx| {
                let scale = window_rem_scale(window);
                let scaled_item_h = ITEM_HEIGHT * scale;
                let total_h = px(item_count as f32 * scaled_item_h);
                let list_h = total_h.min((available_height - px(10.0 * scale)).max(px(scaled_item_h)));
                let click_items = filtered.clone();
                let click_commit = commit_choice.clone();

                div().p(spx(5.0)).w_full().child(
                    PleasantListBox::new(list_id)
                        .preset(ListItemPreset::ComboBox)
                        .item_height(px(scaled_item_h))
                        .w_full()
                        .h(list_h)
                        .track_scroll(scroll_handle)
                        .selected_index(highlighted)
                        .items(filtered)
                        .on_item_click(move |index, window, cx| {
                            if let Some(chosen) = click_items.get(index).cloned() {
                                click_commit(chosen, window, cx);
                            }
                        }),
                )
            });

        field_wrap.style().refine(&self.style);
        div().child(field_wrap).child(popup)
    }
}

pub(crate) fn filter_suggestions(
    items: &[SharedString],
    query: &str,
    mode: AutoCompleteFilterMode,
    case_sensitive: bool,
    minimum_prefix_length: usize,
) -> Vec<SharedString> {
    if query.chars().count() < minimum_prefix_length {
        return Vec::new();
    }

    let query_cmp = if case_sensitive {
        None
    } else {
        Some(query.to_lowercase())
    };

    items
        .iter()
        .filter(|item| {
            let candidate = item.as_ref();
            match &query_cmp {
                Some(q_lower) => {
                    let c_lower = candidate.to_lowercase();
                    match mode {
                        AutoCompleteFilterMode::Contains => c_lower.contains(q_lower.as_str()),
                        AutoCompleteFilterMode::StartsWith => c_lower.starts_with(q_lower.as_str()),
                        AutoCompleteFilterMode::Equals => &c_lower == q_lower,
                    }
                }
                None => match mode {
                    AutoCompleteFilterMode::Contains => candidate.contains(query),
                    AutoCompleteFilterMode::StartsWith => candidate.starts_with(query),
                    AutoCompleteFilterMode::Equals => candidate == query,
                },
            }
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use gpui::SharedString;
    use super::{filter_suggestions, AutoCompleteFilterMode};

    #[test]
    fn filter_suggestions_supports_modes_case_and_prefix_len() {
        let items: Vec<SharedString> = ["Alabama", "Alaska", "California", "Colorado"]
            .into_iter()
            .map(SharedString::from)
            .collect();

        assert!(filter_suggestions(&items, "", AutoCompleteFilterMode::Contains, false, 1).is_empty());

        let starts = filter_suggestions(&items, "al", AutoCompleteFilterMode::StartsWith, false, 1);
        assert_eq!(starts.len(), 2);

        let contains_cs = filter_suggestions(&items, "Ala", AutoCompleteFilterMode::Contains, true, 1);
        assert_eq!(contains_cs.len(), 2);

        let contains_cs_miss = filter_suggestions(&items, "ala", AutoCompleteFilterMode::Contains, true, 1);
        assert!(contains_cs_miss.is_empty());

        let exact = filter_suggestions(&items, "alaska", AutoCompleteFilterMode::Equals, false, 1);
        assert_eq!(exact, vec![SharedString::from("Alaska")]);
    }
}
