//! Clamped numeric input box with spinner buttons, decimal precision, and key/wheel stepping.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::numeric_up_down::PleasantNumericUpDown;
//!
//! let nud = PleasantNumericUpDown::new("font-size")
//!     .minimum(8.0)
//!     .maximum(72.0)
//!     .increment(1.0)
//!     .decimals(Some(0))
//!     .default_value(Some(14.0))
//!     .on_change(|val, _window, _cx| {
//!         let _ = val;
//!     });
//! # let _ = nud;
//! ```

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::input::{Input, InputAccessibility, InputEditorStyle, InputState};
use gpui_base::Disableable;
use crate::constants::ROUNDED_CONTROL_CORNER_RADIUS;
use crate::controls::button::sized_button_icon;
use crate::controls::button_spinner::{ButtonSpinnerLocation, PleasantButtonSpinner, SpinDirection};
use crate::controls::tool_tip::TooltipExt;
use crate::icons::{PleasantIcon, PleasantIconView};
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::elements::ElementIdExt;
use crate::utils::layout::center;
use crate::utils::rem_scale::spx;

type NumericChangeHandler = Rc<dyn Fn(Option<f64>, &mut Window, &mut App) + 'static>;

struct NumericState {
    input: Entity<InputState>,
    _input_sub: Subscription,
    internal_value: Option<f64>,
    last_synced: Option<f64>,
    was_focused: bool,
}

/// Numeric editor combining an embedded text input with [`PleasantButtonSpinner`] controls.
#[derive(IntoElement)]
pub struct PleasantNumericUpDown {
    id: ElementId,
    external_input: Option<Entity<InputState>>,
    value: Option<f64>,
    default_value: Option<f64>,
    minimum: f64,
    maximum: f64,
    increment: f64,
    decimals: Option<usize>,
    format_string: Option<SharedString>,
    icon: Option<PleasantIconView>,
    placeholder: SharedString,
    location: ButtonSpinnerLocation,
    allow_spin: bool,
    show_spinner: bool,
    clip_value_to_min_max: bool,
    read_only: bool,
    disabled: bool,
    error: Option<SharedString>,
    corner_radius: AbsoluteLength,
    on_change: Option<NumericChangeHandler>,
    style: StyleRefinement,
}

impl PleasantNumericUpDown {
    /// Creates a [`PleasantNumericUpDown`] initialized to `0.0`.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            external_input: None,
            value: None,
            default_value: Some(0.0),
            minimum: f64::MIN,
            maximum: f64::MAX,
            increment: 1.0,
            decimals: None,
            format_string: None,
            icon: None,
            placeholder: SharedString::default(),
            location: ButtonSpinnerLocation::Right,
            allow_spin: true,
            show_spinner: true,
            clip_value_to_min_max: true,
            read_only: false,
            disabled: false,
            error: None,
            corner_radius: ROUNDED_CONTROL_CORNER_RADIUS.into(),
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn with_input_state(mut self, state: &Entity<InputState>) -> Self {
        self.external_input = Some(state.clone());
        self
    }

    pub fn value(mut self, value: Option<f64>) -> Self {
        self.value = value;
        self
    }

    pub fn default_value(mut self, value: Option<f64>) -> Self {
        self.default_value = value;
        self
    }

    pub fn minimum(mut self, min: f64) -> Self {
        self.minimum = min;
        self
    }

    pub fn maximum(mut self, max: f64) -> Self {
        self.maximum = max;
        self
    }

    pub fn increment(mut self, increment: f64) -> Self {
        self.increment = increment.abs();
        self
    }

