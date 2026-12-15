use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Cursor;
use std::panic::Location;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use fast_image_resize::images::{Image as FirImage, ImageRef as FirImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use gpui::*;
use image::{Frame, ImageReader, RgbaImage};
use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};
use smallvec::smallvec;
use crate::utils::bounds::content_bounds;
use crate::utils::rotation::{centered_bounds, quantize_angle, rotated_aabb_size};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ImageScaleMode {
    #[default]
    Mipmap,
    Exact,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ImageKey {
    Static(usize, usize),
    Path(Arc<PathBuf>),
    Dynamic(u64),
}

#[derive(Debug, Clone)]
enum ImageSourceData {
    Static(&'static [u8]),
    Path(Arc<PathBuf>),
    Bytes { id: u64, bytes: Arc<[u8]> },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ScaledCacheKey {
    image: ImageKey,
    width_px: u32,
    height_px: u32,
    angle_qdeg: u16,
}

struct DecodedBgra {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

enum DecodeState {
    Loading,
    Ready(Arc<DecodedBgra>),
    Failed,
}

enum ScaleState {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

static NEXT_DYNAMIC_ID: AtomicU64 = AtomicU64::new(1);

static DIMENSIONS_CACHE: LazyLock<Mutex<HashMap<ImageKey, (u32, u32)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static DECODED_CACHE: LazyLock<Mutex<HashMap<ImageKey, DecodeState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static SCALED_CACHE: LazyLock<Mutex<HashMap<ScaledCacheKey, ScaleState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

thread_local! {
    static THREAD_RESIZER: RefCell<Resizer> = RefCell::new(Resizer::new());
}

#[derive(Debug, Clone)]
pub struct PleasantImage {
    data: ImageSourceData,
}

impl PleasantImage {
    pub const fn from_static(bytes: &'static [u8]) -> Self {
        Self {
            data: ImageSourceData::Static(bytes),
        }
    }

    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self {
            data: ImageSourceData::Path(Arc::new(path.into())),
        }
    }

    pub fn from_bytes(bytes: impl Into<Arc<[u8]>>) -> Self {
        let id = NEXT_DYNAMIC_ID.fetch_add(1, Ordering::Relaxed);
        Self {
            data: ImageSourceData::Bytes {
                id,
                bytes: bytes.into(),
            },
        }
    }

    fn cache_key(&self) -> ImageKey {
        match &self.data {
            ImageSourceData::Static(bytes) => {
                ImageKey::Static(bytes.as_ptr() as usize, bytes.len())
            }
            ImageSourceData::Path(path) => ImageKey::Path(Arc::clone(path)),
            ImageSourceData::Bytes { id, .. } => ImageKey::Dynamic(*id),
        }
    }

    pub fn view(&self) -> PleasantImageView {
        PleasantImageView::new(self.clone())
    }

    fn cached_or_probe_dimensions(&self) -> Option<(u32, u32)> {
        let key = self.cache_key();
        {
            let cache = DIMENSIONS_CACHE.lock().expect("dimensions cache poisoned");
            if let Some(&dims) = cache.get(&key) {
                return Some(dims);
            }
        }

        let slice = match &self.data {
            ImageSourceData::Static(b) => *b,
            ImageSourceData::Bytes { bytes, .. } => bytes.as_ref(),
            ImageSourceData::Path(_) => return None,
        };

        let dims = ImageReader::new(Cursor::new(slice))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()?;

        DIMENSIONS_CACHE
            .lock()
            .expect("dimensions cache poisoned")
            .insert(key, dims);

        Some(dims)
    }
}

impl IntoElement for PleasantImage {
    type Element = PleasantImageView;

    fn into_element(self) -> Self::Element {
        PleasantImageView::new(self)
    }
}

pub struct PleasantImageView {
    image: PleasantImage,
    style: StyleRefinement,
    scale_mode: ImageScaleMode,
    filter: FilterType,
    placeholder: Option<Hsla>,
    rotation: Option<Radians>,
}

impl PleasantImageView {
    pub fn new(image: PleasantImage) -> Self {
        Self {
            image,
            style: StyleRefinement::default(),
            scale_mode: ImageScaleMode::Mipmap,
            filter: FilterType::Lanczos3,
            placeholder: None,
            rotation: None,
        }
    }

    pub fn rotate(mut self, radians: impl Into<Radians>) -> Self {
        self.rotation = Some(radians.into());
        self
    }

    pub fn rotate_deg(mut self, degrees: f32) -> Self {
        self.rotation = Some(Radians(degrees.to_radians()));
        self
    }

    pub fn scale_mode(mut self, mode: ImageScaleMode) -> Self {
        self.scale_mode = mode;
        self
    }

    pub fn exact(mut self) -> Self {
        self.scale_mode = ImageScaleMode::Exact;
        self
    }

    pub fn filter(mut self, filter: FilterType) -> Self {
        self.filter = filter;
        self
    }

    pub fn placeholder(mut self, color: impl Into<Hsla>) -> Self {
        self.placeholder = Some(color.into());
        self
    }
}

impl Styled for PleasantImageView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for PleasantImageView {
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

        let dims = self.image.cached_or_probe_dimensions();
        let (nat_w, nat_h) = dims
            .map(|(w, h)| (w as f32, h as f32))
            .unwrap_or((16.0, 16.0));

        if style.aspect_ratio.is_none() && dims.is_some() && nat_h > 0.0 {
            style.aspect_ratio = Some(nat_w / nat_h);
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
            move |known, available, _window, _cx| {
                measure_box(nat_w, nat_h, known, available, max_w_abs, max_h_abs)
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
        let image = self.image.clone();
        let scale_mode = self.scale_mode;
        let filter = self.filter;
        let placeholder = self.placeholder;
        let rotation = self.rotation;

        style.paint(bounds, window, cx, |window, cx| {
            let rem_size = window.rem_size();
            let content = content_bounds(bounds, style, rem_size);
            if f32::from(content.size.width) <= 0.0 || f32::from(content.size.height) <= 0.0 {
                return;
            }
            let corner_radii = style.corner_radii.to_pixels(rem_size);

            let Some(src) = get_or_spawn_decode(&image, cx) else {
                paint_placeholder(window, content, corner_radii, placeholder);
                return;
            };

            let image_bounds = fit_contain(content, src.width as f32, src.height as f32);
            let scale = window.scale_factor().max(0.5);
            let target_w = (f32::from(image_bounds.size.width) * scale)
                .round()
                .max(1.0) as u32;
            let target_h = (f32::from(image_bounds.size.height) * scale)
                .round()
                .max(1.0) as u32;

            let (tex_w, tex_h) = choose_texture_size(
                src.width,
                src.height,
                target_w,
                target_h,
                scale_mode,
            );

            let angle_qdeg = quantize_angle(rotation);
            let (paint_clip, paint_img_bounds, paint_radii) = if angle_qdeg == 0 {
                (content, image_bounds, corner_radii)
            } else {
                let (rw, rh) = rotated_aabb_size(
                    f32::from(image_bounds.size.width),
                    f32::from(image_bounds.size.height),
                    angle_qdeg,
                );
                let rot_bounds = centered_bounds(image_bounds, rw, rh);
                let radii = if angle_qdeg % 360 == 0 {
                    corner_radii
                } else {
                    Corners::default()
                };
                (rot_bounds, rot_bounds, radii)
            };

            let image_key = image.cache_key();
            let render_image =
                get_or_spawn_resample(&image_key, &src, tex_w, tex_h, angle_qdeg, filter, cx);

            if let Some(render_image) = render_image {
                let _ = window.paint_image(
                    paint_clip,
                    paint_img_bounds,
                    paint_radii,
                    render_image,
                    0,
                    false,
                );
            } else {
                paint_placeholder(window, content, corner_radii, placeholder);
            }
        });
    }
}

pub fn evict_image(image: &PleasantImage, cx: &mut App) {
    let key = image.cache_key();

    DIMENSIONS_CACHE
        .lock()
        .expect("dimensions cache poisoned")
        .remove(&key);

    DECODED_CACHE
        .lock()
        .expect("decoded image cache poisoned")
        .remove(&key);

    let mut evicted = Vec::new();
    {
        let mut cache = SCALED_CACHE.lock().expect("scaled image cache poisoned");
        cache.retain(|k, state| {
            if &k.image == &key {
                if let ScaleState::Ready(img) = state {
                    evicted.push(Arc::clone(img));
                }
                false
            } else {
                true
            }
        });
    }

    if !evicted.is_empty() {
        cx.spawn(async move |cx: &mut AsyncApp| {
            let _ = cx.update(|cx| {
                for img in evicted {
                    cx.drop_image(img, None);
                }
            });
        })
            .detach();
    }
}

fn paint_placeholder(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    corner_radii: Corners<Pixels>,
    color: Option<Hsla>,
) {
    if let Some(color) = color {
        let mut quad = fill(bounds, color);
        quad.corner_radii = corner_radii;
        window.paint_quad(quad);
    }
}

fn get_or_spawn_decode(image: &PleasantImage, cx: &mut App) -> Option<Arc<DecodedBgra>> {
    let key = image.cache_key();

    {
        let mut cache = DECODED_CACHE.lock().expect("decoded image cache poisoned");
        match cache.get(&key) {
            Some(DecodeState::Ready(src)) => return Some(Arc::clone(src)),
            Some(DecodeState::Loading) | Some(DecodeState::Failed) => return None,
            None => {
                cache.insert(key.clone(), DecodeState::Loading);
            }
        }
    }

    let data = image.data.clone();

    let bg_task = cx.background_executor().spawn(async move {
        let decoded = decode_to_bgra(&data);
        let dims = decoded.as_ref().map(|s| (s.width, s.height));

        let inserted = {
            let mut cache = DECODED_CACHE.lock().expect("decoded image cache poisoned");
            if !matches!(cache.get(&key), Some(DecodeState::Loading)) {
                return false;
            }
            match decoded {
                Some(src) => {
                    cache.insert(key.clone(), DecodeState::Ready(Arc::new(src)));
                    true
                }
                None => {
                    cache.insert(key.clone(), DecodeState::Failed);
                    false
                }
            }
        };

        if inserted {
            if let Some(dims) = dims {
                DIMENSIONS_CACHE
                    .lock()
                    .expect("dimensions cache poisoned")
                    .insert(key, dims);
            }
        }
        inserted
    });

    cx.spawn(async move |cx: &mut AsyncApp| {
        if bg_task.await {
            let _ = cx.update(|cx| cx.refresh_windows());
        }
    })
        .detach();

    None
}

fn get_or_spawn_resample(
    image_key: &ImageKey,
    src: &Arc<DecodedBgra>,
    width_px: u32,
    height_px: u32,
    angle_qdeg: u16,
    filter: FilterType,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let cache_key = ScaledCacheKey {
        image: image_key.clone(),
        width_px,
        height_px,
        angle_qdeg,
    };

    let should_spawn = {
        let mut cache = SCALED_CACHE.lock().expect("scaled image cache poisoned");
        match cache.get(&cache_key) {
            Some(ScaleState::Ready(img)) => return Some(Arc::clone(img)),
            Some(ScaleState::Loading) | Some(ScaleState::Failed) => false,
            None => {
                cache.insert(cache_key.clone(), ScaleState::Loading);
                true
            }
        }
    };

    if should_spawn {
        let src = Arc::clone(src);
        let key = cache_key.clone();

        let bg_task = cx.background_executor().spawn(async move {
            let rendered = resample_bgra_simd(&src, width_px, height_px, angle_qdeg, filter);
            let mut cache = SCALED_CACHE.lock().expect("scaled image cache poisoned");

            if !matches!(cache.get(&key), Some(ScaleState::Loading)) {
                return false;
            }

            match rendered {
                Some(img) => {
                    cache.insert(key, ScaleState::Ready(img));
                    true
                }
                None => {
                    cache.insert(key, ScaleState::Failed);
                    false
                }
            }
        });

        cx.spawn(async move |cx: &mut AsyncApp| {
            if bg_task.await {
                let _ = cx.update(|cx| cx.refresh_windows());
            }
        })
            .detach();
    }

    find_best_ready_fallback(image_key, width_px, height_px, angle_qdeg)
}

fn find_best_ready_fallback(
    image_key: &ImageKey,
    target_w: u32,
    target_h: u32,
    angle_qdeg: u16,
) -> Option<Arc<RenderImage>> {
    let cache = SCALED_CACHE.lock().expect("scaled image cache poisoned");
    let target_area = (target_w as u64) * (target_h as u64);

    let mut best_larger: Option<(u64, Arc<RenderImage>)> = None;
    let mut best_smaller: Option<(u64, Arc<RenderImage>)> = None;

    for (k, state) in cache.iter() {
        if &k.image != image_key || k.angle_qdeg != angle_qdeg {
            continue;
        }
        let ScaleState::Ready(img) = state else {
            continue;
        };
        let area = (k.width_px as u64) * (k.height_px as u64);
        if area >= target_area {
            if best_larger.as_ref().is_none_or(|(a, _)| area < *a) {
                best_larger = Some((area, Arc::clone(img)));
            }
        } else if best_smaller.as_ref().is_none_or(|(a, _)| area > *a) {
            best_smaller = Some((area, Arc::clone(img)));
        }
    }

    best_larger.or(best_smaller).map(|(_, img)| img)
}

fn decode_to_bgra(data: &ImageSourceData) -> Option<DecodedBgra> {
    let dynamic = match data {
        ImageSourceData::Static(bytes) => image::load_from_memory(bytes).ok()?,
        ImageSourceData::Bytes { bytes, .. } => image::load_from_memory(bytes).ok()?,
        ImageSourceData::Path(path) => ImageReader::open(path.as_ref())
            .ok()?
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()?,
    };

    let rgba = dynamic.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut bgra = rgba.into_raw();

    for p in bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }

    Some(DecodedBgra {
        width,
        height,
        bgra,
    })
}

fn resample_bgra_simd(
    src: &DecodedBgra,
    width_px: u32,
    height_px: u32,
    angle_qdeg: u16,
    filter: FilterType,
) -> Option<Arc<RenderImage>> {
    let bgra_bytes = if width_px == src.width && height_px == src.height {
        src.bgra.clone()
    } else {
        let src_view = FirImageRef::new(src.width, src.height, &src.bgra, PixelType::U8x4).ok()?;
        let mut dst_image = FirImage::new(width_px, height_px, PixelType::U8x4);

        let options = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(filter))
            .use_alpha(true);

        THREAD_RESIZER
            .with(|cell| cell.borrow_mut().resize(&src_view, &mut dst_image, &options))
            .ok()?;

        dst_image.into_vec()
    };

    let (out_w, out_h, out_bytes) = if angle_qdeg == 0 {
        (width_px, height_px, bgra_bytes)
    } else {
        rotate_bgra(bgra_bytes, width_px, height_px, angle_qdeg)?
    };

    let rgba_image = RgbaImage::from_raw(out_w, out_h, out_bytes)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba_image)])))
}

