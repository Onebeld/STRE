use gpui::*;
use rust_i18n::t;
use pleasant_gpui::controls::button::{PleasantButton};
use pleasant_gpui::controls::overlay::message_box::MessageBox;
use pleasant_gpui::controls::overlay::snackbar::PleasantSnackbar;
use pleasant_gpui::controls::progress_bar::PleasantProgressBar;
use pleasant_gpui::controls::progress_ring::PleasantProgressRing;
use pleasant_gpui::controls::selectable_text::PleasantSelectableText;
use pleasant_gpui::images::PleasantImage;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use crate::vectors::{AppIcons};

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
                        AppIcons::APP_LOGO_ICON.view().size(px(50.0))
                    )
                    .child(
                        AppIcons::APP_TITLE_ICON.view()
                            .h_auto()
                            .w(spx(200.0))
                    )
            )
            .child(
                PleasantButton::new("btn-message")
                    .icon(AppIcons::SETTINGS_ICON)
                    .label("Тест")
                    .on_click(cx.listener(|_this, _event, window, cx| {
                        PleasantSnackbar::new("Настройки успешно сохранены")
                            .success()
                            .show(window, cx);
                    }))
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
                            .icon(AppIcons::SETTINGS_ICON)
                            .label(t!("settings.title"))
                            .on_click(cx.listener(|_this, _event, _window, cx| {
                                cx.emit(HomeEvent::OpenSettings);
                            })),
                    )
                    .child(
                        PleasantButton::new("btn-go-about")
                            .icon(AppIcons::INFORMATION_ICON)
                            .label(t!("about.title"))
                            .on_click(cx.listener(|_this, _event, _window, cx| {
                                cx.emit(HomeEvent::OpenAbout);
                            })),
                    )
            )
    }
}