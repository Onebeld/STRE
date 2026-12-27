use gpui::*;
use gpui_base::{v_flex, StyledExt};
use rust_i18n::t;
use pleasant_gpui::constants::CONTROL_CORNER_RADIUS;
use pleasant_gpui::controls::options_display_item::OptionsDisplayItem;
use pleasant_gpui::controls::scroll_viewer::PleasantScrollViewer;
use pleasant_gpui::controls::selectable_text::PleasantSelectableText;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use crate::helpers::into_view::IntoView;
use crate::helpers::ui::page_header;
use crate::models::about::dependency::Dependency;
use crate::vectors::AppIcons;

pub enum AboutEvent {
    GoBack
}

pub struct AboutPage {
    version: &'static str,
    dependencies: Vec<Dependency>
}

impl EventEmitter<AboutEvent> for AboutPage { }

impl AboutPage {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION"),
            dependencies: vec![
                Dependency {
                    id: 0,
                    name: AppIcons::PLEASANT_GPUI_TITLE.into(),
                    version: Some(env!("DEP_VER_PLEASANT_GPUI").into()),
                    author: Some("Onebeld".into()),
                    icon: Some(AppIcons::PLEASANT_GPUI),
                    link: None
                },
                Dependency {
                    id: 1,
                    name: AppIcons::GPUI_LOGO.into(),
                    version: Some(env!("DEP_VER_GPUI").into()),
                    author: Some("Zed Industries".into()),
                    icon: None,
                    link: Some("https://gpui.rs/")
                },
                Dependency {
                    id: 2,
                    name: "GPUI Base".into(),
                    version: Some(env!("DEP_VER_GPUI_BASE").into()),
                    author: Some("Longbridge".into()),
                    icon: Some(AppIcons::GPUI_BASE_LOGO),
                    link: Some("https://gpui-kit.com/")
                },
            ]
        }
    }
}

impl AboutPage {
    fn render_app_banner(&self, cx: &App) -> Div {
        let colors = &cx.global::<AppTheme>().colors;
        let card_bg = colors.background_color_3();
        let text_primary = colors.text_color_1();
        let text_muted = colors.text_color_3();

        div()
            .bg(card_bg)
            .p(px(20.0))
            .flex()
            .gap_1()
            .rounded(CONTROL_CORNER_RADIUS)
            .justify_between()
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(AppIcons::APP_LOGO.view().size(px(80.0)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .gap_1()
                            .child(
                                AppIcons::APP_TITLE
                                    .view()
                                    .text_color(text_primary)
                                    .max_h(px(35.0))
                                    .w_auto(),
                            )
                            .child(
                                div()
                                    .text_color(text_muted)
                                    .text_size(px(12.0))
                                    .flex()
                                    .gap_1()
                                    .child(t!("about.version", version = self.version))
                                    .child("|")
                                    .child(t!("about.license", license = "MIT")),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_end()
                    .gap_1()
                    .text_color(text_muted)
                    .child(
                        AppIcons::ONEBELD
                            .view()
                            .text_color(text_primary)
                            .w(px(180.0))
                            .h_auto(),
                    )
                    .text_size(px(12.0))
                    .child("Dmitry Zhutkov"),
            )
    }

    fn render_description_card(cx: &App) -> Div {
        let colors = &cx.global::<AppTheme>().colors;
        div()
            .bg(colors.background_color_3())
            .p(px(10.0))
            .rounded(CONTROL_CORNER_RADIUS)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .font_semibold()
                    .text_size(px(16.0))
                    .child(AppIcons::INFORMATION.view().size(px(20.0)))
                    .child(t!("about.description.title")),
            )
            .child(
                div()
                    .bg(colors.background_color_4())
                    .rounded(CONTROL_CORNER_RADIUS)
                    .p(px(12.0))
                    .child(
                        PleasantSelectableText::new("about-desc", t!("about.description.content"))
                            .copy_label(t!("system.commands.copy"))
                            .line_height(relative(1.4))
                            .w_full(),
                    ),
            )
    }
}

impl Render for AboutPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dependencies_ui = self.dependencies.build_ui(window, cx);
        let (card_bg, inner_bg) = {
            let colors = &cx.global::<AppTheme>().colors;
            (colors.background_color_2(), colors.background_color_3())
        };

        v_flex()
            .gap_1()
            .h_full()
            .child(page_header(
                AppIcons::INFORMATION.view().size(spx(24.0)),
                t!("about.title"),
                cx.listener(|_, _, _, cx| {
                    cx.emit(AboutEvent::GoBack);
                }),
            ))
            .child(
                div()
                    .bg(card_bg)
                    .flex_1()
                    .min_h_0()
                    .rounded(CONTROL_CORNER_RADIUS)
                    .child(
                        PleasantScrollViewer::new("scroll-about")
                            .size_full()
                            .child(
                                v_flex()
                                    .p(px(10.0))
                                    .gap_2()
                                    .child(self.render_app_banner(cx))
                                    .child(
                                        OptionsDisplayItem::new(
                                            "odi-libraries",
                                            t!("about.used-libraries"),
                                        )
                                        .icon(AppIcons::APPS_BOX)
                                        .expands(true)
                                        .default_expanded(true)
                                        .content(div().child(dependencies_ui)),
                                    )
                                    .child(Self::render_description_card(cx))
                                    .child(
                                        OptionsDisplayItem::new("odi-link", t!("about.links"))
                                            .icon(AppIcons::LINK)
                                            .expands(true)
                                            .content(div().child("Links")),
                                    )
                                    .child(
                                        div()
                                            .bg(inner_bg)
                                            .p(px(10.0))
                                            .rounded(CONTROL_CORNER_RADIUS)
                                            .child(t!("about.license-content")),
                                    ),
                            ),
                    ),
            )
    }
}