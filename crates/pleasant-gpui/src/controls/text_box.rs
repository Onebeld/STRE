//! Single-line and multi-line text input controls.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use gpui_base::input::InputState;
//! use pleasant_gpui::controls::text_box::PleasantTextBox;
//!
//! # fn example(state: Entity<InputState>) {
//! let input = PleasantTextBox::new("search-box", &state)
//!     .label("Search")
//!     .clearable(true);
//! # let _ = input;
//! # }
//! ```

use crate::constants::{
    CONTROL_CORNER_RADIUS, DISABLED_OPACITY, NORMAL_TRANSITION, ROUNDED_CONTROL_CORNER_RADIUS,
    TEXTAREA_SCROLL_STEP,
};
use crate::controls::scroll_bar::{pleasant_textarea_scrollbar, textarea_text_overflows_y};
use crate::controls::tool_tip::TooltipExt;
use crate::effects::scroll_physics::{
    step_scroll_physics, HasScrollPhysics, PleasantScrollPhysics, PleasantScrollPhysicsConfig,
};
use crate::icons::PleasantIcon;
use crate::state_layer::ControlState;
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::elements::ElementIdExt;
use crate::utils::input::pleasant_editor_style;
use crate::utils::transition::use_transition;
use gpui_base::input::{EditorScrollbarContext, InputAccessibility, InputEditorStyle};
use gpui_base::input::{Input, InputState, Textarea, TextareaState};
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::cell::RefCell;
use std::rc::Rc;
use crate::{impl_disableable, impl_lerp, impl_styled};
use crate::utils::color::ColorExt;
use crate::utils::interactive::{use_pointer_state, InteractiveExt, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack, v_stack};
use crate::utils::rem_scale::spx;
use crate::utils::style::PleasantStyledExt;

/// Visual chrome variant for [`PleasantTextBox`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PleasantTextBoxKind {
    #[default]
    Default,
    TextField,
    Multiline,
    MultilineFlat,
}

#[derive(Clone)]
enum TextBoxBackend {
    SingleLine(Entity<InputState>),
    MultiLine(Entity<TextareaState>),
}

impl TextBoxBackend {
    fn is_multiline(&self) -> bool {
        matches!(self, Self::MultiLine(_))
    }

