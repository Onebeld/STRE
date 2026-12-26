use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::Disableable;
use crate::constants::{
    CONTROL_CORNER_RADIUS, FONT_SIZE, NORMAL_TRANSITION,
};
use crate::controls::button::PleasantButtonKind;
use crate::controls::repeat_button::PleasantRepeatButton;
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIcon;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::callbacks::SharedValueHandler;
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack, v_stack};
use crate::utils::rem_scale::spx;
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_bool_transition, PleasantEasing};
use crate::utils::ui::{divider_h, divider_v};

pub(crate) const PICKER_ROW_HEIGHT: f32 = 40.0;
pub(crate) const PICKER_VISIBLE_ROWS: usize = 5;
const STEP_BTN_HEIGHT: f32 = 22.0;

pub(crate) struct PickerColumnSpec {
    pub items: Vec<SharedString>,
    pub selected_index: usize,
    pub looping: bool,
    pub width: Option<Rems>,
    pub on_select: SharedValueHandler<usize>,
}

pub(crate) struct PickerTriggerSpec<E: IntoElement, F: Fn(&mut Window, &mut App) + 'static> {
    pub id: ElementId,
    pub columns: Vec<(SharedString, Option<Rems>)>,
    pub has_value: bool,
    pub min_width: Rems,
    pub max_width: Rems,
    pub corner_radius: AbsoluteLength,
    pub disabled: bool,
    pub bounds_tracker: E,
    pub on_click: F,
}

pub(crate) fn step_picker_index(
    current: usize,
    delta: isize,
    len: usize,
    looping: bool,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if looping {
        let next = (current as isize + delta).rem_euclid(len as isize) as usize;
        (next != current).then_some(next)
    } else {
        let next = (current as isize + delta).clamp(0, (len - 1) as isize) as usize;
        (next != current).then_some(next)
    }
}

pub(crate) fn picker_trigger_button<E: IntoElement, F: Fn(&mut Window, &mut App) + 'static>(
    spec: PickerTriggerSpec<E, F>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let PickerTriggerSpec {
        id,
        columns,
        has_value,
        min_width,
        max_width,
        corner_radius,
        disabled,
        bounds_tracker,
        on_click,
    } = spec;
    let (ptr_state, ptr) = use_pointer_state(id.with_suffix("ptr"), disabled, window, cx);
    let hover_p = use_bool_transition(
        id.with_suffix("hover"),
        ptr.is_hot(),
        (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
        window,
        cx,
    );

    let theme = cx.global::<AppTheme>();
    let c1: Hsla = theme.colors.control_color_1().into();
    let c2: Hsla = theme.colors.control_color_2().into();
    let c3: Hsla = theme.colors.control_color_3().into();
    let border_color = theme.colors.control_border_color();
    let text_color = if disabled || !has_value {
        theme.colors.text_color_3()
    } else {
        theme.colors.text_color_1()
    };

    let bg = if ptr.pressed {
        c3
    } else {
        lerp_color(c1, c2, hover_p)
    };

    let mut row = h_stack().w_full().h_full().items_center();
    let total = columns.len();
    for (idx, (label, col_width)) in columns.into_iter().enumerate() {
        if idx > 0 {
            row = row.child(divider_v(cx));
        }
        let cell = div()
            .h_full()
            .flex()
            .items_center()
            .px(spx(10.0))
            .text_size(FONT_SIZE)
            .text_color(text_color)
            .overflow_hidden()
            .whitespace_nowrap()
            .when_some(col_width, |el, w| el.w(w))
            .when(col_width.is_none(), |el| el.flex_1())
            .when(total == 1, |el| el.justify_start())
            .child(label);
        row = row.child(cell);
    }

    div()
        .id(id.clone())
        .relative()
        .flex()
        .items_center()
        .min_w(min_width)
        .max_w(max_width)
        .h(spx(32.0))
        .rounded(corner_radius)
        .bg(bg)
        .border_1()
        .border_color(border_color)
        .disabled_style(disabled)
        .child(bounds_tracker)
        .child(row)
        .when(!disabled, |el| {
            el.cursor_pointer()
                .track_pointer(&ptr_state)
                .with_ripple(id.with_suffix("ripple"), RippleConfig::new(c3), window, cx)
                .on_click(move |_, window, cx| on_click(window, cx))
        })
}

