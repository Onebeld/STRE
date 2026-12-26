//! XAML-style 2D grid layout ([`GridElement`]) with `Auto`, `Fixed`, and `Star` tracks, spans, and splitters.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::panels::grid::{GridElement, GridItem, GridLength};
//! use pleasant_gpui::utils::rem_scale::spx;
//!
//! let grid = GridElement::new()
//!     .columns([GridLength::fixed(spx(200.0)), GridLength::STAR])
//!     .rows([GridLength::auto(), GridLength::STAR])
//!     .item(GridItem::new("Sidebar").at(0, 0).row_span(2))
//!     .item(GridItem::new("Header").at(0, 1))
//!     .item(GridItem::new("Content").at(1, 1));
//! # let _ = grid;
//! ```

use std::rc::Rc;
use gpui::*;
use crate::controls::panels::common::grid_splitter::GridSplitter;
use crate::impl_styled;
use crate::utils::bounds::content_bounds;
use crate::utils::elements::ElementIdExt;

/// Sizing rule for a grid row or column track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GridLength {
    Auto,
    Fixed(AbsoluteLength),
    Star(f32),
}

impl GridLength {
    pub const STAR: Self = Self::Star(1.0);

    pub const fn auto() -> Self {
        Self::Auto
    }

    pub fn fixed(len: impl Into<AbsoluteLength>) -> Self {
        Self::Fixed(len.into())
    }

    pub fn star(weight: f32) -> Self {
        Self::Star(weight.max(0.0))
    }
}

impl From<Pixels> for GridLength {
    fn from(value: Pixels) -> Self {
        Self::Fixed(value.into())
    }
}

impl From<Rems> for GridLength {
    fn from(value: Rems) -> Self {
        Self::Fixed(value.into())
    }
}

impl From<AbsoluteLength> for GridLength {
    fn from(value: AbsoluteLength) -> Self {
        Self::Fixed(value)
    }
}

/// Row or column definition carrying a [`GridLength`] and optional min/max bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackDef {
    pub size: GridLength,
    pub min_size: Option<AbsoluteLength>,
    pub max_size: Option<AbsoluteLength>,
}

impl TrackDef {
    pub const fn new(size: GridLength) -> Self {
        Self {
            size,
            min_size: None,
            max_size: None,
        }
    }

    pub const fn auto() -> Self {
        Self::new(GridLength::Auto)
    }

    pub fn fixed(len: impl Into<AbsoluteLength>) -> Self {
        Self::new(GridLength::fixed(len))
    }

    pub fn star(weight: f32) -> Self {
        Self::new(GridLength::star(weight))
    }

    pub fn min_size(mut self, len: impl Into<AbsoluteLength>) -> Self {
        self.min_size = Some(len.into());
        self
    }

    pub fn max_size(mut self, len: impl Into<AbsoluteLength>) -> Self {
        self.max_size = Some(len.into());
        self
    }

    fn min_px(&self, rem_size: Pixels) -> f32 {
        self.min_size
            .map(|l| f32::from(l.to_pixels(rem_size)))
            .unwrap_or(0.0)
            .max(0.0)
    }

    fn max_px(&self, rem_size: Pixels) -> f32 {
        let min = self.min_px(rem_size);
        self.max_size
            .map(|l| f32::from(l.to_pixels(rem_size)))
            .unwrap_or(f32::INFINITY)
            .max(min)
    }
}

impl From<GridLength> for TrackDef {
    fn from(size: GridLength) -> Self {
        Self::new(size)
    }
}

impl From<Pixels> for TrackDef {
    fn from(value: Pixels) -> Self {
        Self::fixed(value)
    }
}

impl From<Rems> for TrackDef {
    fn from(value: Rems) -> Self {
        Self::fixed(value)
    }
}

impl From<AbsoluteLength> for TrackDef {
    fn from(value: AbsoluteLength) -> Self {
        Self::fixed(value)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GridAlign {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Default)]
pub struct GridLayoutMetrics {
    pub content_bounds: Bounds<Pixels>,
    pub col_offsets: Vec<f32>,
    pub col_sizes: Vec<f32>,
    pub row_offsets: Vec<f32>,
    pub row_sizes: Vec<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct TrackDragSnapshot {
    pub a_idx: usize,
    pub b_idx: usize,
    pub a_start_px: f32,
    pub b_start_px: f32,
    pub a_start_size: GridLength,
    pub b_start_size: GridLength,
}

#[derive(Debug, Clone, Default)]
pub struct GridSizes {
    pub columns: Vec<Pixels>,
    pub rows: Vec<Pixels>,
}

impl GridSizes {
    pub fn col(&self, index: usize) -> Pixels {
        self.columns.get(index).copied().unwrap_or(px(0.0))
    }

