use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use fern::colors::{Color, ColoredLevelConfig};
use pleasant_gpui::helpers::string::StrOrEmpty;

pub fn get_log_folder() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|parent| parent.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    exe_dir.join("logs")
}

pub fn init_logging(log_dir: &Path) -> gpui::Result<(), fern::InitError> {
    fs::create_dir_all(&log_dir)?;

    let app_name = env!("CARGO_PKG_NAME");
    let file_prefix = log_dir.join(format!("{}_", app_name));

    let file_config = fern::Dispatch::new()
        .format(|out, message, record| {
            out.finish(format_args!(
                "[{}] [{}] [{}] {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.level(),
                record.target().or_empty("unknown"),
                message
            ))
        })
        .chain(fern::DateBased::new(file_prefix, "%Y-%m-%d.log"));

    let mut base_config = fern::Dispatch::new()
        .level(log::LevelFilter::Info)
        .chain(file_config);

    #[cfg(debug_assertions)]
    {
        let colors = ColoredLevelConfig::new()
            .error(Color::Red)
            .warn(Color::Yellow)
            .info(Color::Green)
            .debug(Color::Cyan)
            .trace(Color::BrightBlack);

        let stdout_config = fern::Dispatch::new()
            .format(move |out, message, record| {
                out.finish(format_args!(
                    "[{}] [{}] [{}] {}",
                    chrono::Local::now().format("%H:%M:%S"),
                    colors.color(record.level()),
                    record.target().or_empty("unknown"),
                    message
                ))
            })
            .chain(std::io::stdout());

        base_config = base_config.chain(stdout_config);
    }

    base_config.apply()?;
    Ok(())
}

pub fn cleanup_old_logs(log_dir: &Path, max_age_days: u64) {
    let max_age = Duration::from_secs(max_age_days * 24 * 60 * 60);
    let now = SystemTime::now();
    let app_prefix = format!("{}_", env!("CARGO_BIN_NAME"));

    let Ok(entries) = fs::read_dir(log_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        let is_our_log = path.extension().and_then(|ext| ext.to_str()) == Some("log")
            && path
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.starts_with(&app_prefix))
            .unwrap_or(false);

        if !is_our_log {
            continue;
        }

        if let Ok(metadata) = entry.metadata() {
            if let Ok(modified) = metadata.modified() {
                if let Ok(age) = now.duration_since(modified) {
                    if age > max_age {
                        if let Err(e) = fs::remove_file(&path) {
                            log::warn!("Couldn't delete old log {:?}: {}", path, e);
                        }
                    }
                }
            }
        }
    }
}

