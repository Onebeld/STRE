//! Theme palettes, preset definitions, and global [`AppTheme`] management.
//!
//! # Example
//!
//! ```rust
//! use pleasant_gpui::theme::{AppTheme, ThemeId};
//!
//! let presets = AppTheme::presets();
//! assert!(presets.iter().any(|t| t.id == ThemeId::Dark));
//! let dark = AppTheme::dark();
//! assert!(dark.is_dark);
//! ```

use gpui::{rgba, Rgba, Global, App, WindowAppearance, SharedString, Window};
use rust_i18n::t;
use serde::{Deserialize, Serialize};
use crate::utils::color::{is_light_rgba, pack_rgb, unpack_rgb};
use crate::utils::interactive::PointerState;

const DEFAULT_CRITICAL_COLOR: u32 = 0xC42B1CFF;
const DEFAULT_SUCCESS_COLOR: u32 = 0x0F7B0FFF;
const DEFAULT_CAUTION_COLOR: u32 = 0xECB500FF;
const DEFAULT_NEUTRAL_COLOR: u32 = 0x4B6ACAFF;
const DEFAULT_DANGER_COLOR: u32 = 0xD72F1EFF;
const DEFAULT_DANGER_BORDER_COLOR: u32 = 0xB72B1DFF;
const DEFAULT_DANGER_SELECTED_COLOR: u32 = 0xB93C22FF;

macro_rules! define_theme_colors {
    ($($field:ident),* $(,)?) => {
        /// Semantic color tokens backing an [`AppTheme`].
        #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
        pub struct ThemeColors {
            $( $field: u32, )*
        }

        /// Identifies a color token slot in [`ThemeColors`].
        #[allow(non_camel_case_types)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ThemeColorToken {
            $($field,)*
        }

        impl ThemeColors {
            $(
                /// Returns this theme color token as a GPUI [`Rgba`].
                pub fn $field(&self) -> Rgba {
                    rgba(self.$field)
                }
            )*

            /// Returns a copy of `self` with `token` replaced by `color`.
            pub fn with(mut self, token: ThemeColorToken, color: Rgba) -> Self {
                let packed = (pack_rgb(color.r * 255.0, color.g * 255.0, color.b * 255.0) << 8)
                    | (color.a.clamp(0.0, 1.0) * 255.0).round() as u32;
                match token {
                    $(ThemeColorToken::$field => self.$field = packed,)*
                }
                self
            }

            /// Resolves the standard control background (`control_color_1..3`) from pointer state.
            pub fn control_bg(&self, pointer: PointerState) -> Rgba {
                if pointer.pressed {
                    self.control_color_3()
                } else if pointer.hovered {
                    self.control_color_2()
                } else {
                    self.control_color_1()
                }
            }
        }

        impl Default for ThemeColors {
            fn default() -> Self {
                AppTheme::light().colors
            }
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
                            ..ThemeColors::DEFAULT_SEMANTICS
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

impl ThemeColors {
    const DEFAULT_SEMANTICS: Self = Self {
        text_color_1: 0,
        text_color_2: 0,
        text_color_3: 0,
        control_color_1: 0,
        control_color_2: 0,
        control_color_3: 0,
        control_dark_color_1: 0,
        control_dark_color_2: 0,
        control_dark_color_3: 0,
        control_border_color: 0,
        background_color_1: 0,
        background_color_2: 0,
        background_color_3: 0,
        background_color_4: 0,
        critical_color: DEFAULT_CRITICAL_COLOR,
        success_color: DEFAULT_SUCCESS_COLOR,
        caution_color: DEFAULT_CAUTION_COLOR,
        neutral_color: DEFAULT_NEUTRAL_COLOR,
        danger_color: DEFAULT_DANGER_COLOR,
        danger_border_color: DEFAULT_DANGER_BORDER_COLOR,
        danger_selected_color: DEFAULT_DANGER_SELECTED_COLOR,
    };
}

/// User-selectable theme entry covering system-following, built-in presets, or custom themes.
#[derive(Debug, Clone, PartialEq)]
pub enum ThemeOption {
    /// Automatically follow the OS light/dark appearance.
    System,
    /// Use one of the built-in [`AppTheme`] presets.
    Preset(AppTheme),
    /// User-defined custom theme.
    Custom,
}

impl ThemeOption {
    /// Returns the localized display title for this option.
    pub fn title(&self) -> SharedString {
        match self {
            Self::System => t!("theme.system").into(),
            Self::Preset(theme) => theme.title(),
            Self::Custom => t!("theme.custom").into(),
        }
    }

    /// Returns `true` when this option corresponds to `id`.
    pub fn matches(&self, id: &ThemeId) -> bool {
        match (self, id) {
            (Self::System, ThemeId::System) => true,
            (Self::Preset(theme), active) => &theme.id == active,
            (Self::Custom, ThemeId::Custom(_)) => true,
            _ => false,
        }
    }
}

/// Identifier of an active or stored theme.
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

/// Complete theme definition registered as a GPUI [`Global`].
///
/// # Example
///
/// ```rust,no_run
/// # use gpui::App;
/// use pleasant_gpui::theme::AppTheme;
///
/// # fn switch_theme(cx: &mut App) {
/// AppTheme::apply(AppTheme::dark(), cx);
/// # }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppTheme {
    /// Unique identifier for the theme.
    pub id: ThemeId,
    /// Optional custom display name (used for [`ThemeId::Custom`]).
    pub title: Option<String>,
    /// Whether this palette targets dark surfaces.
    pub is_dark: bool,
    /// Color tokens used by controls and chrome.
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
        }
    }
}

