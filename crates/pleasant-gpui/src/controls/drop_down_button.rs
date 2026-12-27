//! Button with trailing chevron that opens either a custom flyout or a [`PleasantMenuItem`] list.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::drop_down_button::PleasantDropDownButton;
//! use pleasant_gpui::controls::menu::PleasantMenuItem;
//!
//! let dd = PleasantDropDownButton::new("export-menu")
//!     .label("Export")
//!     .menu([
//!         PleasantMenuItem::item("Export JSON").on_click(|_, _| {}),
//!         PleasantMenuItem::item("Export CSV").on_click(|_, _| {}),
//!     ]);
//! # let _ = dd;
//! ```

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{NORMAL_TRANSITION, ROUNDED_CONTROL_CORNER_RADIUS};
use crate::controls::button::{sized_button_icon, PleasantButtonSize};
use crate::controls::menu::{render_menu_list, PleasantMenuItem};
use crate::controls::popup::{use_anchor_bounds, PleasantPopup, PopupAlign, PopupPlacement};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::effects::shadow::ShadowPreset;
use crate::icons::{PleasantIcon, PleasantIconView};
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::state_layer::ControlState;
use crate::theme::AppTheme;
use crate::utils::callbacks::{SharedActionHandler, ToggleHandler};
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack};
use crate::utils::rem_scale::spx;
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_transition, PleasantEasing};

const CHEVRON_TRANSITION_DURATION: Duration = Duration::from_millis(75);

type FlyoutBuilder = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

/// Drop-down button pairing a Fluent trigger with an animated popup flyout or menu.
#[derive(IntoElement)]
pub struct PleasantDropDownButton {
    id: ElementId,
    size: PleasantButtonSize,
    label: Option<SharedString>,
    icon: Option<PleasantIconView>,
    child: Option<AnyElement>,
    open: Option<bool>,
    placement: PopupPlacement,
    align: PopupAlign,
    corner_radius: AbsoluteLength,
    disabled: bool,
    flyout: Option<FlyoutBuilder>,
    menu_items: Vec<PleasantMenuItem>,
    on_open_change: Option<ToggleHandler>,
    style: StyleRefinement,
}

