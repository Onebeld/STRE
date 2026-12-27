//! Custom Pleasant window chrome, title bar configuration, and top-level window creation.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::chrome::{open_pleasant_window, PleasantWindowOptions};
//! use pleasant_gpui::controls::chrome::title_bar::TitleBarType;
//!
//! # fn launch(cx: &mut App) {
//! let options = PleasantWindowOptions::centered(size(px(960.0), px(640.0)), cx)
//!     .title("My App")
//!     .title_bar_type(TitleBarType::ClassicExtended);
//! let _task = open_pleasant_window(options, cx, |_window, cx| cx.new(|_| EmptyView));
//! # }
//! ```

mod caption_buttons;
mod floating_window;
mod shell;
/// Title bar layout styles ([`title_bar::TitleBarType`]).
pub mod title_bar;

use std::rc::Rc;

use gpui::*;
use gpui_base::Root;

use crate::controls::chrome::shell::{
    current_window_settings, open_chrome_window, ChromeWindowLaunch, PleasantWindowShell,
};
use crate::controls::chrome::title_bar::{PleasantTitleBar, TitleBarType};
use crate::controls::overlay::PleasantOverlayHost;
use crate::utils::callbacks::ElementRenderer;

pub use floating_window::{
    open_pleasant_floating_window, PleasantFloatingWindow, PleasantFloatingWindowOptions,
};

/// Configuration options passed to [`open_pleasant_window`].
pub struct PleasantWindowOptions {
    pub bounds: Option<WindowBounds>,
    pub title: Option<SharedString>,
    pub title_builder: Option<ElementRenderer>,
    pub subtitle: Option<SharedString>,
    pub icon: Option<ElementRenderer>,
    pub left_title_bar_content: Option<ElementRenderer>,
    pub center_title_bar_content: Option<ElementRenderer>,
    pub title_bar_type: TitleBarType,
    pub extends_content_into_title_bar: bool,
    pub show_minimize: bool,
    pub show_maximize: bool,
    pub show_close: bool,
    pub window_min_size: Option<Size<Pixels>>,
    pub is_resizable: bool,
}

impl Default for PleasantWindowOptions {
    fn default() -> Self {
        Self {
            bounds: None,
            title: None,
            title_builder: None,
            subtitle: None,
            icon: None,
            left_title_bar_content: None,
            center_title_bar_content: None,
            title_bar_type: TitleBarType::Classic,
            extends_content_into_title_bar: false,
            show_minimize: true,
            show_maximize: true,
            show_close: true,
            window_min_size: None,
            is_resizable: true,
        }
    }
}

