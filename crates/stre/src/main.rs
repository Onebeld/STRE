#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
extern crate core;

mod pages;
mod components;
mod routing;
mod settings;
mod localization;
pub mod vectors;
pub mod app_view;
pub mod check;
pub mod logging;
pub mod helpers;
pub mod models;
pub mod modals;
pub mod common;
pub mod windows;

use std::{env, io};
use std::io::{Error, ErrorKind};
use std::path::PathBuf;
use gpui::*;
use gpui_base::{init, Root};
use gpui_platform::application;
use pleasant_gpui::controls::chrome::{open_pleasant_window, PleasantWindowOptions};
use pleasant_gpui::controls::chrome::title_bar::TitleBarType;
use pleasant_gpui::storage::{ConfigStorage, JsonFileStorage};
use pleasant_gpui::utils::rem_scale::spx;
use crate::app_view::AppView;
use crate::common::database::check_database_status;
use crate::logging::{cleanup_old_logs, get_log_folder, init_logging};
use crate::settings::AppSettings;
use crate::vectors::{AppIcons};

rust_i18n::i18n!("../../locales", fallback = "en");

fn get_settings_dir() -> io::Result<PathBuf> {
    let exe_path = env::current_exe()?;
    exe_path
        .parent()
        .map(|parent| parent.join("settings"))
        .ok_or_else(|| Error::new(ErrorKind::NotFound, "Could not determine the parent directory"))
}

fn main() {
    rust_i18n::extend!(pleasant_gpui);

    let log_dir = get_log_folder();

    if let Err(e) = init_logging(&log_dir) {
        eprintln!("Log initialization error: {e}");
    }

    cleanup_old_logs(&log_dir, 15);

    let settings_dir = get_settings_dir().ok();
    let app_config: AppSettings = settings_dir
        .as_ref()
        .map(|dir| JsonFileStorage::new(dir.join("app.json")).load().unwrap_or_default())
        .unwrap_or_default();
    rust_i18n::set_locale(&app_config.locale);

    #[cfg(windows)]
    if !check::dx_check::is_dx11_supported() {
        log::error!("Critical error: The graphics card does not support hardware DirectX 11 (Feature Level 11_0)");
        check::dx_check::show_dx11_error_dialog();
        std::process::exit(1);
    }

    application().run(move |cx| {
        init(cx);

        if let Some(ref settings_dir) = settings_dir {
            pleasant_gpui::apply(cx, settings_dir.join("pleasant_gpui.json"));
        }
        cx.set_global(app_config);

        cx.set_global(check_database_status());

        let options = PleasantWindowOptions::centered(size(px(900.0), px(620.0)), cx)
            .title("STRE")
            .title_element(|_window, _cx| {
                AppIcons::APP_TITLE.view()
                    .h(spx(10.0))
                    .into_any_element()
            })
            .icon(|_, _| AppIcons::APP_LOGO)
            .title_bar_type(TitleBarType::Classic);

        open_pleasant_window(options, cx, |window, cx| {
            let app = cx.new(|cx| AppView::new(window, cx));
            cx.new(|cx| Root::new(app, window, cx))
        }).detach_and_log_err(cx);
    });
}