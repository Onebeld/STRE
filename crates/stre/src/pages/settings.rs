use gpui_kit::*;
use gpui_kit::component::button::{Button, ButtonVariants};

pub enum SettingsEvent {
    GoBack
}

pub struct SettingsPage {}

impl EventEmitter<SettingsEvent> for SettingsPage { }

impl SettingsPage {
    pub fn new() -> SettingsPage {
        Self { }
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(format!("Настройки"))
            .child(
                Button::new("go_back")
                    .primary()
                    .label("Go Back")
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(SettingsEvent::GoBack);
                    })),
            )
    }
}