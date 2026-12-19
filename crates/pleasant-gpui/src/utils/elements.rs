//! Child [`ElementId`] derivation helpers for composite controls.
//!
//! # Example
//!
//! ```rust
//! use gpui::ElementId;
//! use pleasant_gpui::utils::elements::ElementIdExt;
//!
//! let root = ElementId::from("toolbar");
//! let _btn_id = root.with_suffix("save");
//! let _row_id = root.with_index(0);
//! ```

use std::sync::Arc;
use gpui::{ElementId, SharedString};

/// Derives scoped child [`ElementId`] values without allocating flat string keys unnecessarily.
pub trait ElementIdExt {
    /// Returns a child ID named `suffix` under `self`.
    fn with_suffix(&self, suffix: impl Into<SharedString>) -> ElementId;
    /// Returns an indexed child ID under `self`.
    fn with_index(&self, index: usize) -> ElementId;
}

impl ElementIdExt for ElementId {
    fn with_suffix(&self, suffix: impl Into<SharedString>) -> ElementId {
        ElementId::NamedChild(Arc::new(self.clone()), suffix.into())
    }

    fn with_index(&self, index: usize) -> ElementId {
        match self {
            ElementId::Name(name) => ElementId::NamedInteger(name.clone(), index as u64),
            _ => ElementId::NamedChild(Arc::new(self.clone()), index.to_string().into()),
        }
    }
}