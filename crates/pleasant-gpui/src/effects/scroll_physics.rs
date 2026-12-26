//! Smooth wheel interpolation and drag-to-scroll inertia physics for scrollable containers.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::effects::scroll_physics::{PleasantScrollPhysics, PleasantScrollPhysicsConfig};
//!
//! let mut physics = PleasantScrollPhysics::default();
//! let _cfg = PleasantScrollPhysicsConfig {
//!     can_scroll_x: false,
//!     can_scroll_y: true,
//!     animated_scroll: true,
//!     inertia_enabled: true,
//!     scroll_step: 20.0,
//! };
//! let _ = physics.is_pointer_down();
//! ```

use std::time::{Duration, Instant};
use gpui::*;
use crate::controls::scroll_bar::ScrollableHandle;

const SMOOTH_SCROLL_SPEED: f64 = 16.0;
const INERTIA_DECAY: f64 = 7.5;
const MIN_INERTIA_VELOCITY: f64 = 15.0;
const DRAG_THRESHOLD: f64 = 6.0;
const OFFSET_EPSILON: f64 = 0.01;
const STOP_EPSILON: f64 = 0.35;
const MAX_INERTIA_PAUSE: Duration = Duration::from_millis(100);
const CLICK_SUPPRESS_AFTER_DRAG: Duration = Duration::from_millis(50);

/// Runtime flags controlling animated wheel stepping and drag inertia.
#[derive(Clone, Copy)]
pub struct PleasantScrollPhysicsConfig {
    pub can_scroll_x: bool,
    pub can_scroll_y: bool,
    pub animated_scroll: bool,
    pub inertia_enabled: bool,
    pub scroll_step: f64,
}

/// Stateful per-container scroll physics controller integrating wheel targets and drag velocity.
#[derive(Default)]
pub struct PleasantScrollPhysics {
    target_offset: Option<(f64, f64)>,
    last_frame: Option<Instant>,
    last_external_revision: u64,
    pointer_down: bool,
    is_dragging: bool,
    last_drag_end: Option<Instant>,
    drag_start_pos: (f64, f64),
    drag_start_offset: (f64, f64),
    last_drag_pos: (f64, f64),
    last_drag_time: Option<Instant>,
    inertia_velocity: (f64, f64),
}

impl PleasantScrollPhysics {
    pub fn is_pointer_down(&self) -> bool {
        self.pointer_down
    }

    pub fn should_suppress_click(&self) -> bool {
        self.is_dragging
            || self
            .last_drag_end
            .is_some_and(|t| t.elapsed() < CLICK_SUPPRESS_AFTER_DRAG)
    }

    pub fn needs_step(&self, handle: &impl ScrollableHandle, cfg: PleasantScrollPhysicsConfig) -> bool {
        if self.last_external_revision != handle.external_revision() {
            return true;
        }
        (cfg.animated_scroll && self.target_offset.is_some())
            || (cfg.inertia_enabled
            && !self.is_dragging
            && (self.inertia_velocity.0.abs() > MIN_INERTIA_VELOCITY
            || self.inertia_velocity.1.abs() > MIN_INERTIA_VELOCITY))
    }

