//! Smooth height, slide, and opacity expand/collapse container ([`SmoothCollapse`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::effects::smooth::SmoothCollapse;
//!
//! let section = SmoothCollapse::new("details-collapse", true)
//!     .child(div().p_2().child("Revealed body"));
//! # let _ = section;
//! ```

use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::{impl_parent_element, impl_styled};
use crate::utils::rem_scale::window_rem_scale;
use crate::utils::transition::{use_bool_transition, DirectionalSpec, PleasantEasing};

const DEFAULT_DURATION: Duration = Duration::from_millis(200);
const HEIGHT_EPSILON: f32 = 0.5;

#[derive(Default)]
struct CollapseState {
    measured_height: f32,
}

/// Animates child height, vertical slide offset, and opacity when `open` toggles.
#[derive(IntoElement)]
pub struct SmoothCollapse {
    id: ElementId,
    open: bool,
    spec: DirectionalSpec,
    fade: bool,
    slide: bool,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl SmoothCollapse {
    pub fn new(id: impl Into<ElementId>, open: bool) -> Self {
        Self {
            id: id.into(),
            open,
            spec: DirectionalSpec::from((DEFAULT_DURATION, PleasantEasing::EaseOut)),
            fade: true,
            slide: true,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn duration(mut self, enter: Duration, exit: Duration) -> Self {
        self.spec.enter.duration = enter;
        self.spec.exit.duration = exit;
        self
    }

    pub fn easing(mut self, easing: PleasantEasing) -> Self {
        self.spec.enter.easing = easing;
        self.spec.exit.easing = easing;
        self
    }

    pub fn transition(mut self, spec: impl Into<DirectionalSpec>) -> Self {
        self.spec = spec.into();
        self
    }

    pub fn fade(mut self, enabled: bool) -> Self {
        self.fade = enabled;
        self
    }

    pub fn slide(mut self, enabled: bool) -> Self {
        self.slide = enabled;
        self
    }
}

impl_parent_element!(SmoothCollapse);
impl_styled!(SmoothCollapse);

impl RenderOnce for SmoothCollapse {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(
            (self.id.clone(), "smooth-collapse"),
            cx,
            |_, _| CollapseState::default(),
        );

        let progress = use_bool_transition(
            (self.id.clone(), "smooth-collapse-anim"),
            self.open,
            self.spec,
            window,
            cx,
        );

        if !self.open && progress <= 0.005 {
            return Empty.into_any_element();
        }

        let measured_height = state.read(cx).measured_height;
        let is_fully_open = self.open && progress >= 0.995;

        let measure_state = state.clone();
        let height_probe = canvas(
            move |bounds, _window, cx| {
                let h = f32::from(bounds.size.height);
                let prev = measure_state.read(cx).measured_height;
                if (h - prev).abs() > HEIGHT_EPSILON {
                    measure_state.update(cx, |s, cx| {
                        s.measured_height = h;
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
            .absolute()
            .inset_0()
            .size_full();

        let inner = div()
            .relative()
            .w_full()
            .flex_shrink_0()
            .when(self.fade && !is_fully_open, |this| this.opacity(progress))
            .when(self.slide && !is_fully_open, |this| {
                let offset_y = -(measured_height * 0.25).min(24.0 * window_rem_scale(window))
                    * (1.0 - progress);
                this.top(px(offset_y))
            })
            .child(height_probe)
            .children(self.children);

        let mut root = div()
            .id(self.id)
            .w_full()
            .flex()
            .flex_col()
            .when(!is_fully_open, |this| {
                this.overflow_hidden().h(px(measured_height * progress))
            })
            .child(inner);

        root.style().refine(&self.style);
        root.into_any_element()
    }
}