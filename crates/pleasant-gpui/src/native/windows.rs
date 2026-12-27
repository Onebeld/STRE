use gpui::{Pixels, Point, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWINDOWATTRIBUTE,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
};

pub(crate) fn window_hwnd_raw(window: &Window) -> Option<isize> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return None;
    };
    Some(win32.hwnd.get())
}

pub(crate) fn window_hwnd(window: &Window) -> Option<HWND> {
    window_hwnd_raw(window).map(|raw| HWND(raw as *mut _))
}

pub(crate) fn client_point(window: &Window, pos: Point<Pixels>) -> POINT {
    let scale = window.scale_factor();
    POINT {
        x: (f32::from(pos.x) * scale).round() as i32,
        y: (f32::from(pos.y) * scale).round() as i32,
    }
}

unsafe fn set_dwm_attribute<T>(hwnd: HWND, attr: DWMWINDOWATTRIBUTE, value: &T) {
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            attr,
            value as *const T as *const _,
            std::mem::size_of::<T>() as u32,
        );
    }
}

pub(crate) fn apply_backdrop(window: &Window, enable: bool) {
    let Some(hwnd) = window_hwnd(window) else {
        return;
    };
    let backdrop = if enable {
        DWMSBT_TRANSIENTWINDOW
    } else {
        DWMSBT_NONE
    };
    unsafe {
        set_dwm_attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &backdrop);
    }
}

pub(crate) fn apply_dark_mode(window: &Window, is_dark: bool) {
    let Some(hwnd) = window_hwnd(window) else {
        return;
    };
    super::menu::apply_windows_menu_theme(is_dark);
    let dark = BOOL::from(is_dark);
    unsafe {
        set_dwm_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark);
    }
}

pub(crate) fn apply_topmost(window: &Window, topmost: bool) {
    let Some(hwnd) = window_hwnd(window) else {
        return;
    };
    let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(insert_after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}
