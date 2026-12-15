use pleasant_gpui::images::PleasantImage;
use pleasant_gpui::pleasant_icons;

pleasant_icons! {
    pub struct AppIcons;

    colored "assets/vectors" {
        APP_LOGO_ICON => "stre-logo.svg",
        PLEASANT_GPUI_ICON => "pleasant-gpui.svg",
        GPUI_BASE_LOGO_ICON => "gpui-base-logo.svg",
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
        ONEBELD_ICON => "onebeld.svg",
        PLEASANT_GPUI_TITLE_ICON => "pleasant-gpui-title.svg",
        GPUI_LOGO_ICON => "gpui-logo.svg",
    }
}
