use gpui::{AnyElement, App, Window};

pub trait IntoView {
    fn build_ui(&self, window: &mut Window, cx: &App) -> AnyElement;
}