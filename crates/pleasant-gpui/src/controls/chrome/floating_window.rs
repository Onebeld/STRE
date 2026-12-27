use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::Root;

use crate::controls::button::PleasantButton;
use crate::controls::chrome::shell::{
    current_window_settings, localized_chrome_text, open_chrome_window, ChromeWindowLaunch,
    PleasantWindowShell,
};
use crate::controls::chrome::title_bar::MACOS_TRAFFIC_LIGHTS_INSET;
use crate::controls::overlay::PleasantOverlayHost;
use crate::controls::toggle_button::PleasantToggleButton;
use crate::controls::tool_tip::TooltipExt;
use crate::icons::PleasantIcon;
#[cfg(target_os = "windows")]
use crate::native::menu::show_windows_system_menu;
use crate::theme::AppTheme;
use crate::utils::rem_scale::spx;

const FLOATING_BAR_HEIGHT_PX: f32 = 32.0;

/// Configuration options passed to [`open_pleasant_floating_window`].
pub struct PleasantFloatingWindowOptions {
    pub bounds: Option<WindowBounds>,
    pub title: Option<SharedString>,
    pub extends_content_into_title_bar: bool,
    pub show_pin_button: bool,
    pub show_minimize_button: bool,
    pub show_close_button: bool,
    pub topmost: bool,
    pub window_min_size: Option<Size<Pixels>>,
    pub is_resizable: bool,
}

impl Default for PleasantFloatingWindowOptions {
    fn default() -> Self {
        Self {
            bounds: None,
            title: None,
            extends_content_into_title_bar: false,
            show_pin_button: true,
            show_minimize_button: false,
            show_close_button: true,
            topmost: false,
            window_min_size: None,
            is_resizable: true,
        }
    }
}

impl PleasantFloatingWindowOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bounds(mut self, bounds: WindowBounds) -> Self {
        self.bounds = Some(bounds);
        self
    }

    /// Creates a [`PleasantFloatingWindowOptions`] centered on screen with the given pixel `size`.
    pub fn centered(size: Size<Pixels>, cx: &App) -> Self {
        let bounds = Bounds::centered(None, size, cx);
        Self::default().bounds(WindowBounds::Windowed(bounds))
    }

    /// Sets the native OS / taskbar window title.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn extends_content_into_title_bar(mut self, extends: bool) -> Self {
        self.extends_content_into_title_bar = extends;
        self
    }

    pub fn show_pin_button(mut self, show: bool) -> Self {
        self.show_pin_button = show;
        self
    }

    pub fn show_minimize_button(mut self, show: bool) -> Self {
        self.show_minimize_button = show;
        self
    }

    pub fn show_close_button(mut self, show: bool) -> Self {
        self.show_close_button = show;
        self
    }

    /// Sets whether the window starts pinned above other windows.
    pub fn topmost(mut self, topmost: bool) -> Self {
        self.topmost = topmost;
        self
    }

    pub fn min_size(mut self, size: Size<Pixels>) -> Self {
        self.window_min_size = Some(size);
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.is_resizable = resizable;
        self
    }

    pub fn caption_buttons(mut self, pin: bool, minimize: bool, close: bool) -> Self {
        self.show_pin_button = pin;
        self.show_minimize_button = minimize;
        self.show_close_button = close;
        self
    }
}

/// Compact floating utility window with a minimal drag handle, always-on-top pin toggle,
/// and optional minimize/close buttons.
pub struct PleasantFloatingWindow {
    shell: PleasantWindowShell,
    extends_content_into_title_bar: bool,
    show_pin_button: bool,
    show_minimize_button: bool,
    show_close_button: bool,
    topmost: bool,
    last_topmost: Option<bool>,
}

impl PleasantFloatingWindow {
    pub fn new(
        content: AnyView,
        options: PleasantFloatingWindowOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if options.topmost {
            crate::native::apply_topmost(window, true);
        }

        Self {
            shell: PleasantWindowShell::new(content, window, cx),
            extends_content_into_title_bar: options.extends_content_into_title_bar,
            show_pin_button: options.show_pin_button,
            show_minimize_button: options.show_minimize_button,
            show_close_button: options.show_close_button,
            topmost: options.topmost,
            last_topmost: Some(options.topmost),
        }
    }