impl PleasantDropDownButton {
    /// Creates a [`PleasantDropDownButton`] opening downward from the start edge.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            size: PleasantButtonSize::Small,
            label: None,
            icon: None,
            child: None,
            open: None,
            placement: PopupPlacement::Bottom,
            align: PopupAlign::Start,
            corner_radius: ROUNDED_CONTROL_CORNER_RADIUS.into(),
            disabled: false,
            flyout: None,
            menu_items: Vec::new(),
            on_open_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<PleasantIconView>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.child = Some(element.into_any_element());
        self
    }

    pub fn with_size(mut self, size: PleasantButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn placement(mut self, placement: PopupPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn align(mut self, align: PopupAlign) -> Self {
        self.align = align;
        self
    }

    pub fn flyout<E: IntoElement>(
        mut self,
        builder: impl FnOnce(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.flyout = Some(Box::new(move |window, cx| builder(window, cx).into_any_element()));
        self
    }

    pub fn menu(mut self, items: impl IntoIterator<Item = PleasantMenuItem>) -> Self {
        self.menu_items.extend(items);
        self
    }

    pub fn on_open_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantDropDownButton);
impl_styled!(PleasantDropDownButton);
impl_corner_radius!(PleasantDropDownButton);

impl RenderOnce for PleasantDropDownButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.with_suffix("open"), cx, |_, _| false);
        let controlled = self.open.is_some();
        if self.disabled && !controlled && *state.read(cx) {
            state.update(cx, |open, _| *open = false);
        }
        let is_open = !self.disabled && self.open.unwrap_or_else(|| *state.read(cx));

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);
        let (anchor_bounds, bounds_tracker) =
            use_anchor_bounds(self.id.with_suffix("bounds"), window, cx);

        let (bg_normal, bg_hover, ripple_color, border_color, fg_color, chevron_color) = {
            let theme = cx.global::<AppTheme>();
            let base = theme.colors.control_color();
            (
                Hsla::from(base),
                Hsla::from(theme.colors.apply_state(base, ControlState::Hover)),
                Hsla::from(theme.colors.state_overlay(base, ControlState::Pressed)),
                theme.colors.control_border_color(),
                theme.colors.text_color_1(),
                theme.colors.text_color_2(),
            )
        };

        let bg = use_transition(
            self.id.with_suffix("bg"),
            if !self.disabled && (pointer.is_hot() || is_open) {
                bg_hover
            } else {
                bg_normal
            },
            (NORMAL_TRANSITION, PleasantEasing::EaseOut),
            window,
            cx,
        );

        let target_chevron_scale = if self.disabled {
            1.0_f32
        } else if pointer.pressed {
            0.9_f32
        } else if pointer.hovered {
            1.1_f32
        } else {
            1.0_f32
        };
        let chevron_scale = use_transition(
            self.id.with_suffix("chevron"),
            target_chevron_scale,
            (CHEVRON_TRANSITION_DURATION, PleasantEasing::EaseOut),
            window,
            cx,
        );

        let (height, pad_x, text_size) = self.size.metrics();
        let on_open_change: Option<crate::utils::callbacks::SharedValueHandler<bool>> =
            self.on_open_change.map(Rc::from);

        let set_open = {
            let state = state.clone();
            let on_open_change = on_open_change.clone();
            move |next: bool, window: &mut Window, cx: &mut App| {
                if !controlled {
                    state.update(cx, |open, cx| {
                        if *open != next {
                            *open = next;
                            cx.notify();
                        }
                    });
                }
                if let Some(ref cb) = on_open_change {
                    cb(next, window, cx);
                }
            }
        };

        let mut trigger = h_stack()
            .id(self.id.with_suffix("trigger"))
            .relative()
            .justify_between()
            .gap_2()
            .h(height)
            .pl(pad_x)
            .rounded(self.corner_radius)
            .border_1()
            .border_color(border_color)
            .bg(bg)
            .text_color(fg_color)
            .text_size(text_size)
            .disabled_style(self.disabled)
            .child(bounds_tracker)
            .child(
                h_stack()
                    .flex_1()
                    .gap_2()
                    .when_some(self.icon, |this, icon| this.child(sized_button_icon(icon)))
                    .when_some(self.label, |this, label| this.child(label))
                    .when_some(self.child, |this, child| this.child(child)),
            )
            .child(
                center()
                    .mr(spx(10.0))
                    .child(
                        PleasantIcon::CHEVRON_DOWN
                            .view()
                            .size(spx(12.0 * chevron_scale))
                            .text_color(chevron_color),
                    ),
            );

        trigger.style().refine(&self.style);

        let trigger = trigger.when(!self.disabled, |this| {
            let toggle = set_open.clone();
            this.cursor_pointer()
                .track_pointer(&pointer_state)
                .on_click(move |_, window, cx| toggle(!is_open, window, cx))
                .with_ripple(
                    self.id.with_suffix("ripple"),
                    RippleConfig::new(ripple_color),
                    window,
                    cx,
                )
        });

        let dismiss = set_open;
        let flyout = self.flyout;
        let menu_items = self.menu_items;
        let has_menu = flyout.is_none() && !menu_items.is_empty();
        let popup_id = self.id.with_suffix("popup");
        let close_menu: SharedActionHandler = {
            let dismiss = dismiss.clone();
            Rc::new(move |window, cx| dismiss(false, window, cx))
        };

        let popup = PleasantPopup::new(popup_id.clone())
            .open(is_open)
            .anchor_bounds(anchor_bounds)
            .placement(self.placement)
            .align(self.align)
            .match_anchor_width(!has_menu)
            .shadow(ShadowPreset::SMALL)
            .on_dismiss(move |window, cx| dismiss(false, window, cx))
            .when_some(flyout, |this, build| {
                this.content_with_height(move |_, window, cx| build(window, cx))
            })
            .when(has_menu, |this| {
                let list_id = popup_id.with_suffix("menu-list");
                this.max_width(spx(456.0))
                    .content_with_height(move |_, window, cx| {
                        render_menu_list(list_id, menu_items, is_open, 3, close_menu, window, cx)
                    })
            });

        div().child(trigger).child(popup)
    }
}
