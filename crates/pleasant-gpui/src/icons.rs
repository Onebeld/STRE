//! Embedded vector icons, tinted SVG rasterization cache, and custom icon macros.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::icons::PleasantIcon;
//! use pleasant_gpui::utils::rem_scale::spx;
//!
//! let icon = PleasantIcon::CHECK
//!     .view()
//!     .size(spx(16.0))
//!     .color(hsla(0.58, 0.8, 0.5, 1.0));
//! # let _ = icon;
//! ```

use std::borrow::Cow;
use std::collections::HashMap;
use std::panic::Location;
use std::sync::{Arc, LazyLock, Mutex};
use gpui::*;
use image::{Frame, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};
use smallvec::smallvec;
use crate::impl_styled;
use crate::utils::bounds::content_bounds;
use crate::utils::media::{
    drop_render_images, measure_aspect_box, render_image_from_raw, style_max_size_px,
    unpremultiply_channel,
};
use crate::utils::rotation::{
    quantize_angle, rotated_aabb_size, snap_bounds_to_device_pixels, snap_length_to_device_pixels,
};

macro_rules! define_icons {
    (
        $(
            monochrome {
                $( $m_name:ident => $m_file:literal ),* $(,)?
            }
        )?
        $(
            colored {
                $( $c_name:ident => $c_file:literal ),* $(,)?
            }
        )?
    ) => {
        impl PleasantIcon {
            $(
                $(
                    pub const $m_name: Self = Self::monochrome(
                        include_bytes!(concat!("../assets/icons/", $m_file))
                    );
                )*
            )?
            $(
                $(
                    pub const $c_name: Self = Self::colored(
                        include_bytes!(concat!("../assets/icons/", $c_file))
                    );
                )*
            )?
        }
    };
}

/// Declares strongly typed [`PleasantIcon`] constants embedded at compile time from SVG files.
///
/// # Example
///
/// ```rust,ignore
/// pleasant_gpui::pleasant_icons! {
///     pub struct AppIcons;
///     monochrome "assets/icons" {
///         LOGO => "logo.svg",
///     }
/// }
/// ```
#[macro_export]
macro_rules! pleasant_icons {
    (
        $(#[$struct_meta:meta])*
        $struct_vis:vis struct $struct_name:ident;
        $(
            $kind:ident $dir:literal {
                $( $(#[$meta:meta])* $name:ident => $file:literal ),* $(,)?
            }
        )*
    ) => {
        $(#[$struct_meta])*
        $struct_vis struct $struct_name;

        impl $struct_name {
            $(
                $(
                    $(#[$meta])*
                    pub const $name: $crate::icons::PleasantIcon =
                        $crate::pleasant_icons!(@build $kind, $dir, $file);
                )*
            )*
        }
    };

    (
        $(
            $vis:vis $kind:ident $dir:literal {
                $( $(#[$meta:meta])* $name:ident => $file:literal ),* $(,)?
            }
        )*
    ) => {
        $(
            $(
                $(#[$meta])*
                $vis const $name: $crate::icons::PleasantIcon =
                    $crate::pleasant_icons!(@build $kind, $dir, $file);
            )*
        )*
    };

    (@build monochrome, $dir:literal, $file:literal) => {
        $crate::icons::PleasantIcon::monochrome(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/",
            $dir,
            "/",
            $file
        )))
    };

    (@build colored, $dir:literal, $file:literal) => {
        $crate::icons::PleasantIcon::colored(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/",
            $dir,
            "/",
            $file
        )))
    };

    (@build $other:ident, $dir:literal, $file:literal) => {
        compile_error!(concat!(
            "Unknown icon type `",
            stringify!($other),
            "`: use `monochrome` or `colored`"
        ))
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct RasterCacheKey {
    svg_ptr: usize,
    svg_len: usize,
    kind: IconKind,
    base_width_px: u32,
    base_height_px: u32,
    angle_qdeg: u16,
    color: Option<[u8; 4]>,
}

const MAX_RASTER_CACHE_ENTRIES: usize = 512;
static SVG_META_CACHE: LazyLock<Mutex<HashMap<(usize, usize), SvgMeta>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static RASTER_CACHE: LazyLock<Mutex<HashMap<RasterCacheKey, Arc<RenderImage>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static EMPTY_IMAGE: LazyLock<Arc<RenderImage>> = LazyLock::new(|| {
    let rgba = RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 0]));
    Arc::new(RenderImage::new(smallvec![Frame::new(rgba)]))
});

/// Evicts only tinted monochrome icon textures from the raster cache (e.g. after a theme switch).
pub fn clear_tinted_icon_cache(cx: &mut App) {
    evict_icon_cache(cx, |key| key.color.is_some());
}

/// Evicts all rasterized SVG icon textures from the cache.
pub fn clear_all_icon_cache(cx: &mut App) {
    evict_icon_cache(cx, |_| true);
}

fn evict_icon_cache(cx: &mut App, mut should_evict: impl FnMut(&RasterCacheKey) -> bool) {
    let mut evicted: Vec<Arc<RenderImage>> = Vec::new();

    {
        let mut cache = RASTER_CACHE.lock().expect("icon raster cache poisoned");
        cache.retain(|key, image| {
            if should_evict(key) {
                evicted.push(Arc::clone(image));
                false
            } else {
                true
            }
        });
    }

    if evicted.is_empty() {
        return;
    }

    drop_render_images(evicted, cx);
}

/// Determines whether an SVG icon inherits foreground tint or keeps original embedded colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconKind {
    /// Tinted to the active text/explicit color (unless the SVG lacks `currentColor` rules).
    Monochrome,
    /// Rendered with its native multi-color palette.
    Colored,
}

#[derive(Debug, Clone, Copy)]
struct SvgMeta {
    width: f32,
    height: f32,
    has_current_color: bool,
}

impl SvgMeta {
    fn aspect_ratio(self) -> f32 {
        if self.height > 0.0 {
            self.width / self.height
        } else {
            1.0
        }
    }
}

/// Lightweight handle to an embedded SVG icon asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PleasantIcon {
    bytes: &'static [u8],
    kind: IconKind,
}

impl PleasantIcon {
    /// Constructs a monochrome [`PleasantIcon`] from static SVG bytes.
    pub const fn monochrome(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            kind: IconKind::Monochrome,
        }
    }

    /// Constructs a full-color [`PleasantIcon`] from static SVG bytes.
    pub const fn colored(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            kind: IconKind::Colored,
        }
    }

    /// Returns the raw SVG byte slice.
    pub const fn svg_bytes(self) -> &'static [u8] {
        self.bytes
    }

    /// Returns the [`IconKind`] tint mode of this icon.
    pub const fn kind(self) -> IconKind {
        self.kind
    }

    /// Creates a configurable [`PleasantIconView`] element for rendering in GPUI.
    pub fn view(self) -> PleasantIconView {
        PleasantIconView::new(self)
    }

    fn meta(self) -> SvgMeta {
        svg_meta(self.bytes)
    }
}