fn choose_texture_size(
    src_w: u32,
    src_h: u32,
    target_w: u32,
    target_h: u32,
    mode: ImageScaleMode,
) -> (u32, u32) {
    if target_w >= src_w && target_h >= src_h {
        return (src_w, src_h);
    }

    match mode {
        ImageScaleMode::Exact => (target_w.min(src_w).max(1), target_h.min(src_h).max(1)),
        ImageScaleMode::Mipmap => {
            let mut w = src_w;
            let mut h = src_h;
            while w / 2 >= target_w && h / 2 >= target_h && w > 1 && h > 1 {
                w = (w / 2).max(1);
                h = (h / 2).max(1);
            }
            (w, h)
        }
    }
}

fn fit_contain(bounds: Bounds<Pixels>, src_w: f32, src_h: f32) -> Bounds<Pixels> {
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    if bw <= 0.0 || bh <= 0.0 || src_w <= 0.0 || src_h <= 0.0 {
        return bounds;
    }

    let scale = (bw / src_w).min(bh / src_h);
    let w = src_w * scale;
    let h = src_h * scale;
    let dx = (bw - w) * 0.5;
    let dy = (bh - h) * 0.5;

    Bounds::new(
        point(bounds.origin.x + px(dx), bounds.origin.y + px(dy)),
        size(px(w), px(h)),
    )
}

