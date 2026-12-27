//! Right-click cursor context menu popup ([`PleasantContextMenu`]) and attachment helpers ([`ContextMenuHost`], [`ContextMenuExt`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::context_menu::ContextMenuExt;
//! use pleasant_gpui::controls::menu::PleasantMenuItem;
//!
//! let target = div()
//!     .child("Right-click me")
//!     .with_context_menu("row-ctx", [
//!         PleasantMenuItem::item("Copy").shortcut("Ctrl+C").on_click(|_, _| {}),
//!         PleasantMenuItem::item("Delete").on_click(|_, _| {}),
//!     ]);
//! # let _ = target;
//! ```

use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::CONTROL_CORNER_RADIUS;
use crate::controls::menu::{render_menu_list, PleasantMenuItem};
use crate::controls::popup::{
    use_popup_state, PleasantPopup, PopupEntityExt, PopupPlacement, PopupState,
};
use crate::controls::scroll_viewer::{PleasantScrollViewer, ScrollBarVisibility};
use crate::effects::shadow::ShadowPreset;
use crate::{impl_corner_radius, impl_parent_element, impl_styled};
use crate::utils::callbacks::{ActionHandler, SharedActionHandler};
use crate::utils::elements::ElementIdExt;
use crate::utils::rem_scale::spx;

const CONTEXT_OPEN_DURATION: Duration = Duration::from_millis(200);
const CONTEXT_MAX_WIDTH: f32 = 456.0;
const CONTEXT_MIN_HEIGHT: f32 = 40.0;

/// Scrollable context menu popup anchored at a cursor point (`PopupPlacement::AtPoint`).
#[derive(IntoElement)]
pub struct PleasantContextMenu {
    id: ElementId,
    state: Option<Entity<PopupState>>,
    open: Option<bool>,
    position: Option<Point<Pixels>>,
    items: Vec<PleasantMenuItem>,
    max_width: AbsoluteLength,
    min_height: Length,
    max_height: Option<AbsoluteLength>,
    corner_radius: AbsoluteLength,
    priority: usize,
    on_dismiss: Option<ActionHandler>,
    style: StyleRefinement,
}

impl PleasantContextMenu {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            state: None,
            open: None,
            position: None,
            items: Vec::new(),
            max_width: spx(CONTEXT_MAX_WIDTH).into(),
            min_height: spx(CONTEXT_MIN_HEIGHT).into(),
            max_height: None,
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            priority: 4,
            on_dismiss: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn with_state(id: impl Into<ElementId>, state: &Entity<PopupState>) -> Self {
        Self::new(id).state(state)
    }

    pub fn state(mut self, state: &Entity<PopupState>) -> Self {
        self.state = Some(state.clone());
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn position(mut self, pos: impl Into<Option<Point<Pixels>>>) -> Self {
        self.position = pos.into();
        self
    }

    pub fn item(mut self, item: PleasantMenuItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = PleasantMenuItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn max_width(mut self, width: impl Into<AbsoluteLength>) -> Self {
        self.max_width = width.into();
        self
    }

    pub fn min_height(mut self, height: impl Into<Length>) -> Self {
        self.min_height = height.into();
        self
    }

    pub fn max_height(mut self, height: impl Into<AbsoluteLength>) -> Self {
        self.max_height = Some(height.into());
        self
    }

    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = priority;
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }
}

impl_corner_radius!(PleasantContextMenu);
impl_styled!(PleasantContextMenu);

impl RenderOnce for PleasantContextMenu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on_dismiss = self.on_dismiss.map(std::rc::Rc::<dyn Fn(&mut Window, &mut App)>::from);
        let dismiss_state = self.state.clone();
        let close_for_list: SharedActionHandler = {
            let dismiss_state = dismiss_state.clone();
            let on_dismiss = on_dismiss.clone();
            std::rc::Rc::new(move |window: &mut Window, cx: &mut App| {
                if let Some(ref state) = dismiss_state {
                    state.close(cx);
                }
                if let Some(ref cb) = on_dismiss {
                    cb(window, cx);
                }
            })
        };

