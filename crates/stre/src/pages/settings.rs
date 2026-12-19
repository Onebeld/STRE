use gpui::*;
use gpui_base::StyledExt;
use rust_i18n::t;
use pleasant_gpui::constants::CONTROL_CORNER_RADIUS;
use pleasant_gpui::controls::button::{PleasantButton};
use pleasant_gpui::controls::combo_box::PleasantComboBox;
use pleasant_gpui::controls::options_display_item::OptionsDisplayItem;
use pleasant_gpui::controls::scroll_viewer::PleasantScrollViewer;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::theme::{AppTheme, ThemeId, ThemeOption};
use crate::localization::{available_languages, switch_app_locale};
use crate::settings::AppSettings;
use crate::vectors::AppIcons;

pub enum SettingsEvent {
    GoBack
}

pub struct SettingsPage {
    selecting_custom_theme: bool,
}

impl EventEmitter<SettingsEvent> for SettingsPage { }

impl SettingsPage {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            selecting_custom_theme: false,
        }
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let languages = available_languages();
        let current_locale = &cx.global::<AppSettings>().locale;
        let selected_language_index = languages.iter().position(|l| l.code == *current_locale);

        let options = AppTheme::available_options();
        let theme = cx.global::<AppTheme>();
        let active_id = &theme.id;
        let is_custom = self.selecting_custom_theme || matches!(active_id, ThemeId::Custom(_));

        let selected_theme_index = if is_custom {
            options.iter().position(|opt| matches!(opt, ThemeOption::Custom))
        } else {
            options.iter().position(|opt| opt.matches(active_id))
        };

        let labels: Vec<SharedString> = options.iter().map(ThemeOption::title).collect();

        let on_theme_change = cx.listener(move |this, index: &usize, window, cx| {
            let Some(option) = options.get(*index) else {
                return;
            };

            match option {
                ThemeOption::Custom => {
                    this.selecting_custom_theme = true;
                    cx.notify();
                }
                _ => {
                    this.selecting_custom_theme = false;
                    AppTheme::select_option(option, window, cx);
                }
            }
        });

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
                            cx.emit(SettingsEvent::GoBack);
                        }))
                        .with_tooltip("go_back_tooltip", t!("pleasant_gpui.common.back"), false))
                    .child(AppIcons::SETTINGS_ICON
                        .view()
                        .size(px(24.0)))
                    .child(t!("settings.title"))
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
                        PleasantScrollViewer::new("scroll-settings")
                            .size_full()
                            .child(
                                div()
                                    .p(px(10.0))
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_color(theme.colors.text_color_2())
                                            .font_semibold()
                                            .text_sm()
                                            .child(t!("settings.group.base"))
                                    )
                                    .child(
                                        OptionsDisplayItem::new("opt-lang", t!("settings.language"))
                                            .icon(AppIcons::LANGUAGES_ICON)
                                            .action_button(PleasantComboBox::new("language-selector")
                                                               .selected_index(selected_language_index)
                                                               .items(languages.iter().map(|l| l.name.clone()))
                                                               .on_change(move |index, _window, cx| {
                                                                   if let Some(lang) = available_languages().get(index) {
                                                                       switch_app_locale(&lang.code, cx);
                                                                   }
                                                               }),
                                            )
                                    )
                                    .child(
                                        div()
                                            .text_color(theme.colors.text_color_2())
                                            .font_semibold()
                                            .text_sm()
                                            .mt_2()
                                            .child(t!("settings.group.appearance"))
                                    )
                                    .child(
                                        OptionsDisplayItem::new("opt-theme", t!("settings.theme"))
                                            .icon(AppIcons::BRUSH_ICON)
                                            .action_button(PleasantComboBox::new("theme-selector")
                                                               .selected_index(selected_theme_index)
                                                               .items(labels)
                                                               .on_change(move |index, window, cx| {
                                                                   on_theme_change(&index, window, cx);
                                                               }),
                                            )
                                    )
                            )
                    )
            )
    }
}