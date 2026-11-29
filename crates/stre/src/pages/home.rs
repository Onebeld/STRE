use gpui_kit::*;
use rust_i18n::t;

pub enum HomeEvent {
    OpenDetails { title: SharedString },
}

pub struct HomePage;

impl EventEmitter<HomeEvent> for HomePage { }

impl HomePage {
    pub fn new() -> HomePage {
        Self
    }
}

impl Render for HomePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .gap_4()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .child("Главная страница"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0x666666))
                    .child(t!("settings.language")),
            )
            .child(
                div()
                    .id("btn-go-details")
                    .px_4()
                    .py_2()
                    .bg(rgb(0x2563eb))
                    .text_color(rgb(0xffffff))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x1d4ed8)))
                    .child("Перейти к деталям →")
                    .on_click(cx.listener(|_this, _event, _window, cx| {
                        // Сообщаем роутеру о желании перейти на другой экран
                        cx.emit(HomeEvent::OpenDetails {
                            title: "Карточка проекта #42".into(),
                        });
                    })),
            )
    }
}