impl From<PleasantIcon> for PleasantIconView {
    fn from(icon: PleasantIcon) -> Self {
        icon.view()
    }
}

impl IntoElement for PleasantIcon {
    type Element = PleasantIconView;

    fn into_element(self) -> Self::Element {
        self.view()
    }
}

/// GPUI element that rasterizes and renders a [`PleasantIcon`] with optional rotation and tint.
pub struct PleasantIconView {
    icon: PleasantIcon,
    style: StyleRefinement,
    kind_override: Option<IconKind>,
    color_override: Option<Hsla>,
    rotation: Option<Radians>,
}

impl PleasantIconView {
    /// Creates a new view wrapping `icon`.
    pub fn new(icon: PleasantIcon) -> Self {
        Self {
            icon,
            style: StyleRefinement::default(),
            kind_override: None,
            color_override: None,
            rotation: None,
        }
    }

    /// Rotates the icon clockwise by `radians`.
    pub fn rotate(mut self, radians: impl Into<Radians>) -> Self {
        self.rotation = Some(radians.into());
        self
    }

    /// Rotates the icon clockwise by `degrees`.
    pub fn rotate_deg(mut self, degrees: f32) -> Self {
        self.rotation = Some(Radians(degrees.to_radians()));
        self
    }

    /// Forces monochrome tinting regardless of the underlying [`IconKind`].
    pub fn monochrome(mut self) -> Self {
        self.kind_override = Some(IconKind::Monochrome);
        self
    }

    /// Preserves the SVG's embedded colors regardless of the underlying [`IconKind`].
    pub fn colored(mut self) -> Self {
        self.kind_override = Some(IconKind::Colored);
        self
    }

    /// Overrides the tint color applied when rendering as monochrome.
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color_override = Some(color.into());
        self
    }
}

impl_styled!(PleasantIconView);

impl Element for PleasantIconView {
    type RequestLayoutState = Style;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.refine(&self.style);

        if self.style.flex_shrink.is_none() {
            style.flex_shrink = 0.0;
        }

        let scale = window.scale_factor().max(0.5);
        let rem_size = window.rem_size();