    pub fn overlay_host(&self) -> &Entity<PleasantOverlayHost> {
        self.shell.overlay_host()
    }

    pub fn is_topmost(&self) -> bool {
        self.topmost
    }

    pub fn set_topmost(&mut self, topmost: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.topmost == topmost && self.last_topmost == Some(topmost) {
            return;
        }
        self.topmost = topmost;
        self.last_topmost = Some(topmost);
        crate::native::apply_topmost(window, topmost);
        cx.notify();
    }

    pub fn toggle_topmost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_topmost(!self.topmost, window, cx);
    }

    pub fn set_show_pin_button(&mut self, show: bool, cx: &mut Context<Self>) {
        self.show_pin_button = show;
        cx.notify();
    }

    pub fn set_show_minimize_button(&mut self, show: bool, cx: &mut Context<Self>) {
        self.show_minimize_button = show;
        cx.notify();
    }

    pub fn set_show_close_button(&mut self, show: bool, cx: &mut Context<Self>) {
        self.show_close_button = show;
        cx.notify();
    }

    pub fn set_splash(&mut self, splash: Option<AnyView>, cx: &mut Context<Self>) {
        self.shell.set_splash(splash, cx);
    }

    pub fn push_overlay(&mut self, overlay: AnyView, cx: &mut Context<Self>) {
        self.shell.push_overlay(overlay, cx);
    }

    pub fn pop_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyView> {
        self.shell.pop_overlay(cx)
    }

    pub fn clear_overlays(&mut self, cx: &mut Context<Self>) {
        self.shell.clear_overlays(cx);
    }

    fn render_chrome_bar(
        &self,
        show_custom_chrome: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !show_custom_chrome && !self.show_pin_button {
            return None;
        }

        let grab_handle_color = cx.global::<AppTheme>().colors.text_color_3();
        let entity = cx.entity().clone();
        let show_right_buttons =
            show_custom_chrome && (self.show_minimize_button || self.show_close_button);

        let bar = div()
            .id("pleasant-floating-chrome-bar")
            .relative()
            .w_full()
            .h(spx(FLOATING_BAR_HEIGHT_PX))
            .when(show_custom_chrome, |this| {
                this.child(
                    div()
                        .id("pleasant-floating-drag-area")
                        .absolute()
                        .inset_0()
                        .window_control_area(WindowControlArea::Drag)
                        .on_mouse_down(MouseButton::Left, |event, window, _| {
                            if event.click_count == 2 {
                                window.titlebar_double_click();
                            }
                        })
                        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            #[cfg(target_os = "windows")]
                            show_windows_system_menu(window, event.position, cx);

                            #[cfg(not(target_os = "windows"))]
                            window.show_window_menu(event.position);
                        }),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .w(spx(30.0))
                                .h(spx(3.0))
                                .rounded_full()
                                .bg(grab_handle_color),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .size_full()
                    .px(spx(4.0))
                    .when(cfg!(target_os = "macos") && show_custom_chrome, |this| {
                        this.pl(MACOS_TRAFFIC_LIGHTS_INSET + px(4.0))
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(if self.show_pin_button {
                        div()
                            .occlude()
                            .child(
                                PleasantToggleButton::new("pleasant-floating-pin-btn")
                                    .app_bar()
                                    .xsmall()
                                    .w(spx(24.0))
                                    .px_0()
                                    .checked(self.topmost)
                                    .icon(PleasantIcon::PIN.view().size(spx(12.0)))
                                    .on_change(move |checked, window, cx| {
                                        entity.update(cx, |this, cx| {
                                            this.set_topmost(checked, window, cx);
                                        });
                                    })
                                    .with_tooltip(
                                        "pleasant-floating-pin-tip",
                                        localized_chrome_text("window.pin", "Attach over windows"),
                                        false,
                                    ),
                            )
                            .into_any_element()
                    } else {
                        Empty.into_any_element()
                    })
                    .when(show_right_buttons, |this| {
                        this.child(
                            div()
                                .occlude()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(spx(2.0))
                                .when(self.show_minimize_button, |row| {
                                    row.child(
                                        PleasantButton::new("pleasant-floating-min-btn")
                                            .app_bar()
                                            .xsmall()
                                            .w(spx(24.0))
                                            .px_0()
                                            .icon(PleasantIcon::MINUS.view().size(spx(12.0)))
                                            .on_click(|_, window, _| window.minimize_window())
                                            .with_tooltip(
                                                "pleasant-floating-min-tip",
                                                localized_chrome_text(
                                                    "window.minimize",
                                                    "Collapse",
                                                ),
                                                false,
                                            ),
                                    )
                                })
                                .when(self.show_close_button, |row| {
                                    row.child(
                                        PleasantButton::new("pleasant-floating-close-btn")
                                            .close()
                                            .xsmall()
                                            .w(spx(24.0))
                                            .px_0()
                                            .icon(PleasantIcon::CLOSE.view().size(spx(12.0)))
                                            .on_click(|_, window, _| window.remove_window())
                                            .with_tooltip(
                                                "pleasant-floating-close-tip",
                                                localized_chrome_text("window.close", "Close"),
                                                false,
                                            ),
                                    )
                                }),
                        )
                    }),
            );

        Some(bar.into_any_element())
    }
}

impl Render for PleasantFloatingWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.last_topmost != Some(self.topmost) {
            self.last_topmost = Some(self.topmost);
            crate::native::apply_topmost(window, self.topmost);
        }

        let win_settings = current_window_settings(cx);
        let show_custom_chrome = win_settings.enable_custom_title_bar && !window.is_fullscreen();
        let chrome_bar = self.render_chrome_bar(show_custom_chrome, cx);

        self.shell.render_frame(
            "pleasant-floating-window-root",
            self.extends_content_into_title_bar,
            chrome_bar,
            window,
            cx,
        )
    }
}

