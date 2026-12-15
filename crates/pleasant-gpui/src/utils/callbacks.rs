use std::rc::Rc;
use gpui::{AnyElement, App, ClickEvent, Window};

pub type ElementRenderer = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
pub type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
pub type ActionHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;
pub type ValueHandler<T> = Box<dyn Fn(T, &mut Window, &mut App) + 'static>;
pub type ToggleHandler = Box<dyn Fn(bool, &mut Window, &mut App) + 'static>;
pub type SelectHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;

pub type SharedClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
pub type SharedValueHandler<T> = Rc<dyn Fn(T, &mut Window, &mut App) + 'static>;