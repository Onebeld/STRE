use gpui::*;

pub const BASE_REM_SIZE: f32 = 16.0;

#[inline]
pub const fn spx(value: f32) -> Rems {
    Rems(value / BASE_REM_SIZE)
}

#[inline]
pub fn px_to_spx(value: Pixels) -> Rems {
    spx(f32::from(value))
}

#[inline]
pub fn window_rem_scale(window: &Window) -> f32 {
    (f32::from(window.rem_size()) / BASE_REM_SIZE).max(0.01)
}

pub struct RemScale {
    scale: f32,
    child: AnyElement,
}

impl RemScale {
    pub fn new(scale: f32, child: impl IntoElement) -> Self {
        Self {
            scale: (scale * 100.0).round() / 100.0,
            child: child.into_any_element(),
        }
    }

    #[inline]
    fn with_scaled_rem<R>(
        scale: f32,
        window: &mut Window,
        f: impl FnOnce(&mut Window) -> R,
    ) -> R {
        if (scale - 1.0).abs() <= 0.001 {
            f(window)
        } else {
            let scaled = window.rem_size() * scale;
            window.with_rem_size(Some(scaled), f)
        }
    }
}

impl Element for RemScale {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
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
        let layout_id = Self::with_scaled_rem(self.scale, window, |window| {
            self.child.request_layout(window, cx)
        });
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        Self::with_scaled_rem(self.scale, window, |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        Self::with_scaled_rem(self.scale, window, |window| {
            self.child.paint(window, cx);
        });
    }
}

pub trait RemScaleExt: IntoElement + Sized {
    fn rem_scale(self, scale: f32) -> RemScale {
        RemScale::new(scale, self)
    }
}

impl<E: IntoElement> RemScaleExt for E {}