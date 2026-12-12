use crate::constants::{CONTROL_CORNER_RADIUS, NORMAL_TRANSITION, ROUNDED_CONTROL_CORNER_RADIUS, TEXTAREA_SCROLL_STEP};
use crate::controls::scroll_bar::{pleasant_textarea_scrollbar, textarea_text_overflows_y};
use crate::controls::tool_tip::TooltipExt;
use crate::effects::scroll_physics::{PleasantScrollPhysics, PleasantScrollPhysicsConfig};
use crate::icons::PleasantIcon;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::elements::ElementIdExt;
use crate::utils::transition::{Lerp, PleasantTransition};
use gpui_kit::base::input::EditorScrollbarContext;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;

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

impl Lerp for TextBoxVisual {
    fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            bg: self.bg.lerp(target.bg, t),
            border: self.border.lerp(target.border, t),
        }
    }
}

struct TextBoxChromeState {
    hovered: bool,
    revealed: bool,
    mask_initialized: bool,
    scrollbar_ctx: Rc<RefCell<Option<EditorScrollbarContext>>>,
    scroll_physics: PleasantScrollPhysics,
    transition: PleasantTransition<TextBoxVisual>,
}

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
    pub fn new(id: impl Into<ElementId>, state: &Entity<InputState>) -> Self {
        Self::with_backend(
            id.into(),
            TextBoxBackend::SingleLine(state.clone()),
            PleasantTextBoxKind::Default,
        )
    }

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

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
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

    fn corner_radius(&self) -> Pixels {
        match self.kind {
            PleasantTextBoxKind::Default => ROUNDED_CONTROL_CORNER_RADIUS,
            PleasantTextBoxKind::TextField | PleasantTextBoxKind::Multiline => {
                CONTROL_CORNER_RADIUS
            }
            PleasantTextBoxKind::MultilineFlat => px(0.0),
        }
    }
}

