//! Horizontal menu bar ([`PleasantMenu`]) and cascading popup menu items ([`PleasantMenuItem`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::menu::{PleasantMenu, PleasantMenuItem};
//!
//! let menu = PleasantMenu::new("main-menu")
//!     .item(PleasantMenuItem::submenu("File", [
//!         PleasantMenuItem::item("New").shortcut("Ctrl+N").on_click(|_, _| {}),
//!         PleasantMenuItem::separator(),
//!         PleasantMenuItem::item("Exit").on_click(|_, _| {}),
//!     ]));
//! # let _ = menu;
//! ```

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{
    CONTROL_CORNER_RADIUS, FONT_SIZE, NORMAL_TRANSITION,
};
use crate::controls::popup::{use_anchor_bounds, PleasantPopup, PopupAlign, PopupPlacement};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::effects::shadow::ShadowPreset;
use crate::icons::{PleasantIcon, PleasantIconView};
use crate::{impl_disableable, impl_styled};
use crate::theme::AppTheme;
use crate::utils::callbacks::{ActionHandler, SharedActionHandler};
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::h_stack;
use crate::utils::rem_scale::spx;
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_bool_transition, PleasantEasing};
use crate::utils::ui::divider_h;

const MENU_POPUP_OPEN_DURATION: Duration = Duration::from_millis(150);
const MENU_MAX_WIDTH: f32 = 456.0;
const MENU_MIN_WIDTH: f32 = 160.0;

/// Entry in a [`PleasantMenu`], [`PleasantContextMenu`](crate::controls::context_menu::PleasantContextMenu), or drop-down menu.
pub enum PleasantMenuItem {
    /// Horizontal divider line separating adjacent groups.
    Separator,
    /// Clickable action row, toggleable checkmark item, or nested submenu header.
    Action {
        label: SharedString,
        icon: Option<Box<PleasantIconView>>,
        shortcut: Option<SharedString>,
        checked: Option<bool>,
        disabled: bool,
        on_click: Option<ActionHandler>,
        submenu: Vec<PleasantMenuItem>,
    },
}

impl PleasantMenuItem {
    pub fn item(label: impl Into<SharedString>) -> Self {
        Self::Action {
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: None,
            disabled: false,
            on_click: None,
            submenu: Vec::new(),
        }
    }

    pub fn submenu(
        label: impl Into<SharedString>,
        items: impl IntoIterator<Item = PleasantMenuItem>,
    ) -> Self {
        Self::Action {
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: None,
            disabled: false,
            on_click: None,
            submenu: items.into_iter().collect(),
        }
    }

    pub fn separator() -> Self {
        Self::Separator
    }

    pub fn icon(mut self, icon: PleasantIconView) -> Self {
        if let Self::Action { icon: slot, .. } = &mut self {
            *slot = Some(Box::new(icon));
        }
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        if let Self::Action { shortcut: slot, .. } = &mut self {
            *slot = Some(shortcut.into());
        }
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        if let Self::Action { checked: slot, .. } = &mut self {
            *slot = Some(checked);
        }
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        if let Self::Action { disabled: slot, .. } = &mut self {
            *slot = disabled;
        }
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        if let Self::Action { on_click, .. } = &mut self {
            *on_click = Some(Box::new(handler));
        }
        self
    }

    pub fn submenu_items(
        mut self,
        items: impl IntoIterator<Item = PleasantMenuItem>,
    ) -> Self {
        if let Self::Action { submenu, .. } = &mut self {
            submenu.extend(items);
        }
        self
    }

    fn has_leading_indicator(&self) -> bool {
        matches!(
            self,
            Self::Action { icon: Some(_), .. } | Self::Action { checked: Some(_), .. }
        )
    }
}

/// Horizontal application menu bar with hover-switching top-level popups and nested submenus.
#[derive(IntoElement)]
pub struct PleasantMenu {
    id: ElementId,
    items: Vec<PleasantMenuItem>,
    disabled: bool,
    style: StyleRefinement,
}

