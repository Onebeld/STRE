//! Interactive month, year, and decade calendar widget ([`PleasantCalendar`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::calendar::PleasantCalendar;
//! use pleasant_gpui::utils::date_time::PleasantDate;
//!
//! let calendar = PleasantCalendar::new("event-calendar")
//!     .default_selected_date(PleasantDate::new(2026, 6, 15))
//!     .first_day_of_week(1)
//!     .on_select(|date, _window, _cx| {
//!         let _ = date;
//!     });
//! # let _ = calendar;
//! ```

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{
    CONTROL_CORNER_RADIUS, DISABLED_OPACITY, NORMAL_TRANSITION,
};
use crate::controls::button::app_bar_icon_button;
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIcon;
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::state_layer::ControlState;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::callbacks::{SharedValueHandler, ValueHandler};
use crate::utils::color::lerp_color;
use crate::utils::date_time::{DateRange, PleasantDate};
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack, v_stack};
use crate::utils::rem_scale::spx;
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_bool_transition, PleasantEasing};

/// Active zoom level rendered by [`PleasantCalendar`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CalendarDisplayMode {
    #[default]
    Month,
    Year,
    Decade,
}

#[derive(Clone, Copy)]
struct CalendarViewState {
    selected: Option<PleasantDate>,
    display_date: PleasantDate,
    last_display_prop: Option<PleasantDate>,
    mode: CalendarDisplayMode,
}

/// Interactive calendar supporting date ranges, blackout dates, and zoom modes.
#[derive(IntoElement)]
pub struct PleasantCalendar {
    id: ElementId,
    selected_date: Option<Option<PleasantDate>>,
    default_selected_date: Option<PleasantDate>,
    display_date: Option<PleasantDate>,
    first_day_of_week: Option<u8>,
    min_date: Option<PleasantDate>,
    max_date: Option<PleasantDate>,
    blackout_dates: Vec<DateRange>,
    is_today_highlighted: bool,
    corner_radius: AbsoluteLength,
    disabled: bool,
    on_select: Option<ValueHandler<PleasantDate>>,
    style: StyleRefinement,
}

