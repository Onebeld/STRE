//! Three-column looping wheel date picker ([`PleasantDatePicker`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::date_picker::PleasantDatePicker;
//! use pleasant_gpui::utils::date_time::PleasantDate;
//!
//! let picker = PleasantDatePicker::new("birth-date")
//!     .min_year(1950)
//!     .max_year(2035)
//!     .default_selected_date(PleasantDate::new(2000, 1, 1))
//!     .on_change(|date, _window, _cx| {
//!         let _ = date;
//!     });
//! # let _ = picker;
//! ```

use std::rc::Rc;

use gpui::*;
use crate::constants::CONTROL_CORNER_RADIUS;
use crate::controls::picker_shared::{
    picker_popup_shell, picker_trigger_button, PickerColumnSpec, PickerTriggerSpec,
};
use crate::controls::popup::{use_anchor_bounds, PleasantPopup, PopupAlign, PopupPlacement};
use crate::effects::shadow::ShadowPreset;
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::utils::callbacks::{SharedValueHandler, ValueHandler};
use crate::utils::date_time::{localized_date_text, DateFieldOrder, PleasantDate};
use crate::utils::elements::ElementIdExt;
use crate::utils::rem_scale::spx;

const POPUP_WIDTH: f32 = 296.0;
const DEFAULT_MIN_YEAR: i32 = 1920;
const DEFAULT_MAX_YEAR: i32 = 2100;

#[derive(Clone, Copy)]
struct DatePickerState {
    open: bool,
    selected: Option<PleasantDate>,
    draft: PleasantDate,
}

/// Segmented trigger button paired with a wheel-based month/day/year selector popup.
#[derive(IntoElement)]
pub struct PleasantDatePicker {
    id: ElementId,
    selected_date: Option<Option<PleasantDate>>,
    default_selected_date: Option<PleasantDate>,
    min_year: i32,
    max_year: i32,
    day_visible: bool,
    month_visible: bool,
    year_visible: bool,
    corner_radius: AbsoluteLength,
    disabled: bool,
    on_change: Option<ValueHandler<Option<PleasantDate>>>,
    style: StyleRefinement,
}

impl PleasantDatePicker {
    /// Creates a [`PleasantDatePicker`] spanning `1920..=2100` by default.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            selected_date: None,
            default_selected_date: None,
            min_year: DEFAULT_MIN_YEAR,
            max_year: DEFAULT_MAX_YEAR,
            day_visible: true,
            month_visible: true,
            year_visible: true,
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn selected_date(mut self, date: impl Into<Option<PleasantDate>>) -> Self {
        self.selected_date = Some(date.into());
        self
    }

    pub fn default_selected_date(mut self, date: impl Into<Option<PleasantDate>>) -> Self {
        self.default_selected_date = date.into();
        self
    }

    pub fn min_year(mut self, year: i32) -> Self {
        self.min_year = year;
        self
    }

    pub fn max_year(mut self, year: i32) -> Self {
        self.max_year = year;
        self
    }

    pub fn day_visible(mut self, visible: bool) -> Self {
        self.day_visible = visible;
        self
    }

    pub fn month_visible(mut self, visible: bool) -> Self {
        self.month_visible = visible;
        self
    }

