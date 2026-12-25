use gpui::*;
use pleasant_gpui::controls::navigation::router::{BuiltRoute, PageTransition, PleasantRouter};
use crate::pages::about::{AboutEvent, AboutPage};
use crate::pages::graph::{GraphEvent, GraphPage};
use crate::pages::home::{HomeEvent, HomePage};
use crate::pages::search::{SearchEvent, SearchPage};
use crate::pages::settings::{SettingsEvent, SettingsPage};

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Home,
    Settings,
    About,
    Search,
    Graph(u64),
}

pub fn create_app_router(
    window: &mut Window,
    cx: &mut App,
) -> Entity<PleasantRouter<Route>> {
    cx.new(|cx| {
        PleasantRouter::new(
            Route::Home,
            |route, window, cx| match route {
                Route::Home => {
                    let page = cx.new(|cx| HomePage::new(window, cx));
                    let sub = cx.subscribe_in(&page, window, |router, _, event: &HomeEvent, window, cx| {
                        match event {
                            HomeEvent::OpenSettings { .. } => {
                                router.push(Route::Settings, window, cx);
                            }
                            HomeEvent::OpenAbout { .. } => {
                                router.push(Route::About, window, cx);
                            }
                            HomeEvent::OpenSearch { .. } => {
                                router.push(Route::Search, window, cx);
                            }
                        }
                    });
                    BuiltRoute::new(page).with_subscription(sub)
                }
                Route::Settings => {
                    let page = cx.new(|cx| SettingsPage::new(window, cx));
                    let sub = cx.subscribe_in(&page, window, |router, _, event: &SettingsEvent, window, cx| {
                        match event {
                            SettingsEvent::GoBack => {
                                router.pop(window, cx);
                            }
                        }
                    });
                    BuiltRoute::new(page).with_subscription(sub)
                }
                Route::About => {
                    let page = cx.new(|cx| AboutPage::new(window, cx));
                    let sub = cx.subscribe_in(&page, window, |router, _, event: &AboutEvent, window, cx| {
                        match event {
                            AboutEvent::GoBack => {
                                router.pop(window, cx);
                            }
                        }
                    });
                    BuiltRoute::new(page).with_subscription(sub)
                }
                Route::Search => {
                    let page = cx.new(|cx| SearchPage::new(window, cx));
                    let sub = cx.subscribe_in(&page, window, |router, _, event: &SearchEvent, window, cx| {
                        match event {
                            SearchEvent::GoBack => {
                                router.pop(window, cx);
                            }
                            SearchEvent::OpenGraph(instance) => {
                                router.push(Route::Graph(*instance), window, cx);
                            }
                        }
                    });
                    BuiltRoute::new(page).with_subscription(sub)
                }
                Route::Graph(instance) => {
                    let page = cx.new(|cx| GraphPage::new(*instance, window, cx));
                    let sub = cx.subscribe_in(&page, window, |router, _, event: &GraphEvent, window, cx| {
                        match event {
                            GraphEvent::GoBack => {
                                router.pop(window, cx);
                            }
                        }
                    });
                    BuiltRoute::new(page).with_subscription(sub)
                }
            },
            window,
            cx,
        )
            .with_transition(PageTransition::Slide)
    })
}