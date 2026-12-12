use std::sync::Arc;
use gpui_kit::component::Icon;
use gpui_kit::{img, Image, ImageFormat, ImageSource, Img, Rgba};

macro_rules! define_icons {
    ($( $name:ident => $file:literal ),* $(,)?) => {
        impl PleasantIcon {
            $(
                pub const $name: Self = Self(include_bytes!(concat!("../assets/icons/", $file)));
            )*
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PleasantIcon(&'static [u8]);

impl PleasantIcon {
    pub const fn from_svg(bytes: &'static [u8]) -> Self {
        Self(bytes)
    }

    pub const fn svg_bytes(self) -> &'static [u8] {
        self.0
    }

    pub fn into_icon(self) -> Icon {
        Icon::default().data(self.0)
    }

    pub fn into_img(self) -> Img {
        let image = Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            self.0.to_vec(),
        ));
        img(ImageSource::Image(image))
    }

    pub fn into_colored_img(self, color: impl Into<Rgba>) -> Img {
        let rgba: Rgba = color.into();
        let css_rgba = format!(
            "rgba({}, {}, {}, {:.3})",
            (rgba.r * 255.0).round() as u8,
            (rgba.g * 255.0).round() as u8,
            (rgba.b * 255.0).round() as u8,
            rgba.a
        );

        let svg_str = std::str::from_utf8(self.0)
            .unwrap_or_default()
            .replace("currentColor", &css_rgba);

        let image = Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            svg_str.into_bytes(),
        ));
        img(ImageSource::Image(image))
    }

    pub fn into_image_source(self) -> ImageSource {
        let image = Arc::new(Image::from_bytes(ImageFormat::Svg, self.0.to_vec()));
        ImageSource::Image(image)
    }
}

impl From<PleasantIcon> for Icon {
    fn from(icon: PleasantIcon) -> Self {
        icon.into_icon()
    }
}

impl From<PleasantIcon> for ImageSource {
    fn from(icon: PleasantIcon) -> Self {
        icon.into_image_source()
    }
}

define_icons! {
    CHEVRON_DOWN => "chevron-down.svg",
    CHECK => "check.svg",
    ALERT_CIRCLE => "alert-circle.svg",
    CLOSE => "close.svg",
    PASSWORD_HIDE => "password-hide.svg",
    PASSWORD_REVEAL => "password-reveal.svg",
    MINUS => "minus.svg",
    SQUARE => "square.svg"
}