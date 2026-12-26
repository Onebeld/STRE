//! Pre-styled message box dialogs ([`MessageBox`]) supporting standard buttons and danger styling.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::overlay::message_box::{MessageBox, MessageBoxButton};
//!
//! # fn confirm_delete(window: &mut Window, cx: &mut App) {
//! let _future = MessageBox::new("Delete item?", "This action cannot be undone.")
//!     .danger()
//!     .buttons([MessageBoxButton::yes(), MessageBoxButton::no()])
//!     .show(window, cx);
//! # }
//! ```

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::input::TextareaState;
use crate::constants::CONTROL_CORNER_RADIUS;
use crate::controls::button::{PleasantButton, PleasantButtonKind};
use crate::controls::overlay::content_dialog::{ContentDialog, DialogResultFuture};
use crate::controls::overlay::OverlayId;
use crate::controls::scroll_viewer::PleasantScrollViewer;
use crate::controls::text_box::PleasantTextBox;
use crate::icons::PleasantIcon;
use crate::theme::AppTheme;
use crate::utils::callbacks::ElementRenderer;
use crate::utils::dialogs::dialog_action_row;
use crate::utils::rem_scale::spx;
use crate::utils::style::{CornerRadiusExt, ResolvedCorners};

const MESSAGE_BOX_MARGIN: Rems = spx(50.0);
const MESSAGE_BOX_MIN_WIDTH: Rems = spx(300.0);
const MESSAGE_BOX_MIN_HEIGHT: Rems = spx(180.0);

type ResultMapper<T> = Rc<dyn Fn(MessageBoxButtonResult, &App) -> T>;

/// Visual severity style applied to a [`MessageBox`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MessageBoxStyle {
    #[default]
    Default,
    Danger,
}

/// Standard or custom button result returned when a [`MessageBox`] closes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MessageBoxButtonResult {
    Ok,
    Cancel,
    Yes,
    No,
    Retry,
    Abort,
    Ignore,
    Close,
    Custom(SharedString),
}

impl MessageBoxButtonResult {
    pub fn custom(value: impl Into<SharedString>) -> Self {
        Self::Custom(value.into())
    }

    pub fn is_custom(&self, value: &str) -> bool {
        matches!(self, Self::Custom(s) if s.as_ref() == value)
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Ok => "OK",
            Self::Cancel => "Cancel",
            Self::Yes => "Yes",
            Self::No => "No",
            Self::Retry => "Retry",
            Self::Abort => "Abort",
            Self::Ignore => "Ignore",
            Self::Close => "Close",
            Self::Custom(s) => s.as_ref(),
        }
    }
}

impl From<&'static str> for MessageBoxButtonResult {
    fn from(value: &'static str) -> Self {
        Self::Custom(value.into())
    }
}

impl From<String> for MessageBoxButtonResult {
    fn from(value: String) -> Self {
        Self::Custom(value.into())
    }
}

impl From<SharedString> for MessageBoxButtonResult {
    fn from(value: SharedString) -> Self {
        Self::Custom(value)
    }
}

/// Button specification for [`MessageBox`] (e.g. [`MessageBoxButton::ok`], [`MessageBoxButton::cancel`]).
#[derive(Debug, Clone)]
pub struct MessageBoxButton {
    pub text: SharedString,
    pub result: MessageBoxButtonResult,
    pub default: bool,
    pub is_key_down: bool,
    pub kind: Option<PleasantButtonKind>,
}

impl MessageBoxButton {
    pub fn new(
        text: impl Into<SharedString>,
        result: impl Into<MessageBoxButtonResult>,
    ) -> Self {
        Self {
            text: text.into(),
            result: result.into(),
            default: false,
            is_key_down: false,
            kind: None,
        }
    }

    pub fn custom(text: impl Into<SharedString>, result: impl Into<SharedString>) -> Self {
        Self::new(text, MessageBoxButtonResult::Custom(result.into()))
    }

    pub fn ok() -> Self {
        Self::new("OK", MessageBoxButtonResult::Ok)
            .default(true)
            .is_key_down(true)
    }

