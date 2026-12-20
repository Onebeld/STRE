use gpui::{div, Context, EventEmitter, IntoElement, Render, Window, Styled, ParentElement};
use gpui_base::{v_flex, StyledExt, h_flex, Disableable};
use rust_i18n::t;
use pleasant_gpui::constants::CONTROL_CORNER_RADIUS;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use crate::vectors::AppIcons;

pub enum SearchEvent {
    GoBack
}

pub struct SearchPage {

}

impl EventEmitter<SearchEvent> for SearchPage { }

impl SearchPage {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {

        }
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .font_semibold()
            .text_2xl()
            .mb_2()
            .child(
                PleasantButton::new("go-back")
                    .icon(AppIcons::ARROW_LEFT)
                    .size(spx(32.0))
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(SearchEvent::GoBack);
                    }))
                    .with_tooltip("go_back_tooltip", t!("pleasant_gpui.common.back"), false),
            )
            .child(PleasantIcon::SEARCH.view().size(spx(24.0)))
            .child(t!("Поиск"))
    }
}

impl Render for SearchPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let bg_card = theme.colors.background_color_2();

        v_flex()
            .gap_1()
            .size_full()
            .child(self.render_header(cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .child(
                        div()
                            .bg(bg_card)
                            .rounded(CONTROL_CORNER_RADIUS)
                            .h(spx(50.0))
                    )
                    .child(
                        div()
                            .bg(bg_card)
                            .rounded(CONTROL_CORNER_RADIUS)
                            .flex_1()
                            .flex()
                            .h_full()
                    )
                    .child(
                        h_flex()
                            .bg(bg_card)
                            .rounded(CONTROL_CORNER_RADIUS)
                            .h(spx(50.0))
                            .px(spx(10.0))
                            .justify_between()
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(
                                        PleasantButton::new("btn-open-xml")
                                            .label("Открыть XML")
                                            .disabled(true)
                                    )
                                    .child(
                                        PleasantButton::new("btn-export-xml")
                                            .label("Экспорт XML")
                                            .disabled(true)
                                    )
                            )
                            .child(
                                PleasantButton::new("btn-graph")
                                    .accent()
                                    .label("Open Graph")
                                    .icon(AppIcons::GRAPH_HUB)
                                    .disabled(true)
                            )
                    )
            )
    }
}