    pub fn year_visible(mut self, visible: bool) -> Self {
        self.year_visible = visible;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(Option<PleasantDate>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantDatePicker);
impl_corner_radius!(PleasantDatePicker);
impl_styled!(PleasantDatePicker);

impl RenderOnce for PleasantDatePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let min_year = self.min_year.min(self.max_year);
        let max_year = self.max_year.max(min_year);
        let initial_selected = self.selected_date.unwrap_or(self.default_selected_date);

        let state = window.use_keyed_state(self.id.with_suffix("state"), cx, |_, _| {
            DatePickerState {
                open: false,
                selected: initial_selected,
                draft: initial_selected.unwrap_or_else(PleasantDate::today),
            }
        });

        if self.disabled && state.read(cx).open {
            state.update(cx, |s, _| s.open = false);
        }
        let controlled = self.selected_date.is_some();
        let snapshot = *state.read(cx);
        let active_date = self.selected_date.unwrap_or(snapshot.selected);
        let is_open = !self.disabled && snapshot.open;

        let (anchor_bounds, bounds_tracker) =
            use_anchor_bounds(self.id.with_suffix("anchor"), window, cx);

        let date_order = PleasantDate::localized_date_order();
        let mut trigger_cols: Vec<(SharedString, Option<Rems>)> = Vec::new();
        let push_month = |cols: &mut Vec<(SharedString, Option<Rems>)>| {
            if self.month_visible {
                let label = active_date
                    .map(|d| PleasantDate::localized_month_name(d.month).into())
                    .unwrap_or_else(|| localized_date_text("date.placeholders.month", "month").into());
                cols.push((label, None));
            }
        };
        let push_day = |cols: &mut Vec<(SharedString, Option<Rems>)>| {
            if self.day_visible {
                let label = active_date
                    .map(|d| d.day.to_string().into())
                    .unwrap_or_else(|| localized_date_text("date.placeholders.day", "day").into());
                cols.push((label, Some(spx(56.0))));
            }
        };
        match date_order {
            DateFieldOrder::MonthDayYear => {
                push_month(&mut trigger_cols);
                push_day(&mut trigger_cols);
            }
            DateFieldOrder::DayMonthYear => {
                push_day(&mut trigger_cols);
                push_month(&mut trigger_cols);
            }
        }
        if self.year_visible {
            let label = active_date
                .map(|d| d.year.to_string().into())
                .unwrap_or_else(|| localized_date_text("date.placeholders.year", "year").into());
            trigger_cols.push((label, Some(spx(72.0))));
        }
        if trigger_cols.is_empty() {
            trigger_cols.push((
                active_date
                    .map(|d| format!("{:04}-{:02}-{:02}", d.year, d.month, d.day).into())
                    .unwrap_or_else(|| {
                        localized_date_text("date.placeholders.select", "Select a date").into()
                    }),
                None,
            ));
        }

        let open_state = state.clone();
        let mut trigger = picker_trigger_button(
            PickerTriggerSpec {
                id: self.id.with_suffix("trigger"),
                columns: trigger_cols,
                has_value: active_date.is_some(),
                min_width: spx(POPUP_WIDTH),
                max_width: spx(456.0),
                corner_radius: self.corner_radius,
                disabled: self.disabled,
                bounds_tracker,
                on_click: move |_, cx| {
                    let seed = active_date.unwrap_or_else(PleasantDate::today);
                    let clamped_seed = PleasantDate::clamped(
                        seed.year.clamp(min_year, max_year),
                        seed.month,
                        seed.day,
                    );
                    open_state.update(cx, |s, cx| {
                        s.open = !s.open;
                        if s.open {
                            s.draft = clamped_seed;
                        }
                        cx.notify();
                    });
                },
            },
            window,
            cx,
        );
        trigger.style().refine(&self.style);

        let draft = PleasantDate::clamped(
            snapshot.draft.year.clamp(min_year, max_year),
            snapshot.draft.month,
            snapshot.draft.day,
        );
        let dismiss_state = state.clone();
        let accept_state = state.clone();
        let on_change: Option<SharedValueHandler<Option<PleasantDate>>> =
            self.on_change.map(Rc::from);

        let day_visible = self.day_visible;
        let month_visible = self.month_visible;
        let year_visible = self.year_visible;
        let popup_id = self.id.with_suffix("popup");
        let shell_id = self.id.with_suffix("shell");

        let popup = PleasantPopup::new(popup_id)
            .open(is_open)
            .anchor_bounds(anchor_bounds)
            .placement(PopupPlacement::Bottom)
            .align(PopupAlign::Center)
            .match_anchor_width(false)
            .shadow(ShadowPreset::MEDIUM)
            .on_dismiss(move |_, cx| {
                dismiss_state.update(cx, |s, cx| {
                    if s.open {
                        s.open = false;
                        cx.notify();
                    }
                });
            })
            .content_with_height(move |_, window, cx| {
                let mut cols = Vec::new();
                let month_col = if month_visible {
                    let months: Vec<SharedString> = (1..=12)
                        .map(|m| PleasantDate::localized_month_name(m).into())
                        .collect();
                    let month_state = state.clone();
                    Some(PickerColumnSpec {
                        items: months,
                        selected_index: (draft.month - 1) as usize,
                        looping: true,
                        width: None,
                        on_select: Rc::new(move |idx, _, cx| {
                            month_state.update(cx, |s, cx| {
                                s.draft = PleasantDate::clamped(
                                    s.draft.year,
                                    (idx + 1) as u8,
                                    s.draft.day,
                                );
                                cx.notify();
                            });
                        }),
                    })
                } else {
                    None
                };

                let day_col = if day_visible {
                    let days_count = PleasantDate::days_in_month(draft.year, draft.month);
                    let days: Vec<SharedString> =
                        (1..=days_count).map(|d| d.to_string().into()).collect();
                    let day_state = state.clone();
                    Some(PickerColumnSpec {
                        items: days,
                        selected_index: (draft.day.min(days_count) - 1) as usize,
                        looping: true,
                        width: Some(spx(64.0)),
                        on_select: Rc::new(move |idx, _, cx| {
                            day_state.update(cx, |s, cx| {
                                s.draft = PleasantDate::clamped(
                                    s.draft.year,
                                    s.draft.month,
                                    (idx + 1) as u8,
                                );
                                cx.notify();
                            });
                        }),
                    })
                } else {
                    None
                };

                match date_order {
                    DateFieldOrder::MonthDayYear => {
                        if let Some(c) = month_col {
                            cols.push(c);
                        }
                        if let Some(c) = day_col {
                            cols.push(c);
                        }
                    }
                    DateFieldOrder::DayMonthYear => {
                        if let Some(c) = day_col {
                            cols.push(c);
                        }
                        if let Some(c) = month_col {
                            cols.push(c);
                        }
                    }
                }

                if year_visible {
                    let years: Vec<SharedString> =
                        (min_year..=max_year).map(|y| y.to_string().into()).collect();
                    let year_state = state.clone();
                    cols.push(PickerColumnSpec {
                        items: years,
                        selected_index: (draft.year - min_year).max(0) as usize,
                        looping: false,
                        width: Some(spx(84.0)),
                        on_select: Rc::new(move |idx, _, cx| {
                            year_state.update(cx, |s, cx| {
                                s.draft = PleasantDate::clamped(
                                    min_year + idx as i32,
                                    s.draft.month,
                                    s.draft.day,
                                );
                                cx.notify();
                            });
                        }),
                    });
                }

                let dismiss_footer = state.clone();
                picker_popup_shell(
                    shell_id,
                    spx(POPUP_WIDTH),
                    cols,
                    move |window, cx| {
                        let committed = accept_state.update(cx, |s, cx| {
                            let val = PleasantDate::clamped(
                                s.draft.year.clamp(min_year, max_year),
                                s.draft.month,
                                s.draft.day,
                            );
                            if !controlled {
                                s.selected = Some(val);
                            }
                            s.open = false;
                            cx.notify();
                            val
                        });
                        if let Some(cb) = &on_change {
                            cb(Some(committed), window, cx);
                        }
                    },
                    move |_, cx| {
                        dismiss_footer.update(cx, |s, cx| {
                            s.open = false;
                            cx.notify();
                        });
                    },
                    window,
                    cx,
                )
            });

        div().child(trigger).child(popup)
    }
}
