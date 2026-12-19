//! Draggable resize handle for adjacent tracks in a [`GridState`].
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::panels::common::grid_splitter::GridSplitter;
//! use pleasant_gpui::controls::panels::grid::GridState;
//!
//! # fn splitter(state: &Entity<GridState>) -> GridSplitter {
//! GridSplitter::columns("col-split", state, 0, 1)
//! # }
//! ```

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::controls::panels::grid::{GridResizeCallback, GridSizes, GridState, TrackDragSnapshot};
use crate::{impl_disableable, impl_styled};
use crate::utils::elements::ElementIdExt;

/// Track axis resized by [`GridSplitter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitterAxis {
    Columns,
    Rows,
}

#[derive(Default)]
struct SplitterDragState {
    is_hovered: bool,
    is_dragging: bool,
    drag_start_pos: Pixels,
    snapshot: Option<TrackDragSnapshot>,
}

/// Interactive drag splitter resizing two adjacent columns or rows of a [`GridState`].
#[derive(IntoElement)]
pub struct GridSplitter {
    id: ElementId,
    grid_state: Entity<GridState>,
    axis: SplitterAxis,
    first_track: usize,
    second_track: usize,
    disabled: bool,
    indicator_thickness: AbsoluteLength,
    idle_color: Hsla,
    hover_color: Hsla,
    active_color: Hsla,
    style: StyleRefinement,
    on_resize: Option<GridResizeCallback>,
    on_resize_end: Option<GridResizeCallback>,
}

impl GridSplitter {
    pub fn columns(
        id: impl Into<ElementId>,
        grid_state: &Entity<GridState>,
        left_col: usize,
        right_col: usize,
    ) -> Self {
        Self::new(id, grid_state, SplitterAxis::Columns, left_col, right_col)
    }

    pub fn between_columns(
        id: impl Into<ElementId>,
        grid_state: &Entity<GridState>,
        splitter_col: usize,
    ) -> Self {
        Self::columns(
            id,
            grid_state,
            splitter_col.saturating_sub(1),
            splitter_col + 1,
        )
    }

    pub fn rows(
        id: impl Into<ElementId>,
        grid_state: &Entity<GridState>,
        top_row: usize,
        bottom_row: usize,
    ) -> Self {
        Self::new(id, grid_state, SplitterAxis::Rows, top_row, bottom_row)
    }

    pub fn on_resize(
        mut self,
        handler: impl Fn(&GridSizes, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_resize = Some(Rc::new(handler));
        self
    }

    pub fn on_resize_end(
        mut self,
        handler: impl Fn(&GridSizes, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_resize_end = Some(Rc::new(handler));
        self
    }

    pub(crate) fn with_on_resize_rc(mut self, cb: GridResizeCallback) -> Self {
        if self.on_resize.is_none() {
            self.on_resize = Some(cb);
        }
        self
    }

    pub(crate) fn with_on_resize_end_rc(mut self, cb: GridResizeCallback) -> Self {
        if self.on_resize_end.is_none() {
            self.on_resize_end = Some(cb);
        }
        self
    }

    pub fn between_rows(
        id: impl Into<ElementId>,
        grid_state: &Entity<GridState>,
        splitter_row: usize,
    ) -> Self {
        Self::rows(
            id,
            grid_state,
            splitter_row.saturating_sub(1),
            splitter_row + 1,
        )
    }

    fn new(
        id: impl Into<ElementId>,
        grid_state: &Entity<GridState>,
        axis: SplitterAxis,
        first_track: usize,
        second_track: usize,
    ) -> Self {
        Self {
            id: id.into(),
            grid_state: grid_state.clone(),
            axis,
            first_track,
            second_track,
            disabled: false,
            indicator_thickness: crate::utils::rem_scale::spx(2.0).into(),
            idle_color: Hsla::transparent_black(),
            hover_color: hsla(0.0, 0.0, 0.5, 0.45),
            active_color: hsla(0.0, 0.0, 0.5, 0.75),
            style: StyleRefinement::default(),
            on_resize: None,
            on_resize_end: None,
        }
    }

    pub fn indicator_thickness(mut self, thickness: impl Into<AbsoluteLength>) -> Self {
        self.indicator_thickness = thickness.into();
        self
    }

    pub fn idle_color(mut self, color: impl Into<Hsla>) -> Self {
        self.idle_color = color.into();
        self
    }

    pub fn hover_color(mut self, color: impl Into<Hsla>) -> Self {
        self.hover_color = color.into();
        self
    }

    pub fn active_color(mut self, color: impl Into<Hsla>) -> Self {
        self.active_color = color.into();
        self
    }
}

impl_disableable!(GridSplitter);
impl_styled!(GridSplitter);

impl RenderOnce for GridSplitter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let drag_state = window.use_keyed_state(
            self.id.with_suffix("splitter-state"),
            cx,
            |_, _| SplitterDragState::default(),
        );

        if self.disabled {
            let needs_reset = {
                let s = drag_state.read(cx);
                s.is_dragging || s.is_hovered
            };
            if needs_reset {
                drag_state.update(cx, |s, _| {
                    s.is_dragging = false;
                    s.is_hovered = false;
                    s.snapshot = None;
                });
            }
        }

        let (is_hovered, is_dragging) = {
            let s = drag_state.read(cx);
            (!self.disabled && s.is_hovered, !self.disabled && s.is_dragging)
        };

        let indicator_color = if is_dragging {
            self.active_color
        } else if is_hovered {
            self.hover_color
        } else {
            self.idle_color
        };

        let axis = self.axis;
        let disabled = self.disabled;
        let grid_state_drag = self.grid_state.clone();
        let drag_state_overlay = drag_state.clone();

        let on_resize = self.on_resize.clone();
        let on_resize_end = self.on_resize_end.clone();

        let drag_overlay = canvas(
            |_, _, _| {},
            move |_bounds, _, window, cx| {
                if disabled || !drag_state_overlay.read(cx).is_dragging {
                    return;
                }

                let move_state = drag_state_overlay.clone();
                let move_grid = grid_state_drag.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        move_state.update(cx, |s, cx| {
                            if s.is_dragging {
                                s.is_dragging = false;
                                s.snapshot = None;
                                cx.notify();
                            }
                        });
                        return;
                    }

                    let (dragging, start_pos, snapshot) = {
                        let s = move_state.read(cx);
                        (s.is_dragging, s.drag_start_pos, s.snapshot)
                    };
                    let (true, Some(snap)) = (dragging, snapshot) else {
                        return;
                    };

                    let cursor = match axis {
                        SplitterAxis::Columns => event.position.x,
                        SplitterAxis::Rows => event.position.y,
                    };
                    let total_delta_px = f32::from(cursor - start_pos);
                    let rem_size = window.rem_size();

                    let (owner_view, sizes) = move_grid.update(cx, |grid, cx| {
                        match axis {
                            SplitterAxis::Columns => grid.apply_column_drag(snap, total_delta_px, rem_size),
                            SplitterAxis::Rows => grid.apply_row_drag(snap, total_delta_px, rem_size),
                        }
                        cx.notify();
                        (grid.owner_view, grid.current_sizes())
                    });

                    if let Some(view_id) = owner_view {
                        cx.notify(view_id);
                    }
                    if let Some(ref cb) = on_resize {
                        cb(&sizes, window, cx);
                    }
                });

