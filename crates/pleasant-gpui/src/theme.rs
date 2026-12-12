use gpui_kit::{rgba, Rgba, Global, App, WindowAppearance, SharedString, Window};
use gpui_kit::component::{Theme, ThemeMode};
use rust_i18n::t;
use serde::{Deserialize, Serialize};
use crate::utils::color::{pack_rgb, unpack_rgb};

macro_rules! define_theme_colors {
    ($($field:ident),* $(,)?) => {
        #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
        pub struct ThemeColors {
            $( $field: u32, )*
        }

        impl ThemeColors {
            $(
                pub fn $field(&self) -> Rgba {
                    rgba(self.$field)
                }
            )*
        }
    };
}

macro_rules! define_theme_presets {
    (
        $(
            $fn_name:ident {
                id: $id:expr,
                is_dark: $is_dark:expr,
                colors: { $($field:ident : $val:expr),* $(,)? }
            }
        ),* $(,)?
    ) => {
        impl AppTheme {
            $(
                pub fn $fn_name() -> Self {
                    Self {
                        id: $id,
                        title: None,
                        is_dark: $is_dark,
                        colors: ThemeColors {
                            $( $field: $val, )*
                        },
                    }
                }
            )*

            pub fn presets() -> Vec<Self> {
                vec![ $( Self::$fn_name() ),* ]
            }
        }
    };
}

