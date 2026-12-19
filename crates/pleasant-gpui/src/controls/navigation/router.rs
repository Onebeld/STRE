//! Stateful typed route stack with animated slide and fade page transitions.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::navigation::router::{BuiltRoute, PageTransition, PleasantRouter};
//!
//! #[derive(Clone, PartialEq)]
//! enum Route { Home, Settings }
//!
//! # fn create_router(window: &mut Window, cx: &mut Context<PleasantRouter<Route>>) -> PleasantRouter<Route> {
//! PleasantRouter::new(Route::Home, |route, _window, cx| {
//!     let view: AnyView = cx.new(|_| EmptyView).into();
//!     let _ = route;
//!     BuiltRoute::new(view)
//! }, window, cx)
//!     .with_transition(PageTransition::Slide)
//! # }
//! ```

use std::time::{Duration, Instant};

use gpui::*;
use crate::utils::layout::overlay_fill;

const DEFAULT_TRANSITION_DURATION: Duration = Duration::from_millis(280);

/// Navigation direction used by [`PageTransition::Slide`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SlideDirection {
    #[default]
    Forward,
    Backward,
}

/// Visual transition animation played when navigating between routes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PageTransition {
    #[default]
    Slide,
    Fade,
    None,
}

/// Event emitted by [`PleasantRouter`] after completing a route change.
#[derive(Debug, Clone, PartialEq)]
pub enum RouterEvent<R> {
    Navigated {
        route: R,
        direction: SlideDirection,
    },
}

/// Constructed route page view together with any subscriptions tied to the route lifetime.
pub struct BuiltRoute {
    pub view: AnyView,
    pub subscriptions: Vec<Subscription>,
}

impl BuiltRoute {
    pub fn new(view: impl Into<AnyView>) -> Self {
        Self {
            view: view.into(),
            subscriptions: Vec::new(),
        }
    }

    pub fn with_subscription(mut self, subscription: Subscription) -> Self {
        self.subscriptions.push(subscription);
        self
    }

    pub fn with_subscriptions(
        mut self,
        subscriptions: impl IntoIterator<Item = Subscription>,
    ) -> Self {
        self.subscriptions.extend(subscriptions);
        self
    }
}

impl From<AnyView> for BuiltRoute {
    fn from(view: AnyView) -> Self {
        Self::new(view)
    }
}

impl From<(AnyView, Subscription)> for BuiltRoute {
    fn from((view, subscription): (AnyView, Subscription)) -> Self {
        Self::new(view).with_subscription(subscription)
    }
}

impl From<(AnyView, Vec<Subscription>)> for BuiltRoute {
    fn from((view, subscriptions): (AnyView, Vec<Subscription>)) -> Self {
        Self::new(view).with_subscriptions(subscriptions)
    }
}

type RouteBuilder<R> = Box<dyn Fn(&R, &mut Window, &mut Context<PleasantRouter<R>>) -> BuiltRoute + 'static>;

/// Weak handle allowing child views to push, pop, replace, or reset routes on a [`PleasantRouter`].
pub struct RouterHandle<R: Clone + PartialEq + 'static> {
    router: WeakEntity<PleasantRouter<R>>,
}

impl<R: Clone + PartialEq + 'static> Clone for RouterHandle<R> {
    fn clone(&self) -> Self {
        Self {
            router: self.router.clone(),
        }
    }
}

impl<R: Clone + PartialEq + 'static> RouterHandle<R> {
    pub fn push(&self, route: R, window: &mut Window, cx: &mut App) {
        let _ = self.router.update(cx, |r, cx| r.push(route, window, cx));
    }

    pub fn pop(&self, window: &mut Window, cx: &mut App) -> bool {
        self.router
            .update(cx, |r, cx| r.pop(window, cx))
            .unwrap_or(false)
    }

    pub fn replace(&self, route: R, direction: SlideDirection, window: &mut Window, cx: &mut App) {
        let _ = self
            .router
            .update(cx, |r, cx| r.replace(route, direction, window, cx));
    }

    pub fn reset(&self, route: R, direction: SlideDirection, window: &mut Window, cx: &mut App) {
        let _ = self
            .router
            .update(cx, |r, cx| r.reset(route, direction, window, cx));
    }
}

/// Typed navigation controller maintaining a route history stack and transition animations.
pub struct PleasantRouter<R: Clone + PartialEq + 'static> {
    history: Vec<R>,
    active_view: AnyView,
    previous_view: Option<AnyView>,
    _subscriptions: Vec<Subscription>,
    builder: RouteBuilder<R>,
    transition: PageTransition,
    transition_duration: Duration,
    transition_started_at: Option<Instant>,
    direction: SlideDirection,
}

