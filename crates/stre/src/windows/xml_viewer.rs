use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use engine::database::XmlNameEntry;
use engine::dbpf::xml_writer::AttributeNormalization;
use engine::scanning::extract_resource_xml;
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::input::{
    Editor, EditorScrollbarContext, EditorState, InputEvent, InputState, RangeDecoration,
    RangeDecorationCollection, RangeDecorationStyle, RopeExt,
};
use gpui_base::{h_flex, v_flex, Disableable, Root};
use pleasant_gpui::constants::{CONTROL_CORNER_RADIUS, ROUNDED_CONTROL_CORNER_RADIUS};
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::chrome::{
    open_pleasant_floating_window, PleasantFloatingWindowOptions,
};
use pleasant_gpui::controls::context_menu::PleasantContextMenu;
use pleasant_gpui::controls::menu::PleasantMenuItem;
use pleasant_gpui::controls::progress_ring::PleasantProgressRing;
use pleasant_gpui::controls::scroll_bar::pleasant_multiline_scrollbar;
use pleasant_gpui::controls::text_box::PleasantTextBox;
use pleasant_gpui::controls::toggle_button::PleasantToggleButton;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::effects::smooth::SmoothCollapse;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::system_accent::SystemAccent;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::input::{input_state, pleasant_editor_style, InputEntityExt};
use pleasant_gpui::utils::interactive::KeystrokeExt;
use pleasant_gpui::utils::rem_scale::spx;
use regex::RegexBuilder;
use rust_i18n::t;

use crate::common::database::open_database;
use crate::vectors::AppIcons;
use crate::windows::xml_highlighter::{XmlHighlightTheme, XmlHighlighter};

const MONOSPACE_FONT_FAMILY: &str = if cfg!(target_os = "windows") {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "monospace"
};

const MAX_REGEX_DECORATIONS: usize = 2000;

#[derive(Default)]
struct XmlViewerRegistry {
    windows: HashMap<u64, WindowHandle<Root>>,
}

impl Global for XmlViewerRegistry {}

/// Opens (or activates an existing) floating XML viewer window for `entry`.
pub fn open_xml_viewer(entry: XmlNameEntry, cx: &mut App) {
    let instance = entry.instance;

    if let Some(existing) = cx
        .try_global::<XmlViewerRegistry>()
        .and_then(|reg| reg.windows.get(&instance).copied())
    {
        if existing
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
        cx.update_global::<XmlViewerRegistry, _>(|reg, _| {
            reg.windows.remove(&instance);
        });
    }

    let options = PleasantFloatingWindowOptions::centered(size(px(860.0), px(640.0)), cx)
        .title(entry.name.clone())
        .min_size(size(px(440.0), px(320.0)))
        .caption_buttons(true, true, true);

    let task = open_pleasant_floating_window(options, cx, move |window, cx| {
        cx.new(|cx| XmlViewerView::new(entry, window, cx))
    });

    cx.spawn(async move |cx| {
        match task.await {
            Ok(handle) => {
                let _ = cx.update(|cx| {
                    if !cx.has_global::<XmlViewerRegistry>() {
                        cx.set_global(XmlViewerRegistry::default());
                    }
                    cx.update_global::<XmlViewerRegistry, _>(|reg, _| {
                        reg.windows.insert(instance, handle);
                    });
                });
            }
            Err(err) => {
                log::error!("Failed to open XML viewer window for {instance}: {err}");
            }
        }
    })
    .detach();
}

struct XmlViewerView {
    entry: XmlNameEntry,
    editor: Entity<EditorState>,
    _scrollbar_ctx: Rc<RefCell<Option<EditorScrollbarContext>>>,
    menu_open: bool,
    context_menu_open: bool,
    context_menu_pos: Option<Point<Pixels>>,
    context_menu_has_selection: bool,
    search_open: bool,
    search_input: Entity<InputState>,
    search_case_sensitive: bool,
    search_whole_word: bool,
    search_regex: bool,
    regex_matches: Vec<Range<usize>>,
    regex_current_index: Option<usize>,
    regex_error: Option<SharedString>,
    regex_decorations: RangeDecorationCollection,
    soft_wrap: bool,
    copied: bool,
    copy_generation: u64,
    xml_text: Option<SharedString>,
    loading: bool,
    error: Option<SharedString>,
    _load_task: Task<()>,
    _subs: Vec<Subscription>,
}

