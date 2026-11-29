use gpui_kit::{rgba, Rgba, Global, App, WindowAppearance, SharedString};
use gpui_kit::component::{Theme, ThemeMode};
use rust_i18n::t;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ThemeId {
    System,
    Light,
    Dark,
    Custom(String)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeColors {
    text_color_1: u32,
    text_color_2: u32,
    text_color_3: u32,

    control_color_1: u32,
    control_color_2: u32,
    control_color_3: u32,

    control_dark_color_1: u32,
    control_dark_color_2: u32,
    control_dark_color_3: u32,

    control_border_color: u32,

    background_color_1: u32,
    background_color_2: u32,
    background_color_3: u32,
    background_color_4: u32,

    critical_color: u32,
    success_color: u32,
    caution_color: u32,
    neutral_color: u32,

    danger_color: u32,
    danger_border_color: u32,
    danger_selected_color: u32,
}

impl ThemeColors {
    pub fn text_color_1(&self) -> Rgba { rgba(self.text_color_1) }
    pub fn text_color_2(&self) -> Rgba { rgba(self.text_color_2) }
    pub fn text_color_3(&self) -> Rgba { rgba(self.text_color_3) }

    pub fn control_color_1(&self) -> Rgba { rgba(self.control_color_1) }
    pub fn control_color_2(&self) -> Rgba { rgba(self.control_color_2) }
    pub fn control_color_3(&self) -> Rgba { rgba(self.control_color_3) }

    pub fn control_dark_color_1(&self) -> Rgba { rgba(self.control_dark_color_1) }
    pub fn control_dark_color_2(&self) -> Rgba { rgba(self.control_dark_color_2) }
    pub fn control_dark_color_3(&self) -> Rgba { rgba(self.control_dark_color_3) }

    pub fn control_border_color(&self) -> Rgba { rgba(self.control_border_color) }

    pub fn background_color_1(&self) -> Rgba { rgba(self.background_color_1) }
    pub fn background_color_2(&self) -> Rgba { rgba(self.background_color_2) }
    pub fn background_color_3(&self) -> Rgba { rgba(self.background_color_3) }
    pub fn background_color_4(&self) -> Rgba { rgba(self.background_color_4) }

    pub fn critical_color(&self) -> Rgba { rgba(self.critical_color) }
    pub fn success_color(&self) -> Rgba { rgba(self.success_color) }
    pub fn caution_color(&self) -> Rgba { rgba(self.caution_color) }
    pub fn neutral_color(&self) -> Rgba { rgba(self.neutral_color) }

    pub fn danger_color(&self) -> Rgba { rgba(self.danger_color) }
    pub fn danger_border_color(&self) -> Rgba { rgba(self.danger_border_color) }
    pub fn danger_selected_color(&self) -> Rgba { rgba(self.danger_selected_color) }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppTheme {
    pub id: ThemeId,
    pub title: Option<String>,
    pub is_dark: bool,
    pub colors: ThemeColors,
}

impl Global for AppTheme {}

impl AppTheme {
    pub fn light() -> Self {
        Self {
            id: ThemeId::Light,
            title: None,
            is_dark: false,
            colors: ThemeColors {
                text_color_1: 0x03461F,
                text_color_2: 0x04341A9E,
                text_color_3: 0x04341A72,

                control_color_1: 0x7DB28A33,
                control_color_2: 0x6B997733,
                control_color_3: 0x59806233,

                control_dark_color_1: 0x046A38BE,
                control_dark_color_2: 0x046A38E1,
                control_dark_color_3: 0x046A38,

                control_border_color: 0x04341A28,

                background_color_1: 0xCFE6D9,
                background_color_2: 0xBDDECC,
                background_color_3: 0xADD9BF,
                background_color_4: 0x99CCAF,

                critical_color: 0xC42B1C,
                success_color: 0x0F7B0F,
                caution_color: 0xECB500,
                neutral_color: 0x4B6ACA,

                danger_color: 0xD72F1E,
                danger_border_color: 0xB72B1D,
                danger_selected_color: 0xB93C22
            }
        }
    }

    pub fn dark() -> Self {
        Self {
            id: ThemeId::Dark,
            title: None,
            is_dark: false,
            colors: ThemeColors {
                text_color_1: 0x03461F,
                text_color_2: 0x04341A9E,
                text_color_3: 0x04341A72,

                control_color_1: 0x7DB28A33,
                control_color_2: 0x6B997733,
                control_color_3: 0x59806233,

                control_dark_color_1: 0x046A38BE,
                control_dark_color_2: 0x046A38E1,
                control_dark_color_3: 0x046A38,

                control_border_color: 0x04341A28,

                background_color_1: 0xCFE6D9,
                background_color_2: 0xBDDECC,
                background_color_3: 0xADD9BF,
                background_color_4: 0x99CCAF,

                critical_color: 0xC42B1C,
                success_color: 0x0F7B0F,
                caution_color: 0xECB500,
                neutral_color: 0x4B6ACA,

                danger_color: 0xD72F1E,
                danger_border_color: 0xB72B1D,
                danger_selected_color: 0xB93C22
            }
        }
    }

    pub fn new_custom(
        id: impl Into<String>,
        title: impl Into<String>,
        is_dark: bool,
        colors: ThemeColors
    ) -> Self {
        Self {
            id: ThemeId::Custom(id.into()),
            title: Some(title.into()),
            is_dark,
            colors
        }
    }

    pub fn presets() -> Vec<Self> {
        vec![Self::light()]
    }

    pub fn apply(theme: AppTheme, cx: &mut App) {
        let kit = Theme::global_mut(cx);

        kit.mode = if theme.is_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };

        kit.background = theme.colors.background_color_1().into();
        kit.foreground = theme.colors.text_color_1().into();
        kit.border = theme.colors.control_border_color().into();

        cx.set_global(theme);
        cx.refresh_windows();
    }

    pub fn title(&self) -> SharedString {
        match &self.id {
            ThemeId::System => t!("theme.system").into_owned().into(),
            ThemeId::Light => t!("theme.light").into_owned().into(),
            ThemeId::Dark => t!("theme.dark").into_owned().into(),
            ThemeId::Custom(id) => self
                .title
                .clone()
                .unwrap_or_else(|| id.clone())
                .into(),
        }
    }

    pub fn from_system_appearance(appearance: WindowAppearance) -> Self {
        let mut theme = match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
        };

        theme.id = ThemeId::System;
        theme
    }

    pub fn is_light_color(hex: u32) -> bool {
        let r = ((hex >> 16) & 0xff) as f32;
        let g = ((hex >> 8) & 0xff) as f32;
        let b = (hex & 0xff) as f32;

        let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;

        luminance > 155.0
    }

    pub fn darken_rgb(hex: u32, amount: f32) -> u32 {
        let factor = 1.0 - amount.clamp(0.0, 1.0);

        let r = (((hex >> 16) & 0xff) as f32 * factor).round() as u32;
        let g = (((hex >> 8) & 0xff) as f32 * factor).round() as u32;
        let b = ((hex & 0xff) as f32 * factor).round() as u32;

        (r << 16) | (g << 8) | b
    }

    pub fn lighten_rgb(hex: u32, amount: f32) -> u32 {
        let r = ((hex >> 16) & 0xff) as f32;
        let g = ((hex >> 8) & 0xff) as f32;
        let b = (hex & 0xff) as f32;

        let nr = (r + (255.0 - r) * amount).round() as u32;
        let ng = (g + (255.0 - g) * amount).round() as u32;
        let nb = (b + (255.0 - b) * amount).round() as u32;

        (nr << 16) | (ng << 8) | nb
    }
}