    pub fn step(&mut self, handle: &impl ScrollableHandle, cfg: PleasantScrollPhysicsConfig) -> bool {
        let ext_rev = handle.external_revision();
        if self.last_external_revision != ext_rev {
            self.last_external_revision = ext_rev;
            self.target_offset = None;
            self.inertia_velocity = (0.0, 0.0);
            self.last_frame = None;
            return false;
        }

        let now = Instant::now();
        let dt = self
            .last_frame
            .map(|prev| now.duration_since(prev).as_secs_f64().min(0.05))
            .unwrap_or(1.0 / 60.0);

        if cfg.animated_scroll
            && let Some((raw_tx, raw_ty)) = self.target_offset
        {
            self.last_frame = Some(now);
            let (max_x, max_y) = handle.max_offset_f64();
            let max_x = max_x.max(0.0);
            let max_y = max_y.max(0.0);
            let tx = raw_tx.clamp(-max_x, 0.0);
            let ty = raw_ty.clamp(-max_y, 0.0);
            self.target_offset = Some((tx, ty));

            let (cur_x, cur_y) = handle.offset_f64();
            let factor = 1.0 - (-SMOOTH_SCROLL_SPEED * dt).exp();
            let next_x = cur_x + (tx - cur_x) * factor;
            let next_y = cur_y + (ty - cur_y) * factor;

            if (tx - next_x).abs() < STOP_EPSILON && (ty - next_y).abs() < STOP_EPSILON {
                handle.set_offset_internal_f64(tx, ty);
                self.target_offset = None;
                self.last_frame = None;
                return false;
            }

            handle.set_offset_internal_f64(next_x, next_y);
            return true;
        }

        if cfg.inertia_enabled
            && !self.is_dragging
            && (self.inertia_velocity.0.abs() > MIN_INERTIA_VELOCITY
            || self.inertia_velocity.1.abs() > MIN_INERTIA_VELOCITY)
        {
            self.last_frame = Some(now);
            let (max_x, max_y) = handle.max_offset_f64();
            let max_x = max_x.max(0.0);
            let max_y = max_y.max(0.0);
            let (cur_x, cur_y) = handle.offset_f64();

            let raw_x = cur_x + self.inertia_velocity.0 * dt;
            let raw_y = cur_y + self.inertia_velocity.1 * dt;
            let clamped_x = raw_x.clamp(-max_x, 0.0);
            let clamped_y = raw_y.clamp(-max_y, 0.0);

            handle.set_offset_internal_f64(clamped_x, clamped_y);

            let decay = (-INERTIA_DECAY * dt).exp();
            self.inertia_velocity.0 = if (clamped_x - raw_x).abs() > 0.1 {
                0.0
            } else {
                self.inertia_velocity.0 * decay
            };
            self.inertia_velocity.1 = if (clamped_y - raw_y).abs() > 0.1 {
                0.0
            } else {
                self.inertia_velocity.1 * decay
            };

            if self.inertia_velocity.0.abs() <= MIN_INERTIA_VELOCITY
                && self.inertia_velocity.1.abs() <= MIN_INERTIA_VELOCITY
            {
                self.inertia_velocity = (0.0, 0.0);
                self.last_frame = None;
                return false;
            }
            return true;
        }

        false
    }

    pub fn apply_scroll_delta(
        &mut self,
        delta: ScrollDelta,
        handle: &impl ScrollableHandle,
        cfg: PleasantScrollPhysicsConfig,
    ) -> bool {
        self.last_external_revision = handle.external_revision();
        let (max_x, max_y) = handle.max_offset_f64();
        let max_x = max_x.max(0.0);
        let max_y = max_y.max(0.0);

        match delta {
            ScrollDelta::Lines(d) => {
                let dx = if cfg.can_scroll_x { d.x as f64 * cfg.scroll_step } else { 0.0 };
                let dy = if cfg.can_scroll_y { d.y as f64 * cfg.scroll_step } else { 0.0 };
                if dx == 0.0 && dy == 0.0 {
                    return false;
                }

                if cfg.animated_scroll {
                    let (base_x, base_y) =
                        self.target_offset.unwrap_or_else(|| handle.offset_f64());
                    let next_x = (base_x + dx).clamp(-max_x, 0.0);
                    let next_y = (base_y + dy).clamp(-max_y, 0.0);
                    if (next_x - base_x).abs() < OFFSET_EPSILON
                        && (next_y - base_y).abs() < OFFSET_EPSILON
                    {
                        return false;
                    }
                    self.target_offset = Some((next_x, next_y));
                    self.inertia_velocity = (0.0, 0.0);
                    self.last_frame.get_or_insert_with(Instant::now);
                    true
                } else {
                    self.apply_immediate(dx, dy, handle, (max_x, max_y))
                }
            }
            ScrollDelta::Pixels(d) => {
                let dx = if cfg.can_scroll_x { f32::from(d.x) as f64 } else { 0.0 };
                let dy = if cfg.can_scroll_y { f32::from(d.y) as f64 } else { 0.0 };
                if dx == 0.0 && dy == 0.0 {
                    return false;
                }
                self.apply_immediate(dx, dy, handle, (max_x, max_y))
            }
        }
    }

