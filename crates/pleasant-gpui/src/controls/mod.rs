//! Fluent-inspired GPUI UI controls, overlays, chrome, navigation, and layout panels.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::button::PleasantButton;
//! use pleasant_gpui::controls::check_box::PleasantCheckBox;
//! use pleasant_gpui::controls::slider::PleasantSlider;
//!
//! let panel = div()
//!     .flex()
//!     .flex_col()
//!     .gap_2()
//!     .child(PleasantButton::new("save-btn").accent().label("Save"))
//!     .child(PleasantCheckBox::new("agree").checked(true).label("Remember choice"))
//!     .child(PleasantSlider::new("volume").minimum(0.0).maximum(100.0).default_value(50.0));
//! # let _ = panel;
//! ```

/// Standard push button ([`button::PleasantButton`]), sizes, and visual kinds.
pub mod button;
/// Settings/options row container ([`options_display_item::OptionsDisplayItem`]).
pub mod options_display_item;
/// Drop-down selection control ([`combo_box::PleasantComboBox`]).
pub mod combo_box;
/// Positioned overlay popup primitive ([`popup::PleasantPopup`]).
pub mod popup;
/// Selectable list/navigation item ([`list_item::PleasantListItem`]).
pub mod list_item;
/// Virtualized and styled scroll bars ([`scroll_bar::PleasantScrollBar`]).
pub mod scroll_bar;
/// Scrollable viewport container ([`scroll_viewer::PleasantScrollViewer`]).
pub mod scroll_viewer;
/// Virtualized selectable list ([`list_box::PleasantListBox`]).
pub mod list_box;
/// Two-state and tri-state checkbox ([`check_box::PleasantCheckBox`]).
pub mod check_box;
/// Hover tooltip configuration and host extension ([`tool_tip::PleasantToolTip`], [`tool_tip::TooltipExt`]).
pub mod tool_tip;
/// Single-line and multi-line text input controls ([`text_box::PleasantTextBox`], [`text_box::PleasantTextBox::multiline`]).
pub mod text_box;
/// Animated pill toggle switch ([`toggle_switch::PleasantToggleSwitch`]).
pub mod toggle_switch;
/// Navigation routing views and page transitions ([`navigation::router::PleasantRouter`]).
pub mod navigation;
/// Custom window title bar and caption buttons.
pub mod chrome;
/// Modal dialogs, message boxes, and snackbar hosts.
pub mod overlay;
/// Determinate and indeterminate progress bar ([`progress_bar::PleasantProgressBar`]).
pub mod progress_bar;
/// Circular progress indicator ([`progress_ring::PleasantProgressRing`]).
pub mod progress_ring;
/// Dock and grid layout panels.
pub mod panels;
/// Selectable read-only rich text block ([`selectable_text::PleasantSelectableText`]).
pub mod selectable_text;
/// Horizontal/vertical range slider ([`slider::PleasantSlider`]).
pub mod slider;
/// Press-and-hold repeating button ([`repeat_button::PleasantRepeatButton`]).
pub mod repeat_button;
/// Latching toggle button ([`toggle_button::PleasantToggleButton`]).
pub mod toggle_button;
/// Radio button and exclusive radio group ([`radio_button::PleasantRadioButton`], [`radio_button::PleasantRadioGroup`]).
pub mod radio_button;
/// Drop-down flyout/menu button ([`drop_down_button::PleasantDropDownButton`]).
pub mod drop_down_button;
/// Content host with up/down repeat spinner buttons ([`button_spinner::PleasantButtonSpinner`]).
pub mod button_spinner;
/// Clamped decimal numeric editor ([`numeric_up_down::PleasantNumericUpDown`]).
pub mod numeric_up_down;
/// Autocomplete text input with filtered suggestion popup ([`auto_complete_box::PleasantAutoCompleteBox`]).
pub mod auto_complete_box;
/// Collapsible header-and-content container ([`expander::PleasantExpander`]).
pub mod expander;
/// Tab strip and tabbed content switcher ([`tab::PleasantTabControl`], [`tab::PleasantTabStrip`]).
pub mod tab;
/// Horizontal menu bar and cascading submenus ([`menu::PleasantMenu`], [`menu::PleasantMenuItem`]).
pub mod menu;
/// Cursor-positioned context menu and right-click host ([`context_menu::PleasantContextMenu`], [`context_menu::ContextMenuExt`]).
pub mod context_menu;
/// Interactive month/year/decade calendar ([`calendar::PleasantCalendar`]).
pub mod calendar;
pub(crate) mod picker_shared;
/// Looping wheel date picker ([`date_picker::PleasantDatePicker`]).
pub mod date_picker;
/// Looping wheel 12h/24h time picker ([`time_picker::PleasantTimePicker`]).
pub mod time_picker;