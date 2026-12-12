use std::sync::Arc;
use gpui_kit::{ElementId, SharedString};

pub trait ElementIdExt {
    fn with_suffix(&self, suffix: impl Into<SharedString>) -> ElementId;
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