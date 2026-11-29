use std::borrow::Cow;
use gpui_kit::*;
use sys_locale::get_locale;
use crate::config::AppConfig;

pub fn switch_app_locale(new_locale: &str, cx: &mut App) {
    rust_i18n::set_locale(new_locale);

    cx.update_global::<AppConfig, _>(|cfg, _| {
        cfg.locale = new_locale.to_string();
    });

    cx.refresh_windows();
}

pub fn detect_system_locale() -> String {
    let supported = rust_i18n::available_locales!();

    let Some(raw_locale) = get_locale() else {
        return "en".to_string();
    };

    let lang_code = raw_locale
        .split(['-', '_', '.'])
        .next()
        .unwrap_or("en")
        .to_lowercase();

    if supported.contains(&Cow::from(lang_code.as_str())) {
        lang_code
    } else {
        "en".to_string()
    }
}