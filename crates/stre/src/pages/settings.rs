use gpui::*;
use gpui_base::{v_flex, StyledExt};
use rust_i18n::t;
use pleasant_gpui::constants::CONTROL_CORNER_RADIUS;
use pleasant_gpui::controls::button::{PleasantButton};
use pleasant_gpui::controls::combo_box::PleasantComboBox;
use pleasant_gpui::controls::options_display_item::OptionsDisplayItem;
use pleasant_gpui::controls::scroll_viewer::PleasantScrollViewer;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::settings::PleasantSettingsManager;
use pleasant_gpui::theme::{AppTheme, ThemeId, ThemeOption};
use pleasant_gpui::utils::rem_scale::spx;
use crate::localization::{available_languages, switch_app_locale};
use crate::settings::AppSettings;
use crate::vectors::AppIcons;

pub enum SettingsEvent {
    GoBack
}

pub struct SettingsPage {
    selecting_custom_theme: bool,
    language_codes: Vec<SharedString>,
    language_names: Vec<SharedString>,
    theme_options: Vec<ThemeOption>,
    theme_labels: Vec<SharedString>,
    fonts: Vec<Option<SharedString>>,
}

impl EventEmitter<SettingsEvent> for SettingsPage { }

impl SettingsPage {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let languages = available_languages();
        let mut language_codes = Vec::with_capacity(languages.len());
        let mut language_names = Vec::with_capacity(languages.len());

        for lang in languages {
            language_codes.push(lang.code.clone().into());
            language_names.push(lang.name.clone().into());
        }

        let theme_options = AppTheme::available_options();
        let theme_labels = theme_options.iter().map(ThemeOption::title).collect();

        let mut system_fonts = cx.text_system().all_font_names();
        system_fonts.sort();
        system_fonts.dedup();

        let mut fonts: Vec<Option<SharedString>> = Self::load_valid_fonts(cx);

