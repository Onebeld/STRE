use std::path::PathBuf;
use gpui::App;
use crate::settings::PleasantSettingsManager;
use crate::storage::JsonFileStorage;
use crate::system_accent::SystemAccent;

pub mod theme;
pub mod system_accent;
pub mod controls;
pub mod effects;
pub mod storage;
pub mod settings;
pub mod icons;
pub mod utils;
pub mod constants;
mod native;
pub mod images;

rust_i18n::i18n!();

pub fn apply(cx: &mut App, settings_path: PathBuf) -> bool {
    let storage = JsonFileStorage::new(settings_path);
    PleasantSettingsManager::init(storage, cx);

    SystemAccent::sync(cx)
}