    fn is_empty(&self, cx: &App) -> bool {
        match self {
            Self::SingleLine(s) => s.read(cx).value().is_empty(),
            Self::MultiLine(s) => s.read(cx).value().is_empty(),
        }
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        match self {
            Self::SingleLine(s) => s.focus_handle(cx).is_focused(window),
            Self::MultiLine(s) => s.focus_handle(cx).is_focused(window),
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::SingleLine(s) => s.focus_handle(cx).focus(window, cx),
            Self::MultiLine(s) => s.focus_handle(cx).focus(window, cx),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TextBoxVisual {
    bg: Rgba,
    border: Rgba,
}

impl_lerp!(TextBoxVisual { bg, border });

#[derive(Default)]
struct TextBoxChromeState {
    revealed: bool,
    last_password: bool,
    configured_textarea_id: Option<EntityId>,
    scrollbar_ctx: Rc<RefCell<Option<EditorScrollbarContext>>>,
    scroll_physics: PleasantScrollPhysics,
}

impl HasScrollPhysics for TextBoxChromeState {
    fn physics(&self) -> &PleasantScrollPhysics {
        &self.scroll_physics
    }

    fn physics_mut(&mut self) -> &mut PleasantScrollPhysics {
        &mut self.scroll_physics
    }
}

/// Text editor supporting labels, password masking, clear button, error text, and scrollbars.
#[derive(IntoElement)]
pub struct PleasantTextBox {
    id: ElementId,
    backend: TextBoxBackend,
    kind: PleasantTextBoxKind,
    label: Option<SharedString>,
    clearable: bool,
    password: bool,
    read_only: bool,
    disabled: bool,
    error: Option<SharedString>,
    inner_left: Option<AnyElement>,
    inner_right: Option<AnyElement>,
    style: StyleRefinement,
}

impl PleasantTextBox {
    /// Creates a single-line text box backed by `state`.
    pub fn new(id: impl Into<ElementId>, state: &Entity<InputState>) -> Self {
        Self::with_backend(
            id.into(),
            TextBoxBackend::SingleLine(state.clone()),
            PleasantTextBoxKind::Default,
        )
    }

    /// Creates a multi-line text area backed by `state`.
    pub fn multiline(id: impl Into<ElementId>, state: &Entity<TextareaState>) -> Self {
        Self::with_backend(
            id.into(),
            TextBoxBackend::MultiLine(state.clone()),
            PleasantTextBoxKind::Multiline,
        )
    }

    fn with_backend(
        id: ElementId,
        backend: TextBoxBackend,
        kind: PleasantTextBoxKind,
    ) -> Self {
        Self {
            id,
            backend,
            kind,
            label: None,
            clearable: false,
            password: false,
            read_only: false,
            disabled: false,
            error: None,
            inner_left: None,
            inner_right: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn kind(mut self, kind: PleasantTextBoxKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn text_field(self) -> Self {
        self.kind(PleasantTextBoxKind::TextField)
    }

    pub fn multiline_flat(self) -> Self {
        self.kind(PleasantTextBoxKind::MultilineFlat)
    }

    pub fn label(mut self, text: impl Into<SharedString>) -> Self {
        self.label = Some(text.into());
        self
    }

    pub fn clearable(mut self, enabled: bool) -> Self {
        self.clearable = enabled;
        self
    }

    pub fn password(mut self, enabled: bool) -> Self {
        self.password = enabled;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn error(mut self, message: impl Into<SharedString>) -> Self {
        self.error = Some(message.into());
        self
    }

    pub fn inner_left(mut self, element: impl IntoElement) -> Self {
        self.inner_left = Some(element.into_any_element());
        self
    }

    pub fn inner_right(mut self, element: impl IntoElement) -> Self {
        self.inner_right = Some(element.into_any_element());
        self
    }

    fn corner_radius(&self) -> Rems {
        match self.kind {
            PleasantTextBoxKind::Default => ROUNDED_CONTROL_CORNER_RADIUS,
            PleasantTextBoxKind::TextField | PleasantTextBoxKind::Multiline => {
                CONTROL_CORNER_RADIUS
            }
            PleasantTextBoxKind::MultilineFlat => spx(0.0),
        }
    }
}

impl_styled!(PleasantTextBox);
impl_disableable!(PleasantTextBox);

impl RenderOnce for PleasantTextBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_multiline = self.backend.is_multiline();
        let is_empty = self.backend.is_empty(cx);
        let is_focused = !self.disabled && self.backend.is_focused(window, cx);
        let corner_radius = self.corner_radius();

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);

        let (editor_style, target_visual, text_primary, text_secondary, hover_bg, danger_color) = {
            let editor_style = pleasant_editor_style(cx);
            let theme = cx.global::<AppTheme>();
            let accent = cx.global::<crate::system_accent::SystemAccent>();
            let base_bg = theme.colors.control_color();
            let active_bg = theme.colors.apply_state(base_bg, ControlState::Hover);

            let target = TextBoxVisual {
                bg: if is_focused || pointer.hovered {
                    active_bg
                } else {
                    base_bg
                },
                border: if self.error.is_some() {
                    theme.colors.danger_color()
                } else if is_focused {
                    accent.light_3
                } else {
                    accent.light_3.with_alpha(0.0)
                },
            };

            (
                editor_style,
                target,
                theme.colors.text_color_1(),
                theme.colors.text_color_2(),
                Hsla::from(active_bg),
                theme.colors.danger_color(),
            )
        };

        let visual = use_transition(
            self.id.with_suffix("visual"),
            target_visual,
            NORMAL_TRANSITION,
            window,
            cx,
        );

        let chrome = window.use_keyed_state(self.id.with_suffix("chrome"), cx, |_, _| {
            TextBoxChromeState::default()
        });

        let (revealed, needs_mask_sync, scrollbar_ctx_slot, configured_textarea_id) =
            chrome.update(cx, |c, _| {
                let mut sync_mask = false;
                if self.password != c.last_password {
                    c.last_password = self.password;
                    c.revealed = false;
                    sync_mask = true;
                } else if self.password && is_empty && c.revealed {
                    c.revealed = false;
                    sync_mask = true;
                }
                (
                    c.revealed,
                    sync_mask,
                    c.scrollbar_ctx.clone(),
                    c.configured_textarea_id,
                )
            });

        if needs_mask_sync
            && let TextBoxBackend::SingleLine(ref state) = self.backend
        {
            state.update(cx, |s, cx| s.set_masked(self.password && !revealed, window, cx));
        }

        let physics_cfg = PleasantScrollPhysicsConfig {
            can_scroll_x: false,
            can_scroll_y: true,
            animated_scroll: true,
            inertia_enabled: true,
            scroll_step: TEXTAREA_SCROLL_STEP,
        };

        if let TextBoxBackend::MultiLine(ref textarea) = self.backend
            && let Some(ctx) = scrollbar_ctx_slot.borrow().clone()
            && step_scroll_physics(&chrome, &ctx, physics_cfg, window, cx)
        {
            textarea.update(cx, |_, cx| cx.notify());
        }

        let show_clear =
            self.clearable && !is_multiline && !self.read_only && !self.disabled && !is_empty;
        let show_reveal = self.password && !is_multiline && !self.disabled && !is_empty;

        let inner_input: AnyElement = match &self.backend {
            TextBoxBackend::SingleLine(state) => {
                state.update(cx, |s, cx| {
                    configure_editor_state(s, editor_style, self.disabled, self.read_only, &self.label, cx);
                });
                Input::new(state).into_any_element()
            }
            TextBoxBackend::MultiLine(state) => {
                let textarea_id = state.entity_id();
                let needs_sb = configured_textarea_id != Some(textarea_id);
                let sb_id = self.id.with_suffix("scrollbar");
                state.update(cx, |s, cx| {
                    configure_editor_state(s, editor_style, self.disabled, self.read_only, &self.label, cx);
                    if needs_sb {
                        s.set_scrollbar_renderer(Some(pleasant_textarea_scrollbar(
                            sb_id,
                            state.clone(),
                            scrollbar_ctx_slot.clone(),
                            true,
                        )));
                    }
                });
                if needs_sb {
                    chrome.update(cx, |c, _| c.configured_textarea_id = Some(textarea_id));
                }
                Textarea::new(state).into_any_element()
            }
        };

        let scroll_interceptor = match &self.backend {
            TextBoxBackend::MultiLine(textarea) if !self.disabled => Some(render_scroll_interceptor(
                &chrome,
                textarea,
                &scrollbar_ctx_slot,
                physics_cfg,
            )),
            _ => None,
        };

        let trailing_actions = render_trailing_actions(
            &self.id,
            &self.backend,
            &chrome,
            show_clear,
            show_reveal,
            revealed,
            text_primary,
            hover_bg,
        );

        let mut field = h_stack()
            .id(self.id.clone())
            .relative()
            .min_w(spx(64.0))
            .map(|this| {
                if is_multiline {
                    this.items_start()
                } else {
                    this.h(spx(32.0))
                }
            })
            .rounded(corner_radius)
            .bg(visual.bg)
            .border_1()
            .border_color(visual.border)
            .text_color(text_primary)
            .disabled_style(self.disabled)
            .when(!self.disabled, |this| {
                let focus_backend = self.backend.clone();

                this.track_pointer(&pointer_state)
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if !window.default_prevented() {
                            focus_backend.focus(window, cx);
                        }
                    })
            })
            .when_some(self.inner_left, |this, left| this.child(left))
            .child(
                h_stack()
                    .flex_1()
                    .when(is_multiline, |this| this.h_full())
                    .px(spx(10.0))
                    .py(spx(5.0))
                    .child(inner_input),
            )
            .children(trailing_actions)
            .when_some(self.error, |this, err_msg| {
                this.child(
                    center()
                        .mr(spx(6.0))
                        .stop_click_propagation()
                        .child(
                            PleasantIcon::ALERT_CIRCLE
                                .view()
                                .size(spx(16.0))
                                .text_color(danger_color),
                        )
                        .with_tooltip(self.id.with_suffix("error-tip"), err_msg, false),
                )
            })
            .when_some(self.inner_right, |this, right| this.child(right))
            .when_some(scroll_interceptor, |this, el| this.child(el));

        let Some(label) = self.label else {
            field.style().refine(&self.style);
            return field.into_any_element();
        };

        let label_focus = self.backend.clone();
        let mut container = v_stack()
            .gap(spx(4.0))
            .child(
                div()
                    .pl(spx(2.0))
                    .text_role(TextRole::Caption)
                    .text_color(text_secondary)
                    .when(self.disabled, |this| this.opacity(DISABLED_OPACITY))
                    .when(!self.disabled, |this| {
                        this.cursor_default()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                label_focus.focus(window, cx);
                            })
                    })
                    .child(label),
            )
            .child(field.w_full().when(is_multiline, |this| this.flex_1()));

        container.style().refine(&self.style);
        container.into_any_element()
    }
}

