use gpui::{rgb, App, Global, Rgba, Hsla};
use crate::theme::AppTheme;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemAccent {
    pub raw: u32,
    pub color: Rgba,              // AccentColor
    pub light_1: Rgba,            // AccentLightColor1
    pub light_2: Rgba,            // AccentLightColor2
    pub light_3: Rgba,            // AccentLightColor3
    pub hover: Rgba,
    pub foreground: Rgba,         // ForegroundBased AccentColor
    pub light_2_foreground: Rgba, // ForegroundBased AccentLightColor2
    pub light_3_foreground: Rgba, // ForegroundBased AccentLightColor3
}

impl Global for SystemAccent {}

impl SystemAccent {
    pub fn detect() -> Self {
        let hex = get_system_accent_color().unwrap_or(0x2563eb);
        Self::from_hex(hex)
    }

    pub fn from_hex(hex: u32) -> Self {
        let light_1_hex = AppTheme::lighten_rgb(hex, 0.12);
        let light_2_hex = AppTheme::lighten_rgb(hex, 0.24);
        let light_3_hex = AppTheme::lighten_rgb(hex, 0.36);
        let hover_hex = AppTheme::darken_rgb(hex, 0.12);

        let contrast = |c: u32| {
            if AppTheme::is_light_color(c) {
                rgb(0x111827)
            } else {
                rgb(0xffffff)
            }
        };

        Self {
            raw: hex,
            color: rgb(hex),
            light_1: rgb(light_1_hex),
            light_2: rgb(light_2_hex),
            light_3: rgb(light_3_hex),
            hover: rgb(hover_hex),
            foreground: contrast(hex),
            light_2_foreground: contrast(light_2_hex),
            light_3_foreground: contrast(light_3_hex),
        }
    }

    pub fn selection(&self) -> Hsla {
        let mut selection: Hsla = self.color.into();
        selection.a = if AppTheme::is_light_color(self.raw) {
            0.38
        } else {
            0.28
        };
        selection
    }

    pub fn sync(cx: &mut App) -> bool {
        let next = Self::detect();

        let is_changed = cx
            .try_global::<SystemAccent>()
            .map(|current| current.raw != next.raw)
            .unwrap_or(true);

        if is_changed {
            cx.set_global(next);
            cx.refresh_windows();
        }

        is_changed
    }
}

pub fn get_system_accent_color() -> Option<u32> {
    #[cfg(target_os = "windows")]
    {
        windows_accent()
    }
    #[cfg(target_os = "macos")]
    {
        macos_accent()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
fn windows_accent() -> Option<u32> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};

    let settings = UISettings::new().ok()?;
    let color = settings.GetColorValue(UIColorType::Accent).ok()?;
    Some(((color.R as u32) << 16) | ((color.G as u32) << 8) | (color.B as u32))
}

#[cfg(target_os = "macos")]
fn macos_accent() -> Option<u32> {
    use objc2_app_kit::{NSColor, NSColorSpace};

    unsafe {
        let accent = NSColor::controlAccentColor();
        let srgb = NSColorSpace::sRGBColorSpace();
        let converted = accent.colorUsingColorSpace(&srgb);

        let r = (*converted?.redComponent() * 255.0).round() as u32;
        let g = (*converted?.greenComponent() * 255.0).round() as u32;
        let b = (converted?.blueComponent() * 255.0).round() as u32;

        Some((r << 16) | (g << 8) | b)
    }
}