impl XmlViewerView {
    fn new(entry: XmlNameEntry, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let scrollbar_ctx: Rc<RefCell<Option<EditorScrollbarContext>>> =
            Rc::new(RefCell::new(None));

        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("xml")
                .line_number(true)
                .folding(true)
                .soft_wrap(false)
                .searchable(false)
        });

        let editor_for_sb = editor.clone();
        let sb_ctx = scrollbar_ctx.clone();
        let view_weak = cx.weak_entity();
        let regex_decorations = editor.update(cx, |state, cx| {
            state.set_readonly(true, cx);
            state.set_highlighter_factory(
                Rc::new(|_| Some(Box::new(XmlHighlighter::default()))),
                cx,
            );
            state.set_scrollbar_renderer(Some(pleasant_multiline_scrollbar(
                "xml-viewer-scrollbar",
                editor_for_sb,
                sb_ctx,
                true,
            )));
            state.on_context_menu(Rc::new(move |_menu, capabilities, position, _window, cx| {
                let _ = view_weak.update(cx, |this, cx| {
                    this.menu_open = false;
                    this.context_menu_open = true;
                    this.context_menu_pos = Some(position);
                    this.context_menu_has_selection = capabilities.has_selection();
                    cx.notify();
                });
            }));
            state.create_range_decorations_collection(Vec::new(), cx)
        });

        let search_input = input_state(t!("xml-viewer.search-placeholder"), "", window, cx);
        let search_sub = cx.subscribe_in(
            &search_input,
            window,
            |this, _input, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    this.refresh_search(cx);
                }
                InputEvent::PressEnter { shift, .. } => {
                    this.step_search(*shift, cx);
                }
                _ => {}
            },
        );

        let instance = entry.instance;
        let entity = cx.entity().downgrade();
        let load_task = window.spawn(cx, async move |cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let db = open_database()?;
                    let extracted =
                        extract_resource_xml(&db, instance, AttributeNormalization::None)
                            .map_err(|e| e.to_string())?
                            .ok_or_else(|| t!("tuning-search.export-result.not-found").to_string())?;
                    let text = match String::from_utf8(extracted.xml_bytes) {
                        Ok(s) => s,
                        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
                    };
                    Ok::<_, String>(SharedString::from(text))
                })
                .await;

            let _ = cx.update(|window, cx| {
                let _ = entity.update(cx, |view, cx| {
                    view.loading = false;
                    match loaded {
                        Ok(xml) => {
                            view.xml_text = Some(xml.clone());
                            view.editor.update(cx, |s, cx| {
                                s.set_value(xml, window, cx);
                                s.set_readonly(true, cx);
                            });
                        }
                        Err(err) => {
                            view.error = Some(err.into());
                        }
                    }
                    cx.notify();
                });
            });
        });

        Self {
            entry,
            editor,
            _scrollbar_ctx: scrollbar_ctx,
            menu_open: false,
            context_menu_open: false,
            context_menu_pos: None,
            context_menu_has_selection: false,
            search_open: false,
            search_input,
            search_case_sensitive: false,
            search_whole_word: false,
            search_regex: false,
            regex_matches: Vec::new(),
            regex_current_index: None,
            regex_error: None,
            regex_decorations,
            soft_wrap: false,
            copied: false,
            copy_generation: 0,
            xml_text: None,
            loading: true,
            error: None,
            _load_task: load_task,
            _subs: vec![search_sub],
        }
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.xml_text.is_none() {
            return;
        }
        self.menu_open = false;
        self.context_menu_open = false;
        self.search_open = true;
        self.refresh_search(cx);
        self.search_input.focus_in(window, cx);
        cx.notify();
    }

    fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_open {
            self.close_search(window, cx);
        } else {
            self.open_search(window, cx);
        }
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search_open {
            return;
        }
        self.search_open = false;
        self.regex_matches.clear();
        self.regex_current_index = None;
        self.regex_error = None;
        self.regex_decorations.clear(cx);
        self.editor.update(cx, |ed, cx| ed.close_search(cx));
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn refresh_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_input.text(cx).to_string();
        if !self.search_open || query.is_empty() {
            self.regex_matches.clear();
            self.regex_current_index = None;
            self.regex_error = None;
            self.regex_decorations.clear(cx);
            self.editor.update(cx, |ed, cx| ed.close_search(cx));
            cx.notify();
            return;
        }

        if self.search_regex {
            self.editor.update(cx, |ed, cx| ed.close_search(cx));
            match self.xml_text.as_deref() {
                Some(text) => match find_regex_matches(
                    text,
                    &query,
                    self.search_case_sensitive,
                    self.search_whole_word,
                ) {
                    Ok(matches) => {
                        self.regex_error = None;
                        self.regex_current_index = (!matches.is_empty()).then_some(0);
                        self.regex_matches = matches;
                        self.sync_regex_decorations(cx);
                    }
                    Err(err) => {
                        self.regex_error = Some(err.into());
                        self.regex_matches.clear();
                        self.regex_current_index = None;
                        self.regex_decorations.clear(cx);
                    }
                },
                None => {
                    self.regex_matches.clear();
                    self.regex_current_index = None;
                    self.regex_error = None;
                    self.regex_decorations.clear(cx);
                }
            }
        } else {
            self.regex_matches.clear();
            self.regex_current_index = None;
            self.regex_error = None;
            self.regex_decorations.clear(cx);
            let case_insensitive = !self.search_case_sensitive;
            let whole_word = self.search_whole_word;
            self.editor.update(cx, |ed, cx| {
                ed.set_search_whole_word(whole_word, cx);
                ed.set_search_query(query, case_insensitive, cx);
            });
        }

        cx.notify();
    }

    fn sync_regex_decorations(&self, cx: &mut Context<Self>) {
        if self.regex_matches.is_empty() {
            self.regex_decorations.clear(cx);
            return;
        }

        let accent = Hsla::from(cx.global::<SystemAccent>().color);
        let passive_bg = hsla(accent.h, accent.s, accent.l, 0.20);
        let active_bg = hsla(accent.h, accent.s, accent.l, 0.42);
        let active_idx = self.regex_current_index;

        let mut decorations: Vec<RangeDecoration> = self
            .regex_matches
            .iter()
            .take(MAX_REGEX_DECORATIONS)
            .enumerate()
            .map(|(idx, range)| {
                let is_active = active_idx == Some(idx);
                RangeDecoration::new(range.clone())
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(if is_active { active_bg } else { passive_bg })
            })
            .collect();

        if let Some(idx) = active_idx
            && let Some(active_range) = self.regex_matches.get(idx)
        {
            decorations.push(
                RangeDecoration::new(active_range.clone())
                    .with_style(RangeDecorationStyle::Frame)
                    .with_color(accent),
            );
        }

        self.regex_decorations.set(decorations, cx);
    }

    fn step_search(&mut self, backwards: bool, cx: &mut Context<Self>) {
        if self.search_regex {
            let count = self.regex_matches.len();
            if count == 0 {
                return;
            }
            let next_idx = match self.regex_current_index {
                Some(idx) if backwards => {
                    if idx == 0 {
                        count - 1
                    } else {
                        idx - 1
                    }
                }
                Some(idx) => (idx + 1) % count,
                None => 0,
            };
            self.regex_current_index = Some(next_idx);
            let range = self.regex_matches[next_idx].clone();
            self.sync_regex_decorations(cx);
            self.editor.update(cx, |ed, cx| {
                let pos = ed.text().offset_to_position(range.start);
                ed.unfold_at(pos, cx);
                ed.set_selected_range(range, cx);
            });
        } else {
            self.editor.update(cx, |ed, cx| {
                if backwards {
                    ed.previous_search_match(cx);
                } else {
                    ed.next_search_match(cx);
                }
            });
        }
        cx.notify();
    }

    fn toggle_soft_wrap(&mut self, wrap: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.soft_wrap = wrap;
        self.editor.update(cx, |ed, cx| {
            ed.set_soft_wrap(wrap, window, cx);
        });
        cx.notify();
    }

    fn copy_selection(&self, cx: &mut App) {
        let selected = self
            .editor
            .read(cx)
            .selected_text()
            .to_string();
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
        }
    }

    fn copy_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ref xml) = self.xml_text else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(xml.to_string()));
        self.copied = true;
        self.copy_generation = self.copy_generation.wrapping_add(1);
        let generation = self.copy_generation;
        cx.notify();

        let entity = cx.entity().downgrade();
        window
            .spawn(cx, async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(1500))
                    .await;
                let _ = cx.update(|_, cx| {
                    let _ = entity.update(cx, |view, cx| {
                        if view.copy_generation == generation && view.copied {
                            view.copied = false;
                            cx.notify();
                        }
                    });
                });
            })
            .detach();
    }

    fn render_header(
        &self,
        bg_card: Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.global::<AppTheme>().colors;
        let text_primary = colors.text_color_1();
        let text_muted = colors.text_color_3();
        let badge_bg = colors.control_color();

        let kind_label = if !self.entry.instance_type.is_empty() {
            self.entry.instance_type.clone()
        } else if !self.entry.class_name.is_empty() {
            self.entry.class_name.clone()
        } else {
            "XML".to_string()
        };
        let instance_dec = self.entry.instance.to_string();
        let has_xml = self.xml_text.is_some();
        let search_entity = cx.entity().clone();

        h_flex()
            .w_full()
            .h(spx(50.0))
            .px(spx(12.0))
            .gap(spx(10.0))
            .items_center()
            .justify_between()
            .bg(bg_card)
            .rounded(CONTROL_CORNER_RADIUS)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(spx(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text_primary)
                            .child(self.entry.name.clone()),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(
                                div()
                                    .px(spx(6.0))
                                    .py(spx(1.0))
                                    .rounded(ROUNDED_CONTROL_CORNER_RADIUS)
                                    .bg(badge_bg)
                                    .text_size(spx(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(text_muted)
                                    .child(kind_label),
                            )
                            .child(
                                div()
                                    .text_size(spx(11.0))
                                    .text_color(text_muted)
                                    .child(instance_dec),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(spx(4.0))
                    .items_center()
                    .child(
                        PleasantToggleButton::new("xml-search-toggle")
                            .app_bar()
                            .small()
                            .checked(self.search_open)
                            .disabled(!has_xml)
                            .icon(PleasantIcon::SEARCH.view().size(spx(14.0)))
                            .on_change(move |_, window, cx| {
                                search_entity.update(cx, |this, cx| {
                                    this.toggle_search(window, cx);
                                });
                            })
                            .with_tooltip(
                                "xml-search-tip",
                                format!("{} (Ctrl+F)", t!("xml-viewer.search")),
                                false,
                            ),
                    )
            )
    }

    fn render_search_bar(&self, bg_card: Rgba, cx: &mut Context<Self>) -> impl IntoElement {
        let (text_muted, danger_color) = {
            let colors = &cx.global::<AppTheme>().colors;
            (colors.text_color_3(), colors.danger_color())
        };

        let is_blank = self.search_input.is_blank(cx);
        let (match_count, match_label) = if is_blank {
            (0usize, String::new())
        } else if self.search_regex {
            if self.regex_error.is_some() {
                (0usize, String::new())
            } else {
                let total = self.regex_matches.len();
                if total == 0 {
                    (0usize, t!("xml-viewer.no-matches").to_string())
                } else {
                    let current = self.regex_current_index.map(|i| i + 1).unwrap_or(1);
                    (total, format!("{current}/{total}"))
                }
            }
        } else {
            let ed = self.editor.read(cx);
            let matcher = &ed.search_session().matcher;
            let total = matcher.len();
            if total == 0 {
                (0usize, t!("xml-viewer.no-matches").to_string())
            } else {
                (total, matcher.label())
            }
        };

        let has_matches = match_count > 0;
        let case_entity = cx.entity().clone();
        let word_entity = cx.entity().clone();
        let regex_entity = cx.entity().clone();

        let mut search_box = PleasantTextBox::new("xml-search-input", &self.search_input)
            .clearable(true)
            .inner_left(
                PleasantIcon::SEARCH
                    .view()
                    .size(spx(13.0))
                    .ml(spx(8.0))
                    .text_color(text_muted),
            )
            .flex_1()
            .min_w(spx(160.0));
        if let Some(ref err) = self.regex_error {
            search_box = search_box.error(err.clone());
        }

        div().pt_2().child(
            h_flex()
                .w_full()
                .min_h(spx(50.0))
                .px(spx(10.0))
                .py(spx(8.0))
                .gap(spx(6.0))
                .items_center()
                .flex_wrap()
                .bg(bg_card)
                .rounded(CONTROL_CORNER_RADIUS)
                .child(search_box)
                .child(
                    h_flex()
                        .gap(spx(4.0))
                        .items_center()
                        .child(
                            PleasantToggleButton::new("xml-search-case")
                                .app_bar()
                                .xsmall()
                                .px(spx(6.0))
                                .checked(self.search_case_sensitive)
                                .label("Aa")
                                .on_change(move |checked, _, cx| {
                                    case_entity.update(cx, |this, cx| {
                                        this.search_case_sensitive = checked;
                                        this.refresh_search(cx);
                                    });
                                })
                                .with_tooltip(
                                    "xml-search-case-tip",
                                    t!("xml-viewer.match-case"),
                                    false,
                                ),
                        )
                        .child(
                            PleasantToggleButton::new("xml-search-word")
                                .app_bar()
                                .xsmall()
                                .px(spx(6.0))
                                .checked(self.search_whole_word)
                                .label("W")
                                .on_change(move |checked, _, cx| {
                                    word_entity.update(cx, |this, cx| {
                                        this.search_whole_word = checked;
                                        this.refresh_search(cx);
                                    });
                                })
                                .with_tooltip(
                                    "xml-search-word-tip",
                                    t!("xml-viewer.whole-word"),
                                    false,
                                ),
                        )
                        .child(
                            PleasantToggleButton::new("xml-search-regex")
                                .app_bar()
                                .xsmall()
                                .px(spx(6.0))
                                .checked(self.search_regex)
                                .label(".*")
                                .on_change(move |checked, _, cx| {
                                    regex_entity.update(cx, |this, cx| {
                                        this.search_regex = checked;
                                        this.refresh_search(cx);
                                    });
                                })
                                .with_tooltip(
                                    "xml-search-regex-tip",
                                    t!("xml-viewer.regex"),
                                    false,
                                ),
                        ),
                )
                .when(self.regex_error.is_some(), |row| {
                    row.child(
                        div()
                            .text_size(spx(11.0))
                            .text_color(danger_color)
                            .child(t!("xml-viewer.invalid-regex")),
                    )
                })
                .when(!match_label.is_empty(), |row| {
                    row.child(
                        div()
                            .text_size(spx(12.0))
                            .text_color(text_muted)
                            .min_w(spx(48.0))
                            .child(match_label),
                    )
                })
                .child(
                    h_flex()
                        .gap(spx(2.0))
                        .items_center()
                        .child(
                            PleasantButton::new("xml-search-prev")
                                .app_bar()
                                .xsmall()
                                .w(spx(24.0))
                                .px_0()
                                .disabled(!has_matches)
                                .icon(
                                    PleasantIcon::CHEVRON_DOWN
                                        .view()
                                        .size(spx(12.0))
                                        .rotate_deg(180.0),
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.step_search(true, cx)))
                                .with_tooltip(
                                    "xml-search-prev-tip",
                                    t!("xml-viewer.prev-match"),
                                    false,
                                ),
                        )
                        .child(
                            PleasantButton::new("xml-search-next")
                                .app_bar()
                                .xsmall()
                                .w(spx(24.0))
                                .px_0()
                                .disabled(!has_matches)
                                .icon(PleasantIcon::CHEVRON_DOWN.view().size(spx(12.0)))
                                .on_click(cx.listener(|this, _, _, cx| this.step_search(false, cx)))
                                .with_tooltip(
                                    "xml-search-next-tip",
                                    t!("xml-viewer.next-match"),
                                    false,
                                ),
                        )
                        .child(
                            PleasantButton::new("xml-search-close")
                                .app_bar()
                                .xsmall()
                                .w(spx(24.0))
                                .px_0()
                                .icon(PleasantIcon::CLOSE.view().size(spx(10.0)))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_search(window, cx)
                                }))
                                .with_tooltip(
                                    "xml-search-close-tip",
                                    t!("xml-viewer.close-search"),
                                    false,
                                ),
                        ),
                ),
        )
    }

    fn render_editor_context_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let has_xml = self.xml_text.is_some();
        let has_selection = self.context_menu_has_selection;
        let next_wrap = !self.soft_wrap;

        let view_dismiss = cx.entity().downgrade();
        let view_copy_sel = cx.entity().downgrade();
        let view_copy_all = cx.entity().downgrade();
        let view_select_all = cx.entity().downgrade();
        let view_find = cx.entity().downgrade();
        let view_wrap = cx.entity().downgrade();
        let view_fold = cx.entity().downgrade();
        let view_unfold = cx.entity().downgrade();

        PleasantContextMenu::new("xml-editor-context-menu")
            .open(self.context_menu_open)
            .position(self.context_menu_pos)
            .on_dismiss(move |_, cx| {
                let _ = view_dismiss.update(cx, |this, cx| {
                    if this.context_menu_open {
                        this.context_menu_open = false;
                        cx.notify();
                    }
                });
            })
            .item(
                PleasantMenuItem::item(t!("system.commands.copy"))
                    .shortcut("Ctrl+C")
                    .icon(AppIcons::CLIPBOARD_COPY.view())
                    .disabled(!has_selection)
                    .on_click(move |_, cx| {
                        let _ = view_copy_sel.update(cx, |this, cx| {
                            this.context_menu_open = false;
                            this.copy_selection(cx);
                            cx.notify();
                        });
                    }),
            )
            .item(
                PleasantMenuItem::item(t!("xml-viewer.copy-all"))
                    .disabled(!has_xml)
                    .on_click(move |window, cx| {
                        let _ = view_copy_all.update(cx, |this, cx| {
                            this.context_menu_open = false;
                            this.copy_all(window, cx);
                        });
                    }),
            )
            .item(PleasantMenuItem::separator())
            .item(
                PleasantMenuItem::item(t!("xml-viewer.select-all"))
                    .shortcut("Ctrl+A")
                    .disabled(!has_xml)
                    .on_click(move |window, cx| {
                        let _ = view_select_all.update(cx, |this, cx| {
                            this.context_menu_open = false;
                            this.editor.update(cx, |ed, cx| {
                                ed.select_all(window, cx);
                                ed.focus(window, cx);
                            });
                            cx.notify();
                        });
                    }),
            )
            .item(
                PleasantMenuItem::item(t!("xml-viewer.search"))
                    .shortcut("Ctrl+F")
                    .icon(PleasantIcon::SEARCH.view())
                    .disabled(!has_xml)
                    .on_click(move |window, cx| {
                        let _ = view_find.update(cx, |this, cx| {
                            this.open_search(window, cx);
                        });
                    }),
            )
            .item(PleasantMenuItem::separator())
            .item(
                PleasantMenuItem::item(t!("xml-viewer.wrap"))
                    .checked(self.soft_wrap)
                    .disabled(!has_xml)
                    .on_click(move |window, cx| {
                        let _ = view_wrap.update(cx, |this, cx| {
                            this.context_menu_open = false;
                            this.toggle_soft_wrap(next_wrap, window, cx);
                        });
                    }),
            )
            .item(
                PleasantMenuItem::item(t!("xml-viewer.fold-all"))
                    .disabled(!has_xml)
                    .on_click(move |_, cx| {
                        let _ = view_fold.update(cx, |this, cx| {
                            this.context_menu_open = false;
                            this.editor.update(cx, |ed, cx| ed.fold_all(cx));
                            cx.notify();
                        });
                    }),
            )
            .item(
                PleasantMenuItem::item(t!("xml-viewer.unfold-all"))
                    .disabled(!has_xml)
                    .on_click(move |_, cx| {
                        let _ = view_unfold.update(cx, |this, cx| {
                            this.context_menu_open = false;
                            this.editor.update(cx, |ed, cx| ed.unfold_all(cx));
                            cx.notify();
                        });
                    }),
            )
    }
}

