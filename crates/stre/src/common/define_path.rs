use std::path::{Path, PathBuf};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

const GAME_EXE_CANDIDATES: &[&str] = &[
    r"Game\Bin\TS4_x64.exe",
    r"Game\Bin\TS4_DX9_x64.exe",
    r"Game\Bin_LE\TS4.exe",
];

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
        .find(|dir| GAME_EXE_CANDIDATES.iter().any(|rel| dir.join(rel).is_file()))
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

/// Returns the user's Documents folder (`My Documents`).
pub fn get_documents_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

        let path_ptr = unsafe { SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None) };
        if let Ok(pwstr) = path_ptr {
            let result = unsafe { pwstr.to_string() }.ok().map(PathBuf::from);
            unsafe { CoTaskMemFree(Some(pwstr.as_ptr().cast())) };
            if result.is_some() {
                return result;
            }
        }
    }

    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join("Documents"))
}

/// Returns `<My Documents>/STRE/database.duckdb`.
pub fn get_database_path() -> Option<PathBuf> {
    get_documents_dir().map(|docs| docs.join("STRE").join("database.duckdb"))
}

/// Reads the installed game version from `<game_dir>/Game/Bin/TS4_x64.exe` (or fallback executables).
pub fn get_game_version(game_dir: &Path) -> Option<String> {
    #[cfg(windows)]
    {
        for rel in GAME_EXE_CANDIDATES {
            let exe_path = game_dir.join(rel);
            if exe_path.is_file()
                && let Some(ver) = read_pe_file_version(&exe_path)
            {
                return Some(ver);
            }
        }
    }

    None
}

#[cfg(windows)]
fn read_pe_file_version(path: &Path) -> Option<String> {
    use std::ffi::c_void;
    use windows::core::{HSTRING, PCWSTR, w};
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };

    let wide_path = HSTRING::from(path.as_os_str());
    let mut handle = 0u32;
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(wide_path.as_ptr()), Some(&mut handle)) };
    if size == 0 {
        return None;
    }

    let mut buffer = vec![0u8; size as usize];
    let ok = unsafe {
        GetFileVersionInfoW(
            PCWSTR(wide_path.as_ptr()),
            Some(handle),
            size,
            buffer.as_mut_ptr().cast::<c_void>(),
        )
    };
    if ok.is_err() {
        return None;
    }

    let mut info_ptr: *mut c_void = std::ptr::null_mut();
    let mut info_len = 0u32;
    let found = unsafe {
        VerQueryValueW(
            buffer.as_ptr().cast::<c_void>(),
            w!("\\"),
            &mut info_ptr,
            &mut info_len,
        )
    };

    if !found.as_bool()
        || info_ptr.is_null()
        || (info_len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
    {
        return None;
    }

    let info = unsafe { std::ptr::read_unaligned(info_ptr.cast::<VS_FIXEDFILEINFO>()) };
    let major = (info.dwFileVersionMS >> 16) & 0xFFFF;
    let minor = info.dwFileVersionMS & 0xFFFF;
    let build = (info.dwFileVersionLS >> 16) & 0xFFFF;
    let revision = info.dwFileVersionLS & 0xFFFF;

    Some(format!("{major}.{minor}.{build}.{revision}"))
}
