//! Looping wheel time picker supporting 12-hour/24-hour clocks and optional seconds.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::time_picker::{ClockIdentifier, PleasantTimePicker};
//! use pleasant_gpui::utils::date_time::PleasantTime;
//!
//! let picker = PleasantTimePicker::new("alarm-time")
//!     .clock(ClockIdentifier::Hour24)
//!     .minute_increment(5)
//!     .default_selected_time(PleasantTime::hm(8, 30))
//!     .on_change(|time, _window, _cx| {
//!         let _ = time;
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
use crate::utils::date_time::{localized_date_text, PleasantTime};
use crate::utils::elements::ElementIdExt;
use crate::utils::rem_scale::spx;

const POPUP_WIDTH: f32 = 242.0;
const POPUP_WIDTH_SECONDS: f32 = 296.0;

/// Clock format displayed by [`PleasantTimePicker`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ClockIdentifier {
    #[default]
    Hour12,
    Hour24,
}

#[derive(Clone, Copy)]
struct TimePickerState {
    open: bool,
    selected: Option<PleasantTime>,
    draft: PleasantTime,
}

/// Segmented trigger button opening a scrollable hour/minute/second/AM-PM selector popup.
#[derive(IntoElement)]
pub struct PleasantTimePicker {
    id: ElementId,
    selected_time: Option<Option<PleasantTime>>,
    default_selected_time: Option<PleasantTime>,
    clock: ClockIdentifier,
    minute_increment: u8,
    use_seconds: bool,
    corner_radius: AbsoluteLength,
    disabled: bool,
    on_change: Option<ValueHandler<Option<PleasantTime>>>,
    style: StyleRefinement,
}

impl PleasantTimePicker {
    /// Creates a [`PleasantTimePicker`] using 12-hour format and 1-minute increments.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            selected_time: None,
            default_selected_time: None,
            clock: ClockIdentifier::Hour12,
            minute_increment: 1,
            use_seconds: false,
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn selected_time(mut self, time: impl Into<Option<PleasantTime>>) -> Self {
        self.selected_time = Some(time.into());
        self
    }

    pub fn default_selected_time(mut self, time: impl Into<Option<PleasantTime>>) -> Self {
        self.default_selected_time = time.into();
        self
    }

    pub fn clock(mut self, clock: ClockIdentifier) -> Self {
        self.clock = clock;
        self
    }

    pub fn minute_increment(mut self, step: u8) -> Self {
        self.minute_increment = step.clamp(1, 30);
        self
    }

