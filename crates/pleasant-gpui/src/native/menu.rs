use gpui_kit::{App, Pixels, Point, Window};
use windows::Win32::UI::WindowsAndMessaging::{EnableMenuItem, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED, SC_MAXIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE};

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