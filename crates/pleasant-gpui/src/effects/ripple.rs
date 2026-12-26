//! Material/Fluent radial ripple effect triggered on left mouse press.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::effects::ripple::{RippleConfig, RippleExt};
//! use pleasant_gpui::utils::rem_scale::spx;
//!
//! # fn attach(window: &mut Window, cx: &mut App) -> Stateful<Div> {
//! div()
//!     .id("tile")
//!     .rounded(spx(8.0))
//!     .with_ripple("tile-ripple", RippleConfig::new(hsla(0.0, 0.0, 1.0, 1.0)), window, cx)
//! # }
//! ```

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::time::{Duration, Instant};
use gpui::*;
use crate::constants::ROUNDED_CONTROL_CORNER_RADIUS;
use crate::utils::elements::ElementIdExt;
use crate::utils::rem_scale::spx;
use crate::utils::transition::PleasantEasing;

const CIRCLE_SEGMENTS: usize = 48;
const CORNER_STEPS: usize = 8;
const MAX_ACTIVE_RIPPLES: usize = 6;
const MIN_LAYER_ALPHA: f32 = 2.0 / 255.0;

/// Visual and timing configuration for a ripple animation.
#[derive(Clone, Copy)]
pub struct RippleConfig {
    pub color: Hsla,
    pub corner_radius: AbsoluteLength,
    pub max_alpha: f32,
    pub expand_duration: Duration,
    pub fade_duration: Duration,
    pub feather_layers: usize,
    pub feather_ratio: f32,
}

impl RippleConfig {
    pub fn new(color: impl Into<Hsla>) -> Self {
        Self {
            color: color.into(),
            corner_radius: AbsoluteLength::Rems(spx(0.0)),
            max_alpha: 0.28,
            expand_duration: Duration::from_millis(380),
            fade_duration: Duration::from_millis(260),
            feather_layers: 6,
            feather_ratio: 0.35,
        }
    }

    pub fn pill(mut self) -> Self {
        self.corner_radius = ROUNDED_CONTROL_CORNER_RADIUS.into();
        self
    }

    pub fn corner_radius(mut self, radius: impl Into<AbsoluteLength>) -> Self {
        self.corner_radius = radius.into();
        self
    }

    pub fn max_alpha(mut self, alpha: f32) -> Self {
        self.max_alpha = alpha;
        self
    }

    pub fn expand_duration(mut self, duration: Duration) -> Self {
        self.expand_duration = duration;
        self
    }

    pub fn fade_duration(mut self, duration: Duration) -> Self {
        self.fade_duration = duration;
        self
    }
}

#[derive(Clone, Copy, Default)]
struct RippleRadii {
    tl: f32,
    tr: f32,
    br: f32,
    bl: f32,
}

impl RippleRadii {
    fn from_style(
        style: &StyleRefinement,
        fallback_corner_radius: AbsoluteLength,
        rem_size: Pixels,
    ) -> Self {
        let fallback_px = f32::from(fallback_corner_radius.to_pixels(rem_size));
        let to_f32 = |opt: Option<AbsoluteLength>| {
            opt.map(|len| f32::from(len.to_pixels(rem_size)))
                .unwrap_or(fallback_px)
        };
        let cr = &style.corner_radii;
        Self {
            tl: to_f32(cr.top_left),
            tr: to_f32(cr.top_right),
            br: to_f32(cr.bottom_right),
            bl: to_f32(cr.bottom_left),
        }
    }

    fn clamped(self, w: f32, h: f32) -> Self {
        let cap = w.min(h).max(0.0);
        let mut tl = self.tl.clamp(0.0, cap);
        let mut tr = self.tr.clamp(0.0, cap);
        let mut br = self.br.clamp(0.0, cap);
        let mut bl = self.bl.clamp(0.0, cap);

        let scale = [
            if tl + tr > 0.0 { w / (tl + tr) } else { 1.0 },
            if bl + br > 0.0 { w / (bl + br) } else { 1.0 },
            if tl + bl > 0.0 { h / (tl + bl) } else { 1.0 },
            if tr + br > 0.0 { h / (tr + br) } else { 1.0 },
        ]
            .into_iter()
            .fold(1.0_f32, f32::min);

        tl *= scale;
        tr *= scale;
        br *= scale;
        bl *= scale;

        Self { tl, tr, br, bl }
    }

    fn approx_eq(self, other: Self) -> bool {
        (self.tl - other.tl).abs() <= 0.01
            && (self.tr - other.tr).abs() <= 0.01
            && (self.br - other.br).abs() <= 0.01
            && (self.bl - other.bl).abs() <= 0.01
    }
}

