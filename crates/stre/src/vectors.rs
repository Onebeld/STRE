use pleasant_gpui::pleasant_icons;

/*pub const APP_LOGO_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/vectors/stre-logo.svg"));
pub const APP_TITLE_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/vectors/stre-title.svg"));
pub const ONEBELD_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/vectors/onebeld.svg"));
pub const PLEASANT_GPUI_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/vectors/pleasant-gpui.svg"));

pub const LINK_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/icons/link.svg"));
pub const INFORMATION_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/icons/info.svg"));
pub const BRUSH_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/icons/paintbrush.svg"));
pub const ARROW_LEFT_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/icons/arrow-left.svg"));
pub const LANGUAGES_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/icons/languages.svg"));
pub const SETTINGS_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/icons/settings.svg"));
pub const APPS_BOX_ICON: PleasantIcon = PleasantIcon::from_svg(include_bytes!("../assets/icons/apps-box.svg"));*/

pleasant_icons! {
    pub struct AppIcons;

    colored "assets/vectors" {
        APP_LOGO_ICON => "stre-logo.svg",
        PLEASANT_GPUI_ICON => "pleasant-gpui.svg"
    }

    monochrome "assets/icons" {
        LINK_ICON => "link.svg",
        INFORMATION_ICON => "info.svg",
        BRUSH_ICON => "paintbrush.svg",
        ARROW_LEFT_ICON => "arrow-left.svg",
        LANGUAGES_ICON => "languages.svg",
        SETTINGS_ICON => "settings.svg",
        APPS_BOX_ICON => "apps-box.svg"
    }

    monochrome "assets/vectors" {
        APP_TITLE_ICON => "stre-title.svg",
        ONEBELD_ICON => "onebeld.svg"
    }
}