        style.size.width = snap_length_to_device_pixels(style.size.width, rem_size, scale);
        style.size.height = snap_length_to_device_pixels(style.size.height, rem_size, scale);

        let meta = self.icon.meta();
        if style.aspect_ratio.is_none() {
            style.aspect_ratio = Some(meta.aspect_ratio());
        }

        let max_size = style_max_size_px(&style, rem_size);

        let layout_id = window.request_measured_layout(
            style.clone(),
            move |known_dimensions, available_space, _window, _cx| {
                measure_aspect_box(
                    meta.width,
                    meta.height,
                    known_dimensions,
                    available_space,
                    max_size,
                    Some(scale),
                )
            },
        );

        (layout_id, style)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let style = &*style;
        let icon = self.icon;
        let kind = self.kind_override.unwrap_or(icon.kind);
        let color_override = self.color_override;

        let rotation = self.rotation;

        style.paint(bounds, window, cx, |window, cx| {
            let rem_size = window.rem_size();
            let content = content_bounds(bounds, style, rem_size);
            let w = f32::from(content.size.width);
            let h = f32::from(content.size.height);
            if w <= 0.0 || h <= 0.0 {
                return;
            }

            let scale = window.scale_factor().max(0.5);
            let base_w_px = (w * scale).round().max(1.0) as u32;
            let base_h_px = (h * scale).round().max(1.0) as u32;
            let angle_qdeg = quantize_angle(rotation);

            let (pix_w, pix_h) = if angle_qdeg == 0 {
                (base_w_px, base_h_px)
            } else {
                let (rw, rh) = rotated_aabb_size(base_w_px as f32, base_h_px as f32, angle_qdeg);
                (rw.ceil().max(1.0) as u32, rh.ceil().max(1.0) as u32)
            };

            let paint_bounds = snap_bounds_to_device_pixels(content, pix_w, pix_h, scale);

            let meta = icon.meta();
            let needs_color = kind == IconKind::Monochrome || meta.has_current_color;
            let tint = if needs_color {
                let hsla = color_override
                    .or(style.text.color)
                    .unwrap_or_else(|| window.text_style().color);
                Some(rgba_to_bytes(Rgba::from(hsla)))
            } else {
                None
            };

            let render_image = rasterize_cached(
                icon.bytes,
                RasterParams {
                    kind,
                    base_w_px,
                    base_h_px,
                    pix_w,
                    pix_h,
                    angle_qdeg,
                    color: tint,
                },
                cx,
            );
            let corner_radii = style.corner_radii.to_pixels(rem_size);
            let _ = window.paint_image(paint_bounds, paint_bounds, corner_radii, render_image, 0, false);
        });
    }
}

#[derive(Clone, Copy)]
struct RasterParams {
    kind: IconKind,
    base_w_px: u32,
    base_h_px: u32,
    pix_w: u32,
    pix_h: u32,
    angle_qdeg: u16,
    color: Option<[u8; 4]>,
}

fn svg_meta(bytes: &'static [u8]) -> SvgMeta {
    let key = (bytes.as_ptr() as usize, bytes.len());
    if let Some(&meta) = SVG_META_CACHE.lock().expect("svg meta cache poisoned").get(&key) {
        return meta;
    }

    let has_current_color = std::str::from_utf8(bytes)
        .map(|s| s.contains("currentColor"))
        .unwrap_or(false);

    let (width, height) = Tree::from_data(bytes, &Options::default())
        .map(|t| (t.size().width(), t.size().height()))
        .unwrap_or((16.0, 16.0));

    let meta = SvgMeta {
        width,
        height,
        has_current_color,
    };

    SVG_META_CACHE
        .lock()
        .expect("svg meta cache poisoned")
        .insert(key, meta);
    meta
}

fn rgba_to_bytes(rgba: Rgba) -> [u8; 4] {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [to_u8(rgba.r), to_u8(rgba.g), to_u8(rgba.b), to_u8(rgba.a)]
}

