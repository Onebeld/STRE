//! Helpers for constructing lists of [`ItemRenderer`] callbacks.
//!
//! # Example
//!
//! ```rust,no_run
//! use pleasant_gpui::utils::items::text_renderers;
//!
//! let renderers = text_renderers(["Alpha", "Beta", "Gamma"]);
//! assert_eq!(renderers.len(), 3);
//! ```

use std::rc::Rc;
use gpui::*;
use crate::controls::list_box::ItemRenderer;

/// Converts string-like items into truncated text [`ItemRenderer`] closures.
pub fn text_renderers(
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> Vec<ItemRenderer> {
    items
        .into_iter()
        .map(|text| {
            let label: SharedString = text.into();
            Rc::new(move |_: &mut gpui::Window, _: &mut gpui::App| div().truncate().child(label.clone()).into_any_element())
                as ItemRenderer
        })
        .collect()
}

/// Wraps a custom element render closure into an [`ItemRenderer`].
pub fn item_renderer<E: IntoElement>(
    render: impl Fn(&mut Window, &mut App) -> E + 'static,
) -> ItemRenderer {
    Rc::new(move |window, cx| render(window, cx).into_any_element())
}

/// Maps typed items `T` into [`ItemRenderer`] closures via `render`.
pub fn mapped_renderers<T: 'static, E: IntoElement>(
    items: impl IntoIterator<Item = T>,
    render: impl Fn(&T, &mut Window, &mut App) -> E + 'static,
) -> Vec<ItemRenderer> {
    let render = Rc::new(render);
    items
        .into_iter()
        .map(|item| {
            let render = render.clone();
            Rc::new(move |window: &mut gpui::Window, cx: &mut gpui::App| render(&item, window, cx).into_any_element()) as ItemRenderer
        })
        .collect()
}