pub(crate) fn picker_popup_shell(
    id: ElementId,
    width: Rems,
    columns: Vec<PickerColumnSpec>,
    on_accept: impl Fn(&mut Window, &mut App) + 'static,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let accent = *cx.global::<SystemAccent>();
    let highlight_bg = Hsla::from(accent.light_2);
    let highlight_fg = Hsla::from(accent.light_2_foreground);
    let wheel_height = spx(PICKER_ROW_HEIGHT * PICKER_VISIBLE_ROWS as f32);
    let center_offset = spx(PICKER_ROW_HEIGHT * ((PICKER_VISIBLE_ROWS / 2) as f32));

    let highlight_band = div()
        .absolute()
        .left(spx(4.0))
        .right(spx(4.0))
        .top(center_offset)
        .h(spx(PICKER_ROW_HEIGHT))
        .rounded(CONTROL_CORNER_RADIUS)
        .bg(highlight_bg);

    let mut cols_row = h_stack().w_full().h(wheel_height).relative().child(highlight_band);
    for (col_idx, col) in columns.into_iter().enumerate() {
        if col_idx > 0 {
            cols_row = cols_row.child(divider_v(cx));
        }
        cols_row = cols_row.child(render_wheel_column(
            id.with_suffix("col").with_index(col_idx),
            col,
            highlight_fg,
            window,
            cx,
        ));
    }

    let accept_btn = render_footer_icon_btn(
        id.with_suffix("accept"),
        PleasantIcon::CHECK.view().size(spx(14.0)),
        on_accept,
        window,
        cx,
    );
    let dismiss_btn = render_footer_icon_btn(
        id.with_suffix("dismiss"),
        PleasantIcon::CLOSE.view().size(spx(12.0)),
        on_dismiss,
        window,
        cx,
    );

    let footer = h_stack()
        .w_full()
        .h(spx(40.0))
        .p(spx(2.0))
        .gap(spx(2.0))
        .child(accept_btn)
        .child(dismiss_btn);

    v_stack()
        .w(width)
        .max_h(spx(398.0))
        .overflow_hidden()
        .child(cols_row)
        .child(divider_h(cx))
        .child(footer)
}