    pub fn row(&self, index: usize) -> Pixels {
        self.rows.get(index).copied().unwrap_or(px(0.0))
    }
}

pub type GridResizeCallback = Rc<dyn Fn(&GridSizes, &mut Window, &mut App)>;

/// Persistent track sizes and layout metrics entity used with [`GridSplitter`].
#[derive(Debug, Clone, Default)]
pub struct GridState {
    pub columns: Vec<TrackDef>,
    pub rows: Vec<TrackDef>,
    pub last_metrics: GridLayoutMetrics,
    pub(crate) owner_view: Option<EntityId>,
}

impl GridState {
    pub fn new(
        columns: impl IntoIterator<Item = impl Into<TrackDef>>,
        rows: impl IntoIterator<Item = impl Into<TrackDef>>,
    ) -> Self {
        Self {
            columns: columns.into_iter().map(Into::into).collect(),
            rows: rows.into_iter().map(Into::into).collect(),
            last_metrics: GridLayoutMetrics::default(),
            owner_view: None,
        }
    }

    pub fn resize_columns(
        &mut self,
        left_idx: usize,
        right_idx: usize,
        delta_px: f32,
        rem_size: Pixels,
    ) {
        Self::resize_track_pair(
            &mut self.columns,
            &self.last_metrics.col_sizes,
            left_idx,
            right_idx,
            delta_px,
            rem_size,
        );
    }

    pub fn resize_rows(
        &mut self,
        top_idx: usize,
        bottom_idx: usize,
        delta_px: f32,
        rem_size: Pixels,
    ) {
        Self::resize_track_pair(
            &mut self.rows,
            &self.last_metrics.row_sizes,
            top_idx,
            bottom_idx,
            delta_px,
            rem_size,
        );
    }

    pub fn snapshot_columns(&self, left_idx: usize, right_idx: usize) -> Option<TrackDragSnapshot> {
        Self::snapshot_pair(&self.columns, &self.last_metrics.col_sizes, left_idx, right_idx)
    }

    pub fn snapshot_rows(&self, top_idx: usize, bottom_idx: usize) -> Option<TrackDragSnapshot> {
        Self::snapshot_pair(&self.rows, &self.last_metrics.row_sizes, top_idx, bottom_idx)
    }

    pub fn apply_column_drag(
        &mut self,
        snapshot: TrackDragSnapshot,
        total_delta_px: f32,
        rem_size: Pixels,
    ) {
        Self::apply_pair_drag(
            &mut self.columns,
            &mut self.last_metrics.col_sizes,
            snapshot,
            total_delta_px,
            rem_size,
        );
    }

    pub fn apply_row_drag(
        &mut self,
        snapshot: TrackDragSnapshot,
        total_delta_px: f32,
        rem_size: Pixels,
    ) {
        Self::apply_pair_drag(
            &mut self.rows,
            &mut self.last_metrics.row_sizes,
            snapshot,
            total_delta_px,
            rem_size,
        );
    }

    fn snapshot_pair(
        tracks: &[TrackDef],
        measured: &[f32],
        a_idx: usize,
        b_idx: usize,
    ) -> Option<TrackDragSnapshot> {
        if a_idx >= tracks.len()
            || b_idx >= tracks.len()
            || a_idx >= measured.len()
            || b_idx >= measured.len()
        {
            return None;
        }
        Some(TrackDragSnapshot {
            a_idx,
            b_idx,
            a_start_px: measured[a_idx],
            b_start_px: measured[b_idx],
            a_start_size: tracks[a_idx].size,
            b_start_size: tracks[b_idx].size,
        })
    }

    fn compute_pair_resize(
        tracks: &mut [TrackDef],
        snap: TrackDragSnapshot,
        delta_px: f32,
        rem_size: Pixels,
    ) -> Option<(f32, f32)> {
        if snap.a_idx >= tracks.len() || snap.b_idx >= tracks.len() {
            return None;
        }
        let a_min = tracks[snap.a_idx].min_px(rem_size);
        let a_max = tracks[snap.a_idx].max_px(rem_size);
        let b_min = tracks[snap.b_idx].min_px(rem_size);
        let b_max = tracks[snap.b_idx].max_px(rem_size);

        let clamped_delta = delta_px
            .clamp(a_min - snap.a_start_px, a_max - snap.a_start_px)
            .clamp(snap.b_start_px - b_max, snap.b_start_px - b_min);

        let a_next = (snap.a_start_px + clamped_delta).max(0.0);
        let b_next = (snap.b_start_px - clamped_delta).max(0.0);

        match (snap.a_start_size, snap.b_start_size) {
            (GridLength::Star(wa), GridLength::Star(wb)) => {
                let total_w = (wa + wb).max(f32::EPSILON);
                let total_px = (a_next + b_next).max(1.0);
                tracks[snap.a_idx].size = GridLength::Star(total_w * (a_next / total_px));
                tracks[snap.b_idx].size = GridLength::Star(total_w * (b_next / total_px));
            }
            (GridLength::Star(_), _) => {
                tracks[snap.b_idx].size = GridLength::Fixed(px(b_next).into());
            }
            (_, GridLength::Star(_)) => {
                tracks[snap.a_idx].size = GridLength::Fixed(px(a_next).into());
            }
            _ => {
                tracks[snap.a_idx].size = GridLength::Fixed(px(a_next).into());
                tracks[snap.b_idx].size = GridLength::Fixed(px(b_next).into());
            }
        }

        Some((a_next, b_next))
    }