struct CachedRays {
    bounds: Bounds<Pixels>,
    radii: RippleRadii,
    ox: f32,
    oy: f32,
    max_ray_dist: f32,
    rays: Vec<(f32, f32, f32)>, // (dx, dy, max_d)
}

struct Ripple {
    position: Point<Pixels>,
    started_at: Instant,
    released_at: Option<Instant>,
    cached_rays: Option<CachedRays>,
}

#[derive(Default)]
struct RippleState {
    ripples: Vec<Ripple>,
}

/// Attaches radial pointer-down ripple rendering to any styled interactive container element.
pub trait RippleExt: Sized {
    /// Instruments `self` with click-point ripple waves using `config`.
    fn with_ripple(
        self,
        id: impl Into<ElementId>,
        config: RippleConfig,
        window: &mut Window,
        cx: &mut App,
    ) -> Self;
}

/// Convenience extension wrapping arbitrary `IntoElement` values inside a ripple-enabled [`Div`].
pub trait RippleOverlayExt: Sized + IntoElement {
    /// Wraps `self` in a flex [`Div`] and attaches [`RippleExt::with_ripple`].
    fn with_ripple_overlay(
        self,
        id: impl Into<ElementId>,
        config: RippleConfig,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        div()
            .flex()
            .child(self)
            .with_ripple(id, config, window, cx)
    }
}

impl<E: IntoElement> RippleOverlayExt for E {}

impl<E> RippleExt for E
where
    E: Styled + InteractiveElement + ParentElement,
{
    fn with_ripple(
        mut self,
        id: impl Into<ElementId>,
        config: RippleConfig,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let raw_radii =
            RippleRadii::from_style(self.style(), config.corner_radius, window.rem_size());

        let id = id.into();
        let state = window.use_keyed_state(id.with_suffix("ripple-state"), cx, |_, _| {
            RippleState::default()
        });

        let has_ripples = !state.read(cx).ripples.is_empty();

        let down_state = state.clone();
        let up_state = state.clone();
        let up_out_state = state.clone();

        let mut element = self
            .relative()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, move |event, _window, cx| {
                down_state.update(cx, |s, cx| {
                    if s.ripples.len() >= MAX_ACTIVE_RIPPLES {
                        s.ripples.remove(0);
                    }
                    s.ripples.push(Ripple {
                        position: event.position,
                        started_at: Instant::now(),
                        released_at: None,
                        cached_rays: None,
                    });
                    cx.notify();
                });
            })
            .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                release_ripples(&up_state, cx);
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                release_ripples(&up_out_state, cx);
            });

        if has_ripples {
            let paint_state = state;
            let ripple_layer = canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    let now = Instant::now();
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w <= 0.0 || h <= 0.0 {
                        return;
                    }
                    let radii = raw_radii.clamped(w, h);

                    let needs_next_frame = paint_state.update(cx, |s, _| {
                        s.ripples.retain(|r| {
                            let expand_done =
                                now.duration_since(r.started_at) >= config.expand_duration;
                            let fade_done = r
                                .released_at
                                .map(|t| now.duration_since(t) >= config.fade_duration)
                                .unwrap_or(false);
                            !(expand_done && fade_done)
                        });

                        if s.ripples.is_empty() {
                            return false;
                        }

                        let mut animating = false;
                        let feather_ratio = config.feather_ratio.clamp(0.0, 0.95);
                        let feather_scale = 1.0 / (1.0 - feather_ratio).max(0.1);
                        let expand_secs = config.expand_duration.as_secs_f32().max(1e-4);
                        let fade_secs = config.fade_duration.as_secs_f32().max(1e-4);

                        for r in &mut s.ripples {
                            let elapsed_expand = now.duration_since(r.started_at);
                            if elapsed_expand < config.expand_duration || r.released_at.is_some() {
                                animating = true;
                            }

                            let dx = (r.position.x - bounds.left())
                                .abs()
                                .max((r.position.x - bounds.right()).abs());
                            let dy = (r.position.y - bounds.top())
                                .abs()
                                .max((r.position.y - bounds.bottom()).abs());
                            let base_radius = f32::from(dx).hypot(f32::from(dy));
                            let max_radius = base_radius * feather_scale + 16.0;

                            let t_expand =
                                (elapsed_expand.as_secs_f32() / expand_secs).clamp(0.0, 1.0);
                            let eased_expand = PleasantEasing::EaseOutCubic.apply(t_expand);
                            let radius = max_radius * eased_expand;

                            let fade_in = (t_expand / 0.18).clamp(0.0, 1.0);
                            let fade_out = match r.released_at {
                                Some(released) => {
                                    let t_fade = (now.duration_since(released).as_secs_f32()
                                        / fade_secs)
                                        .clamp(0.0, 1.0);
                                    1.0 - t_fade * t_fade
                                }
                                None => 1.0,
                            };

                            let alpha = config.max_alpha * fade_in * fade_out;
                            if radius <= 1.0 || alpha <= 0.001 {
                                continue;
                            }

                            let needs_rebuild = r
                                .cached_rays
                                .as_ref()
                                .map(|c| c.bounds != bounds || !c.radii.approx_eq(radii))
                                .unwrap_or(true);
                            if needs_rebuild {
                                r.cached_rays =
                                    Some(build_cached_rays(r.position, bounds, radii));
                            }

                            if let Some(ref cached) = r.cached_rays {
                                paint_cached_ripple(window, cached, config, radius, alpha);
                            }
                        }

                        animating
                    });

                    if needs_next_frame {
                        window.request_animation_frame();
                    }
                },
            )
                .absolute()
                .inset_0()
                .size_full();

            element = element.child(ripple_layer);
        }

        element
    }
}

