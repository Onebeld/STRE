use std::time::Duration;
use gpui_kit::*;
use crate::pages::home::{HomeEvent, HomePage};
use crate::pages::settings::{SettingsEvent, SettingsPage};

const TRANSITION_DURATION: Duration = Duration::from_millis(280);

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Home,
    Settings
}

#[derive(Clone, Copy, PartialEq)]
pub enum SlideDirection {
    Forward,
    Backward
}

pub struct RouterApp {
    active_view: AnyView,
    previous_view: Option<AnyView>,
    _subscription: Subscription,

    transition_id: usize,
    direction: SlideDirection
}

impl RouterApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (active_view, _subscription) = Self::build_route(Route::Home, cx);
        Self {
            active_view,
            previous_view: None,
            _subscription,
            transition_id: 0,
            direction: SlideDirection::Forward
        }
    }

    pub fn navigate(&mut self, route: Route, direction: SlideDirection, cx: &mut Context<Self>) {
        let (next_view, subscription) = Self::build_route(route, cx);

        let old_view = std::mem::replace(&mut self.active_view, next_view);

        self.previous_view = Some(old_view);
        self._subscription = subscription;
        self.direction = direction;

        self.transition_id = self.transition_id.wrapping_add(1);

        let current_transition = self.transition_id;

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TRANSITION_DURATION).await;
            let _ = this.update(cx, |router, cx| {
                if router.transition_id == current_transition {
                    router.previous_view = None;
                    cx.notify();
                }
            });
        })
            .detach();

        cx.notify();
    }

    fn build_route(route: Route, cx: &mut Context<Self>) -> (AnyView, Subscription) {
        match route {
            Route::Home => {
                let page = cx.new(|_| HomePage::new());
                let sub = cx.subscribe(&page, |this, _, event: &HomeEvent, cx| match event {
                    HomeEvent::OpenDetails { .. } => {
                        this.navigate(
                            Route::Settings {},
                            SlideDirection::Forward,
                            cx,
                        );
                    }
                });
                (page.into(), sub)
            }
            Route::Settings => {
                let page = cx.new(|_| SettingsPage::new());
                let sub = cx.subscribe(&page, |this, _, event: &SettingsEvent, cx| match event {
                    SettingsEvent::GoBack => {
                        this.navigate(
                            Route::Home,
                            SlideDirection::Backward,
                            cx
                        );
                    }
                });
                (page.into(), sub)
            }
        }
    }
}

impl Render for RouterApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let direction = self.direction;
        let transition_id = self.transition_id;

        let mut container = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(rgb(0x111827));

        if let Some(prev_view) = &self.previous_view {
            let exiting_layer = div()
                .absolute()
                .inset_0()
                .size_full()
                .child(prev_view.clone())
                .with_animation(
                    ("page-exit", transition_id),
                    Animation::new(TRANSITION_DURATION).with_easing(ease_out_quint()),
                    move |el, delta| {
                        let offset = match direction {
                            SlideDirection::Forward => relative(-0.3 * delta),
                            SlideDirection::Backward => relative(1.0 * delta),
                        };
                        el.left(offset).opacity(1.0 - delta * 0.6)
                    },
                );

            container = container.child(exiting_layer);
        }

        let entering_layer = if self.previous_view.is_some() {
            div()
                .absolute()
                .inset_0()
                .size_full()
                .child(self.active_view.clone())
                .with_animation(
                    ("page-enter", transition_id),
                    Animation::new(TRANSITION_DURATION).with_easing(ease_out_quint()),
                    move |el, delta| {
                        let offset = match direction {
                            SlideDirection::Forward => relative(1.0 - delta),
                            SlideDirection::Backward => relative(-0.3 * (1.0 - delta))
                        };
                        el.left(offset).opacity(0.4 + 0.6 * delta)
                    },
                )
                .into_any_element()
        } else {
            div()
                .size_full()
                .child(self.active_view.clone())
                .into_any_element()
        };

        container.child(entering_layer)
    }
}