impl PleasantCalendar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            selected_date: None,
            default_selected_date: None,
            display_date: None,
            first_day_of_week: None,
            min_date: None,
            max_date: None,
            blackout_dates: Vec::new(),
            is_today_highlighted: true,
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            disabled: false,
            on_select: None,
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

    pub fn display_date(mut self, date: PleasantDate) -> Self {
        self.display_date = Some(date);
        self
    }

    /// `0` = Sunday, `1` = Monday, ..., `6` = Saturday.
    /// Defaults to the active locale's first day of week when unset.
    pub fn first_day_of_week(mut self, day: u8) -> Self {
        self.first_day_of_week = Some(day % 7);
        self
    }

    pub fn min_date(mut self, date: impl Into<Option<PleasantDate>>) -> Self {
        self.min_date = date.into();
        self
    }

    pub fn max_date(mut self, date: impl Into<Option<PleasantDate>>) -> Self {
        self.max_date = date.into();
        self
    }

    pub fn blackout_range(mut self, range: DateRange) -> Self {
        self.blackout_dates.push(range);
        self
    }

    pub fn blackout_dates(mut self, ranges: impl IntoIterator<Item = DateRange>) -> Self {
        self.blackout_dates.extend(ranges);
        self
    }

    pub fn highlight_today(mut self, enabled: bool) -> Self {
        self.is_today_highlighted = enabled;
        self
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(PleasantDate, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantCalendar);
impl_corner_radius!(PleasantCalendar);
impl_styled!(PleasantCalendar);

/// Builds the 42-cell (6x7) grid of dates covering `year`/`month` starting at `first_day_of_week`.
///
/// # Example
///
/// ```rust
/// use pleasant_gpui::controls::calendar::build_month_grid;
/// use pleasant_gpui::utils::date_time::PleasantDate;
///
/// let grid = build_month_grid(2025, 2, 0);
/// assert_eq!(grid[6], PleasantDate::new(2025, 2, 1).unwrap());
/// ```
pub fn build_month_grid(year: i32, month: u8, first_day_of_week: u8) -> [PleasantDate; 42] {
    let first = PleasantDate::clamped(year, month, 1);
    let offset = (first.weekday() as i64 - (first_day_of_week % 7) as i64).rem_euclid(7);
    let start = first.add_days(-offset);
    std::array::from_fn(|idx| start.add_days(idx as i64))
}

/// Returns the first year of the decade containing `year`.
///
/// # Example
///
/// ```rust
/// use pleasant_gpui::controls::calendar::decade_start;
///
/// assert_eq!(decade_start(2026), 2020);
/// ```
pub fn decade_start(year: i32) -> i32 {
    year.div_euclid(10) * 10
}

impl RenderOnce for PleasantCalendar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let initial_selected = self.selected_date.unwrap_or(self.default_selected_date);
        let initial_display = self
            .display_date
            .or(initial_selected)
            .unwrap_or_else(PleasantDate::today);

        let display_prop = self.display_date;
        let state = window.use_keyed_state(self.id.with_suffix("state"), cx, |_, _| {
            CalendarViewState {
                selected: initial_selected,
                display_date: initial_display,
                last_display_prop: display_prop,
                mode: CalendarDisplayMode::Month,
            }
        });

        let controlled = self.selected_date.is_some();
        let snapshot = *state.read(cx);
        let display = if display_prop != snapshot.last_display_prop {
            let next_display = display_prop.unwrap_or(snapshot.display_date);
            state.update(cx, |s, _| {
                s.last_display_prop = display_prop;
                if let Some(d) = display_prop {
                    s.display_date = d;
                }
            });
            next_display
        } else {
            snapshot.display_date
        };
        let selected = self.selected_date.unwrap_or(snapshot.selected);
        let mode = snapshot.mode;
        let today = PleasantDate::today();
        let first_day_of_week = self
            .first_day_of_week
            .unwrap_or_else(PleasantDate::localized_first_day_of_week);

        let on_select: Option<SharedValueHandler<PleasantDate>> =
            self.on_select.map(std::rc::Rc::from);

        let palette = CalendarPalette::resolve(cx);
        let header_row = render_calendar_header(
            &self.id,
            mode,
            display,
            self.disabled,
            palette,
            state.clone(),
            window,
            cx,
        );

        let body = match mode {
            CalendarDisplayMode::Month => render_month_grid(
                &self.id,
                MonthGridParams {
                    display,
                    selected,
                    today,
                    first_day_of_week,
                    is_today_highlighted: self.is_today_highlighted,
                    disabled: self.disabled,
                    controlled,
                    min_date: self.min_date,
                    max_date: self.max_date,
                    blackout_dates: &self.blackout_dates,
                },
                palette,
                state.clone(),
                on_select,
                window,
                cx,
            ),
            CalendarDisplayMode::Year => render_zoom_grid(3, 4, window, cx, |idx, window, cx| {
                let month = (idx + 1) as u8;
                let is_current = self.is_today_highlighted
                    && display.year == today.year
                    && month == today.month;
                let is_selected =
                    selected.is_some_and(|d| d.year == display.year && d.month == month);
                let state_click = state.clone();

                render_calendar_cell(
                    CalendarCellSpec {
                        id: self.id.with_suffix("month").with_index(month as usize),
                        label: PleasantDate::localized_month_short_name(month).into(),
                        size_px: 70.0,
                        margin_px: 1.0,
                        selected: is_selected,
                        is_current,
                        muted: false,
                        blackout: false,
                        disabled: self.disabled,
                        bold_when_active: false,
                    },
                    palette,
                    move |_, cx| {
                        state_click.update(cx, |s, cx| {
                            s.display_date = PleasantDate::clamped(
                                s.display_date.year,
                                month,
                                s.display_date.day,
                            );
                            s.mode = CalendarDisplayMode::Month;
                            cx.notify();
                        });
                    },
                    window,
                    cx,
                )
            }),
            CalendarDisplayMode::Decade => {
                let start = decade_start(display.year) - 1;
                render_zoom_grid(3, 4, window, cx, |idx, window, cx| {
                    let year = start + idx as i32;
                    let is_outer = idx == 0 || idx == 11;
                    let is_current = self.is_today_highlighted && year == today.year;
                    let is_selected = selected.is_some_and(|d| d.year == year);
                    let state_click = state.clone();

                    render_calendar_cell(
                        CalendarCellSpec {
                            id: self.id.with_suffix("year").with_index(idx),
                            label: year.to_string().into(),
                            size_px: 70.0,
                            margin_px: 1.0,
                            selected: is_selected,
                            is_current,
                            muted: is_outer,
                            blackout: false,
                            disabled: self.disabled,
                            bold_when_active: false,
                        },
                        palette,
                        move |_, cx| {
                            state_click.update(cx, |s, cx| {
                                s.display_date = PleasantDate::clamped(
                                    year,
                                    s.display_date.month,
                                    s.display_date.day,
                                );
                                s.mode = CalendarDisplayMode::Year;
                                cx.notify();
                            });
                        },
                        window,
                        cx,
                    )
                })
            }
        };

        let mut root = v_stack()
            .min_w(spx(294.0))
            .p(spx(6.0))
            .rounded(self.corner_radius)
            .bg(palette.bg)
            .border_1()
            .border_color(palette.border_color)
            .disabled_style(self.disabled)
            .child(header_row)
            .child(body);
        root.style().refine(&self.style);
        root
    }
}