fn release_ripples(state: &gpui::Entity<RippleState>, cx: &mut App) {
    let has_unreleased = state
        .read(cx)
        .ripples
        .iter()
        .any(|r| r.released_at.is_none());
    if !has_unreleased {
        return;
    }

    state.update(cx, |s, cx| {
        let now = Instant::now();
        for r in &mut s.ripples {
            if r.released_at.is_none() {
                r.released_at = Some(now);
            }
        }
        cx.notify();
    });
}

fn build_cached_rays(origin: Point<Pixels>, bounds: Bounds<Pixels>, radii: RippleRadii) -> CachedRays {
    let left = f32::from(bounds.left());
    let right = f32::from(bounds.right());
    let top = f32::from(bounds.top());
    let bottom = f32::from(bounds.bottom());
    let (ox, oy) = clamp_to_rounded_rect(origin, bounds, radii);

    let mut rays = Vec::with_capacity(CIRCLE_SEGMENTS + 4 * (CORNER_STEPS + 1));

    for i in 0..CIRCLE_SEGMENTS {
        let angle = -PI + (i as f32 / CIRCLE_SEGMENTS as f32) * TAU;
        let (dy, dx) = angle.sin_cos();
        let max_d = ray_to_rounded_rect(ox, oy, dx, dy, bounds, radii);
        rays.push((angle, dx, dy, max_d));
    }

    let corners = [
        (radii.br, right - radii.br, bottom - radii.br, 0.0, FRAC_PI_2, right, bottom),
        (radii.bl, left + radii.bl, bottom - radii.bl, FRAC_PI_2, PI, left, bottom),
        (radii.tl, left + radii.tl, top + radii.tl, PI, 3.0 * FRAC_PI_2, left, top),
        (radii.tr, right - radii.tr, top + radii.tr, 3.0 * FRAC_PI_2, TAU, right, top),
    ];

    for (r, cx, cy, start, end, sx, sy) in corners {
        if r <= 0.01 {
            push_boundary_ray(&mut rays, ox, oy, sx, sy);
        } else {
            for step in 0..=CORNER_STEPS {
                let t = step as f32 / CORNER_STEPS as f32;
                let a = start + (end - start) * t;
                let (sin_a, cos_a) = a.sin_cos();
                push_boundary_ray(&mut rays, ox, oy, cx + r * cos_a, cy + r * sin_a);
            }
        }
    }

    rays.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    rays.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4);

    let max_ray_dist = rays.iter().map(|r| r.3).fold(0.0_f32, f32::max);

    CachedRays {
        bounds,
        radii,
        ox,
        oy,
        max_ray_dist,
        rays: rays.into_iter().map(|(_, dx, dy, d)| (dx, dy, d)).collect(),
    }
}

fn clamp_to_rounded_rect(p: Point<Pixels>, bounds: Bounds<Pixels>, radii: RippleRadii) -> (f32, f32) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let eps = 0.01_f32.min(w * 0.25).min(h * 0.25);

    let left = f32::from(bounds.left()) + eps;
    let right = f32::from(bounds.right()) - eps;
    let top = f32::from(bounds.top()) + eps;
    let bottom = f32::from(bounds.bottom()) - eps;

    let mut x = f32::from(p.x).clamp(left, right);
    let mut y = f32::from(p.y).clamp(top, bottom);

    let tl = (radii.tl - eps).max(0.0);
    let tr = (radii.tr - eps).max(0.0);
    let br = (radii.br - eps).max(0.0);
    let bl = (radii.bl - eps).max(0.0);

    let corner = if tl > 0.0 && x < left + tl && y < top + tl {
        Some((left + tl, top + tl, tl))
    } else if tr > 0.0 && x > right - tr && y < top + tr {
        Some((right - tr, top + tr, tr))
    } else if br > 0.0 && x > right - br && y > bottom - br {
        Some((right - br, bottom - br, br))
    } else if bl > 0.0 && x < left + bl && y > bottom - bl {
        Some((left + bl, bottom - bl, bl))
    } else {
        None
    };

    if let Some((cx, cy, r)) = corner {
        let dx = x - cx;
        let dy = y - cy;
        let dist = dx.hypot(dy);
        if dist > r {
            x = cx + dx * (r / dist);
            y = cy + dy * (r / dist);
        }
    }

    (x, y)
}

