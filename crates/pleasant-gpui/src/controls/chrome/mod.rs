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
/// Title bar layout styles ([`title_bar::TitleBarType`]).
pub mod title_bar;

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::Root;
use crate::controls::chrome::title_bar::{PleasantTitleBar, TitleBarType};
use crate::controls::overlay::PleasantOverlayHost;
use crate::settings::{PleasantSettingsManager, WindowSettings};
use crate::theme::{AppTheme, ThemeId};
use crate::utils::callbacks::ElementRenderer;
use crate::utils::rem_scale::spx;
use crate::utils::transition::PleasantTransition;

const BACKGROUND_OPACITY_DURATION: Duration = Duration::from_millis(200);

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
    content: AnyView,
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
    overlay_host: Entity<PleasantOverlayHost>,
    splash_layer: Option<AnyView>,
    overlays: Vec<AnyView>,
    bg_opacity: PleasantTransition<f32>,
    last_blur_enabled: Option<bool>,
    last_is_dark: Option<bool>,
    _subscriptions: Vec<Subscription>,
}

impl PleasantWindow {
    pub fn new(
        content: AnyView,
        options: PleasantWindowOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let win_settings = current_window_settings(cx);
        let initial_opacity = compute_bg_opacity(&win_settings, window.is_window_active());
        let overlay_host = cx.new(|cx| PleasantOverlayHost::new(window, cx));

        apply_window_blur(window, win_settings.enable_blur);

        let is_system_theme = cx
            .try_global::<PleasantSettingsManager>()
            .map(|m| m.current().active_theme_id == ThemeId::System)
            .unwrap_or_else(|| cx.global::<AppTheme>().id == ThemeId::System);
        if is_system_theme {
            let resolved = AppTheme::from_system_appearance(window.appearance());
            if cx.global::<AppTheme>().is_dark != resolved.is_dark {
                AppTheme::apply(resolved, cx);
            }
        }

        let mut subscriptions = Vec::new();

        subscriptions.push(cx.observe_window_activation(window, |_this, _window, cx| {
            cx.notify();
        }));

        subscriptions.push(cx.observe_window_appearance(window, |_this, window, cx| {
            let is_system = cx
                .try_global::<PleasantSettingsManager>()
                .map(|m| m.current().active_theme_id == ThemeId::System)
                .unwrap_or_else(|| cx.global::<AppTheme>().id == ThemeId::System);

            if is_system {
                let next = AppTheme::from_system_appearance(window.appearance());
                AppTheme::apply(next, cx);
            }
        }));

        Self {
            content,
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
            overlay_host,
            splash_layer: None,
            overlays: Vec::new(),
            bg_opacity: PleasantTransition::new(initial_opacity, BACKGROUND_OPACITY_DURATION),
            last_blur_enabled: Some(win_settings.enable_blur),
            last_is_dark: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn overlay_host(&self) -> &Entity<PleasantOverlayHost> {
        &self.overlay_host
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
        self.splash_layer = splash;
        cx.notify();
    }

    pub fn push_overlay(&mut self, overlay: AnyView, cx: &mut Context<Self>) {
        self.overlays.push(overlay);
        cx.notify();
    }

    pub fn pop_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyView> {
        let removed = self.overlays.pop();
        if removed.is_some() {
            cx.notify();
        }
        removed
    }

    pub fn clear_overlays(&mut self, cx: &mut Context<Self>) {
        if !self.overlays.is_empty() {
            self.overlays.clear();
            cx.notify();
        }
    }
}

impl Render for PleasantWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let win_settings = current_window_settings(cx);

        let font_family = cx
            .try_global::<PleasantSettingsManager>()
            .and_then(|m| m.current().font_family.clone());

        #[cfg(target_os = "windows")]
        if self.last_is_dark != Some(theme.is_dark) {
            self.last_is_dark = Some(theme.is_dark);
            crate::native::windows::apply_dark_mode(window, theme.is_dark);
        }

        if self.last_blur_enabled != Some(win_settings.enable_blur) {
            self.last_blur_enabled = Some(win_settings.enable_blur);
            apply_window_blur(window, win_settings.enable_blur);

        let is_system_theme = cx
            .try_global::<PleasantSettingsManager>()
            .map(|m| m.current().active_theme_id == ThemeId::System)
            .unwrap_or_else(|| cx.global::<AppTheme>().id == ThemeId::System);
        if is_system_theme {
            let resolved = AppTheme::from_system_appearance(window.appearance());
            if cx.global::<AppTheme>().is_dark != resolved.is_dark {
                AppTheme::apply(resolved, cx);
            }
        }
        }

        let target_opacity = compute_bg_opacity(&win_settings, window.is_window_active());
        let bg_opacity = self.bg_opacity.evaluate(target_opacity, window);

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

            bar
        });

        let has_splash_or_overlays = self.splash_layer.is_some() || !self.overlays.is_empty();

        div()
            .id("pleasant-window-root")
            .relative()
            .size_full()
            .text_size(spx(14.0))
            .text_color(theme.colors.text_color_1())
            .when_some(font_family, |this, family| this.font_family(family))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(theme.colors.background_color_1())
                    .opacity(bg_opacity),
            )
            .child(if self.extends_content_into_title_bar {
                div()
                    .relative()
                    .size_full()
                    .child(div().size_full().child(self.content.clone()))
                    .when_some(title_bar, |this, bar| {
                        this.child(div().absolute().top_0().left_0().right_0().child(bar))
                    })
            } else {
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .when_some(title_bar, |this, bar| this.child(bar))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(self.content.clone()),
                    )
            })
            .child(self.overlay_host.clone())
            .when(has_splash_or_overlays, |this| {
                this.child(
                    div()
                        .id("pleasant-splash-layer")
                        .absolute()
                        .inset_0()
                        .size_full()
                        .children(self.overlays.iter().cloned())
                        .when_some(self.splash_layer.clone(), |layer, splash| {
                            layer.child(splash)
                        }),
                )
            })
    }
}

