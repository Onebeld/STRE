//! Tabbed navigation strip ([`PleasantTabStrip`]) and docked content host ([`PleasantTabControl`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::tab::{PleasantTabControl, PleasantTabItem, TabStripPlacement};
//!
//! let tabs = PleasantTabControl::new("editor-tabs")
//!     .placement(TabStripPlacement::Top)
//!     .item(PleasantTabItem::new("general").label("General").content("General settings"))
//!     .item(PleasantTabItem::new("about").label("About").content("Version 1.0"));
//! # let _ = tabs;
//! ```

use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{CONTROL_CORNER_RADIUS, DISABLED_OPACITY, FONT_SIZE};
use crate::controls::panels::dock_panel::{Dock, DockPanel};
use crate::icons::PleasantIconView;
use crate::{impl_disableable, impl_styled};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::callbacks::{SharedValueHandler, ValueHandler};
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, PointerState, StatefulInteractiveExt};
use crate::utils::layout::{h_stack, v_stack, wrap_row};
use crate::utils::rem_scale::{px_to_spx, spx};
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_transition, PleasantEasing};

const PIPE_DURATION: Duration = Duration::from_millis(75);
const TAB_PIPE_WIDTH: f32 = 48.0;

/// Dock edge along which [`PleasantTabStrip`] or [`PleasantTabControl`] places tab headers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TabStripPlacement {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

impl TabStripPlacement {
    fn dock(self) -> Dock {
        match self {
            Self::Top => Dock::Top,
            Self::Bottom => Dock::Bottom,
            Self::Left => Dock::Left,
            Self::Right => Dock::Right,
        }
    }

    fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Tab definition carrying header label/icon/element and optional page content.
pub struct PleasantTabItem {
    /// Unique identifier for the tab item.
    pub id: ElementId,
    /// Optional plain-text tab title.
    pub label: Option<SharedString>,
    /// Optional leading icon view.
    pub icon: Option<PleasantIconView>,
    /// Optional custom header element.
    pub header: Option<AnyElement>,
    /// Page content shown when selected inside [`PleasantTabControl`].
    pub content: Option<AnyElement>,
    /// Whether selecting this tab is disabled.
    pub disabled: bool,
}

impl PleasantTabItem {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            icon: None,
            header: None,
            content: None,
            disabled: false,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: PleasantIconView) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabPipeKind {
    Stretch,
    FixedStrip,
}

struct TabItemHeader {
    label: Option<SharedString>,
    icon: Option<PleasantIconView>,
    header: Option<AnyElement>,
    disabled: bool,
}

impl From<&mut PleasantTabItem> for TabItemHeader {
    fn from(item: &mut PleasantTabItem) -> Self {
        Self {
            label: item.label.clone(),
            icon: item.icon.take(),
            header: item.header.take(),
            disabled: item.disabled,
        }
    }
}

/// Standalone tab strip header row with animated accent selection indicator.
#[derive(IntoElement)]
pub struct PleasantTabStrip {
    id: ElementId,
    placement: TabStripPlacement,
    items: Vec<PleasantTabItem>,
    selected_index: Option<usize>,
    default_selected_index: usize,
    disabled: bool,
    on_change: Option<ValueHandler<usize>>,
    style: StyleRefinement,
}

impl PleasantTabStrip {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            placement: TabStripPlacement::Top,
            items: Vec::new(),
            selected_index: None,
            default_selected_index: 0,
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn placement(mut self, placement: TabStripPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn item(mut self, item: PleasantTabItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = PleasantTabItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn selected_index(mut self, index: impl Into<Option<usize>>) -> Self {
        self.selected_index = index.into();
        self
    }

    pub fn default_selected_index(mut self, index: usize) -> Self {
        self.default_selected_index = index;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantTabStrip);
impl_styled!(PleasantTabStrip);

impl RenderOnce for PleasantTabStrip {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let headers: Vec<TabItemHeader> = self.items.iter_mut().map(TabItemHeader::from).collect();
        let (selected_state, active_index) = resolve_tab_selection(
            &self.id,
            self.selected_index,
            self.default_selected_index,
            headers.len(),
            window,
            cx,
        );
        let controlled = self.selected_index.is_some();

        let mut strip = render_tab_strip_bar(
            &self.id,
            self.placement,
            TabPipeKind::FixedStrip,
            headers,
            active_index,
            self.disabled,
            controlled,
            selected_state,
            self.on_change.map(std::rc::Rc::from),
            window,
            cx,
        );
        *strip.style() = self.style;
        strip
    }
}

/// Docked tab strip paired with a content area displaying the active [`PleasantTabItem`].
#[derive(IntoElement)]
pub struct PleasantTabControl {
    id: ElementId,
    placement: TabStripPlacement,
    items: Vec<PleasantTabItem>,
    selected_index: Option<usize>,
    default_selected_index: usize,
    disabled: bool,
    on_change: Option<ValueHandler<usize>>,
    style: StyleRefinement,
}

impl PleasantTabControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            placement: TabStripPlacement::Top,
            items: Vec::new(),
            selected_index: None,
            default_selected_index: 0,
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn placement(mut self, placement: TabStripPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn item(mut self, item: PleasantTabItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = PleasantTabItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn selected_index(mut self, index: impl Into<Option<usize>>) -> Self {
        self.selected_index = index.into();
        self
    }

    pub fn default_selected_index(mut self, index: usize) -> Self {
        self.default_selected_index = index;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantTabControl);
impl_styled!(PleasantTabControl);

impl RenderOnce for PleasantTabControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut headers = Vec::with_capacity(self.items.len());
        let mut contents = Vec::with_capacity(self.items.len());
        for mut item in self.items {
            headers.push(TabItemHeader::from(&mut item));
            contents.push(item.content);
        }

        let (selected_state, active_index) = resolve_tab_selection(
            &self.id,
            self.selected_index,
            self.default_selected_index,
            headers.len(),
            window,
            cx,
        );
        let controlled = self.selected_index.is_some();

        let strip = render_tab_strip_bar(
            &self.id,
            self.placement,
            TabPipeKind::Stretch,
            headers,
            active_index,
            self.disabled,
            controlled,
            selected_state,
            self.on_change.map(std::rc::Rc::from),
            window,
            cx,
        )
        .when(self.placement == TabStripPlacement::Top, |el| el.mb(spx(2.0)));

        let active_content = contents
            .into_iter()
            .nth(active_index)
            .flatten()
            .unwrap_or_else(|| Empty.into_any_element());

        let content_host = div().flex_1().min_w_0().min_h_0().child(active_content);

        let mut root = DockPanel::new()
            .dock(self.placement.dock(), strip)
            .fill(content_host);
        *root.style() = self.style;
        root
    }
}

fn resolve_tab_selection(
    id: &ElementId,
    selected_index: Option<usize>,
    default_selected_index: usize,
    count: usize,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<usize>, usize) {
    let clamped_default = if count == 0 {
        0
    } else {
        default_selected_index.min(count - 1)
    };
    let state = window.use_keyed_state(id.with_suffix("selected"), cx, |_, _| clamped_default);
    let active = selected_index.unwrap_or_else(|| *state.read(cx));
    let active = if count == 0 { 0 } else { active.min(count - 1) };
    (state, active)
}

#[allow(clippy::too_many_arguments)]
fn render_tab_strip_bar(
    id: &ElementId,
    placement: TabStripPlacement,
    pipe_kind: TabPipeKind,
    headers: Vec<TabItemHeader>,
    active_index: usize,
    strip_disabled: bool,
    controlled: bool,
    selected_state: Entity<usize>,
    on_change: Option<SharedValueHandler<usize>>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let container = if placement.is_vertical() {
        v_stack()
    } else {
        wrap_row()
    };

    container.children(headers.into_iter().enumerate().map(|(index, item)| {
        let is_selected = index == active_index;
        let disabled = strip_disabled || item.disabled;
        let item_id = id.with_index(index);
        let state_click = selected_state.clone();
        let on_change_click = on_change.clone();

        render_tab_item(
            item_id,
            item,
            is_selected,
            disabled,
            pipe_kind,
            move |window, cx| {
                if !controlled {
                    state_click.update(cx, |s, cx| {
                        *s = index;
                        cx.notify();
                    });
                }
                if let Some(cb) = &on_change_click {
                    cb(index, window, cx);
                }
            },
            window,
            cx,
        )
    }))
}

#[allow(clippy::too_many_arguments)]
fn render_tab_item(
    item_id: ElementId,
    item: TabItemHeader,
    selected: bool,
    disabled: bool,
    pipe_kind: TabPipeKind,
    on_select: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let (pointer_state, pointer) =
        use_pointer_state(item_id.with_suffix("ptr"), disabled, window, cx);

    let target_scale = pipe_scale_target(selected, pointer);
    let pipe_scale = use_transition(
        item_id.with_suffix("pipe-scale"),
        target_scale,
        (PIPE_DURATION, PleasantEasing::EaseOut),
        window,
        cx,
    );

    let theme = cx.global::<AppTheme>();
    let accent_pipe = Hsla::from(cx.global::<SystemAccent>().light_2);
    let fg_color = if selected || pointer.is_hot() {
        theme.colors.text_color_1()
    } else {
        theme.colors.text_color_3()
    };

    let pipe_row = match pipe_kind {
        TabPipeKind::Stretch => {
            if pipe_scale <= 0.005 {
                div().h(spx(2.0)).mx(spx(5.0)).mb(spx(2.0))
            } else {
                let inset_pct = ((1.0 - pipe_scale.min(1.0)) * 50.0).max(0.0);
                div()
                    .h(spx(2.0))
                    .mx(spx(5.0))
                    .mb(spx(2.0))
                    .flex()
                    .flex_row()
                    .justify_center()
                    .child(
                        div()
                            .h_full()
                            .w(relative(pipe_scale.min(1.0)))
                            .mx(relative(inset_pct / 100.0))
                            .rounded(px_to_spx(CONTROL_CORNER_RADIUS))
                            .bg(accent_pipe),
                    )
            }
        }
        TabPipeKind::FixedStrip => div()
            .h(spx(3.0))
            .mb(spx(2.0))
            .flex()
            .justify_center()
            .child(
                div()
                    .h_full()
                    .w(spx(TAB_PIPE_WIDTH * pipe_scale))
                    .rounded(px_to_spx(CONTROL_CORNER_RADIUS))
                    .bg(accent_pipe),
            ),
    };

    let content = h_stack()
        .flex_1()
        .gap(spx(8.0))
        .items_center()
        .justify_center()
        .text_size(px_to_spx(FONT_SIZE))
        .text_color(fg_color)
        .when_some(item.icon, |el, icon| el.child(icon.size(spx(16.0)).color(fg_color)))
        .when_some(item.header, |el, header| el.child(header))
        .when_some(item.label, |el, label| el.child(label));

    let base = div()
        .id(item_id)
        .flex()
        .flex_col()
        .justify_between()
        .px(spx(12.0))
        .min_h(spx(48.0))
        .rounded(px_to_spx(CONTROL_CORNER_RADIUS))
        .when(disabled, |el| el.opacity(DISABLED_OPACITY).cursor_not_allowed())
        .when(!disabled, |el| el.cursor_pointer())
        .disabled_style(disabled)
        .child(div().flex_1().flex().items_center().justify_center().child(content))
        .child(pipe_row);

    if disabled {
        base
    } else {
        base.track_pointer(&pointer_state)
            .on_click(move |_, window, cx| on_select(window, cx))
    }
}

fn pipe_scale_target(selected: bool, pointer: PointerState) -> f32 {
    if !selected {
        0.0
    } else if pointer.pressed {
        0.8
    } else if pointer.hovered {
        1.2
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::{pipe_scale_target, TabStripPlacement};
    use crate::utils::interactive::PointerState;

    #[test]
    fn selected_pipe_scale_matches_pointer_states() {
        let idle = PointerState::default();
        let hovered = PointerState {
            hovered: true,
            pressed: false,
        };
        let pressed = PointerState {
            hovered: true,
            pressed: true,
        };
        assert_eq!(pipe_scale_target(false, idle), 0.0);
        assert_eq!(pipe_scale_target(false, hovered), 0.0);
        assert_eq!(pipe_scale_target(true, idle), 1.0);
        assert_eq!(pipe_scale_target(true, hovered), 1.2);
        assert_eq!(pipe_scale_target(true, pressed), 0.8);
    }

    #[test]
    fn placement_orientation_matches_docks() {
        assert!(!TabStripPlacement::Top.is_vertical());
        assert!(!TabStripPlacement::Bottom.is_vertical());
        assert!(TabStripPlacement::Left.is_vertical());
        assert!(TabStripPlacement::Right.is_vertical());
    }
}