impl PleasantMenu {
    /// Creates an empty [`PleasantMenu`] bar.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            disabled: false,
            style: StyleRefinement::default(),
        }
    }

    pub fn item(mut self, item: PleasantMenuItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = PleasantMenuItem>) -> Self {
        self.items.extend(items);
        self
    }
}

impl_disableable!(PleasantMenu);
impl_styled!(PleasantMenu);

impl RenderOnce for PleasantMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open_index = window.use_keyed_state(self.id.with_suffix("open-idx"), cx, |_, _| {
            None::<usize>
        });
        let current_open = if self.disabled {
            open_index.update(cx, |s, _| *s = None);
            None
        } else {
            *open_index.read(cx)
        };

        let close_all: SharedActionHandler = {
            let state = open_index.clone();
            Rc::new(move |_, cx| {
                state.update(cx, |s, cx| {
                    if s.is_some() {
                        *s = None;
                        cx.notify();
                    }
                });
            })
        };

        let theme = cx.global::<AppTheme>();
        let c2: Hsla = theme.colors.control_color_2().into();
        let c3 = theme.colors.control_color_3();
        let text_enabled = theme.colors.text_color_1();
        let text_disabled = theme.colors.text_color_3();

        let children = self.items.into_iter().enumerate().filter_map(|(idx, item)| {
            let PleasantMenuItem::Action {
                label,
                disabled: item_disabled,
                on_click,
                submenu,
                ..
            } = item
            else {
                return None;
            };

            let item_disabled = self.disabled || item_disabled;
            let bar_id = self.id.with_suffix("bar").with_index(idx);
            let is_open = current_open == Some(idx);

            let (pointer_state, pointer) =
                use_pointer_state(bar_id.with_suffix("ptr"), item_disabled, window, cx);
            let (anchor_bounds, anchor_probe) =
                use_anchor_bounds(bar_id.with_suffix("anchor"), window, cx);

            let hover_progress = use_bool_transition(
                bar_id.with_suffix("hover"),
                pointer.is_hot() || is_open,
                (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
                window,
                cx,
            );

            let bg = if is_open || pointer.pressed {
                c2
            } else {
                lerp_color(Hsla::transparent_black(), c2, hover_progress)
            };

            let mut button = div()
                .id(bar_id.clone())
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .px(spx(10.0))
                .py(spx(4.0))
                .rounded(CONTROL_CORNER_RADIUS)
                .bg(bg)
                .text_size(FONT_SIZE)
                .text_color(if item_disabled {
                    text_disabled
                } else {
                    text_enabled
                })
                .cursor(if item_disabled {
                    CursorStyle::OperationNotAllowed
                } else {
                    CursorStyle::PointingHand
                })
                .disabled_style(item_disabled)
                .child(label)
                .child(anchor_probe);

            let has_submenu = !submenu.is_empty();

            if !item_disabled {
                let open_state_hover = open_index.clone();
                let open_state_click = open_index.clone();

                button = button
                    .track_pointer_with_hover(&pointer_state, move |hovered, _, cx| {
                        if hovered && has_submenu {
                            open_state_hover.update(cx, |s, cx| {
                                if s.is_some() && *s != Some(idx) {
                                    *s = Some(idx);
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .with_ripple(
                        bar_id.with_suffix("ripple"),
                        RippleConfig::new(c3),
                        window,
                        cx,
                    )
                    .on_click(move |_, window, cx| {
                        if has_submenu {
                            open_state_click.update(cx, |s, cx| {
                                *s = if *s == Some(idx) { None } else { Some(idx) };
                                cx.notify();
                            });
                        } else {
                            open_state_click.update(cx, |s, cx| {
                                *s = None;
                                cx.notify();
                            });
                            if let Some(cb) = &on_click {
                                cb(window, cx);
                            }
                        }
                    });
            }

            let popup = if has_submenu {
                let dismiss_cb = close_all.clone();
                let close_inside = close_all.clone();
                let popup_id = bar_id.with_suffix("popup");
                let list_id = bar_id.with_suffix("list");
                PleasantPopup::new(popup_id)
                    .open(is_open)
                    .anchor_bounds(anchor_bounds)
                    .placement(PopupPlacement::Bottom)
                    .align(PopupAlign::Start)
                    .match_anchor_width(false)
                    .max_width(spx(MENU_MAX_WIDTH))
                    .open_duration(MENU_POPUP_OPEN_DURATION)
                    .shadow(ShadowPreset::MEDIUM)
                    .priority(2)
                    .on_dismiss(move |window, cx| dismiss_cb(window, cx))
                    .content_with_height(move |_, window, cx| {
                        render_menu_list(list_id, submenu, is_open, 3, close_inside, window, cx)
                    })
                    .into_any_element()
            } else {
                Empty.into_any_element()
            };

            Some(div().child(button).child(popup))
        });

        let mut bar = h_stack().gap(spx(2.0)).children(children);
        bar.style().refine(&self.style);
        bar
    }
}

pub(crate) fn render_menu_list(
    list_id: ElementId,
    items: Vec<PleasantMenuItem>,
    is_open: bool,
    popup_priority: usize,
    on_close_all: SharedActionHandler,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let open_submenu = window.use_keyed_state(list_id.with_suffix("open-sub"), cx, |_, _| {
        None::<usize>
    });
    if !is_open && open_submenu.read(cx).is_some() {
        open_submenu.update(cx, |s, _| *s = None);
    }
    let active_sub = if is_open { *open_submenu.read(cx) } else { None };
    let has_leading = items.iter().any(PleasantMenuItem::has_leading_indicator);

    let theme = cx.global::<AppTheme>();
    let c2: Hsla = theme.colors.control_color_2().into();
    let c3 = theme.colors.control_color_3();
    let text_enabled = theme.colors.text_color_1();
    let text_muted = theme.colors.text_color_2();
    let text_disabled = theme.colors.text_color_3();

    let rows: Vec<AnyElement> = items
        .into_iter()
        .enumerate()
        .map(|(idx, item)| match item {
            PleasantMenuItem::Separator => div().my(spx(2.0)).child(divider_h(cx)).into_any_element(),
            PleasantMenuItem::Action {
                label,
                icon,
                shortcut,
                checked,
                disabled,
                on_click,
                submenu,
            } => {
                let row_id = list_id.with_index(idx);
                let is_sub_open = active_sub == Some(idx);
                let has_submenu = !submenu.is_empty();

                let (pointer_state, pointer) =
                    use_pointer_state(row_id.with_suffix("ptr"), disabled, window, cx);
                let (anchor_bounds, anchor_probe) =
                    use_anchor_bounds(row_id.with_suffix("anchor"), window, cx);

                let hover_progress = use_bool_transition(
                    row_id.with_suffix("hover"),
                    pointer.is_hot() || is_sub_open,
                    (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
                    window,
                    cx,
                );

                let bg = if is_sub_open || pointer.pressed {
                    c2
                } else {
                    lerp_color(Hsla::transparent_black(), c2, hover_progress)
                };
                let fg = if disabled { text_disabled } else { text_enabled };

                let leading = if has_leading {
                    let slot = div()
                        .size(spx(14.0))
                        .mr(spx(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0();
                    let slot = if let Some(icon) = icon {
                        slot.child(icon.size(spx(14.0)).color(fg))
                    } else if checked == Some(true) {
                        slot.child(PleasantIcon::CHECK.view().size(spx(14.0)).color(fg))
                    } else {
                        slot
                    };
                    Some(slot)
                } else {
                    None
                };

                let mut row = div()
                    .id(row_id.clone())
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .mx(spx(4.0))
                    .my(spx(2.0))
                    .px(spx(11.0))
                    .pt(spx(4.0))
                    .pb(spx(5.0))
                    .rounded(CONTROL_CORNER_RADIUS)
                    .bg(bg)
                    .text_size(FONT_SIZE)
                    .text_color(fg)
                    .cursor(if disabled {
                        CursorStyle::OperationNotAllowed
                    } else {
                        CursorStyle::PointingHand
                    })
                    .disabled_style(disabled)
                    .when_some(leading, |el, slot| el.child(slot))
                    .child(div().flex_1().min_w_0().child(label))
                    .when_some(shortcut, |el, sc| {
                        el.child(
                            div()
                                .ml(spx(24.0))
                                .text_size(spx(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if disabled { text_disabled } else { text_muted })
                                .child(sc),
                        )
                    })
                    .when(has_submenu, |el| {
                        el.child(
                            div().ml(spx(24.0)).flex().items_center().child(
                                PleasantIcon::CHEVRON_DOWN
                                    .view()
                                    .size(spx(10.0))
                                    .color(fg)
                                    .rotate_deg(-90.0),
                            ),
                        )
                    })
                    .child(anchor_probe);

                if !disabled {
                    let sub_hover = open_submenu.clone();
                    let sub_click = open_submenu.clone();
                    let close_click = on_close_all.clone();

                    row = row
                        .track_pointer_with_hover(&pointer_state, move |hovered, _, cx| {
                            if hovered {
                                let target = if has_submenu { Some(idx) } else { None };
                                sub_hover.update(cx, |s, cx| {
                                    if *s != target {
                                        *s = target;
                                        cx.notify();
                                    }
                                });
                            }
                        })
                        .with_ripple(
                            row_id.with_suffix("ripple"),
                            RippleConfig::new(c3),
                            window,
                            cx,
                        )
                        .on_click(move |_, window, cx| {
                            if has_submenu {
                                sub_click.update(cx, |s, cx| {
                                    *s = Some(idx);
                                    cx.notify();
                                });
                            } else {
                                sub_click.update(cx, |s, cx| {
                                    if s.is_some() {
                                        *s = None;
                                        cx.notify();
                                    }
                                });
                                if let Some(cb) = &on_click {
                                    cb(window, cx);
                                }
                                close_click(window, cx);
                            }
                        });
                }

                let sub_popup = if has_submenu {
                    let sub_dismiss = open_submenu.clone();
                    let close_child = on_close_all.clone();
                    let sub_list_id = row_id.with_suffix("sub-list");
                    PleasantPopup::new(row_id.with_suffix("sub-popup"))
                        .open(is_sub_open)
                        .anchor_bounds(anchor_bounds)
                        .placement(PopupPlacement::Right)
                        .align(PopupAlign::Start)
                        .gap(spx(-2.0))
                        .match_anchor_width(false)
                        .max_width(spx(MENU_MAX_WIDTH))
                        .open_duration(MENU_POPUP_OPEN_DURATION)
                        .shadow(ShadowPreset::MEDIUM)
                        .priority(popup_priority)
                        .on_dismiss(move |_, cx| {
                            sub_dismiss.update(cx, |s, cx| {
                                if *s == Some(idx) {
                                    *s = None;
                                    cx.notify();
                                }
                            });
                        })
                        .content_with_height(move |_, window, cx| {
                            render_menu_list(
                                sub_list_id,
                                submenu,
                                is_sub_open,
                                popup_priority + 1,
                                close_child,
                                window,
                                cx,
                            )
                        })
                        .into_any_element()
                } else {
                    Empty.into_any_element()
                };

                div().child(row).child(sub_popup).into_any_element()
            }
        })
        .collect();

    div()
        .flex()
        .flex_col()
        .min_w(spx(MENU_MIN_WIDTH))
        .max_w(spx(MENU_MAX_WIDTH))
        .py(spx(2.0))
        .children(rows)
        .into_any_element()
}
