use std::sync::{Arc, Mutex, MutexGuard};
use gpui::*;
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use crate::utils::rotation::snap_px;

pub(crate) fn lock_cache<'a, T>(mutex: &'a Mutex<T>, label: &str) -> MutexGuard<'a, T> {
    mutex.lock().unwrap_or_else(|poisoned| {
        log::warn!("{label} mutex poisoned; recovering cached state");
        poisoned.into_inner()
    })
}

pub(crate) fn style_max_size_px(style: &Style, rem_size: Pixels) -> (Option<f32>, Option<f32>) {
    let extract = |len: Length| match len {
        Length::Definite(DefiniteLength::Absolute(abs)) => Some(f32::from(abs.to_pixels(rem_size))),
        _ => None,
    };
    (extract(style.max_size.width), extract(style.max_size.height))
}

pub(crate) fn measure_aspect_box(
    nat_w: f32,
    nat_h: f32,
    known: Size<Option<Pixels>>,
    available: Size<AvailableSpace>,
    max_size: (Option<f32>, Option<f32>),
    snap_scale: Option<f32>,
) -> Size<Pixels> {
    let aspect = if nat_w > 0.0 && nat_h > 0.0 {
        nat_w / nat_h
    } else {
        1.0
    };
    let finish = |val: f32, clamp_min: bool| -> Pixels {
        match snap_scale {
            Some(scale) => {
                let snapped = snap_px(val, scale);
                px(if clamp_min { snapped.max(1.0 / scale) } else { snapped })
            }
            None => px(val),
        }
    };

    match (known.width, known.height) {
        (Some(w), Some(h)) => size(w, h),
        (Some(w), None) => size(w, finish(f32::from(w) / aspect, true)),
        (None, Some(h)) => size(finish(f32::from(h) * aspect, true), h),
        (None, None) => {
            let avail_w = match available.width {
                AvailableSpace::Definite(w) => Some(f32::from(w)),
                _ => None,
            };
            let avail_h = match available.height {
                AvailableSpace::Definite(h) => Some(f32::from(h)),
                _ => None,
            };

            let limit = |avail: Option<f32>, max_abs: Option<f32>| match (avail, max_abs) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };

            let mut fit_scale = 1.0_f32;
            if let Some(lw) = limit(avail_w, max_size.0)
                && nat_w > lw
                && nat_w > 0.0
            {
                fit_scale = fit_scale.min((lw / nat_w).max(0.0));
            }
            if let Some(lh) = limit(avail_h, max_size.1)
                && nat_h > lh
                && nat_h > 0.0
            {
                fit_scale = fit_scale.min((lh / nat_h).max(0.0));
            }

            size(
                finish(nat_w * fit_scale, false),
                finish(nat_h * fit_scale, false),
            )
        }
    }
}

pub(crate) fn drop_render_images(evicted: Vec<Arc<RenderImage>>, cx: &mut App) {
    if evicted.is_empty() {
        return;
    }
    cx.spawn(async move |cx: &mut AsyncApp| {
        cx.update(|cx| {
            for image in evicted {
                cx.drop_image(image, None);
            }
        });
    })
        .detach();
}

pub(crate) fn render_image_from_raw(
    width: u32,
    height: u32,
    bytes: Vec<u8>,
) -> Option<Arc<RenderImage>> {
    let rgba_image = RgbaImage::from_raw(width, height, bytes)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba_image)])))
}

#[inline]
pub(crate) fn unpremultiply_channel(c: u8, a32: u32) -> u8 {
    ((c as u32 * 255 + a32 / 2) / a32).min(255) as u8
}

#[cfg(test)]
mod tests {
    use gpui::{px, size, AvailableSpace};
    use super::{measure_aspect_box, unpremultiply_channel};

    #[test]
    fn measure_aspect_box_handles_known_and_constrained_sizes() {
        let free = measure_aspect_box(
            200.0,
            100.0,
            size(None, None),
            size(AvailableSpace::MinContent, AvailableSpace::MinContent),
            (None, None),
            None,
        );
        assert_eq!(free, size(px(200.0), px(100.0)));

        let by_width = measure_aspect_box(
            200.0,
            100.0,
            size(Some(px(100.0)), None),
            size(AvailableSpace::MinContent, AvailableSpace::MinContent),
            (None, None),
            None,
        );
        assert_eq!(by_width, size(px(100.0), px(50.0)));

        let capped = measure_aspect_box(
            200.0,
            100.0,
            size(None, None),
            size(AvailableSpace::Definite(px(120.0)), AvailableSpace::Definite(px(80.0))),
            (Some(100.0), None),
            None,
        );
        assert_eq!(capped, size(px(100.0), px(50.0)));

        let snapped = measure_aspect_box(
            15.2,
            15.2,
            size(None, None),
            size(AvailableSpace::MinContent, AvailableSpace::MinContent),
            (None, None),
            Some(2.0),
        );
        assert_eq!(snapped, size(px(15.0), px(15.0)));
    }

    #[test]
    fn unpremultiply_channel_restores_expected_values() {
        assert_eq!(unpremultiply_channel(128, 128), 255);
        assert_eq!(unpremultiply_channel(64, 128), 128);
    }
}
