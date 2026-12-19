//! Layout container panels inspired by XAML (`DockPanel`, `GridElement`) and resize splitters.

/// Edge-docking panel ([`dock_panel::DockPanel`], [`dock_panel::Dock`]).
pub mod dock_panel;
/// Two-dimensional track-based layout grid ([`grid::GridElement`], [`grid::GridState`]).
pub mod grid;
/// Shared panel helpers including [`common::grid_splitter::GridSplitter`].
pub mod common;