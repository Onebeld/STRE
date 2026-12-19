//! Visual interaction and motion effects (ripple ink, shadows, smooth collapse, and scroll physics).

/// Radial ink ripple effect on pointer press ([`ripple::RippleExt`], [`ripple::RippleConfig`]).
pub mod ripple;
/// Layered drop-shadow presets ([`shadow::ShadowPreset`]).
pub mod shadow;
/// Animated height/opacity reveal container ([`smooth::SmoothCollapse`]).
pub mod smooth;
/// Smooth wheel scrolling and drag-inertia state machine ([`scroll_physics::PleasantScrollPhysics`]).
pub mod scroll_physics;