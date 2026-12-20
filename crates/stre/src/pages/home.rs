use crate::vectors::AppIcons;
use gpui::*;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::utils::rem_scale::spx;
use rust_i18n::t;
use crate::modals::export_dialog::show_export_dialog;

pub enum HomeEvent {
    OpenSettings,
    OpenAbout,
}

pub struct HomePage;

impl EventEmitter<HomeEvent> for HomePage {}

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
                    .mb_5()
                    .child(
                        AppIcons::APP_LOGO_ICON.view().size(spx(50.0))
                    )
                    .child(
                        AppIcons::APP_TITLE_ICON.view()
                            .h_auto()
                            .w(spx(200.0))
                    )
            )
            .child(
                PleasantButton::new("btn-extract")
                    .accent()
                    .medium()
                    .label(t!("home.extract-tunings"))
                    .w_72()
                    .on_click(cx.listener(|_this, _event, window, cx| {
                        let result = show_export_dialog(window, cx);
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