//! Edge-docking layout panel ([`DockPanel`]) inspired by XAML's `DockPanel`.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::panels::dock_panel::DockPanel;
//! use pleasant_gpui::utils::rem_scale::spx;
//!
//! let panel = DockPanel::new()
//!     .spacing(spx(8.0))
//!     .top(div().h(spx(32.0)))
//!     .left(div().w(spx(180.0)))
//!     .fill(div().flex_1());
//! # let _ = panel;
//! ```

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::impl_styled;

/// Edge against which a child is docked inside [`DockPanel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dock {
    Left,
    Top,
    Right,
    Bottom,
}

struct DockEntry {
    dock: Dock,
    element: AnyElement,
}

/// Panel that arranges children along edges (`top`, `bottom`, `left`, `right`) around a `fill` child.
#[derive(IntoElement)]
pub struct DockPanel {
    entries: Vec<DockEntry>,
    fill_child: Option<AnyElement>,
    last_child_fill: bool,
    horizontal_spacing: Option<DefiniteLength>,
    vertical_spacing: Option<DefiniteLength>,
    style: StyleRefinement,
}

impl Default for DockPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl DockPanel {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            fill_child: None,
            last_child_fill: true,
            horizontal_spacing: None,
            vertical_spacing: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn last_child_fill(mut self, enabled: bool) -> Self {
        self.last_child_fill = enabled;
        self
    }

    pub fn spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        let len = spacing.into();
        self.horizontal_spacing = Some(len);
        self.vertical_spacing = Some(len);
        self
    }

    pub fn horizontal_spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        self.horizontal_spacing = Some(spacing.into());
        self
    }

    pub fn vertical_spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        self.vertical_spacing = Some(spacing.into());
        self
    }

    pub fn dock(mut self, dock: Dock, element: impl IntoElement) -> Self {
        self.entries.push(DockEntry {
            dock,
            element: element.into_any_element(),
        });
        self
    }

    pub fn left(self, element: impl IntoElement) -> Self {
        self.dock(Dock::Left, element)
    }

    pub fn right(self, element: impl IntoElement) -> Self {
        self.dock(Dock::Right, element)
    }

    pub fn top(self, element: impl IntoElement) -> Self {
        self.dock(Dock::Top, element)
    }

    pub fn bottom(self, element: impl IntoElement) -> Self {
        self.dock(Dock::Bottom, element)
    }

    pub fn fill(mut self, element: impl IntoElement) -> Self {
        self.fill_child = Some(element.into_any_element());
        self
    }
}

impl_styled!(DockPanel);

impl RenderOnce for DockPanel {
    fn render(mut self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let fill_el = self.fill_child.or_else(|| {
            if self.last_child_fill {
                self.entries.pop().map(|e| e.element)
            } else {
                None
            }
        });

        let mut has_remaining = fill_el.is_some();
        let mut inner = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .when_some(fill_el, |this, el| this.child(el));

        for entry in self.entries.into_iter().rev() {
            let (is_horizontal, is_leading) = match entry.dock {
                Dock::Left => (true, true),
                Dock::Right => (true, false),
                Dock::Top => (false, true),
                Dock::Bottom => (false, false),
            };

            let docked = div()
                .flex_none()
                .flex()
                .when(is_horizontal, |d| d.flex_row())
                .when(!is_horizontal, |d| d.flex_col())
                .child(entry.element);

            let spacing = if is_horizontal {
                self.horizontal_spacing
            } else {
                self.vertical_spacing
            };

            let wrapper = div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .when(is_horizontal, |d| d.flex_row())
                .when(!is_horizontal, |d| d.flex_col())
                .when(has_remaining, |this| {
                    this.when_some(spacing, |d, g| d.gap(g))
                });

            inner = if is_leading {
                wrapper.child(docked).child(inner)
            } else {
                wrapper.child(inner).child(docked)
            };

            has_remaining = true;
        }

        let mut root = div().flex().flex_col().child(inner);
        root.style().refine(&self.style);
        root
    }
}