                let up_state = drag_state_overlay.clone();
                let up_grid = grid_state_drag.clone();
                window.on_mouse_event(move |_event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }

                    let was_dragging = up_state.update(cx, |s, cx| {
                        if s.is_dragging {
                            s.is_dragging = false;
                            s.snapshot = None;
                            cx.notify();
                            true
                        } else {
                            false
                        }
                    });
                    if was_dragging
                        && let Some(ref cb) = on_resize_end
                    {
                        let sizes = up_grid.read(cx).current_sizes();
                        cb(&sizes, window, cx);
                    }
                });
            },
        )
            .absolute()
            .inset_0()
            .size_full();

        let indicator = match self.axis {
            SplitterAxis::Columns => div()
                .w(self.indicator_thickness)
                .h_full()
                .rounded_full()
                .bg(indicator_color),
            SplitterAxis::Rows => div()
                .h(self.indicator_thickness)
                .w_full()
                .rounded_full()
                .bg(indicator_color),
        };

        let mut root = div()
            .id(self.id)
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .when(self.disabled, |this| this.cursor_default())
            .when(!self.disabled, |this| {
                let hover_state = drag_state.clone();
                let down_state = drag_state.clone();
                let down_grid = self.grid_state.clone();
                let first = self.first_track;
                let second = self.second_track;

                let cursor = match axis {
                    SplitterAxis::Columns => CursorStyle::ResizeLeftRight,
                    SplitterAxis::Rows => CursorStyle::ResizeUpDown,
                };

                this.cursor(cursor)
                    .on_hover(move |&hovered, _window, cx| {
                        hover_state.update(cx, |s, cx| {
                            if s.is_hovered != hovered {
                                s.is_hovered = hovered;
                                cx.notify();
                            }
                        });
                    })
                    .on_mouse_down(MouseButton::Left, move |event, _window, cx| {
                        cx.stop_propagation();
                        let snap = {
                            let grid = down_grid.read(cx);
                            match axis {
                                SplitterAxis::Columns => grid.snapshot_columns(first, second),
                                SplitterAxis::Rows => grid.snapshot_rows(first, second),
                            }
                        };
                        if let Some(snap) = snap {
                            let start_pos = match axis {
                                SplitterAxis::Columns => event.position.x,
                                SplitterAxis::Rows => event.position.y,
                            };
                            down_state.update(cx, |s, cx| {
                                s.is_dragging = true;
                                s.drag_start_pos = start_pos;
                                s.snapshot = Some(snap);
                                cx.notify();
                            });
                        }
                    })
            })
            .child(drag_overlay)
            .child(indicator);

        root.style().refine(&self.style);
        root
    }
}
