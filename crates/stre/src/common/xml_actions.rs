use std::path::PathBuf;
use engine::database::{ResourceDatabase, XmlNameEntry};
use engine::dbpf::resource::{JAZZ_RESOURCE_TYPE, MODULE_TUNING_TYPE};
use engine::dbpf::xml_writer::{AttributeNormalization, get_tuning_type_id};
use engine::scanning::extract_resource_xml;
use gpui::*;
use pleasant_gpui::controls::overlay::message_box::{MessageBox, MessageBoxButton};
use rust_i18n::t;
use crate::common::define_path::get_database_path;
use crate::modals::naming_dialog::show_naming_dialog;
use crate::settings::AppSettings;

fn resolve_resource_type_hint(entry: &XmlNameEntry) -> u32 {
    if entry.class_name == "JAZZ" || entry.instance_type == "ASM" {
        JAZZ_RESOURCE_TYPE
    } else if entry.instance_type.is_empty() {
        MODULE_TUNING_TYPE
    } else {
        get_tuning_type_id(&entry.instance_type)
    }
}

fn sanitize_filename_part(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect()
}

/// Exports the selected tuning/animation resource to an XML file in a user-selected folder.
pub fn export_tuning_xml(entry: XmlNameEntry, window: &mut Window, cx: &mut App) {
    let remembered = cx
        .try_global::<AppSettings>()
        .and_then(|s| s.naming_convention);

    let window_handle = window.window_handle();
    let type_hint = resolve_resource_type_hint(&entry);

    let naming_future = if remembered.is_none() {
        Some(show_naming_dialog(
            type_hint,
            entry.instance,
            entry.name.clone(),
            window,
            cx,
        ))
    } else {
        None
    };

    cx.spawn(async move |cx| {
        let convention = if let Some(remembered_conv) = remembered {
            remembered_conv
        } else {
            let Some(choice_future) = naming_future else {
                return;
            };
            let Some(choice) = choice_future.await else {
                return;
            };
            if choice.remember {
                let _ = cx.update(|cx| {
                    if cx.has_global::<AppSettings>() {
                        let updated = cx.update_global::<AppSettings, _>(|settings, _| {
                            settings.naming_convention = Some(choice.convention);
                            settings.clone()
                        });
                        updated.save();
                    }
                });
            }
            choice.convention
        };

        let folder_receiver = cx.update(|cx| {
            cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(SharedString::from(t!("system.select-folder"))),
            })
        });

        let Ok(Ok(Some(paths))) = folder_receiver.await else {
            return;
        };
        let Some(dest_dir) = paths.into_iter().next() else {
            return;
        };

        let instance = entry.instance;
        let export_result: Result<PathBuf, String> = cx
            .background_executor()
            .spawn(async move {
                let db_path = get_database_path()
                    .ok_or_else(|| "Could not resolve the Documents/STRE directory".to_string())?;
                let db = ResourceDatabase::open(&db_path).map_err(|e| e.to_string())?;
                let extracted =
                    extract_resource_xml(&db, instance, AttributeNormalization::None)
                        .map_err(|e| e.to_string())?
                        .ok_or_else(|| t!("tuning-search.export-result.not-found").to_string())?;

                let safe_name = sanitize_filename_part(&extracted.name);
                let filename = convention.format_filename(
                    extracted.resource_type,
                    extracted.instance,
                    &safe_name,
                );
                let dest_path = dest_dir.join(filename);
                std::fs::write(&dest_path, &extracted.xml_bytes).map_err(|e| e.to_string())?;
                Ok(dest_path)
            })
            .await;

        let _ = window_handle.update(cx, |_, window, cx| match export_result {
            Ok(saved_path) => {
                let path_display = saved_path.to_string_lossy().to_string();
                MessageBox::new(
                    t!("tuning-search.export-result.success-title"),
                    t!(
                        "tuning-search.export-result.success-message",
                        path = path_display
                    ),
                )
                .button(MessageBoxButton::ok().text(t!("system.ok")))
                .open(window, cx, |_, _, _| {});
            }
            Err(err) => {
                MessageBox::new(t!("tuning-search.export-result.error-title"), err)
                    .danger()
                    .button(MessageBoxButton::ok().text(t!("system.ok")))
                    .open(window, cx, |_, _, _| {});
            }
        });
    })
    .detach();
}

/// Opens the XML viewer window for the selected resource (placeholder until the XML window is implemented).
pub fn open_tuning_xml(_entry: XmlNameEntry, _window: &mut Window, _cx: &mut App) {
    // Intentionally left as a stub: a separate XML viewer window will be implemented later.
}