    fn apply_pair_drag(
        tracks: &mut [TrackDef],
        measured: &mut [f32],
        snap: TrackDragSnapshot,
        total_delta_px: f32,
        rem_size: Pixels,
    ) {
        if let Some((a_next, b_next)) =
            Self::compute_pair_resize(tracks, snap, total_delta_px, rem_size)
        {
            if snap.a_idx < measured.len() {
                measured[snap.a_idx] = a_next;
            }
            if snap.b_idx < measured.len() {
                measured[snap.b_idx] = b_next;
            }
        }
    }

    pub fn col_width(&self, index: usize) -> Pixels {
        self.last_metrics
            .col_sizes
            .get(index)
            .copied()
            .map(px)
            .unwrap_or(px(0.0))
    }

    pub fn row_height(&self, index: usize) -> Pixels {
        self.last_metrics
            .row_sizes
            .get(index)
            .copied()
            .map(px)
            .unwrap_or(px(0.0))
    }

    pub fn current_sizes(&self) -> GridSizes {
        GridSizes {
            columns: self.last_metrics.col_sizes.iter().copied().map(px).collect(),
            rows: self.last_metrics.row_sizes.iter().copied().map(px).collect(),
        }
    }

    fn set_track_size(
        state: &Entity<Self>,
        index: usize,
        size: GridLength,
        is_column: bool,
        cx: &mut App,
    ) {
        let owner = state.update(cx, |s, cx| {
            let tracks = if is_column {
                &mut s.columns
            } else {
                &mut s.rows
            };
            if let Some(track) = tracks.get_mut(index) {
                track.size = size;
                cx.notify();
            }
            s.owner_view
        });
        if let Some(view_id) = owner {
            cx.notify(view_id);
        }
    }

    pub fn set_column_size(
        state: &Entity<Self>,
        index: usize,
        size: impl Into<GridLength>,
        cx: &mut App,
    ) {
        Self::set_track_size(state, index, size.into(), true, cx);
    }

    pub fn set_row_size(
        state: &Entity<Self>,
        index: usize,
        size: impl Into<GridLength>,
        cx: &mut App,
    ) {
        Self::set_track_size(state, index, size.into(), false, cx);
    }

    fn resize_track_pair(
        tracks: &mut [TrackDef],
        measured: &[f32],
        a: usize,
        b: usize,
        delta_px: f32,
        rem_size: Pixels,
    ) {
        if let Some(snap) = Self::snapshot_pair(tracks, measured, a, b) {
            Self::compute_pair_resize(tracks, snap, delta_px, rem_size);
        }
    }
}

enum GridStateSource {
    None,
    Keyed(ElementId),
    External(Entity<GridState>),
}

type SplitterBuilder = Box<dyn FnOnce(ElementId, &Entity<GridState>) -> GridSplitter>;

struct PendingSplitter {
    is_col: bool,
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
    build: SplitterBuilder,
}

/// Child cell placement inside [`GridElement`] with row/column indices, spans, and alignment.
pub struct GridItem {
    element: AnyElement,
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
    h_align: GridAlign,
    v_align: GridAlign,
}

impl GridItem {
    pub fn new(element: impl IntoElement) -> Self {
        Self {
            element: element.into_any_element(),
            row: 0,
            col: 0,
            row_span: 1,
            col_span: 1,
            h_align: GridAlign::Stretch,
            v_align: GridAlign::Stretch,
        }
    }

    pub fn row(mut self, row: usize) -> Self {
        self.row = row;
        self
    }

    pub fn col(mut self, col: usize) -> Self {
        self.col = col;
        self
    }

    pub fn at(mut self, row: usize, col: usize) -> Self {
        self.row = row;
        self.col = col;
        self
    }

    pub fn row_span(mut self, span: usize) -> Self {
        self.row_span = span.max(1);
        self
    }

    pub fn col_span(mut self, span: usize) -> Self {
        self.col_span = span.max(1);
        self
    }

    pub fn h_align(mut self, align: GridAlign) -> Self {
        self.h_align = align;
        self
    }

