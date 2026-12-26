use gpui::{App, Pixels, Point, SharedString, Window};

pub struct NativeMenuItem {
    pub id: usize,
    pub label: SharedString,
    pub shortcut: Option<SharedString>,
    pub enabled: bool,
}

impl NativeMenuItem {
    pub fn new(id: usize, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            label: label.into(),
            shortcut: None,
            enabled: true,
        }
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn show_windows_system_menu(window: &Window, pos: Point<Pixels>, cx: &App) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnableMenuItem, GetSystemMenu, IsWindow, PostMessageW, TrackPopupMenu, MF_BYCOMMAND,
        MF_ENABLED, MF_GRAYED, SC_MAXIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, WM_SYSCOMMAND,
    };

    let Some(hwnd_raw) = super::windows::window_hwnd_raw(window) else {
        return;
    };
    let mut pt = super::windows::client_point(window, pos);
    let maximized = window.is_maximized();

    cx.foreground_executor()
        .spawn(async move {
            let hwnd = HWND(hwnd_raw as *mut _);
            let state =
                |enabled: bool| MF_BYCOMMAND | if enabled { MF_ENABLED } else { MF_GRAYED };

            unsafe {
                if !IsWindow(Some(hwnd)).as_bool() {
                    return;
                }
                let _ = ClientToScreen(hwnd, &mut pt);
                let hmenu = GetSystemMenu(hwnd, false);
                if hmenu.is_invalid() {
                    return;
                }

                let _ = EnableMenuItem(hmenu, SC_RESTORE, state(maximized));
                let _ = EnableMenuItem(hmenu, SC_MAXIMIZE, state(!maximized));
                let _ = EnableMenuItem(hmenu, SC_SIZE, state(!maximized));
                let _ = EnableMenuItem(hmenu, SC_MOVE, state(!maximized));

                let cmd = TrackPopupMenu(
                    hmenu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    pt.x,
                    pt.y,
                    Some(0),
                    hwnd,
                    None,
                );
                if cmd.0 != 0 {
                    let _ = PostMessageW(
                        Some(hwnd),
                        WM_SYSCOMMAND,
                        WPARAM(cmd.0 as usize),
                        LPARAM(0),
                    );
                }
            }
        })
        .detach();
}

#[cfg(target_os = "windows")]
pub fn show_native_menu_async(
    window: &Window,
    pos: Point<Pixels>,
    is_dark: bool,
    items: Vec<NativeMenuItem>,
    on_select: impl FnOnce(usize, &mut App) + 'static,
    cx: &mut App,
) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, IsWindow, LoadCursorW, SetCursor, TrackPopupMenu,
        IDC_ARROW, MF_ENABLED, MF_GRAYED, MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    };

    let Some(hwnd_raw) = super::windows::window_hwnd_raw(window) else {
        return;
    };
    let mut pt = super::windows::client_point(window, pos);

    cx.spawn(async move |cx| {
        let selected_id = unsafe {
            let hwnd = HWND(hwnd_raw as *mut _);
            if !IsWindow(Some(hwnd)).as_bool() {
                return;
            }
            apply_windows_menu_theme(is_dark);
            if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
                SetCursor(Some(arrow));
            }

            let _ = ClientToScreen(hwnd, &mut pt);
            let Ok(hmenu) = CreatePopupMenu() else {
                return;
            };

            for (idx, item) in items.iter().enumerate() {
                let text = match &item.shortcut {
                    Some(sc) => format!("{}\t{}\0", item.label, sc),
                    None => format!("{}\0", item.label),
                };
                let wide: Vec<u16> = text.encode_utf16().collect();
                let flags = MF_STRING | if item.enabled { MF_ENABLED } else { MF_GRAYED };
                let _ = AppendMenuW(hmenu, flags, idx + 1, PCWSTR(wide.as_ptr()));
            }

            let cmd = TrackPopupMenu(
                hmenu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = DestroyMenu(hmenu);
            if cmd.0 > 0 {
                items.get((cmd.0 as usize).saturating_sub(1)).map(|item| item.id)
            } else {
                None
            }
        };

        if let Some(selected_id) = selected_id {
            cx.update(|cx| on_select(selected_id, cx));
        }
    })
        .detach();
}

#[cfg(not(target_os = "windows"))]
pub fn show_native_menu_async(
    _window: &Window,
    _pos: Point<Pixels>,
    _is_dark: bool,
    _items: Vec<NativeMenuItem>,
    _on_select: impl FnOnce(usize, &mut App) + 'static,
    _cx: &mut App,
) {
}

#[cfg(target_os = "windows")]
pub fn apply_windows_menu_theme(is_dark: bool) {
    use std::sync::OnceLock;
    use windows::core::{w, PCSTR};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};

    type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemesFn = unsafe extern "system" fn();

    struct UxThemeFns {
        set_preferred_app_mode: Option<SetPreferredAppModeFn>,
        flush_menu_themes: Option<FlushMenuThemesFn>,
    }

    static UXTHEME_FNS: OnceLock<UxThemeFns> = OnceLock::new();

    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;

    let fns = UXTHEME_FNS.get_or_init(|| unsafe {
        let supported = windows_build_number() >= 18362;
        if !supported {
            return UxThemeFns {
                set_preferred_app_mode: None,
                flush_menu_themes: None,
            };
        }
        let Ok(uxtheme) =
            GetModuleHandleW(w!("uxtheme.dll")).or_else(|_| LoadLibraryW(w!("uxtheme.dll")))
        else {
            return UxThemeFns {
                set_preferred_app_mode: None,
                flush_menu_themes: None,
            };
        };
        let set_preferred_app_mode = GetProcAddress(uxtheme, PCSTR(135 as *const u8))
            .map(|f| std::mem::transmute::<_, SetPreferredAppModeFn>(f));
        let flush_menu_themes = GetProcAddress(uxtheme, PCSTR(136 as *const u8))
            .map(|f| std::mem::transmute::<_, FlushMenuThemesFn>(f));
        UxThemeFns {
            set_preferred_app_mode,
            flush_menu_themes,
        }
    });

    unsafe {
        if let Some(set_mode) = fns.set_preferred_app_mode {
            set_mode(if is_dark { FORCE_DARK } else { FORCE_LIGHT });
        }
        if let Some(flush) = fns.flush_menu_themes {
            flush();
        }
    }
}

#[cfg(target_os = "windows")]
fn windows_build_number() -> u32 {
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }

    unsafe {
        let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) else {
            return 0;
        };
        let Some(proc) = GetProcAddress(ntdll, s!("RtlGetVersion")) else {
            return 0;
        };
        let rtl_get_version: unsafe extern "system" fn(*mut OsVersionInfoW) -> i32 =
            std::mem::transmute(proc);
        let mut info = OsVersionInfoW {
            dw_os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
            dw_major_version: 0,
            dw_minor_version: 0,
            dw_build_number: 0,
            dw_platform_id: 0,
            sz_csd_version: [0; 128],
        };
        if rtl_get_version(&mut info) == 0 {
            info.dw_build_number
        } else {
            0
        }
    }
}