fn paint_cached_ripple(
    window: &mut Window,
    cached: &CachedRays,
    config: RippleConfig,
    radius: f32,
    alpha: f32,
) {
    let effective_alpha = (config.color.a * alpha).clamp(0.0, 1.0);
    if effective_alpha < 0.5 / 255.0 {
        return;
    }

    let inner_r = radius * (1.0 - config.feather_ratio);

    let layers = if inner_r >= cached.max_ray_dist {
        1
    } else {
        let max_layers = config.feather_layers.max(1);
        ((effective_alpha / MIN_LAYER_ALPHA).floor() as usize).clamp(1, max_layers)
    };

    let layer_alpha = effective_alpha / layers as f32;
    let paint_color = Hsla {
        a: layer_alpha,
        ..config.color
    };

    let feather_ratio = config.feather_ratio.clamp(0.0, 0.95);
    for layer in 0..layers {
        let frac = if layers > 1 {
            layer as f32 / (layers - 1) as f32
        } else {
            0.0
        };
        let ring_r = (radius * (1.0 - feather_ratio * frac)).max(0.0);

        let mut builder = PathBuilder::fill();
        for (i, &(dx, dy, max_d)) in cached.rays.iter().enumerate() {
            let d = ring_r.min(max_d);
            let pt = point(px(cached.ox + dx * d), px(cached.oy + dy * d));
            if i == 0 {
                builder.move_to(pt);
            } else {
                builder.line_to(pt);
            }
        }
        builder.close();

        if let Ok(path) = builder.build() {
            window.paint_path(path, paint_color);
        }
    }
}

fn ray_to_rounded_rect(
    ox: f32,
    oy: f32,
    dx: f32,
    dy: f32,
    bounds: Bounds<Pixels>,
    radii: RippleRadii,
) -> f32 {
    let left = f32::from(bounds.left());
    let right = f32::from(bounds.right());
    let top = f32::from(bounds.top());
    let bottom = f32::from(bounds.bottom());

    let tx = if dx > 1e-6 {
        (right - ox) / dx
    } else if dx < -1e-6 {
        (left - ox) / dx
    } else {
        f32::INFINITY
    };

    let ty = if dy > 1e-6 {
        (bottom - oy) / dy
    } else if dy < -1e-6 {
        (top - oy) / dy
    } else {
        f32::INFINITY
    };

    let t_box = tx.min(ty).max(0.0);
    let hx = ox + t_box * dx;
    let hy = oy + t_box * dy;

    let corner = if radii.tl > 0.0 && hx < left + radii.tl && hy < top + radii.tl {
        Some((left + radii.tl, top + radii.tl, radii.tl))
    } else if radii.tr > 0.0 && hx > right - radii.tr && hy < top + radii.tr {
        Some((right - radii.tr, top + radii.tr, radii.tr))
    } else if radii.br > 0.0 && hx > right - radii.br && hy > bottom - radii.br {
        Some((right - radii.br, bottom - radii.br, radii.br))
    } else if radii.bl > 0.0 && hx < left + radii.bl && hy > bottom - radii.bl {
        Some((left + radii.bl, bottom - radii.bl, radii.bl))
    } else {
        None
    };

    if let Some((cx, cy, r)) = corner {
        let mx = ox - cx;
        let my = oy - cy;
        let b = mx * dx + my * dy;
        let c = mx * mx + my * my - r * r;
        let disc = (b * b - c).max(0.0);
        let t_circle = (-b + disc.sqrt()).max(0.0);
        return t_circle.min(t_box);
    }

    t_box
}

fn push_boundary_ray(rays: &mut Vec<(f32, f32, f32, f32)>, ox: f32, oy: f32, bx: f32, by: f32) {
    let vx = bx - ox;
    let vy = by - oy;
    let dist = vx.hypot(vy);
    if dist > 1e-4 {
        let dx = vx / dist;
        let dy = vy / dist;
        rays.push((dy.atan2(dx), dx, dy, dist));
    }
}