use gpui::{hsla, point, px, BoxShadow};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayer {
    pub alpha: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur_radius: f32,
    pub spread_radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowPreset(pub &'static [ShadowLayer]);

impl ShadowPreset {
    pub const NONE: Self = Self(&[]);

    pub const SMALL: Self = Self(&[ShadowLayer {
        alpha: 0.14,
        offset_x: 0.0,
        offset_y: 2.0,
        blur_radius: 8.0,
        spread_radius: 0.0,
    }]);

    pub const MEDIUM: Self = Self(&[ShadowLayer {
        alpha: 0.22,
        offset_x: 0.0,
        offset_y: 4.0,
        blur_radius: 16.0,
        spread_radius: 0.0,
    }]);

    pub const MODAL: Self = Self(&[ShadowLayer {
        alpha: 0x6E as f32 / 255.0,
        offset_x: 0.0,
        offset_y: 6.0,
        blur_radius: 60.0,
        spread_radius: 0.0,
    }]);

    pub const LARGE: Self = Self(&[
        ShadowLayer {
            alpha: 0.16,
            offset_x: 0.0,
            offset_y: 4.0,
            blur_radius: 12.0,
            spread_radius: 0.0,
        },
        ShadowLayer {
            alpha: 0.28,
            offset_x: 0.0,
            offset_y: 12.0,
            blur_radius: 32.0,
            spread_radius: 0.0,
        },
    ]);

    pub fn into_box_shadows(self, opacity: f32) -> Vec<BoxShadow> {
        let opacity = opacity.clamp(0.0, 1.0);
        self.0
            .iter()
            .map(|layer| BoxShadow {
                color: hsla(0.0, 0.0, 0.0, layer.alpha * opacity),
                offset: point(px(layer.offset_x), px(layer.offset_y)),
                blur_radius: px(layer.blur_radius),
                spread_radius: px(layer.spread_radius),
                inset: false,
            })
            .collect()
    }
}