    pub fn decimals(mut self, decimals: Option<usize>) -> Self {
        self.decimals = decimals;
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn location(mut self, location: ButtonSpinnerLocation) -> Self {
        self.location = location;
        self
    }

    pub fn allow_spin(mut self, allow: bool) -> Self {
        self.allow_spin = allow;
        self
    }

    pub fn show_spinner(mut self, show: bool) -> Self {
        self.show_spinner = show;
        self
    }

    pub fn clip_value_to_min_max(mut self, clip: bool) -> Self {
        self.clip_value_to_min_max = clip;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn error(mut self, message: impl Into<SharedString>) -> Self {
        self.error = Some(message.into());
        self
    }

    /// Sets a display format template such as `"{}%"`, `"{value} px"`, or `"%"`.
    pub fn format_string(mut self, format: impl Into<SharedString>) -> Self {
        self.format_string = Some(format.into());
        self
    }

    /// Places a leading icon on the left side of the numeric input.
    pub fn icon(mut self, icon: impl Into<PleasantIconView>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(Option<f64>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl_disableable!(PleasantNumericUpDown);
impl_styled!(PleasantNumericUpDown);
impl_corner_radius!(PleasantNumericUpDown);

impl RenderOnce for PleasantNumericUpDown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let min = self.minimum;
        let max = self.maximum.max(min);
        let decimals = self.decimals;
        let format_string = self.format_string.clone();
        let clip = self.clip_value_to_min_max;
        let controlled = self.value.is_some();
        let initial_val = self.value.or(self.default_value);
        let placeholder = self.placeholder.clone();
        let external = self.external_input.clone();

        let state = window.use_keyed_state(self.id.with_suffix("num-state"), cx, |window, cx| {
            let input = external.unwrap_or_else(|| {
                let st = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
                if let Some(v) = initial_val {
                    let formatted = format_display_number(v, decimals, format_string.as_deref());
                    st.update(cx, |s, cx| s.set_value(formatted, window, cx));
                }
                st
            });
            let _input_sub = cx.observe(&input, |_, _, cx| cx.notify());
            NumericState {
                input,
                _input_sub,
                internal_value: initial_val,
                last_synced: initial_val,
                was_focused: false,
            }
        });

        let input_entity = state.read(cx).input.clone();
        let is_focused = !self.disabled && input_entity.focus_handle(cx).is_focused(window);

        let current_value = self.value.or_else(|| state.read(cx).internal_value);

        let commit_text = {
            let state = state.clone();
            let input_entity = input_entity.clone();
            let on_change = self.on_change.clone();
            let format_string = format_string.clone();
            move |window: &mut Window, cx: &mut App| {
                let raw = input_entity.read(cx).value().clone();
                let parsed =
                    parse_formatted_numeric_input(&raw, min, max, clip, format_string.as_deref());
                let prev = state.read(cx).internal_value;
                let formatted = parsed
                    .map(|v| format_display_number(v, decimals, format_string.as_deref()))
                    .unwrap_or_default();

                input_entity.update(cx, |s, cx| {
                    if s.value() != formatted {
                        s.set_value(formatted, window, cx);
                    }
                });
                state.update(cx, |s, _| {
                    s.internal_value = parsed;
                    s.last_synced = parsed;
                });
                if parsed != prev
                    && let Some(ref cb) = on_change
                {
                    cb(parsed, window, cx);
                }
            }
        };

        let was_focused = state.read(cx).was_focused;
        if was_focused && !is_focused {
            let commit_on_blur = commit_text.clone();
            window
                .spawn(cx, async move |cx| {
                    let _ = cx.update(|window, cx| commit_on_blur(window, cx));
                })
                .detach();
        }
        state.update(cx, |s, _| s.was_focused = is_focused);

        if !is_focused && state.read(cx).last_synced != current_value {
            let text = current_value
                .map(|v| format_display_number(v, decimals, format_string.as_deref()))
                .unwrap_or_default();
            input_entity.update(cx, |s, cx| s.set_value(text, window, cx));
            state.update(cx, |s, _| {
                s.internal_value = current_value;
                s.last_synced = current_value;
            });
        }

        let (editor_style, danger_color, icon_color) = {
            let theme = cx.global::<AppTheme>();
            let accent = cx.global::<SystemAccent>();
            (
                InputEditorStyle {
                    foreground: theme.colors.text_color_1().into(),
                    muted_foreground: theme.colors.text_color_3().into(),
                    background: theme.colors.background_color_1().into(),
                    border: theme.colors.control_border_color().into(),
                    selection: accent.selection(),
                    caret: theme.colors.text_color_1().into(),
                    ..InputEditorStyle::default()
                },
                theme.colors.danger_color(),
                theme.colors.text_color_2(),
            )
        };

        input_entity.update(cx, |s, cx| {
            s.set_editor_style(editor_style);
            s.set_disabled(self.disabled, cx);
            s.set_readonly(self.read_only, cx);
            s.set_accessibility(InputAccessibility::new(None));
        });

        let step_by = {
            let state = state.clone();
            let input_entity = input_entity.clone();
            let on_change = self.on_change.clone();
            let increment = self.increment;
            let format_string = format_string.clone();
            move |dir: SpinDirection, window: &mut Window, cx: &mut App| {
                let raw = input_entity.read(cx).value().clone();
                let base =
                    parse_formatted_numeric_input(&raw, min, max, clip, format_string.as_deref())
                        .or(current_value)
                        .unwrap_or(0.0);
                let next = step_numeric_value(base, dir, increment, min, max, clip);
                let formatted = format_display_number(next, decimals, format_string.as_deref());

                input_entity.update(cx, |s, cx| s.set_value(formatted, window, cx));
                if !controlled {
                    state.update(cx, |s, cx| {
                        s.internal_value = Some(next);
                        s.last_synced = Some(next);
                        cx.notify();
                    });
                } else {
                    state.update(cx, |s, _| s.last_synced = Some(next));
                }
                if let Some(ref cb) = on_change {
                    cb(Some(next), window, cx);
                }
            }
        };

        let can_inc = current_value.is_none_or(|v| v < max - 1e-9);
        let can_dec = current_value.is_none_or(|v| v > min + 1e-9);
        let key_step = step_by.clone();
        let allow_spin = self.allow_spin && !self.read_only && !self.disabled;

        let input_area = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .py(spx(4.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(spx(6.0))
            .on_key_down(move |ev, window, cx| match ev.keystroke.key.as_str() {
                "enter" => {
                    commit_text(window, cx);
                }
                "up" if allow_spin => {
                    cx.stop_propagation();
                    key_step(SpinDirection::Increase, window, cx);
                }
                "down" if allow_spin => {
                    cx.stop_propagation();
                    key_step(SpinDirection::Decrease, window, cx);
                }
                _ => {}
            })
            .when_some(self.icon, |this, icon| {
                this.child(
                    center()
                        .text_color(icon_color)
                        .child(sized_button_icon(icon)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(Input::new(&input_entity)),
            )
            .when_some(self.error.clone(), |this, err_msg| {
                this.child(
                    center()
                        .child(
                            PleasantIcon::ALERT_CIRCLE
                                .view()
                                .size(spx(16.0))
                                .text_color(danger_color),
                        )
                        .with_tooltip(self.id.with_suffix("err-tip"), err_msg, false),
                )
            });

        let mut spinner = PleasantButtonSpinner::new(self.id)
            .location(self.location)
            .allow_spin(allow_spin)
            .show_spinner(self.show_spinner)
            .can_increase(can_inc)
            .can_decrease(can_dec)
            .error(self.error.is_some())
            .disabled(self.disabled)
            .corner_radius(self.corner_radius)
            .child(input_area)
            .on_spin(step_by);

        spinner.style().refine(&self.style);
        spinner
    }
}

pub(crate) fn format_number(value: f64, decimals: Option<usize>) -> String {
    let clean = if value.abs() < 1e-12 { 0.0 } else { value };
    match decimals {
        Some(places) => format!("{clean:.places$}"),
        None => {
            let s = format!("{clean:.6}");
            let trimmed = s.trim_end_matches('0').trim_end_matches('.');
            if trimmed == "-0" || trimmed.is_empty() {
                "0".to_string()
            } else {
                trimmed.to_string()
            }
        }
    }
}

pub(crate) fn format_display_number(
    value: f64,
    decimals: Option<usize>,
    format: Option<&str>,
) -> String {
    let num = format_number(value, decimals);
    match format {
        Some(fmt) if fmt.contains("{value}") => fmt.replacen("{value}", &num, 1),
        Some(fmt) if fmt.contains("{}") => fmt.replacen("{}", &num, 1),
        Some(fmt) => format!("{num}{fmt}"),
        None => num,
    }
}

pub(crate) fn parse_numeric_input(raw: &str, min: f64, max: f64, clip: bool) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed: f64 = trimmed.parse().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    Some(if clip { parsed.clamp(min, max) } else { parsed })
}

pub(crate) fn parse_formatted_numeric_input(
    raw: &str,
    min: f64,
    max: f64,
    clip: bool,
    format: Option<&str>,
) -> Option<f64> {
    let mut s = raw.trim();
    if let Some(fmt) = format {
        if let Some((prefix, suffix)) = fmt.split_once("{value}").or_else(|| fmt.split_once("{}")) {
            let prefix = prefix.trim();
            let suffix = suffix.trim();
            if !prefix.is_empty()
                && let Some(rest) = s.strip_prefix(prefix)
            {
                s = rest.trim();
            }
            if !suffix.is_empty()
                && let Some(rest) = s.strip_suffix(suffix)
            {
                s = rest.trim();
            }
        } else {
            let suffix = fmt.trim();
            if !suffix.is_empty()
                && let Some(rest) = s.strip_suffix(suffix)
            {
                s = rest.trim();
            }
        }
    }
    parse_numeric_input(s, min, max, clip)
}

pub(crate) fn step_numeric_value(
    current: f64,
    dir: SpinDirection,
    increment: f64,
    min: f64,
    max: f64,
    clip: bool,
) -> f64 {
    let delta = match dir {
        SpinDirection::Increase => increment,
        SpinDirection::Decrease => -increment,
    };
    let next = current + delta;
    if clip { next.clamp(min, max) } else { next }
}

#[cfg(test)]
mod tests {
    use super::{
        format_display_number, format_number, parse_formatted_numeric_input, parse_numeric_input,
        step_numeric_value,
    };
    use crate::controls::button_spinner::SpinDirection;

    #[test]
    fn format_number_trims_trailing_zeros_or_uses_fixed_decimals() {
        assert_eq!(format_number(42.0, None), "42");
        assert_eq!(format_number(3.25, None), "3.25");
        assert_eq!(format_number(-0.0, None), "0");
        assert_eq!(format_number(3.5, Some(2)), "3.50");
        assert_eq!(format_display_number(100.0, Some(0), Some("{}%")), "100%");
        assert_eq!(
            format_display_number(12.5, None, Some("{value} px")),
            "12.5 px"
        );
        assert_eq!(format_display_number(75.0, Some(0), Some("%")), "75%");
    }

    #[test]
    fn parse_and_step_numeric_values_clamp_properly() {
        assert_eq!(parse_numeric_input("  12.5 ", 0.0, 10.0, true), Some(10.0));
        assert_eq!(parse_numeric_input("12.5", 0.0, 10.0, false), Some(12.5));
        assert_eq!(parse_numeric_input("abc", 0.0, 10.0, true), None);
        assert_eq!(parse_numeric_input("   ", 0.0, 10.0, true), None);
        assert_eq!(
            parse_formatted_numeric_input(" 125% ", 10.0, 200.0, true, Some("{}%")),
            Some(125.0)
        );
        assert_eq!(
            parse_formatted_numeric_input("125", 10.0, 200.0, true, Some("{}%")),
            Some(125.0)
        );
        assert_eq!(
            parse_formatted_numeric_input(" $42.5 px ", 0.0, 100.0, true, Some("${value} px")),
            Some(42.5)
        );

        assert_eq!(
            step_numeric_value(9.5, SpinDirection::Increase, 1.0, 0.0, 10.0, true),
            10.0
        );
        assert_eq!(
            step_numeric_value(0.5, SpinDirection::Decrease, 1.0, 0.0, 10.0, true),
            0.0
        );
    }
}
