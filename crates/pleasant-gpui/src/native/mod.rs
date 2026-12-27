pub mod menu;
#[cfg(target_os = "windows")]
pub(crate) mod windows;

pub(crate) fn apply_topmost(window: &gpui::Window, topmost: bool) {
    #[cfg(target_os = "windows")]
    windows::apply_topmost(window, topmost);

    #[cfg(not(target_os = "windows"))]
    let _ = (window, topmost);
}