    pub fn use_seconds(mut self, enabled: bool) -> Self {
        self.use_seconds = enabled;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(Option<PleasantTime>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantTimePicker);
impl_corner_radius!(PleasantTimePicker);
impl_styled!(PleasantTimePicker);

impl RenderOnce for PleasantTimePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let initial_selected = self.selected_time.unwrap_or(self.default_selected_time);
        let state = window.use_keyed_state(self.id.with_suffix("state"), cx, |_, _| {
            TimePickerState {
                open: false,
                selected: initial_selected,
                draft: initial_selected.unwrap_or_default(),
            }
        });

        if self.disabled && state.read(cx).open {
            state.update(cx, |s, _| s.open = false);
        }
        let controlled = self.selected_time.is_some();
        let snapshot = *state.read(cx);
        let active_time = self.selected_time.unwrap_or(snapshot.selected);
        let is_open = !self.disabled && snapshot.open;

        let (anchor_bounds, bounds_tracker) =
            use_anchor_bounds(self.id.with_suffix("anchor"), window, cx);

        let am_label: SharedString = localized_date_text("time.am", "AM").into();
        let pm_label: SharedString = localized_date_text("time.pm", "PM").into();

        let mut trigger_cols: Vec<(SharedString, Option<Rems>)> = Vec::new();
        let hour_label: SharedString = match (active_time, self.clock) {
            (Some(t), ClockIdentifier::Hour12) => t.hour_12().0.to_string().into(),
            (Some(t), ClockIdentifier::Hour24) => format!("{:02}", t.hour).into(),
            (None, _) => localized_date_text("time.placeholders.hour", "hour").into(),
        };
        trigger_cols.push((hour_label, None));

        let min_label: SharedString = active_time
            .map(|t| format!("{:02}", t.minute).into())
            .unwrap_or_else(|| localized_date_text("time.placeholders.minute", "minute").into());
        trigger_cols.push((min_label, None));

        if self.use_seconds {
            let sec_label: SharedString = active_time
                .map(|t| format!("{:02}", t.second).into())
                .unwrap_or_else(|| {
                    localized_date_text("time.placeholders.second", "second").into()
                });
            trigger_cols.push((sec_label, None));
        }

        if self.clock == ClockIdentifier::Hour12 {
            let period_label: SharedString = active_time
                .map(|t| {
                    if t.hour_12().1 {
                        pm_label.clone()
                    } else {
                        am_label.clone()
                    }
                })
                .unwrap_or_else(|| {
                    localized_date_text("time.placeholders.period", "AM/PM").into()
                });
            trigger_cols.push((period_label, None));
        }

        let popup_width = spx(if self.use_seconds {
            POPUP_WIDTH_SECONDS
        } else {
            POPUP_WIDTH
        });

        let open_state = state.clone();
        let mut trigger = picker_trigger_button(
            PickerTriggerSpec {
                id: self.id.with_suffix("trigger"),
                columns: trigger_cols,
                has_value: active_time.is_some(),
                min_width: spx(POPUP_WIDTH),
                max_width: spx(456.0),
                corner_radius: self.corner_radius,
                disabled: self.disabled,
                bounds_tracker,
                on_click: move |_, cx| {
                    let seed = active_time.unwrap_or_default();
                    open_state.update(cx, |s, cx| {
                        s.open = !s.open;
                        if s.open {
                            s.draft = seed;
                        }
                        cx.notify();
                    });
                },
            },
            window,
            cx,
        );
        trigger.style().refine(&self.style);

        let draft = snapshot.draft;
        let clock = self.clock;
        let minute_inc = self.minute_increment.max(1);
        let use_seconds = self.use_seconds;
        let dismiss_state = state.clone();
        let accept_state = state.clone();
        let on_change: Option<SharedValueHandler<Option<PleasantTime>>> =
            self.on_change.map(Rc::from);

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

                match clock {
                    ClockIdentifier::Hour12 => {
                        let (h12, is_pm) = draft.hour_12();
                        let hours: Vec<SharedString> =
                            (1..=12).map(|h| h.to_string().into()).collect();
                        let h_state = state.clone();
                        cols.push(PickerColumnSpec {
                            items: hours,
                            selected_index: (h12 - 1) as usize,
                            looping: true,
                            width: None,
                            on_select: Rc::new(move |idx, _, cx| {
                                h_state.update(cx, |s, cx| {
                                    let (_, cur_pm) = s.draft.hour_12();
                                    s.draft = PleasantTime::from_12h(
                                        (idx + 1) as u8,
                                        cur_pm,
                                        s.draft.minute,
                                        s.draft.second,
                                    );
                                    cx.notify();
                                });
                            }),
                        });
                        let _ = is_pm;
                    }
                    ClockIdentifier::Hour24 => {
                        let hours: Vec<SharedString> =
                            (0..24).map(|h| format!("{h:02}").into()).collect();
                        let h_state = state.clone();
                        cols.push(PickerColumnSpec {
                            items: hours,
                            selected_index: draft.hour as usize,
                            looping: true,
                            width: None,
                            on_select: Rc::new(move |idx, _, cx| {
                                h_state.update(cx, |s, cx| {
                                    s.draft.hour = idx as u8;
                                    cx.notify();
                                });
                            }),
                        });
                    }
                }

                let minute_values: Vec<u8> = (0..60).step_by(minute_inc as usize).collect();
                let minute_labels: Vec<SharedString> =
                    minute_values.iter().map(|m| format!("{m:02}").into()).collect();
                let minute_idx = minute_values
                    .iter()
                    .enumerate()
                    .min_by_key(|&(_, &v)| v.abs_diff(draft.minute))
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let m_state = state.clone();
                let min_vals_cb = minute_values;
                cols.push(PickerColumnSpec {
                    items: minute_labels,
                    selected_index: minute_idx,
                    looping: true,
                    width: None,
                    on_select: Rc::new(move |idx, _, cx| {
                        if let Some(&m) = min_vals_cb.get(idx) {
                            m_state.update(cx, |s, cx| {
                                s.draft.minute = m;
                                cx.notify();
                            });
                        }
                    }),
                });

                if use_seconds {
                    let seconds: Vec<SharedString> =
                        (0..60).map(|s| format!("{s:02}").into()).collect();
                    let s_state = state.clone();
                    cols.push(PickerColumnSpec {
                        items: seconds,
                        selected_index: draft.second as usize,
                        looping: true,
                        width: None,
                        on_select: Rc::new(move |idx, _, cx| {
                            s_state.update(cx, |st, cx| {
                                st.draft.second = idx as u8;
                                cx.notify();
                            });
                        }),
                    });
                }

                if clock == ClockIdentifier::Hour12 {
                    let p_state = state.clone();
                    cols.push(PickerColumnSpec {
                        items: vec![am_label, pm_label],
                        selected_index: usize::from(draft.hour_12().1),
                        looping: false,
                        width: None,
                        on_select: Rc::new(move |idx, _, cx| {
                            p_state.update(cx, |s, cx| {
                                let (h12, _) = s.draft.hour_12();
                                s.draft = PleasantTime::from_12h(
                                    h12,
                                    idx == 1,
                                    s.draft.minute,
                                    s.draft.second,
                                );
                                cx.notify();
                            });
                        }),
                    });
                }

                let dismiss_footer = state.clone();
                picker_popup_shell(
                    shell_id,
                    popup_width,
                    cols,
                    move |window, cx| {
                        let committed = accept_state.update(cx, |s, cx| {
                            let val = s.draft;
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
