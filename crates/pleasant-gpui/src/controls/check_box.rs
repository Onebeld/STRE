//! Two-state and tri-state checkbox control with animated check/indeterminate glyphs.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::check_box::PleasantCheckBox;
//!
//! let checkbox = PleasantCheckBox::new("terms")
//!     .checked(Some(true))
//!     .three_state(false)
//!     .label("Accept license")
//!     .on_change(|next, _window, _cx| {
//!         let _ = next;
//!     });
//! # let _ = checkbox;
//! ```

use std::rc::Rc;
use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::constants::{CONTROL_CORNER_RADIUS, NORMAL_TRANSITION};
use crate::icons::PleasantIcon;
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, PointerState, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack};
use crate::utils::rem_scale::{px_to_spx, spx};
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_transition, Lerp};

const CHECK_GLYPH_SIZE: f32 = 16.0;
const INDET_GLYPH_W: f32 = 10.0;
const INDET_GLYPH_H: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct CheckBoxVisual {
    bg: Rgba,
    border: Rgba,
    box_opacity: f32,
    check_progress: f32, // 0.0 -> 1.0
    indet_progress: f32, // 0.0 -> 1.0
    glyph_opacity: f32
}

impl Lerp for CheckBoxVisual {
    fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            bg: self.bg.lerp(target.bg, t),
            border: self.border.lerp(target.border, t),
            box_opacity: self.box_opacity.lerp(target.box_opacity, t),
            check_progress: self.check_progress.lerp(target.check_progress, t),
            indet_progress: self.indet_progress.lerp(target.indet_progress, t),
            glyph_opacity: self.glyph_opacity.lerp(target.glyph_opacity, t),
        }
    }
}

impl CheckBoxVisual {
    fn target(
        checked: Option<bool>,
        pointer: PointerState,
        theme: &AppTheme,
        accent: &SystemAccent,
    ) -> Self {
        let is_active = !matches!(checked, Some(false));

        let (bg, border, box_opacity, glyph_opacity) = if is_active {
            let bg = if pointer.is_hot() {
                accent.light_1
            } else {
                accent.light_2
            };
            let opacity = if pointer.pressed { 0.6 } else { 1.0 };
            (bg, accent.color, opacity, opacity)
        } else {
            (
                theme.colors.control_bg(pointer),
                theme.colors.control_border_color(),
                1.0,
                1.0,
            )
        };

        Self {
            bg,
            border,
            box_opacity,
            check_progress: if checked == Some(true) { 1.0 } else { 0.0 },
            indet_progress: if checked.is_none() { 1.0 } else { 0.0 },
            glyph_opacity,
        }
    }
}

type ChangeHandler = Rc<dyn Fn(&Option<bool>, &mut Window, &mut App) + 'static>;

/// Interactive checkbox supporting `Some(true)`, `Some(false)`, and `None` (indeterminate).
#[derive(IntoElement)]
pub struct PleasantCheckBox {
    id: ElementId,
    checked: Option<bool>,
    three_state: bool,
    disabled: bool,
    corner_radius: Pixels,
    content: Option<AnyElement>,
    on_change: Option<ChangeHandler>,
    style: StyleRefinement,
}

impl PleasantCheckBox {
    /// Creates an unchecked [`PleasantCheckBox`] with the given `id`.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            checked: Some(false),
            three_state: false,
            disabled: false,
            corner_radius: CONTROL_CORNER_RADIUS,
            content: None,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    /// Sets the checked state (`Some(true)` checked, `Some(false)` unchecked, `None` indeterminate).
    pub fn checked(mut self, checked: impl Into<Option<bool>>) -> Self {
        self.checked = checked.into();
        self
    }

    /// Enables cycling through checked, indeterminate, and unchecked states on click.
    pub fn three_state(mut self, enabled: bool) -> Self {
        self.three_state = enabled;
        self
    }

    /// Sets plain text label content beside the checkbox indicator.
    pub fn label(self, label: impl Into<SharedString>) -> Self {
        self.content(label.into())
    }

    /// Sets custom element content beside the checkbox indicator.
    pub fn content(mut self, element: impl IntoElement) -> Self {
        self.content = Some(element.into_any_element());
        self
    }

    /// Registers a callback invoked with the next state when the checkbox is toggled.
    pub fn on_change(
        mut self,
        handler: impl Fn(&Option<bool>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    fn next_state(current: Option<bool>, three_state: bool) -> Option<bool> {
        match (current, three_state) {
            (Some(false), _) => Some(true),
            (Some(true), true) => None,
            (Some(true), false) | (None, _) => Some(false),
        }
    }
}

impl_styled!(PleasantCheckBox);
impl_disableable!(PleasantCheckBox);
impl_corner_radius!(PleasantCheckBox);

impl RenderOnce for PleasantCheckBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (pointer_state, pointer) = use_pointer_state(
            self.id.with_suffix("ptr"),
            self.disabled,
            window,
            cx,
        );

        let (target, text_color, glyph_color) = {
            let theme = cx.global::<AppTheme>();
            let accent = cx.global::<SystemAccent>();
            (
                CheckBoxVisual::target(self.checked, pointer, theme, accent),
                theme.colors.text_color_1(),
                accent.light_2_foreground,
            )
        };

        let visual = use_transition(
            self.id.with_suffix("visual"),
            target,
            NORMAL_TRANSITION,
            window,
            cx,
        );

        let indicator = center()
            .w(spx(24.0))
            .h(spx(32.0))
            .flex_shrink_0()
            .child(
                center()
                    .relative()
                    .size(spx(24.0))
                    .rounded(px_to_spx(self.corner_radius))
                    .border_1()
                    .bg(visual.bg)
                    .border_color(visual.border)
                    .opacity(visual.box_opacity)
                    .when(visual.check_progress > 0.001, |this| {
                        let scale = 0.7 + 0.3 * visual.check_progress;
                        this.child(
                            center()
                                .absolute()
                                .inset_0()
                                .opacity(visual.check_progress * visual.glyph_opacity)
                                .child(
                                    PleasantIcon::CHECK
                                        .view()
                                        .size(spx(CHECK_GLYPH_SIZE * scale))
                                        .text_color(glyph_color),
                                ),
                        )
                    })
                    .when(visual.indet_progress > 0.001, |this| {
                        let scale = 0.7 + 0.3 * visual.indet_progress;
                        this.child(
                            center()
                                .absolute()
                                .inset_0()
                                .opacity(visual.indet_progress * visual.glyph_opacity)
                                .child(
                                    div()
                                        .w(spx(INDET_GLYPH_W * scale))
                                        .h(spx(INDET_GLYPH_H * scale))
                                        .bg(glyph_color),
                                ),
                        )
                    }),
            );

        let mut root = h_stack()
            .id(self.id)
            .min_w(spx(120.0))
            .text_color(text_color)
            .disabled_style(self.disabled)
            .when(!self.disabled, |this| {
                let on_change = self.on_change;
                let next = Self::next_state(self.checked, self.three_state);

                this.cursor_pointer()
                    .track_pointer(&pointer_state)
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &on_change {
                            handler(&next, window, cx);
                        }
                    })
            })
            .child(indicator)
            .when_some(self.content, |this, content| {
                this.child(h_stack().flex_1().pl(spx(8.0)).child(content))
            });

        root.style().refine(&self.style);
        root
    }
}