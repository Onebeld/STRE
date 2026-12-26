use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::constants::DISABLED_OPACITY;
use crate::controls::button::{PleasantButton, PleasantButtonKind};
use crate::icons::PleasantIcon;
use crate::theme::AppTheme;
use crate::utils::elements::ElementIdExt;
use crate::utils::rem_scale::spx;

const CAPTION_BUTTON_WIDTH: Rems = spx(45.0);
const CAPTION_ICON_SIZE: Rems = spx(12.0);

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

        let make_button = |suffix: &'static str,
                           kind: PleasantButtonKind,
                           icon: PleasantIcon,
                           area: WindowControlArea,
                           on_click: fn(&mut Window)| {
            let btn = PleasantButton::new(self.id.with_suffix(suffix))
                .kind(kind)
                .icon(icon.view().size(CAPTION_ICON_SIZE))
                .w(CAPTION_BUTTON_WIDTH)
                .h_full()
                .px_0()
                .rounded_none()
                .on_click(move |_, window, _| on_click(window));

            div()
                .h_full()
                .window_control_area(area)
                .when(!is_active, |this| {
                    this.opacity(DISABLED_OPACITY)
                        .text_color(inactive_fg)
                        .hover(|s| s.opacity(1.0))
                })
                .child(btn)
        };

        // TODO: replace with a dedicated restore icon once available; avoid reusing CLOSE.
        let _ = is_maximized;
        let maximize_icon = PleasantIcon::SQUARE;

        div()
            .id(self.id.clone())
            .flex()
            .flex_row()
            .h_full()
            .items_stretch()
            .when(self.show_minimize, |this| {
                this.child(make_button(
                    "min-btn",
                    PleasantButtonKind::AppBar,
                    PleasantIcon::MINUS,
                    WindowControlArea::Min,
                    |w| w.minimize_window(),
                ))
            })
            .when(self.show_maximize, |this| {
                this.child(make_button(
                    "max-btn",
                    PleasantButtonKind::AppBar,
                    maximize_icon,
                    WindowControlArea::Max,
                    |w| w.zoom_window(),
                ))
            })
            .when(self.show_close, |this| {
                this.child(make_button(
                    "close-btn",
                    PleasantButtonKind::Close,
                    PleasantIcon::CLOSE,
                    WindowControlArea::Close,
                    Window::remove_window,
                ))
            })
            .into_any_element()
    }
}