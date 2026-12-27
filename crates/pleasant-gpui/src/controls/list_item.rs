//! Selectable item row with animated accent indicator pill and preset styling.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::list_item::PleasantListItem;
//!
//! let item = PleasantListItem::list_box("row-0")
//!     .selected(true)
//!     .child("Inbox")
//!     .on_select(|_window, _cx| {});
//! # let _ = item;
//! ```

use std::time::Duration;

use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::constants::{CONTROL_CORNER_RADIUS, NORMAL_TRANSITION};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::callbacks::SelectHandler;
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::rem_scale::spx;
use crate::utils::style::{PleasantStyledExt, SurfaceStyle};
use crate::utils::transition::{use_transition, PleasantEasing};

const INDICATOR_DURATION: Duration = Duration::from_millis(75);

/// Layout axis for [`PleasantListItem`] selection indicator placement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ListItemOrientation {
    /// Vertical list row with a left-edge indicator pill.
    #[default]
    Vertical,
    /// Horizontal item with a bottom-edge indicator pill.
    Horizontal,
}

/// Visual padding and sizing preset for [`PleasantListItem`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ListItemPreset {
    #[default]
    ListBox,
    HorizontalListBox,
    ComboBox,
}

struct ListItemIds {
    ptr: ElementId,
    bg: ElementId,
    indicator: ElementId,
    surface: ElementId,
    ripple: ElementId,
}

impl ListItemIds {
    fn new(root_id: &ElementId) -> Self {
        Self {
            ptr: root_id.with_suffix("ptr"),
            bg: root_id.with_suffix("bg"),
            indicator: root_id.with_suffix("indicator"),
            surface: root_id.with_suffix("surface"),
            ripple: root_id.with_suffix("ripple"),
        }
    }
}

/// Interactive selectable item container used inside list boxes and drop-down menus.
#[derive(IntoElement)]
pub struct PleasantListItem {
    id: ElementId,
    preset: ListItemPreset,
    orientation: ListItemOrientation,
    selected: bool,
    disabled: bool,
    select_on_mouse_down: bool,
    corner_radius: AbsoluteLength,
    content: Option<AnyElement>,
    on_select: Option<SelectHandler>,
    style: StyleRefinement,
}