impl PleasantWindowOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bounds(mut self, bounds: WindowBounds) -> Self {
        self.bounds = Some(bounds);
        self
    }

    /// Creates a [`PleasantWindowOptions`] centered on screen with the given pixel `size`.
    pub fn centered(size: Size<Pixels>, cx: &App) -> Self {
        let bounds = Bounds::centered(None, size, cx);
        Self::default().bounds(WindowBounds::Windowed(bounds))
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn title_element(
        mut self,
        builder: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.title_builder = Some(Rc::new(builder));
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn icon<E: IntoElement>(
        mut self,
        builder: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.icon = Some(Rc::new(move |window, cx| {
            builder(window, cx).into_any_element()
        }));
        self
    }

    pub fn left_title_bar_content(
        mut self,
        builder: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.left_title_bar_content = Some(Rc::new(builder));
        self
    }

    pub fn center_title_bar_content(
        mut self,
        builder: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.center_title_bar_content = Some(Rc::new(builder));
        self
    }

    pub fn title_bar_type(mut self, kind: TitleBarType) -> Self {
        self.title_bar_type = kind;
        self
    }

    pub fn extends_content_into_title_bar(mut self, extends: bool) -> Self {
        self.extends_content_into_title_bar = extends;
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

    pub fn caption_buttons(mut self, minimize: bool, maximize: bool, close: bool) -> Self {
        self.show_minimize = minimize;
        self.show_maximize = maximize;
        self.show_close = close;
        self
    }
}

pub struct PleasantWindow {
    shell: PleasantWindowShell,
    title: Option<SharedString>,
    title_builder: Option<ElementRenderer>,
    subtitle: Option<SharedString>,
    icon: Option<ElementRenderer>,
    left_title_bar_content: Option<ElementRenderer>,
    center_title_bar_content: Option<ElementRenderer>,
    title_bar_type: TitleBarType,
    extends_content_into_title_bar: bool,
    show_minimize: bool,
    show_maximize: bool,
    show_close: bool,
}

impl PleasantWindow {
    pub fn new(
        content: AnyView,
        options: PleasantWindowOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            shell: PleasantWindowShell::new(content, window, cx),
            title: options.title,
            title_builder: options.title_builder,
            subtitle: options.subtitle,
            icon: options.icon,
            left_title_bar_content: options.left_title_bar_content,
            center_title_bar_content: options.center_title_bar_content,
            title_bar_type: options.title_bar_type,
            extends_content_into_title_bar: options.extends_content_into_title_bar,
            show_minimize: options.show_minimize,
            show_maximize: options.show_maximize,
            show_close: options.show_close,
        }
    }

    pub fn overlay_host(&self) -> &Entity<PleasantOverlayHost> {
        self.shell.overlay_host()
    }

    pub fn set_icon<E: IntoElement>(
        &mut self,
        builder: Option<impl Fn(&mut Window, &mut App) -> E + 'static>,
        cx: &mut Context<Self>,
    ) {
        self.icon = builder.map(|b| {
            Rc::new(move |window: &mut Window, cx: &mut App| b(window, cx).into_any_element())
                as ElementRenderer
        });
        cx.notify();
    }

    pub fn set_title(&mut self, title: Option<SharedString>, cx: &mut Context<Self>) {
        self.title = title;
        cx.notify();
    }

    pub fn set_subtitle(&mut self, subtitle: Option<SharedString>, cx: &mut Context<Self>) {
        self.subtitle = subtitle;
        cx.notify();
    }

    pub fn set_title_bar_type(&mut self, kind: TitleBarType, cx: &mut Context<Self>) {
        self.title_bar_type = kind;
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
}

impl Render for PleasantWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let win_settings = current_window_settings(cx);
        let show_title_bar = win_settings.enable_custom_title_bar && !window.is_fullscreen();

        let title_bar = show_title_bar.then(|| {
            let mut bar = PleasantTitleBar::new("pleasant-title-bar")
                .title_bar_type(self.title_bar_type)
                .extends_content(self.extends_content_into_title_bar)
                .show_minimize(self.show_minimize)
                .show_maximize(self.show_maximize)
                .show_close(self.show_close);

            if let Some(icon) = &self.icon {
                bar = bar.icon(icon(window, cx));
            }

            if let Some(builder) = &self.title_builder {
                bar = bar.title_element(builder(window, cx));
            } else if let Some(title) = self.title.clone() {
                bar = bar.title(title);
            }

            if let Some(subtitle) = self.subtitle.clone() {
                bar = bar.subtitle(subtitle);
            }

            if let Some(left) = &self.left_title_bar_content {
                bar = bar.left_content(left(window, cx));
            }

            if let Some(center) = &self.center_title_bar_content {
                bar = bar.center_content(center(window, cx));
            }

            bar.into_any_element()
        });

        self.shell.render_frame(
            "pleasant-window-root",
            self.extends_content_into_title_bar,
            title_bar,
            window,
            cx,
        )
    }
}

/// Opens a themed PleasantUI desktop window hosting `build_content` with overlay and chrome support.
pub fn open_pleasant_window<V: Render + 'static>(
    options: PleasantWindowOptions,
    cx: &mut App,
    build_content: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<gpui::Result<WindowHandle<Root>>> {
    let launch = ChromeWindowLaunch {
        bounds: options.bounds,
        title: options.title.clone(),
        bar_height: options.title_bar_type.height(),
        window_min_size: options.window_min_size,
        is_resizable: options.is_resizable,
    };

    open_chrome_window(
        launch,
        cx,
        build_content,
        move |content, window, cx| PleasantWindow::new(content, options, window, cx),
    )
}
