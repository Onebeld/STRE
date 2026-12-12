use gpui_kit::*;
use pleasant_gpui::controls::navigation::router::PleasantRouter;
use pleasant_gpui::theme::AppTheme;
use crate::routing::{create_app_router, Route};

pub struct AppView {
    router: Entity<PleasantRouter<Route>>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            router: create_app_router(window, cx),
        }
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();

        div()
            .size_full()
            .bg(theme.colors.background_color_1())
            .p_2()
            .child(self.router.clone())
    }
}