use gpui_kit::*;
use gpui_kit::base::StyledExt;
use rust_i18n::t;
use pleasant_gpui::constants::CONTROL_CORNER_RADIUS;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::options_display_item::OptionsDisplayItem;
use pleasant_gpui::controls::scroll_viewer::PleasantScrollViewer;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::theme::AppTheme;
use crate::helpers::into_view::IntoView;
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
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION"),
            dependencies: vec![
                Dependency {
                    name: "pleasant-gpui".into(),
                    version: Some(env!("DEP_VER_PLEASANT_GPUI").into()),
                    author: Some("Onebeld".into()),
                    icon: Some(AppIcons::PLEASANT_GPUI_ICON)
                },
                Dependency {
                    name: "gpui-kit".into(),
                    version: Some(env!("DEP_VER_GPUI_KIT").into()),
                    author: Some("Zed Industries / Community".into()),
                    icon: None
                },
            ]
        }
    }
}

impl Render for AboutPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dependencies_ui = self.dependencies.build_ui(window, cx);

        let theme = cx.global::<AppTheme>();

        div()
            .flex()
            .flex_col()
            .gap_1()
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(PleasantButton::new("go-back")
                        .icon(AppIcons::ARROW_LEFT_ICON)
                        .size(px(32.0))
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(AboutEvent::GoBack);
                        }))
                        .with_tooltip("go_back_tooltip", t!("common.back"))
                    )
                    .child(AppIcons::INFORMATION_ICON
                        .into_icon()
                        .size(px(24.0)))
                    .child(t!("about.title"))
                    .font_semibold()
                    .text_2xl()
                    .mb_2()
            )
            .child(
                div()
                    .bg(theme.colors.background_color_2())
                    .flex_1()
                    .min_h_0()
                    .corner_radii(Corners::all(CONTROL_CORNER_RADIUS))
                    .child(
                        PleasantScrollViewer::new("scroll-about")
                            .size_full()
                            .child(
                                div()
                                    .p(px(10.0))
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .bg(theme.colors.background_color_3())
                                            .p(px(20.0))
                                            .flex()
                                            .gap_1()
                                            .corner_radii(Corners::all(CONTROL_CORNER_RADIUS))
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .gap_4()
                                                    .child(
                                                        AppIcons::APP_LOGO_ICON.view().size(px(80.0))
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .justify_center()
                                                            .gap_1()
                                                            .child(
                                                                AppIcons::APP_TITLE_ICON.view().text_color(theme.colors.text_color_1())
                                                                    .max_h(px(35.0))
                                                                    .w_auto()
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_color(theme.colors.text_color_3())
                                                                    .text_size(px(12.0))
                                                                    .flex()
                                                                    .gap_1()
                                                                    .child(t!("about.version", version = self.version))
                                                                    .child("|")
                                                                    .child(t!("about.license", license = "MIT"))
                                                            )
                                                    )
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .justify_center()
                                                    .items_end()
                                                    .gap_1()
                                                    .text_color(theme.colors.text_color_3())
                                                    .child(
                                                        AppIcons::ONEBELD_ICON.view()
                                                            .text_color(theme.colors.text_color_1())
                                                            .w(px(180.0))
                                                            .h_auto()
                                                    )
                                                    .text_size(px(12.0))
                                                    .child("Dmitry Zhutkov")
                                            )
                                    )
                                    .child(
                                        OptionsDisplayItem::new("odi-libraries", t!("about.used-libraries"))
                                            .icon(AppIcons::APPS_BOX_ICON)
                                            .expands(true)
                                            .default_expanded(true)
                                            .content(
                                                div()
                                                    .child(dependencies_ui)
                                            )
                                    )
                                    .child(
                                        div()
                                            .bg(theme.colors.background_color_3())
                                            .p(px(10.0))
                                            .corner_radii(Corners::all(CONTROL_CORNER_RADIUS))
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
                                                    .child(
                                                        AppIcons::INFORMATION_ICON.into_icon()
                                                            .size(px(20.0))
                                                    )
                                                    .child(t!("about.description.title"))
                                            )
                                            .child(
                                                div()
                                                    .bg(theme.colors.background_color_4())
                                                    .corner_radii(Corners::all(CONTROL_CORNER_RADIUS))
                                                    .p(px(12.0))
                                                    .child(t!("about.description.content"))
                                            )
                                    )
                                    .child(
                                        OptionsDisplayItem::new("odi-link", t!("about.links"))
                                            .icon(AppIcons::LINK_ICON)
                                            .expands(true)
                                            .content(
                                                div()
                                                    .child("Links")
                                            )
                                    )
                                    .child(
                                        div()
                                            .bg(theme.colors.background_color_3())
                                            .p(px(10.0))
                                            .corner_radii(Corners::all(CONTROL_CORNER_RADIUS))
                                            .child(t!("about.license-content"))
                                    )
                            )
                    )
            )

    }
}