fn measure_box(
    nat_w: f32,
    nat_h: f32,
    known: Size<Option<Pixels>>,
    available: Size<AvailableSpace>,
    max_w_abs: Option<f32>,
    max_h_abs: Option<f32>,
) -> Size<Pixels> {
    let aspect = if nat_h > 0.0 { nat_w / nat_h } else { 1.0 };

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
                if nat_w > lw {
                    scale = scale.min((lw / nat_w).max(0.0));
                }
            }
            if let Some(lh) = limit_h {
                if nat_h > lh {
                    scale = scale.min((lh / nat_h).max(0.0));
                }
            }

            size(px(nat_w * scale), px(nat_h * scale))
        }
    }
}

fn rotate_bgra(
    mut bgra: Vec<u8>,
    w: u32,
    h: u32,
    angle_qdeg: u16,
) -> Option<(u32, u32, Vec<u8>)> {
    match angle_qdeg {
        360 => return Some((h, w, rotate_bgra_90_cw(&bgra, w, h))),
        720 => return Some((w, h, rotate_bgra_180(&bgra, w, h))),
        1080 => return Some((h, w, rotate_bgra_270_cw(&bgra, w, h))),
        _ => {}
    }

    let angle_deg = angle_qdeg as f32 * 0.25;
    let (rw, rh) = rotated_aabb_size(w as f32, h as f32, angle_qdeg);
    let out_w = rw.ceil().max(1.0) as u32;
    let out_h = rh.ceil().max(1.0) as u32;

    premultiply_bgra_in_place(&mut bgra);
    let src_ref = PixmapRef::from_bytes(&bgra, w, h)?;

    let mut dst = Pixmap::new(out_w, out_h)?;
    let transform = Transform::from_translate(-(w as f32) * 0.5, -(h as f32) * 0.5)
        .post_rotate(angle_deg)
        .post_translate(out_w as f32 * 0.5, out_h as f32 * 0.5);

    let paint = PixmapPaint {
        quality: FilterQuality::Bicubic,
        ..PixmapPaint::default()
    };
    dst.draw_pixmap(0, 0, src_ref, &paint, transform, None);

    let mut out = dst.take();
    unpremultiply_bgra_in_place(&mut out);
    Some((out_w, out_h, out))
}

