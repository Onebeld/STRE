//! Window-scoped overlay host ([`PleasantOverlayHost`]) for modal dialogs, message boxes, and snackbars.

/// Modal content dialog builder ([`content_dialog::ContentDialog`]).
pub mod content_dialog;
/// Standard confirmation and prompt dialogs ([`message_box::MessageBox`]).
pub mod message_box;
/// Floating toast notifications ([`snackbar::PleasantSnackbar`]).
pub mod snackbar;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::*;
use crate::utils::layout::overlay_fill;

static NEXT_OVERLAY_ID: AtomicU64 = AtomicU64::new(1);

/// Unique identifier assigned to a modal or floating overlay entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OverlayId(u64);

impl OverlayId {
    /// Allocates a monotonically increasing unique [`OverlayId`].
    pub fn next() -> Self {
        Self(NEXT_OVERLAY_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// Alignment anchor for non-modal floating overlays such as [`snackbar::PleasantSnackbar`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OverlayAlignment {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    #[default]
    BottomCenter,
    BottomRight,
    Fill,
}

struct ModalSlot {
    id: OverlayId,
    view: AnyView,
}

struct FloatingSlot {
    id: OverlayId,
    alignment: OverlayAlignment,
    view: AnyView,
}

#[derive(Default)]
struct OverlayRegistry {
    hosts: HashMap<WindowId, WeakEntity<PleasantOverlayHost>>,
}

impl Global for OverlayRegistry {}

/// Per-window overlay container hosting modal backdrops and floating notifications.
pub struct PleasantOverlayHost {
    window_id: WindowId,
    modals: Vec<ModalSlot>,
    floating: Vec<FloatingSlot>,
}

impl PleasantOverlayHost {
    pub fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        let window_id = window.window_handle().window_id();
        let weak = cx.entity().downgrade();

        if !cx.has_global::<OverlayRegistry>() {
            cx.set_global(OverlayRegistry::default());
        }
        cx.update_global::<OverlayRegistry, _>(|reg, _| {
            reg.hosts.insert(window_id, weak);
        });

        let entity_id = cx.entity_id();
        cx.on_release(move |_, cx| {
            if cx.has_global::<OverlayRegistry>() {
                cx.update_global::<OverlayRegistry, _>(|reg, _| {
                    if reg.hosts.get(&window_id).is_some_and(|w| w.entity_id() == entity_id) {
                        reg.hosts.remove(&window_id);
                    }
                });
            }
            snackbar::SnackbarQueueRegistry::clear_window(window_id, cx);
        })
            .detach();

        Self {
            window_id,
            modals: Vec::new(),
            floating: Vec::new(),
        }
    }

    pub fn for_window(window: &Window, cx: &App) -> Option<Entity<Self>> {
        let window_id = window.window_handle().window_id();
        cx.try_global::<OverlayRegistry>()
            .and_then(|reg| reg.hosts.get(&window_id))
            .and_then(WeakEntity::upgrade)
    }

    pub fn window_id(&self) -> WindowId {
        self.window_id
    }

    pub fn has_modals(&self) -> bool {
        !self.modals.is_empty()
    }

    pub fn is_top_modal(&self, id: OverlayId) -> bool {
        self.modals.last().is_some_and(|slot| slot.id == id)
    }

    pub fn push_modal(&mut self, id: OverlayId, view: AnyView, cx: &mut Context<Self>) {
        self.modals.push(ModalSlot { id, view });
        cx.notify();
    }

    pub fn remove_modal(&mut self, id: OverlayId, cx: &mut Context<Self>) {
        let before = self.modals.len();
        self.modals.retain(|slot| slot.id != id);
        if self.modals.len() != before {
            cx.notify();
        }
    }

    pub fn push_floating(
        &mut self,
        alignment: OverlayAlignment,
        view: AnyView,
        cx: &mut Context<Self>,
    ) -> OverlayId {
        let id = OverlayId::next();
        self.floating.push(FloatingSlot {
            id,
            alignment,
            view,
        });
        cx.notify();
        id
    }

    pub fn remove_floating(&mut self, id: OverlayId, cx: &mut Context<Self>) {
        let before = self.floating.len();
        self.floating.retain(|slot| slot.id != id);
        if self.floating.len() != before {
            cx.notify();
        }
    }

    pub fn push_floating_in(
        window: &Window,
        alignment: OverlayAlignment,
        view: AnyView,
        cx: &mut App,
    ) -> Option<OverlayId> {
        let host = Self::for_window(window, cx)?;
        Some(host.update(cx, |h, cx| h.push_floating(alignment, view, cx)))
    }

    pub fn remove_floating_in(window: &Window, id: OverlayId, cx: &mut App) {
        if let Some(host) = Self::for_window(window, cx) {
            host.update(cx, |h, cx| h.remove_floating(id, cx));
        }
    }

    fn render_floating_slot(slot: &FloatingSlot) -> Div {
        let container = overlay_fill().flex();
        match slot.alignment {
            OverlayAlignment::TopLeft => container.items_start().justify_start(),
            OverlayAlignment::TopCenter => container.items_start().justify_center(),
            OverlayAlignment::TopRight => container.items_start().justify_end(),
            OverlayAlignment::BottomLeft => container.items_end().justify_start(),
            OverlayAlignment::BottomCenter => container.items_end().justify_center(),
            OverlayAlignment::BottomRight => container.items_end().justify_end(),
            OverlayAlignment::Fill => container,
        }
            .child(slot.view.clone())
    }
}

impl Render for PleasantOverlayHost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if self.modals.is_empty() && self.floating.is_empty() {
            return Empty.into_any_element();
        }

        overlay_fill()
            .id("pleasant-overlay-host")
            .children(self.modals.iter().map(|slot| slot.view.clone()))
            .children(self.floating.iter().map(Self::render_floating_slot))
            .into_any_element()
    }
}

pub struct PleasantOverlayRoot {
    content: AnyView,
    overlay_host: Entity<PleasantOverlayHost>,
}

impl PleasantOverlayRoot {
    pub fn new<V: Render + 'static>(
        content: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let overlay_host = cx.new(|cx| PleasantOverlayHost::new(window, cx));
        Self {
            content: content.into(),
            overlay_host,
        }
    }

    pub fn overlay_host(&self) -> &Entity<PleasantOverlayHost> {
        &self.overlay_host
    }
}

impl Render for PleasantOverlayRoot {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .child(div().size_full().child(self.content.clone()))
            .child(self.overlay_host.clone())
    }
}