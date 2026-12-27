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

fn build_route<V, E>(
    window: &mut Window,
    cx: &mut Context<PleasantRouter<Route>>,
    make_view: impl FnOnce(&mut Window, &mut Context<V>) -> V,
    on_event: impl Fn(&mut PleasantRouter<Route>, &E, &mut Window, &mut Context<PleasantRouter<Route>>)
        + 'static,
) -> BuiltRoute
where
    V: Render + EventEmitter<E> + 'static,
    E: 'static,
{
    let page = cx.new(|cx| make_view(window, cx));
    let sub = cx.subscribe_in(&page, window, move |router, _, event, window, cx| {
        on_event(router, event, window, cx);
    });
    BuiltRoute::new(page).with_subscription(sub)
}

pub fn create_app_router(
    window: &mut Window,
    cx: &mut App,
) -> Entity<PleasantRouter<Route>> {
    cx.new(|cx| {
        PleasantRouter::new(
            Route::Home,
            |route, window, cx| match route {
                Route::Home => build_route(window, cx, HomePage::new, |router, event: &HomeEvent, window, cx| {
                    let target = match event {
                        HomeEvent::OpenSettings => Route::Settings,
                        HomeEvent::OpenAbout => Route::About,
                        HomeEvent::OpenSearch => Route::Search,
                    };
                    router.push(target, window, cx);
                }),
                Route::Settings => build_route(window, cx, SettingsPage::new, |router, event: &SettingsEvent, window, cx| {
                    match event {
                        SettingsEvent::GoBack => {
                            router.pop(window, cx);
                        }
                    }
                }),
                Route::About => build_route(window, cx, AboutPage::new, |router, event: &AboutEvent, window, cx| {
                    match event {
                        AboutEvent::GoBack => {
                            router.pop(window, cx);
                        }
                    }
                }),
                Route::Search => build_route(window, cx, SearchPage::new, |router, event: &SearchEvent, window, cx| {
                    match event {
                        SearchEvent::GoBack => {
                            router.pop(window, cx);
                        }
                        SearchEvent::OpenGraph(instance) => {
                            router.push(Route::Graph(*instance), window, cx);
                        }
                    }
                }),
                Route::Graph(instance) => {
                    let instance = *instance;
                    build_route(
                        window,
                        cx,
                        move |window, cx| GraphPage::new(instance, window, cx),
                        |router, event: &GraphEvent, window, cx| match event {
                            GraphEvent::GoBack => {
                                router.pop(window, cx);
                            }
                        },
                    )
                }
            },
            window,
            cx,
        )
        .with_transition(PageTransition::Slide)
    })
}