    fn apply_immediate(
        &mut self,
        dx: f64,
        dy: f64,
        handle: &impl ScrollableHandle,
        (max_x, max_y): (f64, f64),
    ) -> bool {
        let (cur_x, cur_y) = handle.offset_f64();
        let next_x = (cur_x + dx).clamp(-max_x, 0.0);
        let next_y = (cur_y + dy).clamp(-max_y, 0.0);
        if (next_x - cur_x).abs() < OFFSET_EPSILON && (next_y - cur_y).abs() < OFFSET_EPSILON {
            return false;
        }
        self.target_offset = None;
        self.inertia_velocity = (0.0, 0.0);
        self.last_frame = None;
        handle.set_offset_internal_f64(next_x, next_y);
        true
    }

    pub fn begin_drag(&mut self, pos: Point<Pixels>, handle: &impl ScrollableHandle) {
        let p = (f32::from(pos.x) as f64, f32::from(pos.y) as f64);
        self.last_external_revision = handle.external_revision();
        self.pointer_down = true;
        self.is_dragging = false;
        self.last_drag_end = None;
        self.drag_start_pos = p;
        self.drag_start_offset = handle.offset_f64();
        self.last_drag_pos = p;
        self.last_drag_time = Some(Instant::now());
        self.target_offset = None;
        self.inertia_velocity = (0.0, 0.0);
    }

    pub fn update_drag(
        &mut self,
        pos: Point<Pixels>,
        handle: &impl ScrollableHandle,
        cfg: PleasantScrollPhysicsConfig,
    ) -> bool {
        if !self.pointer_down {
            return false;
        }

        let px_x = f32::from(pos.x) as f64;
        let px_y = f32::from(pos.y) as f64;
        let total_dx = px_x - self.drag_start_pos.0;
        let total_dy = px_y - self.drag_start_pos.1;

        if !self.is_dragging {
            let dist = (if cfg.can_scroll_x { total_dx.abs() } else { 0.0 })
                .max(if cfg.can_scroll_y { total_dy.abs() } else { 0.0 });
            if dist < DRAG_THRESHOLD {
                return false;
            }
            self.is_dragging = true;
        }

        let now = Instant::now();
        if let Some(prev_time) = self.last_drag_time {
            let dt = now.duration_since(prev_time).as_secs_f64();
            if dt >= 0.004 {
                const MAX_INERTIA_VELOCITY: f64 = 8000.0;
                let vx = if cfg.can_scroll_x {
                    ((px_x - self.last_drag_pos.0) / dt).clamp(-MAX_INERTIA_VELOCITY, MAX_INERTIA_VELOCITY)
                } else {
                    0.0
                };
                let vy = if cfg.can_scroll_y {
                    ((px_y - self.last_drag_pos.1) / dt).clamp(-MAX_INERTIA_VELOCITY, MAX_INERTIA_VELOCITY)
                } else {
                    0.0
                };
                self.inertia_velocity.0 = self.inertia_velocity.0 * 0.4 + vx * 0.6;
                self.inertia_velocity.1 = self.inertia_velocity.1 * 0.4 + vy * 0.6;
            }
        }
        self.last_drag_pos = (px_x, px_y);
        self.last_drag_time = Some(now);

        let (max_x, max_y) = handle.max_offset_f64();
        let next_x = if cfg.can_scroll_x {
            (self.drag_start_offset.0 + total_dx).clamp(-max_x, 0.0)
        } else {
            self.drag_start_offset.0
        };
        let next_y = if cfg.can_scroll_y {
            (self.drag_start_offset.1 + total_dy).clamp(-max_y, 0.0)
        } else {
            self.drag_start_offset.1
        };

        let (cur_x, cur_y) = handle.offset_f64();
        if (next_x - cur_x).abs() >= OFFSET_EPSILON || (next_y - cur_y).abs() >= OFFSET_EPSILON {
            handle.set_offset_internal_f64(next_x, next_y);
            true
        } else {
            false
        }
    }

