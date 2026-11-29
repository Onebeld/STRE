mod pages;
mod router;
mod config;
mod localization;

use gpui_kit::*;
use gpui_kit::base::Root;
use pleasant_gpui::theme::AppTheme;
use crate::config::AppConfig;
use crate::router::RouterApp;

rust_i18n::i18n!("../../locales", fallback = "en");

fn main() {
    application().run(|cx| {
        let bounds = Bounds::centered(None, size(px(500.), px(500.)), cx);

        init(cx);

        let config = AppConfig::default();
        rust_i18n::set_locale(&config.locale);

        let active_theme = config.resolve_active_theme();
        cx.set_global(config);
        AppTheme::apply(active_theme, cx);

        open_window(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_background: WindowBackgroundAppearance::Transparent,
            titlebar: Some(TitlebarOptions {
                title: Some(SharedString::new("STRE")),
                ..Default::default()
            }),
            ..WindowOptions::default()
        }, cx, |window, cx| {
            let router = cx.new(RouterApp::new);
            cx.new(|cx| Root::new(router, window, cx))
        })
        .expect("failed to open window");
    });
}