/// Opens a themed PleasantUI desktop window hosting `build_content` with overlay and chrome support.
pub fn open_pleasant_window<V: Render + 'static>(
    options: PleasantWindowOptions,
    cx: &mut App,
    build_content: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<gpui::Result<WindowHandle<Root>>> {
    let win_settings = current_window_settings(cx);
    let bar_height = options.title_bar_type.height();

    let titlebar = if win_settings.enable_custom_title_bar {
        Some(TitlebarOptions {
            title: options.title.clone(),
            appears_transparent: true,
            traffic_light_position: cfg!(target_os = "macos").then(|| {
                let y = ((f32::from(bar_height) - 12.0) * 0.5).max(6.0);
                point(px(12.0), px(y))
            }),
        })
    } else {
        Some(TitlebarOptions {
            title: options.title.clone(),
            appears_transparent: false,
            traffic_light_position: None,
        })
    };

    let gpui_options = WindowOptions {
        window_bounds: options.bounds,
        titlebar,
        window_background: background_appearance(win_settings.enable_blur),
        window_min_size: options.window_min_size,
        is_resizable: options.is_resizable,
        ..WindowOptions::default()
    };

    cx.open_window(gpui_options, move |window, cx| {
        let content: AnyView = build_content(window, cx).into();
        let pleasant_window = cx.new(|cx| PleasantWindow::new(content, options, window, cx));
        cx.new(|cx| Root::new(pleasant_window, window, cx))
    })
}

fn current_window_settings(cx: &App) -> WindowSettings {
    cx.try_global::<PleasantSettingsManager>()
        .map(|m| m.current().window.clone())
        .unwrap_or_default()
}

fn compute_bg_opacity(settings: &WindowSettings, is_active: bool) -> f32 {
    if !settings.enable_blur {
        return 1.0;
    }

    if cfg!(target_os = "windows") || is_active {
        if settings.opacity_level.is_finite() {
            settings.opacity_level.clamp(0.0, 1.0)
        } else {
            1.0
        }
    } else {
        1.0
    }
}

fn apply_window_blur(window: &mut Window, enable_blur: bool) {
    window.set_background_appearance(background_appearance(enable_blur));

    #[cfg(target_os = "windows")]
    crate::native::windows::apply_backdrop(window, enable_blur);
}

fn background_appearance(enable_blur: bool) -> WindowBackgroundAppearance {
    if !enable_blur {
        return WindowBackgroundAppearance::Opaque;
    }

    if cfg!(target_os = "windows") {
        WindowBackgroundAppearance::MicaBackdrop
    } else {
        WindowBackgroundAppearance::Blurred
    }
}