    pub fn cancel() -> Self {
        Self::new("Cancel", MessageBoxButtonResult::Cancel)
    }

    pub fn yes() -> Self {
        Self::new("Yes", MessageBoxButtonResult::Yes)
            .default(true)
            .is_key_down(true)
    }

    pub fn no() -> Self {
        Self::new("No", MessageBoxButtonResult::No)
    }

    pub fn retry() -> Self {
        Self::new("Retry", MessageBoxButtonResult::Retry)
    }

    pub fn abort() -> Self {
        Self::new("Abort", MessageBoxButtonResult::Abort)
    }

    pub fn ignore() -> Self {
        Self::new("Ignore", MessageBoxButtonResult::Ignore)
    }

    pub fn close() -> Self {
        Self::new("Close", MessageBoxButtonResult::Close)
    }

    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self
    }

    pub fn default(mut self, is_default: bool) -> Self {
        self.default = is_default;
        self
    }

    pub fn is_key_down(mut self, enabled: bool) -> Self {
        self.is_key_down = enabled;
        self
    }

    pub fn kind(mut self, kind: PleasantButtonKind) -> Self {
        self.kind = Some(kind);
        self
    }

    fn resolve_kind(&self, style: MessageBoxStyle) -> PleasantButtonKind {
        if let Some(kind) = self.kind {
            return kind;
        }
        if self.default {
            match style {
                MessageBoxStyle::Danger => PleasantButtonKind::Danger,
                MessageBoxStyle::Default => PleasantButtonKind::Accent,
            }
        } else {
            PleasantButtonKind::Primary
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageBoxResult<T> {
    pub button: MessageBoxButtonResult,
    pub value: T,
}

/// Convenience modal dialog displaying title, message body, optional extra content, and action buttons.
pub struct MessageBox {
    title: SharedString,
    text: SharedString,
    buttons: Vec<MessageBoxButton>,
    additional_text: Option<SharedString>,
    style: MessageBoxStyle,
    extra_content: Option<ElementRenderer>,
    close_on_escape: bool,
    initial_focus: Option<FocusHandle>,
    min_width: Length,
    max_width: Option<Length>,
    min_height: Length,
    max_height: Option<Length>,
}

impl MessageBox {
    pub fn new(title: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            buttons: Vec::new(),
            additional_text: None,
            style: MessageBoxStyle::Default,
            extra_content: None,
            close_on_escape: true,
            initial_focus: None,
            min_width: MESSAGE_BOX_MIN_WIDTH.into(),
            max_width: None,
            min_height: MESSAGE_BOX_MIN_HEIGHT.into(),
            max_height: None,
        }
    }

    pub fn style(mut self, style: MessageBoxStyle) -> Self {
        self.style = style;
        self
    }

    pub fn danger(self) -> Self {
        self.style(MessageBoxStyle::Danger)
    }

    pub fn buttons(mut self, buttons: impl IntoIterator<Item = MessageBoxButton>) -> Self {
        self.buttons = buttons.into_iter().collect();
        self
    }

    pub fn button(mut self, button: MessageBoxButton) -> Self {
        self.buttons.push(button);
        self
    }

    pub fn additional_text(mut self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        if !text.trim().is_empty() {
            self.additional_text = Some(text);
        }
        self
    }

    pub fn extra_content<E: IntoElement>(
        mut self,
        builder: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.extra_content = Some(Rc::new(move |window, cx| {
            builder(window, cx).into_any_element()
        }));
        self
    }

    pub fn extra_view<V: Render + 'static>(self, view: Entity<V>) -> Self {
        self.extra_content(move |_, _| view.clone())
    }

    pub fn close_on_escape(mut self, enabled: bool) -> Self {
        self.close_on_escape = enabled;
        self
    }

    pub fn initial_focus(mut self, handle: FocusHandle) -> Self {
        self.initial_focus = Some(handle);
        self
    }

    pub fn min_width(mut self, width: impl Into<Length>) -> Self {
        self.min_width = width.into();
        self
    }

    pub fn max_width(mut self, width: impl Into<Length>) -> Self {
        self.max_width = Some(width.into());
        self
    }

    pub fn min_height(mut self, height: impl Into<Length>) -> Self {
        self.min_height = height.into();
        self
    }

    pub fn max_height(mut self, height: impl Into<Length>) -> Self {
        self.max_height = Some(height.into());
        self
    }

    pub fn show(
        self,
        window: &mut Window,
        cx: &mut App,
    ) -> DialogResultFuture<MessageBoxButtonResult> {
        self.build_dialog(Rc::new(|button, _| button))
            .show(window, cx)
    }

    pub fn open(
        self,
        window: &mut Window,
        cx: &mut App,
        on_close: impl FnOnce(Option<MessageBoxButtonResult>, &mut Window, &mut App) + 'static,
    ) {
        self.build_dialog(Rc::new(|button, _| button))
            .on_close(on_close)
            .open(window, cx);
    }

    pub fn show_with_value<T: 'static>(
        self,
        window: &mut Window,
        cx: &mut App,
        value_selector: impl Fn(&App) -> T + 'static,
    ) -> DialogResultFuture<MessageBoxResult<T>> {
        self.build_dialog(Self::value_mapper(value_selector))
            .show(window, cx)
    }

    pub fn open_with_value<T: 'static>(
        self,
        window: &mut Window,
        cx: &mut App,
        value_selector: impl Fn(&App) -> T + 'static,
        on_close: impl FnOnce(Option<MessageBoxResult<T>>, &mut Window, &mut App) + 'static,
    ) {
        self.build_dialog(Self::value_mapper(value_selector))
            .on_close(on_close)
            .open(window, cx);
    }

    fn value_mapper<T: 'static>(
        value_selector: impl Fn(&App) -> T + 'static,
    ) -> ResultMapper<MessageBoxResult<T>> {
        Rc::new(move |button, cx: &App| MessageBoxResult {
            button,
            value: value_selector(cx),
        })
    }

    fn build_dialog<T: 'static>(self, map_result: ResultMapper<T>) -> ContentDialog<T> {
        let buttons = if self.buttons.is_empty() {
            vec![MessageBoxButton::ok()]
        } else {
            self.buttons
        };

        let enter_result = buttons
            .iter()
            .find(|b| b.is_key_down)
            .map(|b| b.result.clone());

        let style = self.style;
        let title = self.title;
        let text = self.text;
        let additional_text = self.additional_text;
        let extra_content = self.extra_content;
        let instance_id = OverlayId::next().0;

        let buttons_for_panel = Rc::new(buttons);
        let map_for_panel = map_result.clone();

        let mut dialog = ContentDialog::<T>::new()
            .margin(MESSAGE_BOX_MARGIN)
            .min_width(self.min_width)
            .min_height(self.min_height)
            .close_on_escape(self.close_on_escape)
            .content_view(move |_handle, window, cx| {
                cx.new(|cx| {
                    MessageBoxBodyView::new(
                        MessageBoxBodyConfig {
                            scroll_id: instance_id,
                            title,
                            text,
                            style,
                            additional_text,
                            extra_content,
                        },
                        window,
                        cx,
                    )
                })
            })
            .bottom_panel(move |handle, _window, _cx| {
                let single_button = buttons_for_panel.len() == 1;

                dialog_action_row(
                    single_button
                        .then(|| div().flex_1().m(spx(5.0)).into_any_element())
                        .into_iter()
                        .chain(buttons_for_panel.iter().enumerate().map(|(idx, btn)| {
                            let handle = handle.clone();
                            let result_key = btn.result.clone();
                            let map_result = map_for_panel.clone();
                            let kind = btn.resolve_kind(style);

                            PleasantButton::new((
                                "message-box-btn",
                                instance_id.wrapping_mul(64).wrapping_add(idx as u64),
                            ))
                            .kind(kind)
                            .label(btn.text.clone())
                            .flex_1()
                            .m(spx(5.0))
                            .on_click(move |_, window, cx| {
                                let payload = map_result(result_key.clone(), cx);
                                handle.close(payload, window, cx);
                            })
                            .into_any_element()
                        })),
                )
                .gap_0()
            });

        if let Some(max_w) = self.max_width {
            dialog = dialog.max_width(max_w);
        }
        if let Some(max_h) = self.max_height {
            dialog = dialog.max_height(max_h);
        }
        if let Some(focus) = self.initial_focus {
            dialog = dialog.initial_focus(focus);
        }
        if let Some(enter_res) = enter_result {
            dialog = dialog.on_key_down(move |handle, event, window, cx| {
                if event.keystroke.key.as_str() == "enter" {
                    cx.stop_propagation();
                    let payload = map_result(enter_res.clone(), cx);
                    handle.close(payload, window, cx);
                }
            });
        }

        dialog
    }
}