impl Styled for PleasantTextBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PleasantTextBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_multiline = self.backend.is_multiline();
        let is_empty = self.backend.is_empty(cx);
        let is_focused = !self.disabled && self.backend.is_focused(window, cx);
        let corner_radius = self.corner_radius();

        let theme = cx.global::<AppTheme>().clone();
        let accent = *cx.global::<SystemAccent>();

        let transparent_border = Rgba {
            r: accent.light_3.r,
            g: accent.light_3.g,
            b: accent.light_3.b,
            a: 0.0,
        };

        let compute_visual = |hovered: bool| {
            let bg = if is_focused || hovered {
                theme.colors.control_color_2()
            } else {
                theme.colors.control_color_1()
            };
            let border = if self.error.is_some() {
                theme.colors.danger_color()
            } else if is_focused {
                accent.light_3
            } else {
                transparent_border
            };
            TextBoxVisual { bg, border }
        };

        let chrome = window.use_keyed_state(
            self.id.with_suffix("chrome"),
            cx,
            |_, _| TextBoxChromeState {
                hovered: false,
                revealed: false,
                mask_initialized: false,
                scrollbar_ctx: Rc::new(RefCell::new(None)),
                scroll_physics: PleasantScrollPhysics::default(),
                transition: PleasantTransition::new(compute_visual(false), NORMAL_TRANSITION),
            },
        );

        let (visual, revealed, needs_mask_init, scrollbar_ctx_slot) = chrome.update(cx, |c, _| {
            if self.disabled {
                c.hovered = false;
            }
            let init_mask = self.password && !c.mask_initialized;
            if init_mask {
                c.mask_initialized = true;
            }
            let target = compute_visual(c.hovered);
            (
                c.transition.evaluate(target, window),
                c.revealed,
                init_mask,
                c.scrollbar_ctx.clone(),
            )
        });

        if needs_mask_init {
            if let TextBoxBackend::SingleLine(ref state) = self.backend {
                state.update(cx, |s, cx| s.set_masked(true, window, cx));
            }
        }

        let physics_cfg = PleasantScrollPhysicsConfig {
            can_scroll_x: false,
            can_scroll_y: true,
            animated_scroll: true,
            inertia_enabled: true,
            scroll_step: TEXTAREA_SCROLL_STEP,
        };

        if let TextBoxBackend::MultiLine(ref textarea) = self.backend {
            if let Some(ctx) = scrollbar_ctx_slot.borrow().clone() {
                if chrome.read(cx).scroll_physics.needs_step(&ctx, physics_cfg) {
                    let needs_next =
                        chrome.update(cx, |c, _| c.scroll_physics.step(&ctx, physics_cfg));
                    textarea.update(cx, |_, cx| cx.notify());
                    if needs_next {
                        window.request_animation_frame();
                    }
                }
            }
        }

        let show_clear =
            self.clearable && !is_multiline && !self.read_only && !self.disabled && !is_empty;
        let show_reveal = self.password && !is_multiline && !self.disabled && !is_empty;

        let inner_input: AnyElement = match &self.backend {
            TextBoxBackend::SingleLine(state) => Input::new(state)
                .id(self.id.with_suffix("inner"))
                .appearance(false)
                .bordered(false)
                .focus_bordered(false)
                .disabled(self.disabled)
                .readonly(self.read_only)
                .when_some(self.label.clone(), |this, label| this.aria_label(label))
                .p_0()
                .h_auto()
                .text_color(theme.colors.text_color_1())
                .into_any_element(),
            TextBoxBackend::MultiLine(state) => {
                let sb_id = self.id.with_suffix("scrollbar");
                state.update(cx, |s, _| {
                    s.set_scrollbar_renderer(Some(pleasant_textarea_scrollbar(
                        sb_id,
                        state.clone(),
                        scrollbar_ctx_slot.clone(),
                        true,
                    )));
                });

                Textarea::new(state)
                    .appearance(false)
                    .bordered(false)
                    .disabled(self.disabled)
                    .readonly(self.read_only)
                    .when_some(self.label.clone(), |this, label| this.aria_label(label))
                    .p_0()
                    .h(relative(1.0))
                    .text_color(theme.colors.text_color_1())
                    .into_any_element()
            }
        };

        let scroll_interceptor = match &self.backend {
            TextBoxBackend::MultiLine(textarea) if !self.disabled => {
                let chrome_wheel = chrome.clone();
                let textarea_wheel = textarea.clone();
                let ctx_slot = scrollbar_ctx_slot.clone();

                Some(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _cx| {
                            let chrome_wheel = chrome_wheel.clone();
                            let textarea_wheel = textarea_wheel.clone();
                            let ctx_slot = ctx_slot.clone();

                            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                                if phase != DispatchPhase::Capture
                                    || !bounds.contains(&event.position)
                                {
                                    return;
                                }
                                let Some(ctx) = ctx_slot.borrow().clone() else {
                                    return;
                                };
                                if !textarea_text_overflows_y(&textarea_wheel, &ctx, cx) {
                                    return;
                                }

                                let changed = chrome_wheel.update(cx, |c, cx| {
                                    if c.scroll_physics
                                        .apply_scroll_delta(event.delta, &ctx, physics_cfg)
                                    {
                                        cx.notify();
                                        true
                                    } else {
                                        false
                                    }
                                });

                                if changed {
                                    textarea_wheel.update(cx, |_, cx| cx.notify());
                                    cx.stop_propagation();
                                }
                            });
                        },
                    )
                        .absolute()
                        .inset_0()
                        .size_full(),
                )
            }
            _ => None,
        };

        let mut field = div()
            .id(self.id.clone())
            .relative()
            .min_w(px(64.0))
            .min_h(px(32.0))
            .flex()
            .flex_row()
            .when(!is_multiline, |this| this.items_center())
            .when(is_multiline, |this| this.items_start())
            .rounded(corner_radius)
            .bg(visual.bg)
            .border_1()
            .border_color(visual.border)
            .text_color(theme.colors.text_color_1())
            .when(self.disabled, |this| {
                this.opacity(0.5).cursor_not_allowed()
            })
            .when(!self.disabled, |this| {
                let chrome_hover = chrome.clone();
                let focus_backend = self.backend.clone();

                this.on_hover(move |&hovered, window, cx| {
                    chrome_hover.update(cx, |c, cx| {
                        if c.hovered != hovered {
                            c.hovered = hovered;
                            cx.notify();
                        }
                    });
                })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if !window.default_prevented() {
                            focus_backend.focus(window, cx);
                        }
                    })
            })
            .when_some(self.inner_left, |this, left| this.child(left))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(is_multiline, |this| this.h_full())
                    .px(px(10.0))
                    .py(px(5.0))
                    .flex()
                    .items_center()
                    .child(inner_input),
            )
            .when(show_clear, |this| {
                if let TextBoxBackend::SingleLine(ref state) = self.backend {
                    let state = state.clone();
                    this.child(
                        action_icon_button(
                            self.id.with_suffix("clear"),
                            PleasantIcon::CLOSE,
                            px(14.0),
                            px(6.0),
                            &theme,
                        )
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(move |_, window, cx| {
                                state.update(cx, |s, cx| s.set_value("", window, cx));
                                state.focus_handle(cx).focus(window, cx);
                            }),
                    )
                } else {
                    this
                }
            })
            .when(show_reveal, |this| {
                if let TextBoxBackend::SingleLine(ref state) = self.backend {
                    let state = state.clone();
                    let chrome_toggle = chrome.clone();
                    let icon = if revealed {
                        PleasantIcon::PASSWORD_HIDE
                    } else {
                        PleasantIcon::PASSWORD_REVEAL
                    };
                    this.child(
                        action_icon_button(
                            self.id.with_suffix("reveal"),
                            icon,
                            px(14.0),
                            px(4.0),
                            &theme,
                        )
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(move |_, window, cx| {
                                let next_revealed = chrome_toggle.update(cx, |c, cx| {
                                    c.revealed = !c.revealed;
                                    cx.notify();
                                    c.revealed
                                });
                                state.update(cx, |s, cx| s.set_masked(!next_revealed, window, cx));
                            }),
                    )
                } else {
                    this
                }
            })
            .when_some(self.error, |this, err_msg| {
                this.child(
                    div()
                        .mr(px(6.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            PleasantIcon::ALERT_CIRCLE
                                .into_icon()
                                .size(px(16.0))
                                .text_color(theme.colors.danger_color()),
                        )
                        .with_tooltip(self.id.with_suffix("error-tip"), err_msg),
                )
            })
            .when_some(self.inner_right, |this, right| this.child(right))
            .when_some(scroll_interceptor, |this, el| this.child(el));

        let Some(label) = self.label else {
            field.style().refine(&self.style);
            return field.into_any_element();
        };

        let label_focus = self.backend.clone();
        let mut container = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .pl(px(2.0))
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.colors.text_color_2())
                    .when(self.disabled, |this| this.opacity(0.5))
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

fn action_icon_button(
    id: impl Into<ElementId>,
    icon: PleasantIcon,
    icon_size: Pixels,
    padding: Pixels,
    theme: &AppTheme,
) -> Stateful<Div> {
    let hover_bg: Hsla = theme.colors.control_color_2().into();
    div()
        .id(id)
        .m(px(5.0))
        .p(padding)
        .rounded(ROUNDED_CONTROL_CORNER_RADIUS)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            icon.into_icon()
                .size(icon_size)
                .text_color(theme.colors.text_color_1()),
        )
}