        let open = self
            .open
            .unwrap_or_else(|| self.state.as_ref().is_some_and(|s| s.is_open(cx)));
        let items = self.items;
        let max_width = self.max_width;
        let min_height = self.min_height;
        let priority = self.priority;
        let id = self.id.clone();

        let mut popup = PleasantPopup::new(self.id)
            .when_some(self.state, |p, s| p.state(&s))
            .when_some(self.open, |p, o| p.open(o))
            .when_some(self.position, |p, pos| p.pointer_position(Some(pos)))
            .placement(PopupPlacement::AtPoint)
            .match_anchor_width(false)
            .max_width(max_width)
            .corner_radius(self.corner_radius)
            .open_duration(CONTEXT_OPEN_DURATION)
            .shadow(ShadowPreset::MEDIUM)
            .priority(priority)
            .when_some(self.max_height, |p, mh| p.max_height(mh))
            .when_some(on_dismiss, |p, cb| {
                p.on_dismiss(move |window, cx| cb(window, cx))
            })
            .content_with_height(move |available_height, window, cx| {
                let list_id = id.with_suffix("list");
                let scroll_id = id.with_suffix("scroll");
                let content = render_menu_list(
                    list_id,
                    items,
                    open,
                    priority + 1,
                    close_for_list,
                    window,
                    cx,
                );
                PleasantScrollViewer::new(scroll_id)
                    .vertical_scroll_bar(ScrollBarVisibility::Auto)
                    .horizontal_scroll_bar(ScrollBarVisibility::Disabled)
                    .min_h(min_height)
                    .max_h(available_height)
                    .max_w(max_width)
                    .child(div().mx(spx(1.0)).my(spx(2.0)).child(content))
            });

        popup.style().refine(&self.style);
        popup
    }
}

type MenuItemBuilder = Box<dyn FnOnce(&mut Window, &mut App) -> Vec<PleasantMenuItem>>;

/// Wrapper container that opens a [`PleasantContextMenu`] on right-mouse release.
#[derive(IntoElement)]
pub struct ContextMenuHost {
    id: ElementId,
    items: Vec<PleasantMenuItem>,
    builder: Option<MenuItemBuilder>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl ContextMenuHost {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            builder: None,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn items(mut self, items: impl IntoIterator<Item = PleasantMenuItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn items_fn(
        mut self,
        build: impl FnOnce(&mut Window, &mut App) -> Vec<PleasantMenuItem> + 'static,
    ) -> Self {
        self.builder = Some(Box::new(build));
        self
    }
}

impl_parent_element!(ContextMenuHost);
impl_styled!(ContextMenuHost);

impl RenderOnce for ContextMenuHost {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let popup_state = use_popup_state(self.id.with_suffix("ctx-state"), window, cx);
        let is_open = popup_state.is_open(cx);

        let items = if is_open {
            if let Some(build) = self.builder.take() {
                build(window, cx)
            } else {
                self.items
            }
        } else {
            Vec::new()
        };

        let open_popup = popup_state.clone();

        let mut host = div()
            .id(self.id.with_suffix("host"))
            .on_mouse_up(MouseButton::Right, move |event, _, cx| {
                cx.stop_propagation();
                open_popup.open_at(event.position, cx);
            })
            .children(self.children)
            .child(
                PleasantContextMenu::with_state(self.id.with_suffix("popup"), &popup_state)
                    .items(items),
            );

        host.style().refine(&self.style);
        host
    }
}

/// Extension trait to attach a right-click context menu directly onto any GPUI element.
pub trait ContextMenuExt: IntoElement + Sized {
    /// Wraps `self` in a [`ContextMenuHost`] displaying `items` on right-click.
    fn with_context_menu(
        self,
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = PleasantMenuItem>,
    ) -> ContextMenuHost {
        ContextMenuHost::new(id).items(items).child(self)
    }
}

impl<E: IntoElement> ContextMenuExt for E {}
