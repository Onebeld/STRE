use gpui::{div, AnyElement, App, Window, Styled, ParentElement, IntoElement, px, SharedString, TextAlign, ElementId};
use gpui::prelude::FluentBuilder;
use gpui_base::Disableable;
use rust_i18n::t;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::layout::{h_stack, v_stack};
use pleasant_gpui::utils::rem_scale::spx;
use crate::helpers::into_view::IntoView;
use crate::vectors::AppIcons;

#[derive(Debug, Clone)]
pub enum DependencyName {
    Text(SharedString),
    Icon(PleasantIcon),
}

impl DependencyName {
    fn into_element(&self) -> AnyElement {
        match self {
            Self::Text(text) => text.clone().into_any_element(),
            Self::Icon(icon) => icon.view().max_h(px(15.0)).into_any_element(),
        }
    }
}

impl From<&'static str> for DependencyName {
    fn from(value: &'static str) -> Self {
        Self::Text(value.into())
    }
}

impl From<PleasantIcon> for DependencyName {
    fn from(icon: PleasantIcon) -> Self {
        Self::Icon(icon)
    }
}

pub struct Dependency {
    pub id: u64,
    pub name: DependencyName,
    pub version: Option<SharedString>,
    pub author: Option<SharedString>,
    pub icon: Option<PleasantIcon>,
    pub link: Option<&'static str>,
}

impl IntoView for Dependency {
    fn build_ui(&self, window: &mut Window, cx: &App) -> AnyElement {
        let theme = cx.global::<AppTheme>();
        
        let is_no_link = self.link.is_none();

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
                    .child(self.name.into_element())
            )
            .child(
                h_stack()
                    .gap_1()
                    .child(
                        v_stack()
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
                    .child(
                        PleasantButton::new((ElementId::Integer(self.id), "link"))
                            .app_bar()
                            .p(spx(5.0))
                            .icon(AppIcons::LINK_ICON.view().size(spx(18.0)))
                            .disabled(is_no_link)
                            .when_some(self.link, |e, link| {
                                e.on_click(|e, window, cx| {
                                    cx.open_url(link);
                                })
                            })
                            .with_tooltip((ElementId::Integer(self.id), "tooltip"), "Открыть ссылку", is_no_link)
                    )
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