#[derive(Clone, Copy)]
struct CalendarPalette {
    bg: Hsla,
    c2: Hsla,
    c3: Hsla,
    border_color: Hsla,
    text_primary: Hsla,
    text_muted: Hsla,
    accent: SystemAccent,
    selected_accent_text: Hsla,
}

impl CalendarPalette {
    fn resolve(cx: &App) -> Self {
        let theme = cx.global::<AppTheme>();
        let accent = *cx.global::<SystemAccent>();
        let transparent = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        Self {
            bg: theme.colors.background_color_1().into(),
            c2: theme.colors.apply_state(transparent, ControlState::Hover).into(),
            c3: theme.colors.apply_state(transparent, ControlState::Pressed).into(),
            border_color: theme.colors.control_border_color().into(),
            text_primary: theme.colors.text_color_1().into(),
            text_muted: theme.colors.text_color_3().into(),
            accent,
            selected_accent_text: if theme.is_dark {
                accent.light_2.into()
            } else {
                accent.color.into()
            },
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_calendar_header(
    id: &ElementId,
    mode: CalendarDisplayMode,
    display: PleasantDate,
    disabled: bool,
    palette: CalendarPalette,
    state: Entity<CalendarViewState>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let header_title: SharedString = match mode {
        CalendarDisplayMode::Month => format!(
            "{} {}",
            PleasantDate::localized_month_name(display.month),
            display.year
        )
        .into(),
        CalendarDisplayMode::Year => display.year.to_string().into(),
        CalendarDisplayMode::Decade => {
            let start = decade_start(display.year);
            format!("{start}\u{2013}{}", start + 9).into()
        }
    };

    let title_id = id.with_suffix("header-btn");
    let (ptr_state, ptr) = use_pointer_state(title_id.with_suffix("ptr"), disabled, window, cx);
    let hover_p = use_bool_transition(
        title_id.with_suffix("hover"),
        ptr.is_hot(),
        (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
        window,
        cx,
    );
    let can_zoom_out = !disabled && mode != CalendarDisplayMode::Decade;
    let title_bg = if ptr.pressed && can_zoom_out {
        palette.c3
    } else if can_zoom_out {
        lerp_color(Hsla::transparent_black(), palette.c2, hover_p)
    } else {
        Hsla::transparent_black()
    };

    let state_zoom = state.clone();
    let title_btn = div()
        .id(title_id.clone())
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .justify_start()
        .pl(spx(12.0))
        .rounded(CONTROL_CORNER_RADIUS)
        .bg(title_bg)
        .text_role(TextRole::BodyStrong)
        .text_color(if disabled {
            palette.text_muted
        } else {
            palette.text_primary
        })
        .child(header_title)
        .when(can_zoom_out, |el| {
            el.cursor_pointer()
                .track_pointer(&ptr_state)
                .with_ripple(
                    title_id.with_suffix("ripple"),
                    RippleConfig::new(palette.c3),
                    window,
                    cx,
                )
                .on_click(move |_, _, cx| {
                    state_zoom.update(cx, |s, cx| {
                        s.mode = match s.mode {
                            CalendarDisplayMode::Month => CalendarDisplayMode::Year,
                            CalendarDisplayMode::Year | CalendarDisplayMode::Decade => {
                                CalendarDisplayMode::Decade
                            }
                        };
                        cx.notify();
                    });
                })
        });

    let state_prev = state.clone();
    let prev_btn = render_nav_arrow_btn(
        id.with_suffix("prev"),
        0.0,
        disabled,
        move |_, cx| {
            state_prev.update(cx, |s, cx| {
                s.display_date = match s.mode {
                    CalendarDisplayMode::Month => s.display_date.add_months(-1),
                    CalendarDisplayMode::Year => s.display_date.add_months(-12),
                    CalendarDisplayMode::Decade => s.display_date.add_months(-120),
                };
                cx.notify();
            });
        },
        window,
        cx,
    );

    let next_btn = render_nav_arrow_btn(
        id.with_suffix("next"),
        180.0,
        disabled,
        move |_, cx| {
            state.update(cx, |s, cx| {
                s.display_date = match s.mode {
                    CalendarDisplayMode::Month => s.display_date.add_months(1),
                    CalendarDisplayMode::Year => s.display_date.add_months(12),
                    CalendarDisplayMode::Decade => s.display_date.add_months(120),
                };
                cx.notify();
            });
        },
        window,
        cx,
    );

    h_stack()
        .h(spx(40.0))
        .gap(spx(2.0))
        .child(title_btn)
        .child(prev_btn)
        .child(next_btn)
}

struct MonthGridParams<'a> {
    display: PleasantDate,
    selected: Option<PleasantDate>,
    today: PleasantDate,
    first_day_of_week: u8,
    is_today_highlighted: bool,
    disabled: bool,
    controlled: bool,
    min_date: Option<PleasantDate>,
    max_date: Option<PleasantDate>,
    blackout_dates: &'a [DateRange],
}

impl MonthGridParams<'_> {
    fn is_date_blackout(&self, date: PleasantDate) -> bool {
        self.min_date.is_some_and(|min| date < min)
            || self.max_date.is_some_and(|max| date > max)
            || self.blackout_dates.iter().any(|r| r.contains(date))
    }
}

fn render_month_grid(
    id: &ElementId,
    params: MonthGridParams<'_>,
    palette: CalendarPalette,
    state: Entity<CalendarViewState>,
    on_select: Option<SharedValueHandler<PleasantDate>>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let day_names = PleasantDate::localized_day_short_names(params.first_day_of_week);
    let day_header = h_stack().h(spx(38.0)).children(day_names.into_iter().map(|name| {
        center()
            .flex_1()
            .h_full()
            .text_role(TextRole::CaptionStrong)
            .font_weight(FontWeight::BOLD)
            .text_color(palette.text_primary)
            .child(name)
    }));

    let cells = build_month_grid(
        params.display.year,
        params.display.month,
        params.first_day_of_week,
    );
    let rows = cells.as_chunks::<7>().0.iter().enumerate().map(|(row_idx, week)| {
        let row_cells = week.iter().enumerate().map(|(col_idx, &cell_date)| {
            let cell_idx = row_idx * 7 + col_idx;
            let is_inactive =
                cell_date.month != params.display.month || cell_date.year != params.display.year;
            let blackout = params.is_date_blackout(cell_date);
            let is_current = params.is_today_highlighted && cell_date == params.today;
            let is_selected = params.selected == Some(cell_date);
            let cell_disabled = params.disabled || blackout;
            let state_click = state.clone();
            let on_select_click = on_select.clone();
            let controlled = params.controlled;

            render_calendar_cell(
                CalendarCellSpec {
                    id: id.with_suffix("day").with_index(cell_idx),
                    label: cell_date.day.to_string().into(),
                    size_px: 40.0,
                    margin_px: 2.0,
                    selected: is_selected,
                    is_current,
                    muted: is_inactive,
                    blackout,
                    disabled: cell_disabled,
                    bold_when_active: true,
                },
                palette,
                move |window, cx| {
                    state_click.update(cx, |s, cx| {
                        if !controlled {
                            s.selected = Some(cell_date);
                        }
                        s.display_date = cell_date;
                        cx.notify();
                    });
                    if let Some(cb) = &on_select_click {
                        cb(cell_date, window, cx);
                    }
                },
                window,
                cx,
            )
        });

        h_stack().children(row_cells)
    });

    v_stack()
        .min_h(spx(290.0))
        .child(day_header)
        .children(rows)
        .into_any_element()
}

fn render_zoom_grid(
    row_count: usize,
    col_count: usize,
    window: &mut Window,
    cx: &mut App,
    mut build_cell: impl FnMut(usize, &mut Window, &mut App) -> Stateful<Div>,
) -> AnyElement {
    let rows = (0..row_count).map(|row_idx| {
        let row_cells = (0..col_count).map(|col_idx| build_cell(row_idx * col_count + col_idx, window, cx));
        h_stack().justify_around().children(row_cells)
    });

    v_stack()
        .min_h(spx(290.0))
        .justify_center()
        .gap(spx(6.0))
        .children(rows)
        .into_any_element()
}

fn render_nav_arrow_btn(
    id: ElementId,
    rotate_deg: f32,
    disabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    app_bar_icon_button(
        id,
        PleasantIcon::CHEVRON_DOWN
            .view()
            .size(spx(10.0))
            .rotate_deg(rotate_deg),
        disabled,
        true,
        on_click,
        window,
        cx,
    )
    .w(spx(40.0))
    .h(spx(36.0))
}

struct CalendarCellSpec {
    id: ElementId,
    label: SharedString,
    size_px: f32,
    margin_px: f32,
    selected: bool,
    is_current: bool,
    muted: bool,
    blackout: bool,
    disabled: bool,
    bold_when_active: bool,
}

fn render_calendar_cell(
    spec: CalendarCellSpec,
    palette: CalendarPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let (ptr_state, ptr) = use_pointer_state(spec.id.with_suffix("ptr"), spec.disabled, window, cx);
    let hover_p = use_bool_transition(
        spec.id.with_suffix("hover"),
        ptr.is_hot(),
        (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
        window,
        cx,
    );

    let fg = if spec.is_current {
        Hsla::from(palette.accent.foreground)
    } else if spec.selected && !spec.blackout {
        palette.selected_accent_text
    } else if spec.muted && (!spec.bold_when_active || !(ptr.hovered && !spec.disabled)) {
        palette.text_muted
    } else {
        palette.text_primary
    };

    let hover_bg = if ptr.pressed {
        palette.c3
    } else {
        lerp_color(Hsla::transparent_black(), palette.c2, hover_p)
    };

    let current_bg = if ptr.pressed {
        Hsla::from(palette.accent.color).opacity(0.8)
    } else {
        lerp_color(
            Hsla::from(palette.accent.color),
            Hsla::from(palette.accent.hover),
            hover_p,
        )
    };

    let inner = center()
        .size_full()
        .when(spec.is_current, |d| d.rounded_full().bg(current_bg))
        .text_color(fg)
        .child(spec.label);

    let font_weight = if !spec.bold_when_active
        || spec.is_current
        || spec.selected
        || !spec.muted
    {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    };

    div()
        .id(spec.id.clone())
        .flex()
        .items_center()
        .justify_center()
        .size(spx(spec.size_px))
        .m(spx(spec.margin_px))
        .rounded_full()
        .text_role(TextRole::Body)
        .font_weight(font_weight)
        .when(spec.blackout, |el| {
            el.border_1()
                .border_color(palette.border_color)
                .opacity(DISABLED_OPACITY)
        })
        .when(!spec.blackout && !spec.is_current, |el| el.bg(hover_bg))
        .when(spec.selected, |el| {
            el.when(spec.is_current, |d| d.p(spx(2.0)))
                .border_1()
                .border_color(Hsla::from(palette.accent.color))
        })
        .child(inner)
        .map(|el| {
            if spec.disabled {
                el.cursor_not_allowed()
            } else {
                el.cursor_pointer()
                    .track_pointer(&ptr_state)
                    .with_ripple(
                        spec.id.with_suffix("ripple"),
                        RippleConfig::new(palette.c3).pill(),
                        window,
                        cx,
                    )
                    .on_click(move |_, window, cx| on_click(window, cx))
            }
        })
}

#[cfg(test)]
mod tests {
    use super::{build_month_grid, decade_start};
    use crate::utils::date_time::PleasantDate;

    #[test]
    fn month_grid_starts_on_first_day_of_week_and_has_42_days() {
        // 2025-02-01 is Saturday (weekday 6)
        let grid_sunday = build_month_grid(2025, 2, 0);
        assert_eq!(grid_sunday[0], PleasantDate::new(2025, 1, 26).unwrap());
        assert_eq!(grid_sunday[6], PleasantDate::new(2025, 2, 1).unwrap());
        assert_eq!(grid_sunday[41], PleasantDate::new(2025, 3, 8).unwrap());

        let grid_monday = build_month_grid(2025, 2, 1);
        assert_eq!(grid_monday[0], PleasantDate::new(2025, 1, 27).unwrap());
        assert_eq!(grid_monday[5], PleasantDate::new(2025, 2, 1).unwrap());
    }

    #[test]
    fn decade_start_rounds_down_to_multiple_of_ten() {
        assert_eq!(decade_start(2025), 2020);
        assert_eq!(decade_start(2020), 2020);
        assert_eq!(decade_start(1999), 1990);
    }
}
