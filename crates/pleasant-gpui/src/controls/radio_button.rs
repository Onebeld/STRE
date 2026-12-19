//! Radio button (`Default` dot or `Button` segment) and exclusive [`PleasantRadioGroup`].
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::radio_button::{PleasantRadioGroup, RadioButtonKind};
//!
//! let group = PleasantRadioGroup::new("align-group")
//!     .buttoned()
//!     .horizontal()
//!     .option("left", "Left")
//!     .option("center", "Center")
//!     .option("right", "Right")
//!     .default_selected(Some("left"))
//!     .on_change(|val, _window, _cx| {
//!         let _ = val;
//!     });
//! # let _ = group;
//! ```

use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::Disableable;
use crate::constants::{NORMAL_TRANSITION, ROUNDED_CONTROL_CORNER_RADIUS};
use crate::controls::button::{sized_button_icon, PleasantButtonKind, PleasantButtonSize};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIconView;
use crate::{impl_disableable, impl_styled};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::callbacks::{ActionHandler, SharedValueHandler};
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, PointerState, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack, v_stack};
use crate::utils::rem_scale::{px_to_spx, spx};
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_bool_transition, use_transition, Lerp, PleasantEasing};

const BUTTON_HOVER_DURATION: Duration = Duration::from_millis(150);

/// Presentation style for radio options (`Default` ring indicator or segmented `Button`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RadioButtonKind {
    #[default]
    Default,
    Button,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct RadioVisual {
    bg: Rgba,
    border: Rgba,
    glyph_scale: f32,
    glyph_opacity: f32,
    group_opacity: f32,
}

impl Lerp for RadioVisual {
    fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            bg: self.bg.lerp(target.bg, t),
            border: self.border.lerp(target.border, t),
            glyph_scale: self.glyph_scale.lerp(target.glyph_scale, t),
            glyph_opacity: self.glyph_opacity.lerp(target.glyph_opacity, t),
            group_opacity: self.group_opacity.lerp(target.group_opacity, t),
        }
    }
}

impl RadioVisual {
    fn target(checked: bool, pointer: PointerState, theme: &AppTheme, accent: &SystemAccent) -> Self {
        if checked {
            let bg = if pointer.is_hot() {
                accent.light_2
            } else {
                accent.light_3
            };
            let group_opacity = if pointer.pressed { 0.6 } else { 1.0 };
            Self {
                bg,
                border: accent.light_1,
                glyph_scale: 1.0,
                glyph_opacity: 1.0,
                group_opacity,
            }
        } else {
            Self {
                bg: theme.colors.control_bg(pointer),
                border: theme.colors.control_border_color(),
                glyph_scale: 0.7,
                glyph_opacity: 0.0,
                group_opacity: 1.0,
            }
        }
    }
}

/// Standalone radio button control supporting standard circle and button-pill appearances.
#[derive(IntoElement)]
pub struct PleasantRadioButton {
    id: ElementId,
    kind: RadioButtonKind,
    size: PleasantButtonSize,
    checked: bool,
    disabled: bool,
    icon: Option<PleasantIconView>,
    content: Option<AnyElement>,
    on_select: Option<ActionHandler>,
    style: StyleRefinement,
}