trait EditorStateConfigurable: Sized {
    fn configure_editor(
        &mut self,
        style: InputEditorStyle,
        disabled: bool,
        read_only: bool,
        label: &Option<SharedString>,
        cx: &mut Context<Self>,
    );
}

impl EditorStateConfigurable for InputState {
    fn configure_editor(
        &mut self,
        style: InputEditorStyle,
        disabled: bool,
        read_only: bool,
        label: &Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.set_editor_style(style);
        self.set_disabled(disabled, cx);
        self.set_readonly(read_only, cx);
        if let Some(label) = label.clone() {
            self.set_accessibility(InputAccessibility::new(None).with_label(Some(label)));
        }
    }
}

impl EditorStateConfigurable for TextareaState {
    fn configure_editor(
        &mut self,
        style: InputEditorStyle,
        disabled: bool,
        read_only: bool,
        label: &Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.set_editor_style(style);
        self.set_disabled(disabled, cx);
        self.set_readonly(read_only, cx);
        if let Some(label) = label.clone() {
            self.set_accessibility(InputAccessibility::new(None).with_label(Some(label)));
        }
    }
}

fn configure_editor_state<T: EditorStateConfigurable>(
    editor: &mut T,
    style: InputEditorStyle,
    disabled: bool,
    read_only: bool,
    label: &Option<SharedString>,
    cx: &mut Context<T>,
) {
    editor.configure_editor(style, disabled, read_only, label, cx);
}

