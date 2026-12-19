use std::path::PathBuf;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

pub fn locate_sims4() -> Option<PathBuf> {
    let candidates = [
        define_sims4_path(),
        Some(PathBuf::from(r"C:\Program Files\EA Games\The Sims 4")),
        Some(PathBuf::from(r"C:\Program Files\Electronic Arts\The Sims 4")),
        Some(PathBuf::from(r"C:\Program Files (x86)\Origin Games\The Sims 4")),
    ];

    candidates
        .into_iter()
        .flatten()
        .find(|dir| dir.join(r"Game\Bin\TS4_x64.exe").is_file())
}

fn define_sims4_path() -> Option<PathBuf> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let paths = [
        r"SOFTWARE\Maxis\The Sims 4",
        r"SOFTWARE\WOW6432Node\Maxis\The Sims 4",
    ];

    for reg_path in paths {
        if let Ok(key) = hklm.open_subkey(reg_path) {
            for value_name in ["Install Dir", "InstallDir"] {
                if let Ok(dir) = key.get_value::<String, _>(value_name) {
                    let path = PathBuf::from(dir.trim());
                    if path.exists() {
                        return Some(path);
                    }
                }
            }
        }
    }

    None
}