    pub fn v_align(mut self, align: GridAlign) -> Self {
        self.v_align = align;
        self
    }

    pub fn align(mut self, h: GridAlign, v: GridAlign) -> Self {
        self.h_align = h;
        self.v_align = v;
        self
    }
}

/// Two-dimensional layout container supporting auto, fixed, and proportional star tracks.
pub struct GridElement {
    id: Option<ElementId>,
    state: Option<Entity<GridState>>,
    columns: Vec<TrackDef>,
    rows: Vec<TrackDef>,
    col_spacing: Option<DefiniteLength>,
    row_spacing: Option<DefiniteLength>,
    items: Vec<GridItem>,
    style: StyleRefinement,
}

impl Default for GridElement {
    fn default() -> Self {
        Self::new()
    }
}

impl GridElement {
    pub fn new() -> Self {
        Self {
            id: None,
            state: None,
            columns: Vec::new(),
            rows: Vec::new(),
            col_spacing: None,
            row_spacing: None,
            items: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn with_state(state: &Entity<GridState>) -> Self {
        Self {
            state: Some(state.clone()),
            ..Self::new()
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn columns(mut self, cols: impl IntoIterator<Item = impl Into<TrackDef>>) -> Self {
        self.columns = cols.into_iter().map(Into::into).collect();
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = impl Into<TrackDef>>) -> Self {
        self.rows = rows.into_iter().map(Into::into).collect();
        self
    }

    pub fn spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        let len = spacing.into();
        self.col_spacing = Some(len);
        self.row_spacing = Some(len);
        self
    }

    pub fn col_spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        self.col_spacing = Some(spacing.into());
        self
    }

    pub fn row_spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        self.row_spacing = Some(spacing.into());
        self
    }

    pub fn item(mut self, item: GridItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn cell(self, row: usize, col: usize, element: impl IntoElement) -> Self {
        self.item(GridItem::new(element).at(row, col))
    }

    pub fn child(self, element: impl IntoElement) -> Self {
        self.item(GridItem::new(element))
    }
}

impl_styled!(GridElement);

impl Element for GridElement {
    type RequestLayoutState = GridRequestLayoutState;
    type PrepaintState = GridPrepaintState;

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let (columns, rows) = if let Some(ref state) = self.state {
            let s = state.read(cx);
            (
                ensure_non_empty(&s.columns),
                ensure_non_empty(&s.rows),
            )
        } else {
            (
                ensure_non_empty(&self.columns),
                ensure_non_empty(&self.rows),
            )
        };

        let mut style = Style::default();
        style.refine(&self.style);

        let rem_size = window.rem_size();
        let mut pre_measured = vec![None; self.items.len()];

        let width_is_auto = matches!(style.size.width, Length::Auto) && style.flex_grow == 0.0;
        let height_is_auto = matches!(style.size.height, Length::Auto) && style.flex_grow == 0.0;
        let has_star_cols = columns.iter().any(|t| matches!(t.size, GridLength::Star(_)));
        let has_star_rows = rows.iter().any(|t| matches!(t.size, GridLength::Star(_)));

        let pad_h = definite_to_px(style.padding.left, 0.0, rem_size)
            + definite_to_px(style.padding.right, 0.0, rem_size)
            + f32::from(style.border_widths.left.to_pixels(rem_size))
            + f32::from(style.border_widths.right.to_pixels(rem_size));
        let pad_v = definite_to_px(style.padding.top, 0.0, rem_size)
            + definite_to_px(style.padding.bottom, 0.0, rem_size)
            + f32::from(style.border_widths.top.to_pixels(rem_size))
            + f32::from(style.border_widths.bottom.to_pixels(rem_size));

        let col_gap = self
            .col_spacing
            .map(|g| definite_to_px(g, 0.0, rem_size))
            .unwrap_or(0.0);
        let row_gap = self
            .row_spacing
            .map(|g| definite_to_px(g, 0.0, rem_size))
            .unwrap_or(0.0);

        if width_is_auto && !has_star_cols {
            let mut col_sizes = init_fixed_and_min(&columns, rem_size);
            for (idx, item) in self.items.iter_mut().enumerate() {
                let (c0, c1) = clamp_span(item.col, item.col_span, columns.len());
                if tracks_contain_auto(&columns[c0..c1]) {
                    let sz = item.element.layout_as_root(
                        Size {
                            width: AvailableSpace::MaxContent,
                            height: AvailableSpace::MaxContent,
                        },
                        window,
                        cx,
                    );
                    pre_measured[idx] = Some(sz);
                    grow_auto_tracks(&columns, &mut col_sizes, c0, c1, f32::from(sz.width), col_gap, rem_size);
                }
            }
            let total_w = total_span_size(&col_sizes, col_gap) + pad_h;
            style.size.width = Length::Definite(px(total_w).into());
        }

        if height_is_auto && !has_star_rows {
            let mut row_sizes = init_fixed_and_min(&rows, rem_size);
            for (idx, item) in self.items.iter_mut().enumerate() {
                let (r0, r1) = clamp_span(item.row, item.row_span, rows.len());
                if tracks_contain_auto(&rows[r0..r1]) {
                    let sz = match pre_measured[idx] {
                        Some(existing) => existing,
                        None => {
                            let measured = item.element.layout_as_root(
                                Size {
                                    width: AvailableSpace::MaxContent,
                                    height: AvailableSpace::MaxContent,
                                },
                                window,
                                cx,
                            );
                            pre_measured[idx] = Some(measured);
                            measured
                        }
                    };
                    grow_auto_tracks(&rows, &mut row_sizes, r0, r1, f32::from(sz.height), row_gap, rem_size);
                }
            }
            let total_h = total_span_size(&row_sizes, row_gap) + pad_v;
            style.size.height = Length::Definite(px(total_h).into());
        }

        let layout_id = window.request_layout(style.clone(), [], cx);
        (
            layout_id,
            GridRequestLayoutState {
                style,
                columns,
                rows,
                pre_measured,
            },
        )
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let rem_size = window.rem_size();
        let content = content_bounds(bounds, &state.style, rem_size);
        let content_origin = content.origin;
        let content_w = f32::from(content.size.width);
        let content_h = f32::from(content.size.height);

        let col_gap = self
            .col_spacing
            .map(|g| definite_to_px(g, content_w, rem_size))
            .unwrap_or(0.0);
        let row_gap = self
            .row_spacing
            .map(|g| definite_to_px(g, content_h, rem_size))
            .unwrap_or(0.0);

        let columns = &state.columns;
        let rows = &state.rows;

        let mut col_sizes = init_fixed_and_min(columns, rem_size);
        let mut row_sizes = init_fixed_and_min(rows, rem_size);
        let mut child_sizes: Vec<Option<Size<Pixels>>> = state.pre_measured.clone();

        for (idx, item) in self.items.iter_mut().enumerate() {
            let (c0, c1) = clamp_span(item.col, item.col_span, columns.len());
            if !tracks_contain_auto(&columns[c0..c1]) || tracks_contain_star(&columns[c0..c1]) {
                continue;
            }
            let (r0, r1) = clamp_span(item.row, item.row_span, rows.len());
            let avail_h = if tracks_all_fixed(&rows[r0..r1]) {
                AvailableSpace::Definite(px(span_size(&row_sizes, r0, r1, row_gap)))
            } else {
                AvailableSpace::MaxContent
            };

            let sz = match child_sizes[idx] {
                Some(s) => s,
                None => {
                    let s = item.element.layout_as_root(
                        Size {
                            width: AvailableSpace::MaxContent,
                            height: avail_h,
                        },
                        window,
                        cx,
                    );
                    child_sizes[idx] = Some(s);
                    s
                }
            };
            grow_auto_tracks(columns, &mut col_sizes, c0, c1, f32::from(sz.width), col_gap, rem_size);
            if tracks_contain_auto(&rows[r0..r1]) && !tracks_contain_star(&rows[r0..r1]) {
                grow_auto_tracks(rows, &mut row_sizes, r0, r1, f32::from(sz.height), row_gap, rem_size);
            }
        }

        resolve_star_tracks(columns, &mut col_sizes, content_w, col_gap, rem_size);

        for (idx, item) in self.items.iter_mut().enumerate() {
            let (r0, r1) = clamp_span(item.row, item.row_span, rows.len());
            if !tracks_contain_auto(&rows[r0..r1]) || tracks_contain_star(&rows[r0..r1]) {
                continue;
            }
            let (c0, c1) = clamp_span(item.col, item.col_span, columns.len());
            let cell_w = span_size(&col_sizes, c0, c1, col_gap);

            let sz = match child_sizes[idx] {
                Some(s) => s,
                None => {
                    let s = item.element.layout_as_root(
                        Size {
                            width: AvailableSpace::Definite(px(cell_w)),
                            height: AvailableSpace::MaxContent,
                        },
                        window,
                        cx,
                    );
                    child_sizes[idx] = Some(s);
                    s
                }
            };
            grow_auto_tracks(rows, &mut row_sizes, r0, r1, f32::from(sz.height), row_gap, rem_size);
        }

        resolve_star_tracks(rows, &mut row_sizes, content_h, row_gap, rem_size);

        let col_offsets = compute_offsets(&col_sizes, col_gap);
        let row_offsets = compute_offsets(&row_sizes, row_gap);

        if let Some(ref grid_state) = self.state {
            let metrics = GridLayoutMetrics {
                content_bounds: Bounds {
                    origin: content_origin,
                    size: size(px(content_w), px(content_h)),
                },
                col_offsets: col_offsets.clone(),
                col_sizes: col_sizes.clone(),
                row_offsets: row_offsets.clone(),
                row_sizes: row_sizes.clone(),
            };
            grid_state.update(cx, |s, _| {
                s.last_metrics = metrics;
            });
        }

        for (idx, item) in self.items.iter_mut().enumerate() {
            let (c0, c1) = clamp_span(item.col, item.col_span, columns.len());
            let (r0, r1) = clamp_span(item.row, item.row_span, rows.len());

            let cell_x = col_offsets[c0];
            let cell_y = row_offsets[r0];
            let cell_w = span_size(&col_sizes, c0, c1, col_gap);
            let cell_h = span_size(&row_sizes, r0, r1, row_gap);

            let child_size = if item.h_align == GridAlign::Stretch
                || item.v_align == GridAlign::Stretch
                || child_sizes[idx].is_none()
            {
                item.element.layout_as_root(
                    Size {
                        width: AvailableSpace::Definite(px(cell_w)),
                        height: AvailableSpace::Definite(px(cell_h)),
                    },
                    window,
                    cx,
                )
            } else {
                child_sizes[idx].expect("checked is_none above")
            };

            let dx = align_offset(item.h_align, cell_w, f32::from(child_size.width));
            let dy = align_offset(item.v_align, cell_h, f32::from(child_size.height));

            let origin = point(
                px(f32::from(content_origin.x) + cell_x + dx),
                px(f32::from(content_origin.y) + cell_y + dy),
            );
            item.element.prepaint_at(origin, window, cx);
        }

        GridPrepaintState
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        state.style.paint(bounds, window, cx, |window, cx| {
            for item in &mut self.items {
                item.element.paint(window, cx);
            }
        });
    }
}

#[derive(IntoElement)]
pub struct Grid {
    id: Option<ElementId>,
    state_source: GridStateSource,
    columns: Vec<TrackDef>,
    rows: Vec<TrackDef>,
    col_spacing: Option<DefiniteLength>,
    row_spacing: Option<DefiniteLength>,
    items: Vec<GridItem>,
    splitters: Vec<PendingSplitter>,
    on_resize: Option<GridResizeCallback>,
    on_resize_end: Option<GridResizeCallback>,
    style: StyleRefinement,
}

impl Default for Grid {
    fn default() -> Self {
        Self::new()
    }
}

impl Grid {
    pub fn new() -> Self {
        Self {
            id: None,
            state_source: GridStateSource::None,
            columns: Vec::new(),
            rows: Vec::new(),
            col_spacing: None,
            row_spacing: None,
            items: Vec::new(),
            splitters: Vec::new(),
            on_resize: None,
            on_resize_end: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn stateful(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            id: Some(id.clone()),
            state_source: GridStateSource::Keyed(id),
            ..Self::new()
        }
    }

    pub fn with_state(state: &Entity<GridState>) -> Self {
        Self {
            state_source: GridStateSource::External(state.clone()),
            ..Self::new()
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn columns(mut self, cols: impl IntoIterator<Item = impl Into<TrackDef>>) -> Self {
        self.columns = cols.into_iter().map(Into::into).collect();
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = impl Into<TrackDef>>) -> Self {
        self.rows = rows.into_iter().map(Into::into).collect();
        self
    }

    pub fn spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        let len = spacing.into();
        self.col_spacing = Some(len);
        self.row_spacing = Some(len);
        self
    }

    pub fn col_spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        self.col_spacing = Some(spacing.into());
        self
    }

    pub fn row_spacing(mut self, spacing: impl Into<DefiniteLength>) -> Self {
        self.row_spacing = Some(spacing.into());
        self
    }

    pub fn item(mut self, item: GridItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn cell(self, row: usize, col: usize, element: impl IntoElement) -> Self {
        self.item(GridItem::new(element).at(row, col))
    }

    pub fn child(self, element: impl IntoElement) -> Self {
        self.item(GridItem::new(element))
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

    pub fn column_splitter(
        self,
        row: usize,
        splitter_col: usize,
        configure: impl FnOnce(GridSplitter) -> GridSplitter + 'static,
    ) -> Self {
        self.column_splitter_spanned(row, splitter_col, 1, configure)
    }

    pub fn column_splitter_spanned(
        mut self,
        row: usize,
        splitter_col: usize,
        row_span: usize,
        configure: impl FnOnce(GridSplitter) -> GridSplitter + 'static,
    ) -> Self {
        self.splitters.push(PendingSplitter {
            is_col: true,
            row,
            col: splitter_col,
            row_span: row_span.max(1),
            col_span: 1,
            build: Box::new(move |id, state| {
                configure(GridSplitter::between_columns(id, state, splitter_col))
            }),
        });
        self
    }

    pub fn row_splitter(
        mut self,
        splitter_row: usize,
        col: usize,
        configure: impl FnOnce(GridSplitter) -> GridSplitter + 'static,
    ) -> Self {
        self.splitters.push(PendingSplitter {
            is_col: false,
            row: splitter_row,
            col,
            row_span: 1,
            col_span: 1,
            build: Box::new(move |id, state| {
                configure(GridSplitter::between_rows(id, state, splitter_row))
            }),
        });
        self
    }
}

impl_styled!(Grid);

pub struct GridRequestLayoutState {
    style: Style,
    columns: Vec<TrackDef>,
    rows: Vec<TrackDef>,
    pre_measured: Vec<Option<Size<Pixels>>>,
}

pub struct GridPrepaintState;

impl RenderOnce for Grid {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = match self.state_source {
            GridStateSource::None => None,
            GridStateSource::External(s) => Some(s),
            GridStateSource::Keyed(key) => {
                let init_cols = self.columns.clone();
                let init_rows = self.rows.clone();
                let s = window.use_keyed_state((key, "grid-state"), cx, |_, _| {
                    GridState::new(init_cols, init_rows)
                });
                Some(s)
            }
        };

        if let Some(ref grid_state) = state {
            let view_id = window.current_view();
            if grid_state.read(cx).owner_view != Some(view_id) {
                grid_state.update(cx, |s, _| s.owner_view = Some(view_id));
            }
            let scope_id = self
                .id
                .clone()
                .unwrap_or_else(|| ElementId::from(grid_state.entity_id().as_u64() as usize));
            for (split_idx, pending) in self.splitters.drain(..).enumerate() {
                let kind_tag = if pending.is_col { "col-split" } else { "row-split" };
                let splitter_id = scope_id.with_suffix(kind_tag).with_index(split_idx);
                let mut splitter = (pending.build)(splitter_id, grid_state);
                if let Some(ref cb) = self.on_resize {
                    splitter = splitter.with_on_resize_rc(cb.clone());
                }
                if let Some(ref cb) = self.on_resize_end {
                    splitter = splitter.with_on_resize_end_rc(cb.clone());
                }
                self.items.push(
                    GridItem::new(splitter)
                        .at(pending.row, pending.col)
                        .row_span(pending.row_span)
                        .col_span(pending.col_span),
                );
            }
        }

        GridElement {
            id: self.id,
            state,
            columns: self.columns,
            rows: self.rows,
            col_spacing: self.col_spacing,
            row_spacing: self.row_spacing,
            items: self.items,
            style: self.style,
        }
    }
}

fn ensure_non_empty(tracks: &[TrackDef]) -> Vec<TrackDef> {
    if tracks.is_empty() {
        vec![TrackDef::star(1.0)]
    } else {
        tracks.to_vec()
    }
}

fn definite_to_px(len: DefiniteLength, base: f32, rem_size: Pixels) -> f32 {
    f32::from(len.to_pixels(AbsoluteLength::Pixels(px(base)), rem_size)).max(0.0)
}

fn clamp_span(start: usize, span: usize, count: usize) -> (usize, usize) {
    let s = start.min(count.saturating_sub(1));
    let e = (s + span.max(1)).min(count);
    (s, e)
}

fn tracks_contain_auto(slice: &[TrackDef]) -> bool {
    slice.iter().any(|t| matches!(t.size, GridLength::Auto))
}

fn tracks_contain_star(slice: &[TrackDef]) -> bool {
    slice.iter().any(|t| matches!(t.size, GridLength::Star(_)))
}

fn tracks_all_fixed(slice: &[TrackDef]) -> bool {
    slice.iter().all(|t| matches!(t.size, GridLength::Fixed(_)))
}

fn init_fixed_and_min(tracks: &[TrackDef], rem_size: Pixels) -> Vec<f32> {
    tracks
        .iter()
        .map(|t| match t.size {
            GridLength::Fixed(len) => {
                f32::from(len.to_pixels(rem_size)).clamp(t.min_px(rem_size), t.max_px(rem_size))
            }
            GridLength::Auto | GridLength::Star(_) => t.min_px(rem_size),
        })
        .collect()
}

fn span_size(sizes: &[f32], start: usize, end: usize, gap: f32) -> f32 {
    let sum: f32 = sizes[start..end].iter().sum();
    let gaps = end.saturating_sub(start).saturating_sub(1) as f32 * gap;
    sum + gaps
}

fn total_span_size(sizes: &[f32], gap: f32) -> f32 {
    span_size(sizes, 0, sizes.len(), gap)
}

fn grow_auto_tracks(
    tracks: &[TrackDef],
    sizes: &mut [f32],
    start: usize,
    end: usize,
    needed: f32,
    gap: f32,
    rem_size: Pixels,
) {
    let current = span_size(sizes, start, end, gap);
    let mut deficit = needed - current;
    if deficit <= 0.0 {
        return;
    }

    let auto_indices: Vec<usize> = (start..end)
        .filter(|&i| matches!(tracks[i].size, GridLength::Auto))
        .collect();
    if auto_indices.is_empty() {
        return;
    }

    let share = deficit / auto_indices.len() as f32;
    for idx in auto_indices {
        let max_px = tracks[idx].max_px(rem_size);
        let next = (sizes[idx] + share).min(max_px);
        deficit -= next - sizes[idx];
        sizes[idx] = next;
        if deficit <= 0.0 {
            break;
        }
    }
}

fn resolve_star_tracks(
    tracks: &[TrackDef],
    sizes: &mut [f32],
    available: f32,
    gap: f32,
    rem_size: Pixels,
) {
    let total_gaps = tracks.len().saturating_sub(1) as f32 * gap;
    let mut locked: Vec<bool> = tracks
        .iter()
        .map(|t| !matches!(t.size, GridLength::Star(_)))
        .collect();

    loop {
        let used: f32 = sizes
            .iter()
            .enumerate()
            .filter(|&(i, _)| locked[i])
            .map(|(_, &s)| s)
            .sum();
        let remaining = (available - used - total_gaps).max(0.0);

        let total_weight: f32 = tracks
            .iter()
            .enumerate()
            .filter(|&(i, _)| !locked[i])
            .filter_map(|(_, t)| match t.size {
                GridLength::Star(w) => Some(w),
                _ => None,
            })
            .sum();

        if total_weight <= f32::EPSILON {
            break;
        }

        let mut any_clamped = false;
        for (i, t) in tracks.iter().enumerate() {
            if locked[i] {
                continue;
            }
            if let GridLength::Star(w) = t.size {
                let share = remaining * (w / total_weight);
                let min_px = t.min_px(rem_size);
                let max_px = t.max_px(rem_size);
                if share < min_px {
                    sizes[i] = min_px;
                    locked[i] = true;
                    any_clamped = true;
                } else if share > max_px {
                    sizes[i] = max_px;
                    locked[i] = true;
                    any_clamped = true;
                }
            }
        }

        if !any_clamped {
            for (i, t) in tracks.iter().enumerate() {
                if !locked[i]
                    && let GridLength::Star(w) = t.size
                {
                    sizes[i] = remaining * (w / total_weight);
                }
            }
            break;
        }
    }
}

fn compute_offsets(sizes: &[f32], gap: f32) -> Vec<f32> {
    let mut offsets = Vec::with_capacity(sizes.len());
    let mut cursor = 0.0;
    for &s in sizes {
        offsets.push(cursor);
        cursor += s + gap;
    }
    offsets
}

fn align_offset(align: GridAlign, cell: f32, child: f32) -> f32 {
    match align {
        GridAlign::Stretch | GridAlign::Start => 0.0,
        GridAlign::Center => ((cell - child) * 0.5).max(0.0),
        GridAlign::End => (cell - child).max(0.0),
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;
    use super::{GridLength, GridState, TrackDef};

    #[test]
    fn grid_state_resizes_and_clamps_column_pairs() {
        let mut state = GridState::new(
            [
                TrackDef::star(1.0).min_size(px(40.0)),
                TrackDef::fixed(px(120.0)).max_size(px(160.0)),
            ],
            [TrackDef::star(1.0)],
        );
        state.last_metrics.col_sizes = vec![100.0, 120.0];

        let snap = state.snapshot_columns(0, 1).expect("snapshot exists");
        state.apply_column_drag(snap, 20.0, px(16.0));
        assert_eq!(state.col_width(0), px(120.0));
        assert_eq!(state.col_width(1), px(100.0));

        // Clamped by track 0 min_size (40px) and track 1 max_size (160px).
        state.apply_column_drag(snap, -200.0, px(16.0));
        assert_eq!(state.col_width(0), px(60.0));
        assert_eq!(state.col_width(1), px(160.0));

        // Star+star proportional weight resize.
        let mut star_state = GridState::new([TrackDef::star(1.0), TrackDef::star(1.0)], [TrackDef::auto()]);
        star_state.last_metrics.col_sizes = vec![100.0, 100.0];
        star_state.resize_columns(0, 1, 50.0, px(16.0));
        assert!(matches!(star_state.columns[0].size, GridLength::Star(w) if (w - 1.5).abs() < 1e-4));
        assert!(matches!(star_state.columns[1].size, GridLength::Star(w) if (w - 0.5).abs() < 1e-4));
    }
}