        Self {
            selecting_custom_theme: false,
            language_codes,
            language_names,
            theme_options,
            theme_labels,
            fonts,
        }
    }

    fn load_valid_fonts(cx: &mut Context<Self>) -> Vec<Option<SharedString>> {
        let text_system = cx.text_system();
        let mut raw_fonts = text_system.all_font_names();
        raw_fonts.sort();
        raw_fonts.dedup();

        let mut fonts: Vec<Option<SharedString>> = vec![None];

        for name in raw_fonts {
            if name.is_empty()
                || name.starts_with('.')
                || name.starts_with('@')
                || name.starts_with('#')
            {
                continue;
            }

            let lower = name.to_ascii_lowercase();
            if matches!(
            lower.as_str(),
            "symbol"
                | "webdings"
                | "wingdings"
                | "wingdings 2"
                | "wingdings 3"
                | "marlett"
                | "mt extra"
                | "bookshelf symbol 7"
                | "hololens mdl2 assets"
                | "segoe mdl2 assets"
                | "segoe fluent icons"
                | "ms outlook"
                | "ms reference specialty"
        ) {
                continue;
            }

            if lower.contains("icons")
                || lower.contains("emoji")
                || lower.contains("dingbats")
                || lower.contains("mdl2")
            {
                continue;
            }

            fonts.push(Some(name.into()));
        }

        fonts
    }

    fn selected_language_index(&self, cx: &App) -> Option<usize> {
        let current_locale = cx.global::<AppSettings>().locale.as_str();
        self.language_codes
            .iter()
            .position(|code| code.as_ref() == current_locale)
    }

    fn selected_theme_index(&self, active_id: &ThemeId) -> Option<usize> {
        let is_custom = self.selecting_custom_theme || matches!(active_id, ThemeId::Custom(_));

        if is_custom {
            self.theme_options
                .iter()
                .position(|opt| matches!(opt, ThemeOption::Custom))
        } else {
            self.theme_options
                .iter()
                .position(|opt| opt.matches(active_id))
        }
    }

    fn selected_font_index(&self, cx: &App) -> Option<usize> {
        let current = cx
            .try_global::<PleasantSettingsManager>()
            .and_then(|m| m.current().font_family.as_deref());

        self.fonts.iter().position(|f| match (f, current) {
            (None, None) => true,
            (Some(a), Some(b)) => a.as_ref() == b,
            _ => false,
        })
    }

    fn on_language_change(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(code) = self.language_codes.get(index) {
            switch_app_locale(code.as_ref(), cx);
        }

        let theme_labels = self.theme_options.iter().map(ThemeOption::title).collect();
        self.theme_labels = theme_labels;
    }

    fn on_theme_change(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(option) = self.theme_options.get(index) else {
            return;
        };

        match option {
            ThemeOption::Custom => {
                self.selecting_custom_theme = true;
                cx.notify();
            }
            _ => {
                self.selecting_custom_theme = false;
                AppTheme::select_option(option, window, cx);
            }
        }
    }

    fn on_font_change(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(selected) = self.fonts.get(index).cloned() {
            PleasantSettingsManager::update(cx, |s| {
                s.font_family = selected;
            });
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
                    .icon(AppIcons::ARROW_LEFT_ICON)
                    .size(spx(32.0))
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(SettingsEvent::GoBack);
                    }))
                    .with_tooltip("go_back_tooltip", t!("pleasant_gpui.common.back"), false),
            )
            .child(AppIcons::SETTINGS_ICON.view().size(spx(24.0)))
            .child(t!("settings.title"))
    }

    fn section_title(label: impl Into<SharedString>, color: Rgba) -> Div {
        div()
            .text_color(color)
            .font_semibold()
            .text_sm()
            .child(label.into())
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let bg_card = theme.colors.background_color_2();
        let text_secondary = theme.colors.text_color_2();

        let selected_language_index = self.selected_language_index(cx);
        let selected_theme_index = self.selected_theme_index(&theme.id);
        let selected_font_index = self.selected_font_index(cx);

        let on_language_change = cx.listener(|this, index: &usize, _window, cx| {
            this.on_language_change(*index, cx);
        });
        let on_theme_change = cx.listener(|this, index: &usize, window, cx| {
            this.on_theme_change(*index, window, cx);
        });
        let on_font_change = cx.listener(|this, index: &usize, _window, cx| {
            this.on_font_change(*index, cx);
        });

        let language_items = self.language_names.iter().cloned();
        let theme_items = self.theme_labels.iter().cloned();
        let font_items = self.fonts.iter().cloned();

        v_flex()
            .gap_1()
            .h_full()
            .child(self.render_header(cx))
            .child(
                div()
                    .bg(bg_card)
                    .flex_1()
                    .min_h_0()
                    .rounded(CONTROL_CORNER_RADIUS)
                    .child(
                        PleasantScrollViewer::new("scroll-settings")
                            .size_full()
                            .child(
                                v_flex()
                                    .p(spx(10.0))
                                    .gap_1()
                                    .child(Self::section_title(
                                        t!("settings.group.base"),
                                        text_secondary,
                                    ))
                                    .child(
                                        OptionsDisplayItem::new("opt-lang", t!("settings.language"))
                                            .icon(AppIcons::LANGUAGES_ICON)
                                            .action_button(PleasantComboBox::new("language-selector")
                                                               .selected_index(selected_language_index)
                                                               .items(language_items)
                                                               .on_change(move |index, window, cx| {
                                                                   on_language_change(&index, window, cx);
                                                               }),
                                            )
                                    )
                                    .child(
                                        Self::section_title(
                                            t!("settings.group.appearance"),
                                            text_secondary,
                                        ).mt_2())
                                    .child(
                                        OptionsDisplayItem::new("opt-font", t!("settings.font"))
                                            .icon(AppIcons::TYPE_ICON)
                                            .action_button(PleasantComboBox::new("font-selector")
                                                .searchable(true)
                                                .max_drop_down_height(px(340.0))
                                                .selected_index(selected_font_index)
                                                .searchable_items_with(
                                                    font_items,
                                                    |font| match font {
                                                        Some(family) => family.clone(),
                                                        None => t!("system.default").into(),
                                                    },
                                                    move |font, _window, cx| {
                                                        match font {
                                                            Some(family) =>
                                                                div()
                                                                    .w_full()
                                                                    .truncate()
                                                                    .font_family(family.clone())
                                                                    .child(family.clone())
                                                                    .into_any_element(),
                                                            None => div()
                                                                .w_full()
                                                                .truncate()
                                                                .child(t!("system.default"))
                                                                .into_any_element(),
                                                        }
                                                    },
                                                )
                                                .on_change(move |index, window, cx| {
                                                    on_font_change(&index, window, cx);
                                                }))
                                    )
                                    .child(
                                        OptionsDisplayItem::new("opt-theme", t!("settings.theme"))
                                            .icon(AppIcons::BRUSH_ICON)
                                            .action_button(PleasantComboBox::new("theme-selector")
                                                               .selected_index(selected_theme_index)
                                                               .items(theme_items)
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