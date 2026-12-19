//! Shared callback type aliases used across PleasantUI controls.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::utils::callbacks::ToggleHandler;
//!
//! let cb: ToggleHandler = Box::new(|checked, _window, _cx| {
//!     let _ = checked;
//! });
//! # let _ = cb;
//! ```

use std::rc::Rc;
use gpui::{AnyElement, App, ClickEvent, Window};

/// Reference-counted element factory closure.
pub type ElementRenderer = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
/// Boxed click event callback.
pub type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
/// Boxed fire-and-forget UI action callback.
pub type ActionHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;
/// Boxed value-change callback for typed values `T`.
pub type ValueHandler<T> = Box<dyn Fn(T, &mut Window, &mut App) + 'static>;
/// Boxed boolean toggle callback.
pub type ToggleHandler = Box<dyn Fn(bool, &mut Window, &mut App) + 'static>;
/// Boxed selection notification callback.
pub type SelectHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// Reference-counted UI action callback shareable across child closures.
pub type SharedActionHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
/// Reference-counted click callback shareable across child closures.
pub type SharedClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
/// Reference-counted value-change callback shareable across child closures.
pub type SharedValueHandler<T> = Rc<dyn Fn(T, &mut Window, &mut App) + 'static>;