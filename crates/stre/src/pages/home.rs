use gpui_kit::*;
use rust_i18n::t;
use pleasant_gpui::controls::button::{PleasantButton};
use pleasant_gpui::theme::AppTheme;
use crate::vectors::{APP_LOGO_ICON, APP_TITLE_ICON, SETTINGS_ICON, INFORMATION_ICON};

pub enum HomeEvent {
    OpenSettings,
    OpenAbout,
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
        let theme = cx.global::<AppTheme>();

        div()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .gap_4()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(
                        APP_LOGO_ICON.into_img()
                            .size(px(50.0))
                    )
                    .child(
                        APP_TITLE_ICON.into_colored_img(theme.colors.text_color_1())
                            .h_auto()
                            .w(px(200.0))
                    )
            )
            .child(
                div()
                    .absolute()
                    .bottom_1()
                    .right_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        PleasantButton::new("btn-go-settings")
                            .icon(SETTINGS_ICON)
                            .label(t!("settings.title"))
                            .on_click(cx.listener(|_this, _event, _window, cx| {
                                cx.emit(HomeEvent::OpenSettings);
                            })),
                    )
                    .child(
                        PleasantButton::new("btn-go-about")
                            .icon(INFORMATION_ICON)
                            .label(t!("about.title"))
                            .on_click(cx.listener(|_this, _event, _window, cx| {
                                cx.emit(HomeEvent::OpenAbout);
                            })),
                    )
            )
    }
}