/// Opens a compact floating PleasantUI desktop window hosting `build_content`
/// with a pin-on-top toggle, drag handle, and overlay support.
pub fn open_pleasant_floating_window<V: Render + 'static>(
    options: PleasantFloatingWindowOptions,
    cx: &mut App,
    build_content: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<gpui::Result<WindowHandle<Root>>> {
    let launch = ChromeWindowLaunch {
        bounds: options.bounds,
        title: options.title.clone(),
        bar_height: px(FLOATING_BAR_HEIGHT_PX),
        window_min_size: options.window_min_size,
        is_resizable: options.is_resizable,
    };

    open_chrome_window(
        launch,
        cx,
        build_content,
        move |content, window, cx| PleasantFloatingWindow::new(content, options, window, cx),
    )
}

#[cfg(test)]
mod tests {
    use super::{localized_chrome_text, PleasantFloatingWindowOptions};
    use gpui::{px, size};

    #[test]
    fn options_defaults_match_mini_window_contract() {
        let opts = PleasantFloatingWindowOptions::new();
        assert!(!opts.extends_content_into_title_bar);
        assert!(opts.show_pin_button);
        assert!(!opts.show_minimize_button);
        assert!(opts.show_close_button);
        assert!(!opts.topmost);
        assert!(opts.is_resizable);
        assert!(opts.title.is_none());
        assert!(opts.bounds.is_none());
    }

    #[test]
    fn options_builders_update_fields() {
        let opts = PleasantFloatingWindowOptions::new()
            .title("Inspector")
            .extends_content_into_title_bar(true)
            .topmost(true)
            .resizable(false)
            .min_size(size(px(200.0), px(150.0)))
            .caption_buttons(false, true, false);

        assert_eq!(opts.title.as_deref(), Some("Inspector"));
        assert!(opts.extends_content_into_title_bar);
        assert!(opts.topmost);
        assert!(!opts.is_resizable);
        assert_eq!(opts.window_min_size, Some(size(px(200.0), px(150.0))));
        assert!(!opts.show_pin_button);
        assert!(opts.show_minimize_button);
        assert!(!opts.show_close_button);
    }

    #[test]
    fn chrome_tooltip_falls_back_to_english_defaults() {
        assert_eq!(
            localized_chrome_text("window.pin", "Attach over windows"),
            "Attach over windows"
        );
        assert_eq!(
            localized_chrome_text("window.minimize", "Collapse"),
            "Collapse"
        );
        assert_eq!(localized_chrome_text("window.close", "Close"), "Close");
    }
}