fn render_wheel_column(
    col_id: ElementId,
    col: PickerColumnSpec,
    highlight_fg: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let len = col.items.len();
    let (ptr_state, ptr) = use_pointer_state(col_id.with_suffix("ptr"), false, window, cx);
    let show_arrows = ptr.is_hot();

    let (c2, c3, text_primary, surface_bg, border_color): (Hsla, Hsla, Hsla, Hsla, Hsla) = {
        let theme = cx.global::<AppTheme>();
        (
            theme.colors.control_color_2().into(),
            theme.colors.control_color_3().into(),
            theme.colors.text_color_1().into(),
            theme.colors.background_color_1().into(),
            theme.colors.control_border_color().into(),
        )
    };

    let half = (PICKER_VISIBLE_ROWS / 2) as isize;
    let mut rows = Vec::with_capacity(PICKER_VISIBLE_ROWS);

    for slot in 0..PICKER_VISIBLE_ROWS {
        let offset = slot as isize - half;
        let resolved_idx = if len == 0 {
            None
        } else if col.looping {
            Some((col.selected_index as isize + offset).rem_euclid(len as isize) as usize)
        } else {
            let candidate = col.selected_index as isize + offset;
            if candidate >= 0 && candidate < len as isize {
                Some(candidate as usize)
            } else {
                None
            }
        };

        let is_center = offset == 0;
        let row_id = col_id.with_suffix("row").with_index(slot);

        let row = if let Some(item_idx) = resolved_idx {
            let (row_ptr_state, row_ptr) =
                use_pointer_state(row_id.with_suffix("ptr"), false, window, cx);
            let on_click_cb = col.on_select.clone();
            let row_bg = if is_center {
                Hsla::transparent_black()
            } else if row_ptr.pressed {
                c3
            } else if row_ptr.hovered {
                c2
            } else {
                Hsla::transparent_black()
            };

            div()
                .id(row_id)
                .w_full()
                .h(spx(PICKER_ROW_HEIGHT))
                .px(spx(6.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(CONTROL_CORNER_RADIUS)
                .bg(row_bg)
                .text_size(FONT_SIZE)
                .font_weight(if is_center {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if is_center { highlight_fg } else { text_primary })
                .cursor_pointer()
                .track_pointer(&row_ptr_state)
                .on_click(move |_, window, cx| on_click_cb(item_idx, window, cx))
                .child(col.items[item_idx].clone())
                .into_any_element()
        } else {
            div().w_full().h(spx(PICKER_ROW_HEIGHT)).into_any_element()
        };

        rows.push(row);
    }

    let cur_index_state =
        window.use_keyed_state(col_id.with_suffix("cur-idx"), cx, |_, _| col.selected_index);
    if *cur_index_state.read(cx) != col.selected_index {
        cur_index_state.update(cx, |idx, _| *idx = col.selected_index);
    }

    let wheel_on_select = col.on_select.clone();
    let wheel_idx_state = cur_index_state.clone();
    let wheel_looping = col.looping;

    let up_cb = col.on_select.clone();
    let down_cb = col.on_select;
    let up_idx_state = cur_index_state.clone();
    let down_idx_state = cur_index_state;

    let mut container = div()
        .id(col_id.clone())
        .relative()
        .h_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .when_some(col.width, |el, w| el.w(w))
        .when(col.width.is_none(), |el| el.flex_1())
        .track_pointer(&ptr_state)
        .on_scroll(move |event, window, cx| {
            let delta = event.delta.pixel_delta(window.line_height());
            let dy = f32::from(delta.y);
            if dy.abs() < 1.0 {
                return;
            }
            let step = if dy > 0.0 { -1 } else { 1 };
            let cur = *wheel_idx_state.read(cx);
            if let Some(next) = step_picker_index(cur, step, len, wheel_looping) {
                cx.stop_propagation();
                wheel_on_select(next, window, cx);
            }
        })
        .children(rows);

    if show_arrows {
        let up_disabled = step_picker_index(col.selected_index, -1, len, col.looping).is_none();
        let down_disabled = step_picker_index(col.selected_index, 1, len, col.looping).is_none();

        let up_btn = render_step_arrow(
            col_id.with_suffix("up"),
            180.0,
            up_disabled,
            surface_bg,
            border_color,
            text_primary,
            move |window, cx| {
                let cur = *up_idx_state.read(cx);
                if let Some(next) = step_picker_index(cur, -1, len, col.looping) {
                    up_cb(next, window, cx);
                }
            },
        );
        let down_btn = render_step_arrow(
            col_id.with_suffix("down"),
            0.0,
            down_disabled,
            surface_bg,
            border_color,
            text_primary,
            move |window, cx| {
                let cur = *down_idx_state.read(cx);
                if let Some(next) = step_picker_index(cur, 1, len, col.looping) {
                    down_cb(next, window, cx);
                }
            },
        );

        container = container
            .child(div().absolute().top(spx(2.0)).left(spx(2.0)).right(spx(2.0)).child(up_btn))
            .child(
                div()
                    .absolute()
                    .bottom(spx(2.0))
                    .left(spx(2.0))
                    .right(spx(2.0))
                    .child(down_btn),
            );
    }

    container
}

#[allow(clippy::too_many_arguments)]
fn render_step_arrow(
    id: ElementId,
    rotate_deg: f32,
    disabled: bool,
    surface_bg: Hsla,
    border_color: Hsla,
    fg: Hsla,
    on_step: impl Fn(&mut Window, &mut App) + 'static,
) -> PleasantRepeatButton {
    PleasantRepeatButton::new(id)
        .delay(Duration::from_millis(260))
        .interval(Duration::from_millis(70))
        .disabled(disabled)
        .on_click(move |window, cx| on_step(window, cx))
        .w_full()
        .h(spx(STEP_BTN_HEIGHT))
        .rounded(CONTROL_CORNER_RADIUS)
        .bg(surface_bg)
        .border_1()
        .border_color(border_color)
        .child(
            center().size_full().child(
                PleasantIcon::CHEVRON_DOWN
                    .view()
                    .size(spx(10.0))
                    .color(fg)
                    .rotate_deg(rotate_deg),
            ),
        )
}

fn render_footer_icon_btn(
    id: ElementId,
    icon: crate::icons::PleasantIconView,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let (ptr_state, ptr) = use_pointer_state(id.with_suffix("ptr"), false, window, cx);
    let spec = PleasantButtonKind::AppBar.resolve_spec(cx);
    let hover_p = use_bool_transition(
        id.with_suffix("hover"),
        ptr.is_hot(),
        (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
        window,
        cx,
    );
    let bg = if ptr.pressed {
        spec.bg_hover
    } else {
        lerp_color(spec.bg_base, spec.bg_hover, hover_p)
    };

    div()
        .id(id.clone())
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(CONTROL_CORNER_RADIUS)
        .bg(bg)
        .cursor_pointer()
        .track_pointer(&ptr_state)
        .with_ripple(id.with_suffix("ripple"), RippleConfig::new(spec.ripple_color), window, cx)
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(icon.color(spec.fg_base))
}

#[cfg(test)]
mod tests {
    use super::step_picker_index;

    #[test]
    fn step_picker_index_wraps_or_clamps_properly() {
        assert_eq!(step_picker_index(0, -1, 12, true), Some(11));
        assert_eq!(step_picker_index(11, 1, 12, true), Some(0));
        assert_eq!(step_picker_index(0, -1, 2, false), None);
        assert_eq!(step_picker_index(1, 1, 2, false), None);
        assert_eq!(step_picker_index(0, 1, 2, false), Some(1));
        assert_eq!(step_picker_index(0, 1, 0, true), None);
    }
}