impl<R: Clone + PartialEq + 'static> EventEmitter<RouterEvent<R>> for PleasantRouter<R> {}

impl<R: Clone + PartialEq + 'static> PleasantRouter<R> {
    pub fn new(
        initial_route: R,
        builder: impl Fn(&R, &mut Window, &mut Context<Self>) -> BuiltRoute + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let BuiltRoute {
            view,
            subscriptions,
        } = builder(&initial_route, window, cx);

        Self {
            history: vec![initial_route],
            active_view: view,
            previous_view: None,
            _subscriptions: subscriptions,
            builder: Box::new(builder),
            transition: PageTransition::Slide,
            transition_duration: DEFAULT_TRANSITION_DURATION,
            transition_started_at: None,
            direction: SlideDirection::Forward,
        }
    }

    pub fn with_transition(mut self, transition: PageTransition) -> Self {
        self.transition = transition;
        self
    }

    pub fn with_duration(mut self, duration: Duration) -> Self {
        self.transition_duration = duration;
        self
    }

    pub fn handle(&self, cx: &Context<Self>) -> RouterHandle<R> {
        RouterHandle {
            router: cx.weak_entity(),
        }
    }

    pub fn current(&self) -> &R {
        self.history.last().expect("router history is never empty")
    }

    pub fn history(&self) -> &[R] {
        &self.history
    }

    pub fn can_go_back(&self) -> bool {
        self.history.len() > 1
    }

    pub fn push(&mut self, route: R, window: &mut Window, cx: &mut Context<Self>) {
        if self.current() == &route {
            return;
        }
        self.history.push(route.clone());
        self.apply_route(&route, SlideDirection::Forward, window, cx);
    }

    pub fn pop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.history.len() <= 1 {
            return false;
        }
        self.history.pop();
        let target = self.current().clone();
        self.apply_route(&target, SlideDirection::Backward, window, cx);
        true
    }

    pub fn replace(
        &mut self,
        route: R,
        direction: SlideDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current() == &route {
            return;
        }
        if let Some(last) = self.history.last_mut() {
            *last = route.clone();
        }
        self.apply_route(&route, direction, window, cx);
    }

    pub fn reset(
        &mut self,
        route: R,
        direction: SlideDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history.clear();
        self.history.push(route.clone());
        self.apply_route(&route, direction, window, cx);
    }

    fn apply_route(
        &mut self,
        route: &R,
        direction: SlideDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let BuiltRoute {
            view,
            subscriptions,
        } = (self.builder)(route, window, cx);

        let old_view = std::mem::replace(&mut self.active_view, view);
        self._subscriptions = subscriptions;
        self.direction = direction;

        cx.emit(RouterEvent::Navigated {
            route: route.clone(),
            direction,
        });

        if self.transition == PageTransition::None || self.transition_duration.is_zero() {
            self.previous_view = None;
            self.transition_started_at = None;
        } else {
            self.previous_view = Some(old_view);
            self.transition_started_at = Some(Instant::now());
        }

        cx.notify();
    }
}

impl<R: Clone + PartialEq + 'static> Render for PleasantRouter<R> {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let delta = if let Some(started_at) = self.transition_started_at {
            let raw = (started_at.elapsed().as_secs_f32()
                / self.transition_duration.as_secs_f32().max(1e-4))
                .clamp(0.0, 1.0);

            if raw >= 1.0 {
                self.previous_view = None;
                self.transition_started_at = None;
                None
            } else {
                window.request_animation_frame();
                Some(1.0 - (1.0 - raw).powi(5))
            }
        } else {
            None
        };

        let mut container = div().relative().size_full().overflow_hidden();

        if let (Some(prev_view), Some(delta)) = (&self.previous_view, delta) {
            let exiting = match self.transition {
                PageTransition::Slide => {
                    let offset = match self.direction {
                        SlideDirection::Forward => relative(-delta),
                        SlideDirection::Backward => relative(delta),
                    };
                    overlay_fill().left(offset).opacity(1.0 - delta * 0.6)
                }
                PageTransition::Fade => overlay_fill().opacity(1.0 - delta),
                PageTransition::None => overlay_fill(),
            }
            .child(prev_view.clone());

            container = container.child(exiting);
        }

        let entering = match (self.transition, delta) {
            (PageTransition::Slide, Some(delta)) => {
                let offset = match self.direction {
                    SlideDirection::Forward => relative(1.0 - delta),
                    SlideDirection::Backward => relative(-0.3 * (1.0 - delta)),
                };
                overlay_fill().left(offset).opacity(0.4 + 0.6 * delta)
            }
            (PageTransition::Fade, Some(delta)) => overlay_fill().opacity(delta),
            _ => overlay_fill(),
        }
        .child(self.active_view.clone());

        container.child(entering)
    }
}