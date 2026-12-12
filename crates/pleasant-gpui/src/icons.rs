use std::borrow::Cow;
use std::collections::HashMap;
use std::panic::Location;
use std::sync::{Arc, LazyLock, Mutex};
use gpui_kit::*;
use gpui_kit::component::Icon;
use image::{Frame, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};
use smallvec::smallvec;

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
    width_px: u32,
    height_px: u32,
    color: Option<[u8; 4]>,
}

static SVG_META_CACHE: LazyLock<Mutex<HashMap<(usize, usize), SvgMeta>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static RASTER_CACHE: LazyLock<Mutex<HashMap<RasterCacheKey, Arc<RenderImage>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static EMPTY_IMAGE: LazyLock<Arc<RenderImage>> = LazyLock::new(|| {
    let rgba = RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 0]));
    Arc::new(RenderImage::new(smallvec![Frame::new(rgba)]))
});

pub fn clear_tinted_icon_cache(cx: &mut App) {
    evict_icon_cache(cx, |key| key.color.is_some());
}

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

    cx.spawn(async move |cx: &mut AsyncApp| {
        let _ = cx.update(|cx| {
            for image in evicted {
                cx.drop_image(image, None);
            }
        });
    })
        .detach();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconKind {
    Monochrome,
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
        self.width / self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PleasantIcon {
    bytes: &'static [u8],
    kind: IconKind,
}

impl PleasantIcon {
    pub const fn monochrome(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            kind: IconKind::Monochrome,
        }
    }

    pub const fn colored(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            kind: IconKind::Colored,
        }
    }

    pub const fn svg_bytes(self) -> &'static [u8] {
        self.bytes
    }

    pub const fn kind(self) -> IconKind {
        self.kind
    }

    pub fn view(self) -> PleasantIconView {
        PleasantIconView::new(self)
    }

    pub fn into_icon(self) -> Icon {
        Icon::default().data(self.bytes)
    }

    fn meta(self) -> SvgMeta {
        svg_meta(self.bytes)
    }
}

impl From<PleasantIcon> for Icon {
    fn from(icon: PleasantIcon) -> Self {
        icon.into_icon()
    }
}

impl IntoElement for PleasantIcon {
    type Element = PleasantIconView;

    fn into_element(self) -> Self::Element {
        self.view()
    }
}

pub struct PleasantIconView {
    icon: PleasantIcon,
    style: StyleRefinement,
    kind_override: Option<IconKind>,
    color_override: Option<Hsla>,
}

impl PleasantIconView {
    pub fn new(icon: PleasantIcon) -> Self {
        Self {
            icon,
            style: StyleRefinement::default(),
            kind_override: None,
            color_override: None,
        }
    }

    pub fn monochrome(mut self) -> Self {
        self.kind_override = Some(IconKind::Monochrome);
        self
    }

    pub fn colored(mut self) -> Self {
        self.kind_override = Some(IconKind::Colored);
        self
    }

    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color_override = Some(color.into());
        self
    }
}

impl Styled for PleasantIconView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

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

        let meta = self.icon.meta();
        if style.aspect_ratio.is_none() {
            style.aspect_ratio = Some(meta.aspect_ratio());
        }

        let rem_size = window.rem_size();
        let max_w_abs = match style.max_size.width {
            Length::Definite(DefiniteLength::Absolute(len)) => {
                Some(f32::from(len.to_pixels(rem_size)))
            }
            _ => None,
        };
        let max_h_abs = match style.max_size.height {
            Length::Definite(DefiniteLength::Absolute(len)) => {
                Some(f32::from(len.to_pixels(rem_size)))
            }
            _ => None,
        };

        let layout_id = window.request_measured_layout(
            style.clone(),
            move |known_dimensions, available_space, _window, _cx| {
                measure_svg(meta, known_dimensions, available_space, max_w_abs, max_h_abs)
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

        style.paint(bounds, window, cx, |window, _cx| {
            let rem_size = window.rem_size();
            let content = content_bounds(bounds, style, rem_size);
            let w = f32::from(content.size.width);
            let h = f32::from(content.size.height);
            if w <= 0.0 || h <= 0.0 {
                return;
            }

            let scale = window.scale_factor().max(0.5);
            let width_px = (w * scale).round().max(1.0) as u32;
            let height_px = (h * scale).round().max(1.0) as u32;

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

            let render_image = rasterize_cached(icon.bytes, kind, width_px, height_px, tint);
            let corner_radii = style.corner_radii.to_pixels(rem_size);
            let _ = window.paint_image(
                content,
                content,
                corner_radii,
                render_image,
                0,
                false,
            );
        });
    }
}

