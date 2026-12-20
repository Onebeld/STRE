//! Declarative trait-forwarding macros (`impl_styled!`, `impl_disableable!`, `impl_corner_radius!`, etc.).

/// Implements `gpui::Styled` by forwarding `.style()` to `self.style`.
#[macro_export]
macro_rules! impl_styled {
    ($ty:ident < $gen:ident : 'static >) => {
        impl<$gen: 'static> gpui::Styled for $ty<$gen> {
            fn style(&mut self) -> &mut gpui::StyleRefinement {
                &mut self.style
            }
        }
    };
    ($ty:ident < $($gen:ident $(: $bound:path)?),+ >) => {
        impl<$($gen $(: $bound)?),+> gpui::Styled for $ty<$($gen),+> {
            fn style(&mut self) -> &mut gpui::StyleRefinement {
                &mut self.style
            }
        }
    };
    ($ty:ty) => {
        impl gpui::Styled for $ty {
            fn style(&mut self) -> &mut gpui::StyleRefinement {
                &mut self.style
            }
        }
    };
}

/// Implements `gpui_base::Disableable` by assigning `self.disabled`.
#[macro_export]
macro_rules! impl_disableable {
    ($ty:ident < $($gen:ident $(: $bound:path)?),+ >) => {
        impl<$($gen $(: $bound)?),+> gpui_base::Disableable for $ty<$($gen),+> {
            fn disabled(mut self, disabled: bool) -> Self {
                self.disabled = disabled;
                self
            }
        }
    };
    ($ty:ty) => {
        impl gpui_base::Disableable for $ty {
            fn disabled(mut self, disabled: bool) -> Self {
                self.disabled = disabled;
                self
            }
        }
    };
}

/// Implements a `.on_click(...)` builder storing a boxed `ClickHandler` in `self.on_click`.
#[macro_export]
macro_rules! impl_on_click {
    ($ty:ty) => {
        impl $ty {
            pub fn on_click(
                mut self,
                handler: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App)
                    + 'static,
            ) -> Self {
                self.on_click = Some(Box::new(handler));
                self
            }
        }
    };
}

/// Implements a `.corner_radius(impl Into<AbsoluteLength>)` builder mutating `self.corner_radius`.
#[macro_export]
macro_rules! impl_corner_radius {
    ($ty:ident < $gen:ident : 'static >) => {
        impl<$gen: 'static> $ty<$gen> {
            pub fn corner_radius(mut self, radius: impl Into<gpui::AbsoluteLength>) -> Self {
                self.corner_radius = radius.into();
                self
            }
        }
    };
    ($ty:ty) => {
        impl $ty {
            pub fn corner_radius(mut self, radius: impl Into<gpui::AbsoluteLength>) -> Self {
                self.corner_radius = radius.into();
                self
            }
        }
    };
}

/// Implements `gpui::ParentElement` by extending `self.children`.
#[macro_export]
macro_rules! impl_parent_element {
    ($ty:ty) => {
        impl gpui::ParentElement for $ty {
            fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
                self.children.extend(elements);
            }
        }
    };
}