impl PleasantListItem {
    /// Creates a standard vertical list-box item.
    pub fn list_box(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            preset: ListItemPreset::ListBox,
            orientation: ListItemOrientation::Vertical,
            selected: false,
            disabled: false,
            select_on_mouse_down: false,
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            content: None,
            on_select: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn horizontal_list_box(id: impl Into<ElementId>) -> Self {
        Self {
            preset: ListItemPreset::HorizontalListBox,
            orientation: ListItemOrientation::Horizontal,
            ..Self::list_box(id)
        }
    }

    pub fn combo_box(id: impl Into<ElementId>) -> Self {
        Self {
            preset: ListItemPreset::ComboBox,
            orientation: ListItemOrientation::Vertical,
            select_on_mouse_down: true,
            ..Self::list_box(id)
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn orientation(mut self, orientation: ListItemOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn select_on_mouse_down(mut self, enabled: bool) -> Self {
        self.select_on_mouse_down = enabled;
        self
    }

    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.content = Some(element.into_any_element());
        self
    }

    pub fn on_select(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantListItem);
impl_styled!(PleasantListItem);
impl_corner_radius!(PleasantListItem);

impl RenderOnce for PleasantListItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let bg_level_1: Hsla = theme.colors.control_color_2().into();
        let bg_level_2: Hsla = theme.colors.control_color_3().into();
        let bg_transparent = bg_level_1.opacity(0.0);
        let text_primary: Hsla = theme.colors.text_color_1().into();
        let accent_indicator: Hsla = cx.global::<SystemAccent>().color.into();

        let mut root_style = self.style;
        let surface_style = SurfaceStyle::take_from(&mut root_style, self.corner_radius);

        let ids = ListItemIds::new(&self.id);
        let (pointer_state, pointer) = use_pointer_state(ids.ptr, self.disabled, window, cx);

        let target_bg_level = match (self.selected, pointer.is_hot()) {
            (false, false) => 0.0_f32,
            (false, true) | (true, false) => 1.0_f32,
            (true, true) => 2.0_f32,
        };
        let bg_level = use_transition(
            ids.bg,
            target_bg_level,
            (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
            window,
            cx,
        );
        let bg_color = if bg_level <= 1.0 {
            lerp_color(bg_transparent, bg_level_1, bg_level)
        } else {
            lerp_color(bg_level_1, bg_level_2, bg_level - 1.0)
        };

        let target_scale = if !self.selected {
            0.0_f32
        } else if pointer.pressed {
            0.8_f32
        } else if pointer.hovered {
            1.2_f32
        } else {
            1.0_f32
        };
        let indicator_scale = use_transition(
            ids.indicator,
            target_scale,
            (INDICATOR_DURATION, PleasantEasing::EaseOut),
            window,
            cx,
        );

        let ripple_color = if self.selected {
            bg_level_1
        } else {
            bg_level_2
        };

        let mut surface = div()
            .id(ids.surface)
            .flex()
            .items_center()
            .size_full()
            .bg(bg_color)
            .map(|this| match self.preset {
                ListItemPreset::ListBox => this.px(spx(12.0)),
                ListItemPreset::HorizontalListBox => this.justify_center().p(spx(5.0)),
                ListItemPreset::ComboBox => this.px(spx(10.0)),
            })
            .children(self.content);

        surface_style.apply_to(&mut surface);

        if !self.disabled {
            let on_select = self.on_select;
            surface = surface.cursor_pointer().track_pointer(&pointer_state);

            if self.select_on_mouse_down {
                surface = surface.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    if let Some(ref cb) = on_select {
                        cb(window, cx);
                    }
                });
            } else {
                surface = surface.on_click(move |_, window, cx| {
                    if let Some(ref cb) = on_select {
                        cb(window, cx);
                    }
                });
            }

            surface = surface.with_ripple(
                ids.ripple,
                RippleConfig::new(ripple_color),
                window,
                cx,
            );
        }

        let indicator = if indicator_scale > 0.01 {
            match self.orientation {
                ListItemOrientation::Vertical => {
                    let left_offset = match self.preset {
                        ListItemPreset::ComboBox => spx(6.0),
                        _ => spx(2.0),
                    };
                    Some(
                        div()
                            .absolute()
                            .left(left_offset)
                            .top_0()
                            .h_full()
                            .w(spx(3.0))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .w(spx(3.0))
                                    .h(spx(16.0 * indicator_scale))
                                    .rounded(spx(4.0))
                                    .bg(accent_indicator),
                            )
                            .into_any_element(),
                    )
                }
                ListItemOrientation::Horizontal => Some(
                    div()
                        .absolute()
                        .top(spx(0.0))
                        .left(spx(20.0))
                        .right(spx(20.0))
                        .h(spx(3.0))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .h(spx(3.0))
                                .w(relative(indicator_scale))
                                .rounded(spx(4.0))
                                .bg(accent_indicator),
                        )
                        .into_any_element(),
                ),
            }
        } else {
            None
        };

        let mut root = div()
            .relative()
            .flex()
            .items_center()
            .text_role(TextRole::Body)
            .text_color(text_primary)
            .map(|this| match self.preset {
                ListItemPreset::ListBox => this.min_w(spx(88.0)).min_h(spx(40.0)).p(spx(2.0)),
                ListItemPreset::HorizontalListBox => this.min_h(spx(32.0)),
                ListItemPreset::ComboBox => this.w_full().min_h(spx(32.0)).px(spx(4.0)).py(spx(1.0)),
            })
            .disabled_style(self.disabled)
            .child(surface)
            .children(indicator);

        root.style().refine(&root_style);
        root
    }
}