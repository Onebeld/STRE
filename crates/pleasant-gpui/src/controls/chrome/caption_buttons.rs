use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::controls::button::PleasantButton;
use crate::icons::PleasantIcon;
use crate::theme::AppTheme;

const CAPTION_BUTTON_WIDTH: Pixels = px(45.0);
const CAPTION_ICON_SIZE: Pixels = px(14.0);

#[derive(IntoElement)]
pub struct PleasantCaptionButtons {
    id: ElementId,
    show_minimize: bool,
    show_maximize: bool,
    show_close: bool,
}

impl PleasantCaptionButtons {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            show_minimize: true,
            show_maximize: true,
            show_close: true,
        }
    }

    pub fn show_minimize(mut self, show: bool) -> Self {
        self.show_minimize = show;
        self
    }

    pub fn show_maximize(mut self, show: bool) -> Self {
        self.show_maximize = show;
        self
    }

    pub fn show_close(mut self, show: bool) -> Self {
        self.show_close = show;
        self
    }
}

impl RenderOnce for PleasantCaptionButtons {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if cfg!(target_os = "macos") {
            return Empty.into_any_element();
        }

        let is_active = window.is_window_active();
        let is_maximized = window.is_maximized();
        let inactive_fg = cx.global::<AppTheme>().colors.text_color_2();

        let inactive_wrapper = |control_area: WindowControlArea, btn: PleasantButton| {
            div()
                .h_full()
                .window_control_area(control_area)
                .when(!is_active, |this| {
                    this.opacity(0.5)
                        .text_color(inactive_fg)
                        .hover(|s| s.opacity(1.0))
                })
                .child(btn)
        };

        let maximize_icon = if is_maximized {
            PleasantIcon::CLOSE
        } else {
            PleasantIcon::SQUARE
        };

        div()
            .id(self.id.clone())
            .flex()
            .flex_row()
            .h_full()
            .items_stretch()
            .when(self.show_minimize, |this| {
                let btn = PleasantButton::new((self.id.clone(), "min-btn"))
                    .app_bar()
                    .icon(PleasantIcon::MINUS.into_icon().size(CAPTION_ICON_SIZE))
                    .w(CAPTION_BUTTON_WIDTH)
                    .h_full()
                    .px_0()
                    .rounded_none()
                    .on_click(|_, window, _| {
                        window.minimize_window();
                    });
                this.child(inactive_wrapper(WindowControlArea::Min, btn))
            })
            .when(self.show_maximize, |this| {
                let btn = PleasantButton::new((self.id.clone(), "max-btn"))
                    .app_bar()
                    .icon(maximize_icon.into_icon().size(CAPTION_ICON_SIZE))
                    .w(CAPTION_BUTTON_WIDTH)
                    .h_full()
                    .px_0()
                    .rounded_none()
                    .on_click(|_, window, _| {
                        window.zoom_window();
                    });
                this.child(inactive_wrapper(WindowControlArea::Max, btn))
            })
            .when(self.show_close, |this| {
                let btn = PleasantButton::new((self.id.clone(), "close-btn"))
                    .close()
                    .icon(PleasantIcon::CLOSE.into_icon().size(CAPTION_ICON_SIZE))
                    .w(CAPTION_BUTTON_WIDTH)
                    .h_full()
                    .px_0()
                    .rounded_none()
                    .on_click(|_, window, _| {
                        window.remove_window();
                    });
                this.child(inactive_wrapper(WindowControlArea::Close, btn))
            })
            .into_any_element()
    }
}