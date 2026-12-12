use std::borrow::Cow;
use std::sync::OnceLock;
use gpui_kit::*;
use rust_i18n::t;
use sys_locale::get_locale;
use pleasant_gpui::storage::{ConfigStorage, JsonFileStorage};
use crate::get_settings_dir;
use crate::settings::AppSettings;

#[derive(Debug, Clone)]
pub struct LanguageOption {
    pub code: String,
    pub name: SharedString,
}

pub fn available_languages() -> &'static [LanguageOption] {
    static LANGUAGES: OnceLock<Vec<LanguageOption>> = OnceLock::new();
    LANGUAGES.get_or_init(|| {
        let mut languages: Vec<LanguageOption> = rust_i18n::available_locales!()
            .into_iter()
            .map(|code| {
                let code_str = code.as_ref();
                let translated = t!("language-name", locale = code_str);
                let name = if translated == "language-name" {
                    code_str.to_string()
                } else {
                    translated.into_owned()
                };
                LanguageOption {
                    code: code_str.to_string(),
                    name: name.into(),
                }
            })
            .collect();

        languages.sort_by(|a, b| a.name.cmp(&b.name));
        languages
    })
}

pub fn switch_app_locale(new_locale: &str, cx: &mut App) {
    if cx.global::<AppSettings>().locale == new_locale {
        return;
    }

    rust_i18n::set_locale(new_locale);

    let updated = cx.update_global::<AppSettings, _>(|cfg, _| {
        cfg.locale = new_locale.to_string();
        cfg.clone()
    });

    if let Ok(settings_dir) = get_settings_dir() {
        let storage = JsonFileStorage::new(settings_dir.join("app.json"));
        let _ = storage.save(&updated);
    }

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