#[allow(clippy::too_many_arguments)]
fn render_trailing_actions(
    id: &ElementId,
    backend: &TextBoxBackend,
    chrome: &Entity<TextBoxChromeState>,
    show_clear: bool,
    show_reveal: bool,
    revealed: bool,
    text_primary: Rgba,
    hover_bg: Hsla,
) -> Vec<AnyElement> {
    let TextBoxBackend::SingleLine(state) = backend else {
        return Vec::new();
    };

    let mut actions = Vec::new();
    if show_clear {
        let clear_state = state.clone();
        actions.push(
            action_icon_button(
                id.with_suffix("clear"),
                PleasantIcon::CLOSE,
                spx(12.0),
                spx(6.0),
                text_primary,
                hover_bg,
            )
            .stop_click_propagation()
            .on_click(move |_, window, cx| {
                clear_state.update(cx, |s, cx| s.set_value("", window, cx));
                clear_state.focus_handle(cx).focus(window, cx);
            })
            .into_any_element(),
        );
    }

    if show_reveal {
        let reveal_state = state.clone();
        let chrome_toggle = chrome.clone();
        let icon = if revealed {
            PleasantIcon::PASSWORD_HIDE
        } else {
            PleasantIcon::PASSWORD_REVEAL
        };
        actions.push(
            action_icon_button(
                id.with_suffix("reveal"),
                icon,
                spx(12.0),
                spx(4.0),
                text_primary,
                hover_bg,
            )
            .stop_click_propagation()
            .on_click(move |_, window, cx| {
                let next_revealed = chrome_toggle.update(cx, |c, cx| {
                    c.revealed = !c.revealed;
                    cx.notify();
                    c.revealed
                });
                reveal_state.update(cx, |s, cx| s.set_masked(!next_revealed, window, cx));
            })
            .into_any_element(),
        );
    }

    actions
}

fn render_scroll_interceptor(
    chrome: &Entity<TextBoxChromeState>,
    textarea: &Entity<TextareaState>,
    ctx_slot: &Rc<RefCell<Option<EditorScrollbarContext>>>,
    physics_cfg: PleasantScrollPhysicsConfig,
) -> AnyElement {
    let chrome_wheel = chrome.clone();
    let textarea_wheel = textarea.clone();
    let ctx_slot = ctx_slot.clone();

    canvas(
        |_, _, _| {},
        move |bounds, _, window, _cx| {
            let chrome_wheel = chrome_wheel.clone();
            let textarea_wheel = textarea_wheel.clone();
            let ctx_slot = ctx_slot.clone();

            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !bounds.contains(&event.position) {
                    return;
                }
                let window_id = window.window_handle().window_id();
                if crate::controls::overlay::PleasantOverlayHost::for_window(window, cx)
                    .is_some_and(|h| h.read(cx).has_modals())
                    || crate::controls::popup::ActivePopupRegistry::contains_any(
                        window_id,
                        event.position,
                        cx,
                    )
                {
                    return;
                }
                let Some(ctx) = ctx_slot.borrow().clone() else {
                    return;
                };
                if !textarea_text_overflows_y(&textarea_wheel, &ctx, cx) {
                    return;
                }

                let (changed, animating) = chrome_wheel.update(cx, |c, cx| {
                    let changed = c.scroll_physics.apply_scroll_delta(event.delta, &ctx, physics_cfg);
                    if changed {
                        cx.notify();
                    }
                    let animating = c.scroll_physics.needs_step(&ctx, physics_cfg);
                    (changed, animating)
                });

                if changed {
                    textarea_wheel.update(cx, |_, cx| cx.notify());
                }
                if changed || animating {
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .size_full()
    .into_any_element()
}

fn action_icon_button(
    id: impl Into<ElementId>,
    icon: PleasantIcon,
    icon_size: Rems,
    padding: Rems,
    fg: Rgba,
    hover_bg: Hsla,
) -> Stateful<Div> {
    center()
        .id(id)
        .m(spx(5.0))
        .p(padding)
        .rounded(ROUNDED_CONTROL_CORNER_RADIUS)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(icon.view().size(icon_size).text_color(fg))
}