fn rasterize_cached(
    raw_svg: &'static [u8],
    params: RasterParams,
    cx: &mut App,
) -> Arc<RenderImage> {
    let key = RasterCacheKey {
        svg_ptr: raw_svg.as_ptr() as usize,
        svg_len: raw_svg.len(),
        kind: params.kind,
        base_width_px: params.base_w_px,
        base_height_px: params.base_h_px,
        angle_qdeg: params.angle_qdeg,
        color: params.color,
    };

    {
        let cache = RASTER_CACHE.lock().expect("icon raster cache poisoned");
        if let Some(cached) = cache.get(&key) {
            return Arc::clone(cached);
        }
    }

    let rendered = rasterize_svg(raw_svg, params).unwrap_or_else(|| Arc::clone(&EMPTY_IMAGE));

    let mut evicted = Vec::new();
    let result = {
        let mut cache = RASTER_CACHE.lock().expect("icon raster cache poisoned");
        if cache.len() >= MAX_RASTER_CACHE_ENTRIES && !cache.contains_key(&key) {
            let remove_count = cache.len() / 2;
            let keys_to_remove: Vec<RasterCacheKey> =
                cache.keys().take(remove_count).copied().collect();
            for old_key in keys_to_remove {
                if let Some(img) = cache.remove(&old_key) {
                    evicted.push(img);
                }
            }
        }
        Arc::clone(cache.entry(key).or_insert(rendered))
    };

    drop_render_images(evicted, cx);
    result
}

fn rasterize_svg(raw_svg: &[u8], params: RasterParams) -> Option<Arc<RenderImage>> {
    let svg_bytes: Cow<'_, [u8]> = match (params.kind, params.color) {
        (IconKind::Colored, Some([r, g, b, a])) => {
            let svg_str = std::str::from_utf8(raw_svg).ok()?;
            let replacement = if a == 255 {
                format!("#{r:02x}{g:02x}{b:02x}")
            } else {
                let alpha = (a as f32) / 255.0;
                format!("rgba({r},{g},{b},{alpha:.3})")
            };
            Cow::Owned(svg_str.replace("currentColor", &replacement).into_bytes())
        }
        _ => Cow::Borrowed(raw_svg),
    };

    let tree = Tree::from_data(&svg_bytes, &Options::default()).ok()?;
    let svg_size = tree.size();
    if !svg_size.width().is_finite()
        || !svg_size.height().is_finite()
        || svg_size.width() <= 0.0
        || svg_size.height() <= 0.0
    {
        return None;
    }
    let sx = params.base_w_px as f32 / svg_size.width();
    let sy = params.base_h_px as f32 / svg_size.height();
    let scale = sx.min(sy);

    let transform = if params.angle_qdeg == 0 {
        let dx = ((params.pix_w as f32 - svg_size.width() * scale) * 0.5).round();
        let dy = ((params.pix_h as f32 - svg_size.height() * scale) * 0.5).round();
        Transform::from_row(scale, 0.0, 0.0, scale, dx, dy)
    } else {
        let angle_deg = params.angle_qdeg as f32 * 0.25;
        Transform::from_translate(-svg_size.width() * 0.5, -svg_size.height() * 0.5)
            .post_scale(scale, scale)
            .post_rotate(angle_deg)
            .post_translate(params.pix_w as f32 * 0.5, params.pix_h as f32 * 0.5)
    };

    let mut pixmap = Pixmap::new(params.pix_w, params.pix_h)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let mut data = pixmap.take();

    match params.kind {
        IconKind::Monochrome => {
            let [tr, tg, tb, ta] = params.color.unwrap_or([0, 0, 0, 255]);
            let ta32 = ta as u32;

            for pixel in data.as_chunks_mut::<4>().0 {
                let a = pixel[3];
                if a == 0 {
                    *pixel = [0, 0, 0, 0];
                } else {
                    let out_a = ((a as u32 * ta32 + 127) / 255) as u8;
                    *pixel = [tb, tg, tr, out_a];
                }
            }
        }
        IconKind::Colored => {
            for pixel in data.as_chunks_mut::<4>().0 {
                let a = pixel[3];
                if a == 0 {
                    *pixel = [0, 0, 0, 0];
                    continue;
                }

                let (r, g, b) = if a == 255 {
                    (pixel[0], pixel[1], pixel[2])
                } else {
                    let a32 = a as u32;
                    (
                        unpremultiply_channel(pixel[0], a32),
                        unpremultiply_channel(pixel[1], a32),
                        unpremultiply_channel(pixel[2], a32),
                    )
                };

                *pixel = [b, g, r, a];
            }
        }
    }

    render_image_from_raw(params.pix_w, params.pix_h, data)
}

define_icons! {
    monochrome {
        CHEVRON_DOWN => "chevron-down.svg",
        CHECK => "check.svg",
        ALERT_CIRCLE => "alert-circle.svg",
        CLOSE => "close.svg",
        PASSWORD_HIDE => "password-hide.svg",
        PASSWORD_REVEAL => "password-reveal.svg",
        MINUS => "minus.svg",
        SQUARE => "square.svg",
        SEARCH => "search.svg"
    }
}