impl AppTheme {
    /// Creates a custom [`AppTheme`] from an explicit [`ThemeColors`] palette.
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

    /// Sets `theme` as the active global [`AppTheme`], clears tinted SVG caches, and refreshes windows.
    pub fn apply(theme: AppTheme, cx: &mut App) {
        cx.set_global(theme);
        crate::icons::clear_tinted_icon_cache(cx);
        cx.refresh_windows();
    }

    /// Returns the localized display title of this theme.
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

    /// Resolves a system-following [`AppTheme`] from a GPUI [`WindowAppearance`].
    pub fn from_system_appearance(appearance: WindowAppearance) -> Self {
        let mut theme = match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
        };

        theme.id = ThemeId::System;
        theme
    }

    /// Returns all selectable [`ThemeOption`] entries (`System`, presets, and `Custom`).
    pub fn available_options() -> Vec<ThemeOption> {
        let presets = Self::presets();
        let mut options = Vec::with_capacity(presets.len() + 2);
        options.push(ThemeOption::System);
        options.extend(presets.into_iter().map(ThemeOption::Preset));
        options.push(ThemeOption::Custom);
        options
    }

    /// Applies `option` as the active theme if it differs from the current [`AppTheme`].
    pub fn select_option(option: &ThemeOption, window: &Window, cx: &mut App) -> bool {
        if option.matches(&cx.global::<AppTheme>().id) {
            return false;
        }

        let next = match option {
            ThemeOption::System => Self::from_system_appearance(window.appearance()),
            ThemeOption::Preset(theme) => theme.clone(),
            ThemeOption::Custom => return false,
        };

        if cx.has_global::<crate::settings::PleasantSettingsManager>() {
            let next_id = next.id.clone();
            let appearance_is_dark = next.is_dark;
            crate::settings::PleasantSettingsManager::update(cx, |s| {
                s.active_theme_id = next_id;
            });
            if next.id == ThemeId::System {
                let mut resolved = next;
                resolved.is_dark = appearance_is_dark;
                Self::apply(resolved, cx);
            }
        } else {
            Self::apply(next, cx);
        }

        true
    }

    pub fn is_light_color(hex: u32) -> bool {
        is_light_rgba(gpui::rgb(hex))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_preserve_ids_dark_flags_and_semantic_overrides() {
        let presets = AppTheme::presets();
        assert_eq!(presets.len(), 10);

        let light = AppTheme::light();
        assert_eq!(light.id, ThemeId::Light);
        assert!(!light.is_dark);
        assert_eq!(light.colors.critical_color(), rgba(DEFAULT_CRITICAL_COLOR));
        assert_eq!(light.colors.danger_color(), rgba(DEFAULT_DANGER_COLOR));

        let cave = AppTheme::cave();
        assert_eq!(cave.id, ThemeId::Cave);
        assert!(cave.is_dark);
        assert_eq!(cave.colors.danger_color(), rgba(0xA71F0EFF));
        assert_eq!(cave.colors.danger_border_color(), rgba(0x871B0DFF));
        assert_eq!(cave.colors.danger_selected_color(), rgba(0x892C12FF));
        assert_eq!(cave.colors.success_color(), rgba(DEFAULT_SUCCESS_COLOR));

        let lunar = AppTheme::lunar();
        assert_eq!(lunar.id, ThemeId::Lunar);
        assert!(lunar.is_dark);
        assert_eq!(lunar.colors.critical_color(), rgba(0xFF4B4BFF));
        assert_eq!(lunar.colors.danger_color(), rgba(DEFAULT_DANGER_COLOR));
    }
}