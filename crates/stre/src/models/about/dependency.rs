use gpui_kit::{div, AnyElement, App, Window, Styled, ParentElement, IntoElement, px, SharedString, TextAlign};
use gpui_kit::prelude::FluentBuilder;
use rust_i18n::t;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::theme::AppTheme;
use crate::helpers::into_view::IntoView;

pub struct Dependency {
    pub name: SharedString,
    pub version: Option<SharedString>,
    pub author: Option<SharedString>,
    pub icon: Option<PleasantIcon>
}

impl IntoView for Dependency {
    fn build_ui(&self, window: &mut Window, cx: &App) -> AnyElement {
        let scale = window.scale_factor();
        let theme = cx.global::<AppTheme>();

        div()
            .flex()
            .justify_between()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .when_some(self.icon, |s, icon| {
                        s.child(icon.view().size(px(35.0)))
                    })
                    .child(self.name.clone())
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .text_align(TextAlign::Right)
                    .text_color(theme.colors.text_color_3())
                    .text_size(px(12.0))
                    .when_some(self.author.as_ref(), |s, author| {
                        s.child(t!("about.author", author = author))
                    })
                    .when_some(self.version.as_ref(), |s, version| {
                        s.child(t!("about.version", version = version))
                    })
            )
            .into_any_element()
    }
}

impl IntoView for [Dependency] {
    fn build_ui(&self, window: &mut Window, cx: &App) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(self.iter().map(|item| item.build_ui(window, cx)))
            .into_any_element()
    }
}