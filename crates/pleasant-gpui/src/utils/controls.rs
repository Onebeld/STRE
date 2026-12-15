use gpui::Styled;

pub fn grouped_corners<E: Styled>(el: E, index: usize, total: usize) -> E {
    if total <= 1 {
        el
    } else if index == 0 {
        el.rounded_b_none()
    } else if index + 1 == total {
        el.rounded_t_none()
    } else {
        el.rounded_none()
    }
}