fn measure_svg(
    meta: SvgMeta,
    known: Size<Option<Pixels>>,
    available: Size<AvailableSpace>,
    max_w_abs: Option<f32>,
    max_h_abs: Option<f32>,
) -> Size<Pixels> {
    let aspect = meta.aspect_ratio();

    match (known.width, known.height) {
        (Some(w), Some(h)) => size(w, h),
        (Some(w), None) => size(w, px(f32::from(w) / aspect)),
        (None, Some(h)) => size(px(f32::from(h) * aspect), h),
        (None, None) => {
            let avail_w = match available.width {
                AvailableSpace::Definite(w) => Some(f32::from(w)),
                _ => None,
            };
            let avail_h = match available.height {
                AvailableSpace::Definite(h) => Some(f32::from(h)),
                _ => None,
            };

            let limit_w = match (avail_w, max_w_abs) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            let limit_h = match (avail_h, max_h_abs) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };

            let mut scale = 1.0_f32;
            if let Some(lw) = limit_w {
                if meta.width > lw {
                    scale = scale.min((lw / meta.width).max(0.0));
                }
            }
            if let Some(lh) = limit_h {
                if meta.height > lh {
                    scale = scale.min((lh / meta.height).max(0.0));
                }
            }

            size(px(meta.width * scale), px(meta.height * scale))
        }
    }
}

fn content_bounds(bounds: Bounds<Pixels>, style: &Style, rem_size: Pixels) -> Bounds<Pixels> {
    let parent_w = bounds.size.width.into();
    let parent_h = bounds.size.height.into();

    let left = style.border_widths.left.to_pixels(rem_size)
        + style.padding.left.to_pixels(parent_w, rem_size);
    let right = style.border_widths.right.to_pixels(rem_size)
        + style.padding.right.to_pixels(parent_w, rem_size);
    let top = style.border_widths.top.to_pixels(rem_size)
        + style.padding.top.to_pixels(parent_h, rem_size);
    let bottom = style.border_widths.bottom.to_pixels(rem_size)
        + style.padding.bottom.to_pixels(parent_h, rem_size);

    Bounds::new(
        point(bounds.origin.x + left, bounds.origin.y + top),
        size(
            (bounds.size.width - left - right).max(px(0.0)),
            (bounds.size.height - top - bottom).max(px(0.0)),
        ),
    )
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
    kind: IconKind,
    width_px: u32,
    height_px: u32,
    color: Option<[u8; 4]>,
) -> Arc<RenderImage> {
    let key = RasterCacheKey {
        svg_ptr: raw_svg.as_ptr() as usize,
        svg_len: raw_svg.len(),
        kind,
        width_px,
        height_px,
        color,
    };

    {
        let cache = RASTER_CACHE.lock().expect("icon raster cache poisoned");
        if let Some(cached) = cache.get(&key) {
            return Arc::clone(cached);
        }
    }

    let rendered = rasterize_svg(raw_svg, kind, width_px, height_px, color)
        .unwrap_or_else(|| Arc::clone(&EMPTY_IMAGE));

    let mut cache = RASTER_CACHE.lock().expect("icon raster cache poisoned");
    Arc::clone(cache.entry(key).or_insert(rendered))
}

fn rasterize_svg(
    raw_svg: &[u8],
    kind: IconKind,
    width_px: u32,
    height_px: u32,
    color: Option<[u8; 4]>,
) -> Option<Arc<RenderImage>> {
    let svg_bytes: Cow<'_, [u8]> = match (kind, color) {
        (IconKind::Colored, Some([r, g, b, _])) => {
            let svg_str = std::str::from_utf8(raw_svg).ok()?;
            let hex = format!("#{r:02x}{g:02x}{b:02x}");
            Cow::Owned(svg_str.replace("currentColor", &hex).into_bytes())
        }
        _ => Cow::Borrowed(raw_svg),
    };

    let tree = Tree::from_data(&svg_bytes, &Options::default()).ok()?;
    let svg_size = tree.size();

    let sx = width_px as f32 / svg_size.width();
    let sy = height_px as f32 / svg_size.height();
    let scale = sx.min(sy);
    let dx = ((width_px as f32 - svg_size.width() * scale) * 0.5).round();
    let dy = ((height_px as f32 - svg_size.height() * scale) * 0.5).round();

    let transform = Transform::from_row(scale, 0.0, 0.0, scale, dx, dy);

    let mut pixmap = Pixmap::new(width_px, height_px)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let mut data = pixmap.take();

    match kind {
        IconKind::Monochrome => {
            let [tr, tg, tb, ta] = color.unwrap_or([0, 0, 0, 255]);
            let ta32 = ta as u32;

            for pixel in data.chunks_exact_mut(4) {
                let a = pixel[3];
                if a == 0 {
                    pixel.fill(0);
                } else {
                    let out_a = ((a as u32 * ta32 + 127) / 255) as u8;
                    pixel[0] = tb;
                    pixel[1] = tg;
                    pixel[2] = tr;
                    pixel[3] = out_a;
                }
            }
        }
        IconKind::Colored => {
            for pixel in data.chunks_exact_mut(4) {
                let a = pixel[3];
                if a == 0 {
                    pixel.fill(0);
                    continue;
                }

                let (r, g, b) = if a == 255 {
                    (pixel[0], pixel[1], pixel[2])
                } else {
                    let a32 = a as u32;
                    let unpremul = |c: u8| -> u8 {
                        ((c as u32 * 255 + a32 / 2) / a32).min(255) as u8
                    };
                    (unpremul(pixel[0]), unpremul(pixel[1]), unpremul(pixel[2]))
                };

                pixel[0] = b;
                pixel[1] = g;
                pixel[2] = r;
                pixel[3] = a;
            }
        }
    }

    let rgba_image = RgbaImage::from_raw(width_px, height_px, data)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba_image)])))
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
        SQUARE => "square.svg"
    }
}