impl PleasantRadioButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            kind: RadioButtonKind::Default,
            size: PleasantButtonSize::Small,
            checked: false,
            disabled: false,
            icon: None,
            content: None,
            on_select: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn kind(mut self, kind: RadioButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn buttoned(self) -> Self {
        self.kind(RadioButtonKind::Button)
    }

    pub fn with_size(mut self, size: PleasantButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn icon(mut self, icon: impl Into<PleasantIconView>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn label(self, label: impl Into<SharedString>) -> Self {
        self.content(label.into())
    }

    pub fn content(mut self, element: impl IntoElement) -> Self {
        self.content = Some(element.into_any_element());
        self
    }

    pub fn on_select(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantRadioButton);
impl_styled!(PleasantRadioButton);

impl RenderOnce for PleasantRadioButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        match self.kind {
            RadioButtonKind::Default => self.render_default(window, cx),
            RadioButtonKind::Button => self.render_buttoned(window, cx),
        }
    }
}

impl PleasantRadioButton {
    fn render_default(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);

        let (target, text_color, dot_color) = {
            let theme = cx.global::<AppTheme>();
            let accent = cx.global::<SystemAccent>();
            (
                RadioVisual::target(self.checked, pointer, theme, accent),
                theme.colors.text_color_1(),
                accent.light_3_foreground,
            )
        };

        let visual = use_transition(
            self.id.with_suffix("visual"),
            target,
            NORMAL_TRANSITION,
            window,
            cx,
        );

        let glyph = center()
            .w(spx(20.0))
            .h(spx(32.0))
            .mr(spx(5.0))
            .flex_shrink_0()
            .opacity(visual.group_opacity)
            .child(
                center()
                    .relative()
                    .size(spx(20.0))
                    .rounded_full()
                    .border_1()
                    .bg(visual.bg)
                    .border_color(visual.border)
                    .when(visual.glyph_opacity > 0.001, |this| {
                        this.child(
                            div()
                                .size(spx(8.0 * visual.glyph_scale))
                                .rounded_full()
                                .opacity(visual.glyph_opacity)
                                .bg(dot_color),
                        )
                    }),
            );

        let checked = self.checked;
        let on_select = self.on_select;

        let mut root = h_stack()
            .id(self.id)
            .text_color(text_color)
            .disabled_style(self.disabled)
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .track_pointer(&pointer_state)
                    .on_click(move |_, window, cx| {
                        if !checked && let Some(ref cb) = on_select {
                            cb(window, cx);
                        }
                    })
            })
            .child(glyph)
            .when_some(self.content, |this, content| {
                this.child(h_stack().flex_1().child(content))
            });

        root.style().refine(&self.style);
        root.into_any_element()
    }

    fn render_buttoned(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);

        let progress = use_bool_transition(
            self.id.with_suffix("hover"),
            pointer.is_hot(),
            (BUTTON_HOVER_DURATION, PleasantEasing::EaseInOut),
            window,
            cx,
        );

        let spec = PleasantButtonKind::Primary.resolve_spec(cx);
        let accent = *cx.global::<SystemAccent>();
        let (height, pad_x, text_size) = self.size.metrics();

        let (bg, fg_color, ripple_color, font_weight) = if self.checked {
            let start = lerp_color(accent.color.into(), accent.light_1.into(), progress);
            let end = lerp_color(accent.light_2.into(), accent.light_1.into(), progress);
            let bg = if progress >= 0.999 {
                Background::from(end)
            } else {
                linear_gradient(
                    90.0,
                    linear_color_stop(start, 0.0),
                    linear_color_stop(end, 1.0),
                )
            };
            (
                bg,
                Hsla::from(accent.light_2_foreground),
                hsla(0.0, 0.0, 0.0, 0.2),
                FontWeight::SEMIBOLD,
            )
        } else {
            (
                Background::from(lerp_color(spec.bg_base, spec.bg_hover, progress)),
                spec.fg_base,
                spec.ripple_color,
                spec.font_weight,
            )
        };

        let checked = self.checked;
        let on_select = self.on_select;

        let mut root = center()
            .id(self.id.clone())
            .gap_2()
            .h(height)
            .px(pad_x)
            .rounded(px_to_spx(ROUNDED_CONTROL_CORNER_RADIUS))
            .bg(bg)
            .text_color(fg_color)
            .text_size(text_size)
            .font_weight(font_weight)
            .disabled_style(self.disabled)
            .when_some(self.icon, |this, icon| this.child(sized_button_icon(icon)))
            .when_some(self.content, |this, content| this.child(content))
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .track_pointer(&pointer_state)
                    .on_click(move |_, window, cx| {
                        if !checked && let Some(ref cb) = on_select {
                            cb(window, cx);
                        }
                    })
            });

        root.style().refine(&self.style);

        if !self.disabled {
            root = root.with_ripple(self.id, RippleConfig::new(ripple_color), window, cx);
        }

        root.into_any_element()
    }
}

struct RadioOption<T> {
    value: T,
    label: SharedString,
}

/// Mutually exclusive radio selection group over typed option values `T`.
#[derive(IntoElement)]
pub struct PleasantRadioGroup<T: PartialEq + Clone + 'static> {
    id: ElementId,
    options: Vec<RadioOption<T>>,
    selected: Option<T>,
    default_selected: Option<T>,
    kind: RadioButtonKind,
    horizontal: bool,
    gap: Rems,
    disabled: bool,
    on_change: Option<SharedValueHandler<T>>,
    style: StyleRefinement,
}

impl<T: PartialEq + Clone + 'static> PleasantRadioGroup<T> {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            selected: None,
            default_selected: None,
            kind: RadioButtonKind::Default,
            horizontal: false,
            gap: spx(5.0),
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn option(mut self, value: T, label: impl Into<SharedString>) -> Self {
        self.options.push(RadioOption {
            value,
            label: label.into(),
        });
        self
    }

    pub fn selected(mut self, value: Option<T>) -> Self {
        self.selected = value;
        self
    }

    pub fn default_selected(mut self, value: Option<T>) -> Self {
        self.default_selected = value;
        self
    }

    pub fn buttoned(mut self) -> Self {
        self.kind = RadioButtonKind::Button;
        self
    }

    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    pub fn gap(mut self, gap: Rems) -> Self {
        self.gap = gap;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(T, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(std::rc::Rc::new(handler));
        self
    }
}

impl<T: PartialEq + Clone + 'static> gpui_base::Disableable for PleasantRadioGroup<T> {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<T: PartialEq + Clone + 'static> Styled for PleasantRadioGroup<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<T: PartialEq + Clone + 'static> RenderOnce for PleasantRadioGroup<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let default_selected = self.default_selected;
        let state = window.use_keyed_state(self.id.with_suffix("group-sel"), cx, |_, _| {
            default_selected
        });
        let controlled = self.selected.is_some();
        let active = self.selected.or_else(|| state.read(cx).clone());

        let mut container = if self.horizontal {
            h_stack().gap(self.gap)
        } else {
            v_stack().gap(self.gap)
        };

        for (idx, opt) in self.options.into_iter().enumerate() {
            let is_checked = active.as_ref().is_some_and(|v| v == &opt.value);
            let value = opt.value;
            let state_ref = state.clone();
            let on_change = self.on_change.clone();

            let btn = PleasantRadioButton::new(self.id.with_index(idx))
                .kind(self.kind)
                .checked(is_checked)
                .label(opt.label)
                .disabled(self.disabled)
                .on_select(move |window, cx| {
                    if !controlled {
                        let val = value.clone();
                        state_ref.update(cx, |s, cx| {
                            *s = Some(val);
                            cx.notify();
                        });
                    }
                    if let Some(ref cb) = on_change {
                        cb(value.clone(), window, cx);
                    }
                });

            container = container.child(btn);
        }

        container.style().refine(&self.style);
        container
    }
}