define_theme_colors! {
    text_color_1,
    text_color_2,
    text_color_3,

    control_color_1,
    control_color_2,
    control_color_3,

    control_dark_color_1,
    control_dark_color_2,
    control_dark_color_3,

    control_border_color,

    background_color_1,
    background_color_2,
    background_color_3,
    background_color_4,

    critical_color,
    success_color,
    caution_color,
    neutral_color,

    danger_color,
    danger_border_color,
    danger_selected_color,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ThemeOption {
    System,
    Preset(AppTheme),
    Custom,
}

impl ThemeOption {
    pub fn title(&self) -> SharedString {
        match self {
            Self::System => t!("theme.system").into(),
            Self::Preset(theme) => theme.title(),
            Self::Custom => t!("theme.custom").into(),
        }
    }

    pub fn matches(&self, id: &ThemeId) -> bool {
        match (self, id) {
            (Self::System, ThemeId::System) => true,
            (Self::Preset(theme), active) => &theme.id == active,
            (Self::Custom, ThemeId::Custom(_)) => true,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ThemeId {
    System,
    Light,
    Dark,
    Mint,
    Strawberry,
    Ice,
    Sunny,
    Spruce,
    Cherry,
    Cave,
    Lunar,
    Custom(String)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppTheme {
    pub id: ThemeId,
    pub title: Option<String>,
    pub is_dark: bool,
    pub colors: ThemeColors,
}

impl Global for AppTheme {}

define_theme_presets! {
    light {
        id: ThemeId::Light,
        is_dark: false,
        colors: {
            text_color_1: 0x000000E4,
            text_color_2: 0x0000009E,
            text_color_3: 0x00000072,

            control_color_1: 0x0000000B,
            control_color_2: 0x00000013,
            control_color_3: 0x00000018,

            control_dark_color_1: 0x00000078,
            control_dark_color_2: 0x00000082,
            control_dark_color_3: 0x00000096,

            control_border_color: 0x00000014,

            background_color_1: 0xF0F0F0FF,
            background_color_2: 0xE6E6E6FF,
            background_color_3: 0xDEDEDEFF,
            background_color_4: 0xD9D9D9FF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    },
    dark {
        id: ThemeId::Dark,
        is_dark: true,
        colors: {
            text_color_1: 0xFFFFFFFF,
            text_color_2: 0xFFFFFFC5,
            text_color_3: 0xFFFFFF87,

            control_color_1: 0xFFFFFF0F,
            control_color_2: 0xFFFFFF19,
            control_color_3: 0xFFFFFF23,

            control_dark_color_1: 0xFFFFFF4B,
            control_dark_color_2: 0xFFFFFF55,
            control_dark_color_3: 0xFFFFFF64,

            control_border_color: 0x59595959,

            background_color_1: 0x191919FF,
            background_color_2: 0x252525FF,
            background_color_3: 0x313131FF,
            background_color_4: 0x3F3F3FFF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    },
    mint {
        id: ThemeId::Mint,
        is_dark: false,
        colors: {
            text_color_1: 0x03461FFF,
            text_color_2: 0x04341A9E,
            text_color_3: 0x04341A72,

            control_color_1: 0x7DB28A33,
            control_color_2: 0x6B997733,
            control_color_3: 0x59806233,

            control_dark_color_1: 0x046A38BE,
            control_dark_color_2: 0x046A38E1,
            control_dark_color_3: 0x046A38FF,

            control_border_color: 0x04341A28,

            background_color_1: 0xCFE6D9FF,
            background_color_2: 0xBDDECCFF,
            background_color_3: 0xADD9BFFF,
            background_color_4: 0x99CCAFFF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    },
    strawberry {
        id: ThemeId::Strawberry,
        is_dark: false,
        colors: {
            text_color_1: 0x461323E4,
            text_color_2: 0x4613239E,
            text_color_3: 0x46132372,

            control_color_1: 0x7D22481A,
            control_color_2: 0x7D224826,
            control_color_3: 0x7D224833,

            control_dark_color_1: 0x7D2248BE,
            control_dark_color_2: 0x7D2248E1,
            control_dark_color_3: 0x7D2248FF,

            control_border_color: 0x4613231E,

            background_color_1: 0xEDD5D9FF,
            background_color_2: 0xEDCAD0FF,
            background_color_3: 0xEDBEC7FF,
            background_color_4: 0xEDB2BEFF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    },
    ice {
        id: ThemeId::Ice,
        is_dark: false,
        colors: {
            text_color_1: 0x0C4744FF,
            text_color_2: 0x0C4744C4,
            text_color_3: 0x0C474492,

            control_color_1: 0x82ABBA33,
            control_color_2: 0x82ABBA4C,
            control_color_3: 0x82ABBA66,

            control_dark_color_1: 0x10605AAA,
            control_dark_color_2: 0x10605AC8,
            control_dark_color_3: 0x10605AFF,

            control_border_color: 0x07474329,

            background_color_1: 0xD4FAFAFF,
            background_color_2: 0xC2EDEDFF,
            background_color_3: 0xB8E6E6FF,
            background_color_4: 0xA6DEDEFF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    },
    sunny {
        id: ThemeId::Sunny,
        is_dark: false,
        colors: {
            text_color_1: 0x594E06FF,
            text_color_2: 0x594E06C8,
            text_color_3: 0x594E0696,

            control_color_1: 0x7A73101A,
            control_color_2: 0x7A710F26,
            control_color_3: 0x736B1133,

            control_dark_color_1: 0x594E06BE,
            control_dark_color_2: 0x594E06E1,
            control_dark_color_3: 0x594E06FF,

            control_border_color: 0x04341A28,

            background_color_1: 0xE6DFB8FF,
            background_color_2: 0xDBD3A4FF,
            background_color_3: 0xD4CA94FF,
            background_color_4: 0xCCC185FF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    },
    spruce {
        id: ThemeId::Spruce,
        is_dark: true,
        colors: {
            text_color_1: 0xDBF6E0FF,
            text_color_2: 0x8FA390FF,
            text_color_3: 0x6B8272FF,

            control_color_1: 0x2959427D,
            control_color_2: 0x33634C96,
            control_color_3: 0x3D6D56B4,

            control_dark_color_1: 0x85B698FF,
            control_dark_color_2: 0x9FBF9EFF,
            control_dark_color_3: 0xB9C9A4FF,

            control_border_color: 0x527A644B,

            background_color_1: 0x113322FF,
            background_color_2: 0x1A402DFF,
            background_color_3: 0x204533FF,
            background_color_4: 0x274C3AFF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    },
    cherry {
        id: ThemeId::Cherry,
        is_dark: true,
        colors: {
            text_color_1: 0xF0D8D8FF,
            text_color_2: 0xE0B8B8DF,
            text_color_3: 0xE0B8B8AB,

            control_color_1: 0x802B394C,
            control_color_2: 0x993D4D59,
            control_color_3: 0x802D3AB2,

            control_dark_color_1: 0x802249C9,
            control_dark_color_2: 0x8C2651C9,
            control_dark_color_3: 0xA62D5FC9,

            control_border_color: 0xC41B5159,

            background_color_1: 0x2E1015FF,
            background_color_2: 0x3B151BFF,
            background_color_3: 0x45191FFF,
            background_color_4: 0x521D24FF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    },
    cave {
        id: ThemeId::Cave,
        is_dark: true,
        colors: {
            text_color_1: 0xEFF5F5FF,
            text_color_2: 0xC8D8D8FF,
            text_color_3: 0xA0B0B0FF,

            control_color_1: 0x68DDE01A,
            control_color_2: 0x68DDE02D,
            control_color_3: 0x68DDE03F,

            control_dark_color_1: 0x5A958AD3,
            control_dark_color_2: 0x69ADA1D3,
            control_dark_color_3: 0x72BCAFD3,

            control_border_color: 0x4E897F40,

            background_color_1: 0x202828FF,
            background_color_2: 0x283030FF,
            background_color_3: 0x303838FF,
            background_color_4: 0x384040FF,

            critical_color: 0xC42B1CFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xA71F0EFF,
            danger_border_color: 0x871B0DFF,
            danger_selected_color: 0x892C12FF
        }
    },
    lunar {
        id: ThemeId::Lunar,
        is_dark: true,
        colors: {
            text_color_1: 0xFFFFFFFF,
            text_color_2: 0xC8C8C8FF,
            text_color_3: 0x969696FF,

            control_color_1: 0x9F9FCC17,
            control_color_2: 0x9F9FCC26,
            control_color_3: 0x9F9FCC4E,

            control_dark_color_1: 0x747474FF,
            control_dark_color_2: 0x838383FF,
            control_dark_color_3: 0x989898FF,

            control_border_color: 0xA6A6A637,

            background_color_1: 0x282C34FF,
            background_color_2: 0x31363FFF,
            background_color_3: 0x3A404AFF,
            background_color_4: 0x434A54FF,

            critical_color: 0xFF4B4BFF,
            success_color: 0x0F7B0FFF,
            caution_color: 0xECB500FF,
            neutral_color: 0x4B6ACAFF,

            danger_color: 0xD72F1EFF,
            danger_border_color: 0xB72B1DFF,
            danger_selected_color: 0xB93C22FF
        }
    }
}

impl AppTheme {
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

    pub fn apply(theme: AppTheme, cx: &mut App) {
        let kit = Theme::global_mut(cx);

        kit.mode = if theme.is_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };

        kit.background = theme.colors.background_color_1().into();
        kit.foreground = theme.colors.text_color_1().into();
        kit.muted_foreground = theme.colors.text_color_3().into();
        kit.caret = theme.colors.text_color_1().into();
        kit.border = theme.colors.control_border_color().into();

        cx.set_global(theme);
        crate::icons::clear_tinted_icon_cache(cx);
        cx.refresh_windows();
    }

    pub fn title(&self) -> SharedString {
        match &self.id {
            ThemeId::System => t!("theme.system").into(),
            ThemeId::Light => t!("theme.light").into(),
            ThemeId::Dark => t!("theme.dark").into(),
            ThemeId::Mint => t!("theme.mint").into(),
            ThemeId::Strawberry => t!("theme.strawberry").into(),
            ThemeId::Ice => t!("theme.ice").into(),
            ThemeId::Sunny => t!("theme.sunny").into(),
            ThemeId::Spruce => t!("theme.spruce").into(),
            ThemeId::Cherry => t!("theme.cherry").into(),
            ThemeId::Cave => t!("theme.cave").into(),
            ThemeId::Lunar => t!("theme.lunar").into(),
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

    pub fn available_options() -> Vec<ThemeOption> {
        let presets = Self::presets();
        let mut options = Vec::with_capacity(presets.len() + 2);
        options.push(ThemeOption::System);
        options.extend(presets.into_iter().map(ThemeOption::Preset));
        options.push(ThemeOption::Custom);
        options
    }

    pub fn select_option(option: &ThemeOption, window: &Window, cx: &mut App) -> bool {
        if option.matches(&cx.global::<AppTheme>().id) {
            return false;
        }

        let next = match option {
            ThemeOption::System => Self::from_system_appearance(window.appearance()),
            ThemeOption::Preset(theme) => theme.clone(),
            ThemeOption::Custom => return false,
        };

        Self::apply(next, cx);

        true
    }

    pub fn is_light_color(hex: u32) -> bool {
        let (r, g, b) = unpack_rgb(hex);
        let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        luminance > 155.0
    }

    pub fn darken_rgb(hex: u32, amount: f32) -> u32 {
        let factor = 1.0 - amount.clamp(0.0, 1.0);
        let (r, g, b) = unpack_rgb(hex);
        pack_rgb(r * factor, g * factor, b * factor)
    }

    pub fn lighten_rgb(hex: u32, amount: f32) -> u32 {
        let amount = amount.clamp(0.0, 1.0);
        let (r, g, b) = unpack_rgb(hex);
        pack_rgb(
            r + (255.0 - r) * amount,
            g + (255.0 - g) * amount,
            b + (255.0 - b) * amount,
        )
    }
}