fn rotate_bgra_90_cw(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut dst = vec![0u8; src.len()];
    let dst_w = h as usize;
    let src_w = w as usize;
    let src_h = h as usize;
    for y in 0..src_h {
        for x in 0..src_w {
            let si = (y * src_w + x) * 4;
            let di = (x * dst_w + (src_h - 1 - y)) * 4;
            dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    dst
}

fn rotate_bgra_180(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut dst = vec![0u8; src.len()];
    let total = (w as usize) * (h as usize);
    for i in 0..total {
        let si = i * 4;
        let di = (total - 1 - i) * 4;
        dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
    }
    dst
}

fn rotate_bgra_270_cw(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut dst = vec![0u8; src.len()];
    let dst_w = h as usize;
    let src_w = w as usize;
    let src_h = h as usize;
    for y in 0..src_h {
        for x in 0..src_w {
            let si = (y * src_w + x) * 4;
            let di = ((src_w - 1 - x) * dst_w + y) * 4;
            dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    dst
}

fn premultiply_bgra_in_place(data: &mut [u8]) {
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a == 0 {
            p[0] = 0;
            p[1] = 0;
            p[2] = 0;
        } else if a < 255 {
            p[0] = ((p[0] as u32 * a + 127) / 255) as u8;
            p[1] = ((p[1] as u32 * a + 127) / 255) as u8;
            p[2] = ((p[2] as u32 * a + 127) / 255) as u8;
        }
    }
}

fn unpremultiply_bgra_in_place(data: &mut [u8]) {
    for p in data.chunks_exact_mut(4) {
        let a = p[3];
        if a == 0 {
            p.fill(0);
        } else if a < 255 {
            let a32 = a as u32;
            p[0] = ((p[0] as u32 * 255 + a32 / 2) / a32).min(255) as u8;
            p[1] = ((p[1] as u32 * 255 + a32 / 2) / a32).min(255) as u8;
            p[2] = ((p[2] as u32 * 255 + a32 / 2) / a32).min(255) as u8;
        }
    }
}