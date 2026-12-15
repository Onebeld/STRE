use gpui::prelude::FluentBuilder;
use gpui::*;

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

impl Styled for DockPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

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
            let docked = match entry.dock {
                Dock::Left | Dock::Right => div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .child(entry.element),
                Dock::Top | Dock::Bottom => div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(entry.element),
            };

            inner = match entry.dock {
                Dock::Left => div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(has_remaining, |this| {
                        this.when_some(self.horizontal_spacing, |d, g| d.gap(g))
                    })
                    .child(docked)
                    .child(inner),
                Dock::Right => div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(has_remaining, |this| {
                        this.when_some(self.horizontal_spacing, |d, g| d.gap(g))
                    })
                    .child(inner)
                    .child(docked),
                Dock::Top => div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(has_remaining, |this| {
                        this.when_some(self.vertical_spacing, |d, g| d.gap(g))
                    })
                    .child(docked)
                    .child(inner),
                Dock::Bottom => div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(has_remaining, |this| {
                        this.when_some(self.vertical_spacing, |d, g| d.gap(g))
                    })
                    .child(inner)
                    .child(docked),
            };

            has_remaining = true;
        }

        let mut root = div().flex().flex_col().child(inner);
        root.style().refine(&self.style);
        root
    }
}