    pub fn end_drag(&mut self, inertia_enabled: bool) -> bool {
        if !self.pointer_down {
            return false;
        }
        let was_dragging = self.is_dragging;
        let recent_move = self
            .last_drag_time
            .map(|t| t.elapsed() < MAX_INERTIA_PAUSE)
            .unwrap_or(false);

        self.pointer_down = false;
        self.is_dragging = false;
        self.last_drag_time = None;
        if was_dragging {
            self.last_drag_end = Some(Instant::now());
        }

        let fast_enough = self.inertia_velocity.0.abs() > MIN_INERTIA_VELOCITY
            || self.inertia_velocity.1.abs() > MIN_INERTIA_VELOCITY;

        if was_dragging && inertia_enabled && recent_move && fast_enough {
            self.last_frame = Some(Instant::now());
        } else {
            self.inertia_velocity = (0.0, 0.0);
        }
        true
    }

    pub fn cancel(&mut self) -> bool {
        let was_active = self.pointer_down
            || self.is_dragging
            || self.target_offset.is_some()
            || self.inertia_velocity != (0.0, 0.0);
        if !was_active {
            return false;
        }
        self.pointer_down = false;
        self.is_dragging = false;
        self.last_drag_time = None;
        self.target_offset = None;
        self.inertia_velocity = (0.0, 0.0);
        self.last_frame = None;
        true
    }
}

pub(crate) trait HasScrollPhysics {
    fn physics(&self) -> &PleasantScrollPhysics;
    fn physics_mut(&mut self) -> &mut PleasantScrollPhysics;
}

pub(crate) fn step_scroll_physics<S: HasScrollPhysics + 'static>(
    state: &Entity<S>,
    handle: &impl ScrollableHandle,
    cfg: PleasantScrollPhysicsConfig,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if !state.read(cx).physics().needs_step(handle, cfg) {
        return false;
    }
    let needs_next = state.update(cx, |s, _| s.physics_mut().step(handle, cfg));
    if needs_next {
        window.request_animation_frame();
    }
    true
}

pub(crate) fn attach_drag_handlers<E, S, H>(
    element: E,
    state: &Entity<S>,
    handle: &H,
    inertia_enabled: bool,
) -> E
where
    E: InteractiveElement,
    S: HasScrollPhysics + 'static,
    H: ScrollableHandle,
{
    let down_state = state.clone();
    let down_handle = handle.clone();
    let up_state = state.clone();

    element
        .on_mouse_down(MouseButton::Left, move |event, _window, cx| {
            down_state.update(cx, |s, cx| {
                s.physics_mut().begin_drag(event.position, &down_handle);
                cx.notify();
            });
        })
        .on_mouse_up(MouseButton::Left, move |_event, _window, cx| {
            up_state.update(cx, |s, cx| {
                if s.physics_mut().end_drag(inertia_enabled) {
                    cx.notify();
                }
            });
        })
}

pub(crate) fn register_drag_listeners<S, H>(
    state: &Entity<S>,
    handle: &H,
    cfg: PleasantScrollPhysicsConfig,
    window: &mut Window,
    cx: &App,
) where
    S: HasScrollPhysics + 'static,
    H: ScrollableHandle,
{
    if !state.read(cx).physics().is_pointer_down() {
        return;
    }

    let move_state = state.clone();
    let move_handle = handle.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            move_state.update(cx, |s, cx| {
                if s.physics_mut().cancel() {
                    cx.notify();
                }
            });
            return;
        }
        move_state.update(cx, |s, cx| {
            if s.physics_mut().update_drag(event.position, &move_handle, cfg) {
                cx.notify();
            }
        });
    });

    let up_state = state.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _window, cx| {
        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
            return;
        }
        up_state.update(cx, |s, cx| {
            if s.physics_mut().end_drag(cfg.inertia_enabled) {
                cx.notify();
            }
        });
    });
}