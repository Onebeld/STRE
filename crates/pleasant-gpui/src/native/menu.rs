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
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnableMenuItem, GetSystemMenu, PostMessageW, TrackPopupMenu, MF_BYCOMMAND, MF_ENABLED,
        MF_GRAYED, SC_MAXIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        WM_SYSCOMMAND,
    };

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd_raw = win32.hwnd.get();

    let scale = window.scale_factor();
    let mut pt = POINT {
        x: (f32::from(pos.x) * scale).round() as i32,
        y: (f32::from(pos.y) * scale).round() as i32,
    };
    let maximized = window.is_maximized();

    cx.foreground_executor()
        .spawn(async move {
            let hwnd = HWND(hwnd_raw as *mut _);
            let state =
                |enabled: bool| MF_BYCOMMAND | if enabled { MF_ENABLED } else { MF_GRAYED };

            unsafe {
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
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, LoadCursorW, SetCursor, TrackPopupMenu,
        IDC_ARROW, MF_ENABLED, MF_GRAYED, MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    };

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd_raw = win32.hwnd.get();
    let scale = window.scale_factor();
    let mut pt = POINT {
        x: (f32::from(pos.x) * scale).round() as i32,
        y: (f32::from(pos.y) * scale).round() as i32,
    };

    cx.spawn(async move |cx| {
        let selected_id = unsafe {
            apply_windows_menu_theme(is_dark);
            if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
                SetCursor(Some(arrow));
            }

            let hwnd = HWND(hwnd_raw as *mut _);
            let _ = ClientToScreen(hwnd, &mut pt);
            let Ok(hmenu) = CreatePopupMenu() else {
                return;
            };

            for item in &items {
                let text = match &item.shortcut {
                    Some(sc) => format!("{}\t{}\0", item.label, sc),
                    None => format!("{}\0", item.label),
                };
                let wide: Vec<u16> = text.encode_utf16().collect();
                let flags = MF_STRING | if item.enabled { MF_ENABLED } else { MF_GRAYED };
                let _ = AppendMenuW(hmenu, flags, item.id, PCWSTR(wide.as_ptr()));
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
            cmd.0 as usize
        };

        if selected_id != 0 {
            let _ = cx.update(|cx| on_select(selected_id, cx));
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
    use windows::core::{w, PCSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;

    unsafe {
        let Ok(uxtheme) = LoadLibraryW(w!("uxtheme.dll")) else {
            return;
        };
        if let Some(f) = GetProcAddress(uxtheme, PCSTR(135 as *const u8)) {
            let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            set_mode(if is_dark { FORCE_DARK } else { FORCE_LIGHT });
        }
        if let Some(f) = GetProcAddress(uxtheme, PCSTR(136 as *const u8)) {
            let flush: unsafe extern "system" fn() = std::mem::transmute(f);
            flush();
        }
    }
}