impl Render for XmlViewerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (is_dark, text_muted, danger_color, bg_card, active_line_bg) = {
            let theme = cx.global::<AppTheme>();
            (
                theme.is_dark,
                theme.colors.text_color_3(),
                theme.colors.danger_color(),
                theme.colors.background_color_2(),
                theme.colors.control_color(),
            )
        };

        let mut style = pleasant_editor_style(cx);
        style.background = bg_card.into();
        style.editor_active_line = Some(active_line_bg.into());
        style.editor_gutter_background = Some(bg_card.into());
        style.highlight_styles = Arc::new(XmlHighlightTheme::new(is_dark));

        self.editor.update(cx, |ed, _| {
            ed.set_editor_style(style);
        });

        v_flex()
            .id("xml-viewer-root")
            .size_full()
            .px(spx(10.0))
            .pb(spx(10.0))
            .pt(spx(2.0))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.is_primary() && ev.keystroke.key.as_str() == "f" {
                    this.toggle_search(window, cx);
                    cx.stop_propagation();
                } else if ev.keystroke.key.as_str() == "escape" {
                    if this.menu_open {
                        this.menu_open = false;
                        cx.notify();
                        cx.stop_propagation();
                    } else if this.search_open {
                        this.close_search(window, cx);
                        cx.stop_propagation();
                    }
                }
            }))
            .child(self.render_header(bg_card, cx))
            .child(
                SmoothCollapse::new("xml-search-collapse", self.search_open)
                    .child(self.render_search_bar(bg_card, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pt_2()
                    .child(
                        div()
                            .size_full()
                            .bg(bg_card)
                            .rounded(CONTROL_CORNER_RADIUS)
                            .p(spx(4.0))
                            .overflow_hidden()
                            .relative()
                            .map(|body| {
                                if self.loading {
                                    body.flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            v_flex()
                                                .items_center()
                                                .gap(spx(10.0))
                                                .child(
                                                    PleasantProgressRing::new("xml-loading-ring")
                                                        .indeterminate(true)
                                                        .size(spx(32.0)),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(spx(13.0))
                                                        .text_color(text_muted)
                                                        .child(t!("xml-viewer.loading")),
                                                ),
                                        )
                                } else if let Some(ref err) = self.error {
                                    body.flex()
                                        .items_center()
                                        .justify_center()
                                        .p(spx(24.0))
                                        .child(
                                            v_flex()
                                                .max_w(spx(420.0))
                                                .p(spx(16.0))
                                                .gap(spx(8.0))
                                                .items_center()
                                                .rounded(CONTROL_CORNER_RADIUS)
                                                .child(
                                                    PleasantIcon::ALERT_CIRCLE
                                                        .view()
                                                        .size(spx(24.0))
                                                        .text_color(danger_color),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(spx(14.0))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .child(t!("xml-viewer.error-title")),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(spx(12.0))
                                                        .text_color(text_muted)
                                                        .child(err.clone()),
                                                ),
                                        )
                                } else {
                                    body.font_family(MONOSPACE_FONT_FAMILY)
                                        .text_size(spx(13.0))
                                        .child(Editor::new(&self.editor))
                                }
                            }),
                    ),
            )
            .child(self.render_editor_context_menu(cx))
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_whole_word_span(text: &str, start: usize, end: usize) -> bool {
    let prev_ok = text[..start]
        .chars()
        .next_back()
        .is_none_or(|c| !is_word_char(c));
    let next_ok = text[end..]
        .chars()
        .next()
        .is_none_or(|c| !is_word_char(c));
    prev_ok && next_ok
}

fn find_regex_matches(
    text: &str,
    pattern: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Result<Vec<Range<usize>>, String> {
    let regex = RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|err| err.to_string())?;

    let matches = regex
        .find_iter(text)
        .filter(|m| m.start() < m.end())
        .filter(|m| !whole_word || is_whole_word_span(text, m.start(), m.end()))
        .map(|m| m.start()..m.end())
        .collect();
    Ok(matches)
}

#[cfg(test)]
mod tests {
    use super::find_regex_matches;

    #[test]
    fn regex_search_respects_case_and_whole_word() {
        let xml = "<T n=\"Trait\">trait_1 trait</T>";

        let ci = find_regex_matches(xml, "trait", false, false).unwrap();
        assert_eq!(ci.len(), 3);

        let cs = find_regex_matches(xml, "trait", true, false).unwrap();
        assert_eq!(cs.len(), 2);

        let ww = find_regex_matches(xml, "trait", false, true).unwrap();
        assert_eq!(ww.len(), 2);
        assert_eq!(&xml[ww[0].clone()], "Trait");
        assert_eq!(&xml[ww[1].clone()], "trait");
    }

    #[test]
    fn regex_search_reports_invalid_patterns() {
        assert!(find_regex_matches("abc", "(unclosed", false, false).is_err());
    }
}
