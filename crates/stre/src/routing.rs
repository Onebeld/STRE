use gpui_kit::*;
use pleasant_gpui::controls::navigation::router::{BuiltRoute, PageTransition, PleasantRouter};
use crate::pages::about::{AboutEvent, AboutPage};
use crate::pages::home::{HomeEvent, HomePage};
use crate::pages::settings::{SettingsEvent, SettingsPage};

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Home,
    Settings,
    About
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
                    let page = cx.new(|_| HomePage::new());
                    let sub = cx.subscribe_in(&page, window, |router, _, event: &HomeEvent, window, cx| {
                        match event {
                            HomeEvent::OpenSettings { .. } => {
                                router.push(Route::Settings, window, cx);
                            }
                            HomeEvent::OpenAbout { .. } => {
                                router.push(Route::About, window, cx);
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
            },
            window,
            cx,
        )
            .with_transition(PageTransition::Slide)
    })
}