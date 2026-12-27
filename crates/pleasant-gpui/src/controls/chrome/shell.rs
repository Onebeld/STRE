use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::Root;
use rust_i18n::t;

use crate::controls::overlay::PleasantOverlayHost;
use crate::settings::{PleasantSettingsManager, WindowSettings};
use crate::theme::{AppTheme, ThemeId};
use crate::typography::{TextRole, TypographyExt};
use crate::utils::transition::PleasantTransition;

const BACKGROUND_OPACITY_DURATION: Duration = Duration::from_millis(200);

/// Shared window chrome state handling backdrop blur, opacity transitions,
/// system theme synchronization, font family, and overlay/splash layers.
pub(crate) struct PleasantWindowShell {
    content: AnyView,
    overlay_host: Entity<PleasantOverlayHost>,
    splash_layer: Option<AnyView>,
    overlays: Vec<AnyView>,
    bg_opacity: PleasantTransition<f32>,
    last_blur_enabled: Option<bool>,
    last_is_dark: Option<bool>,
    _subscriptions: Vec<Subscription>,
}

impl PleasantWindowShell {
    pub fn new<V: 'static>(
        content: AnyView,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let win_settings = current_window_settings(cx);
        let initial_opacity = compute_bg_opacity(&win_settings, window.is_window_active());
        let overlay_host = cx.new(|cx| PleasantOverlayHost::new(window, cx));

        apply_window_blur(window, win_settings.enable_blur);

        if is_system_theme_selected(cx) {
            let resolved = AppTheme::from_system_appearance(window.appearance());
            if cx.global::<AppTheme>().is_dark != resolved.is_dark {
                AppTheme::apply(resolved, cx);
            }
        }

        let subscriptions = vec![
            cx.observe_window_activation(window, |_this, _window, cx| {
                cx.notify();
            }),
            cx.observe_window_appearance(window, |_this, window, cx| {
                if is_system_theme_selected(cx) {
                    let next = AppTheme::from_system_appearance(window.appearance());
                    AppTheme::apply(next, cx);
                }
            }),
        ];

        Self {
            content,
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

    pub fn set_splash<V: 'static>(&mut self, splash: Option<AnyView>, cx: &mut Context<V>) {
        self.splash_layer = splash;
        cx.notify();
    }

    pub fn push_overlay<V: 'static>(&mut self, overlay: AnyView, cx: &mut Context<V>) {
        self.overlays.push(overlay);
        cx.notify();
    }

    pub fn pop_overlay<V: 'static>(&mut self, cx: &mut Context<V>) -> Option<AnyView> {
        let removed = self.overlays.pop();
        if removed.is_some() {
            cx.notify();
        }
        removed
    }

    pub fn clear_overlays<V: 'static>(&mut self, cx: &mut Context<V>) {
        if !self.overlays.is_empty() {
            self.overlays.clear();
            cx.notify();
        }
    }

    pub fn render_frame(
        &mut self,
        root_id: &'static str,
        extends_content: bool,
        chrome_bar: Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let (is_dark, text_primary, window_bg) = {
            let theme = cx.global::<AppTheme>();
            (
                theme.is_dark,
                theme.colors.text_color_1(),
                theme.colors.background_color_1(),
            )
        };
        let win_settings = current_window_settings(cx);

        let font_family = cx
            .try_global::<PleasantSettingsManager>()
            .and_then(|m| m.current().font_family.clone());

        #[cfg(target_os = "windows")]
        if self.last_is_dark != Some(is_dark) {
            self.last_is_dark = Some(is_dark);
            crate::native::windows::apply_dark_mode(window, is_dark);
        }

        if self.last_blur_enabled != Some(win_settings.enable_blur) {
            self.last_blur_enabled = Some(win_settings.enable_blur);
            apply_window_blur(window, win_settings.enable_blur);
        }

        if is_system_theme_selected(cx) {
            let resolved = AppTheme::from_system_appearance(window.appearance());
            if is_dark != resolved.is_dark {
                AppTheme::apply(resolved, cx);
            }
        }

        let target_opacity = compute_bg_opacity(&win_settings, window.is_window_active());
        let bg_opacity = self.bg_opacity.evaluate(target_opacity, window);
        let has_splash_or_overlays = self.splash_layer.is_some() || !self.overlays.is_empty();

        div()
            .id(root_id)
            .relative()
            .size_full()
            .text_role(TextRole::Body)
            .text_color(text_primary)
            .when_some(font_family, |this, family| this.font_family(family))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(window_bg)
                    .opacity(bg_opacity),
            )
            .child(if extends_content {
                div()
                    .relative()
                    .size_full()
                    .child(div().size_full().child(self.content.clone()))
                    .when_some(chrome_bar, |this, bar| {
                        this.child(div().absolute().top_0().left_0().right_0().child(bar))
                    })
            } else {
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .when_some(chrome_bar, |this, bar| this.child(bar))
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

pub(crate) struct ChromeWindowLaunch {
    pub bounds: Option<WindowBounds>,
    pub title: Option<SharedString>,
    pub bar_height: Pixels,
    pub window_min_size: Option<Size<Pixels>>,
    pub is_resizable: bool,
}

pub(crate) fn open_chrome_window<W: Render + 'static, V: Render + 'static>(
    launch: ChromeWindowLaunch,
    cx: &mut App,
    build_content: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    build_window: impl FnOnce(AnyView, &mut Window, &mut Context<W>) -> W + 'static,
) -> Task<gpui::Result<WindowHandle<Root>>> {
    let win_settings = current_window_settings(cx);

    let titlebar = if win_settings.enable_custom_title_bar {
        Some(TitlebarOptions {
            title: launch.title,
            appears_transparent: true,
            traffic_light_position: cfg!(target_os = "macos").then(|| {
                let y = ((f32::from(launch.bar_height) - 12.0) * 0.5).max(6.0);
                point(px(12.0), px(y))
            }),
        })
    } else {
        Some(TitlebarOptions {
            title: launch.title,
            appears_transparent: false,
            traffic_light_position: None,
        })
    };

    let gpui_options = WindowOptions {
        window_bounds: launch.bounds,
        titlebar,
        window_background: background_appearance(win_settings.enable_blur),
        window_min_size: launch.window_min_size,
        is_resizable: launch.is_resizable,
        ..WindowOptions::default()
    };

    cx.open_window(gpui_options, move |window, cx| {
        let content: AnyView = build_content(window, cx).into();
        let chrome_window = cx.new(|cx| build_window(content, window, cx));
        cx.new(|cx| Root::new(chrome_window, window, cx))
    })
}

pub(crate) fn current_window_settings(cx: &App) -> WindowSettings {
    cx.try_global::<PleasantSettingsManager>()
        .map(|m| m.current().window.clone())
        .unwrap_or_default()
}

pub(crate) fn localized_chrome_text(key: &str, fallback: &'static str) -> String {
    let translated = match key {
        "window.pin" => t!("window.pin"),
        "window.minimize" => t!("window.minimize"),
        "window.close" => t!("window.close"),
        _ => return fallback.to_string(),
    };
    if translated.as_ref() == key {
        fallback.to_string()
    } else {
        translated.into_owned()
    }
}

fn is_system_theme_selected(cx: &App) -> bool {
    cx.try_global::<PleasantSettingsManager>()
        .map(|m| m.current().active_theme_id == ThemeId::System)
        .unwrap_or_else(|| cx.global::<AppTheme>().id == ThemeId::System)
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