struct MessageBoxBodyConfig {
    scroll_id: u64,
    title: SharedString,
    text: SharedString,
    style: MessageBoxStyle,
    additional_text: Option<SharedString>,
    extra_content: Option<ElementRenderer>,
}

struct MessageBoxBodyView {
    scroll_id: u64,
    title: SharedString,
    text: SharedString,
    style: MessageBoxStyle,
    extra_content: Option<ElementRenderer>,
    additional_text_state: Option<Entity<TextareaState>>,
}

impl MessageBoxBodyView {
    fn new(config: MessageBoxBodyConfig, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let additional_text_state = if config.extra_content.is_none() {
            config.additional_text.map(|content| {
                let state = cx.new(|cx| TextareaState::new(window, cx));
                state.update(cx, |s, cx| s.set_value(content, window, cx));
                state
            })
        } else {
            None
        };

        Self {
            scroll_id: config.scroll_id,
            title: config.title,
            text: config.text,
            style: config.style,
            extra_content: config.extra_content,
            additional_text_state,
        }
    }
}

impl Render for MessageBoxBodyView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let is_danger = self.style == MessageBoxStyle::Danger;

        let extra_element: Option<AnyElement> = if let Some(ref builder) = self.extra_content {
            Some(builder(window, cx))
        } else {
            self.additional_text_state.as_ref().map(|state| {
                PleasantTextBox::multiline(("message-box-additional-text", self.scroll_id), state)
                    .multiline_flat()
                    .read_only(true)
                    .font_family("Cascadia Code")
                    .text_size(spx(12.0))
                    .min_h(spx(100.0))
                    .max_h(spx(300.0))
                    .max_w(spx(600.0))
                    .into_any_element()
            })
        };

        let danger_header_corners = ResolvedCorners::uniform(CONTROL_CORNER_RADIUS)
            .inset(px(1.0), window.rem_size())
            .top_only();

        div()
            .size_full()
            .flex()
            .flex_col()
            .when(is_danger, |this| {
                this.child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .bg(theme.colors.danger_color())
                        .adapt_corners(danger_header_corners)
                        .px(spx(20.0))
                        .py(spx(14.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(spx(10.0))
                        .child(
                            PleasantIcon::ALERT_CIRCLE
                                .view()
                                .size(spx(20.0))
                                .text_color(rgb(0xffffff)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(spx(20.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xffffff))
                                .child(self.title.clone()),
                        ),
                )
            })
            .child(
                PleasantScrollViewer::new(("message-box-scroll", self.scroll_id))
                    .drag_scroll(false)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .p(spx(20.0))
                            .flex()
                            .flex_col()
                            .when(!is_danger && !self.title.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_size(spx(20.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(self.title.clone()),
                                )
                            })
                            .when(!self.text.is_empty(), |this| {
                                this.child(
                                    div()
                                        .when(!is_danger && !self.title.is_empty(), |d| {
                                            d.mt(spx(10.0))
                                        })
                                        .child(self.text.clone()),
                                )
                            })
                            .when_some(extra_element, |this, extra| {
                                this.child(div().mt(spx(10.0)).w_full().child(extra))
                            }),
                    ),
            )
    }
}