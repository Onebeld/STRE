use std::f32::consts::PI;
use std::time::Duration;

use gpui_kit::component::Icon;
use gpui_kit::*;
use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::effects::smooth::SmoothCollapse;
use crate::icons::PleasantIcon;
use crate::theme::AppTheme;
use crate::utils::elements::ElementIdExt;
use crate::utils::style::SurfaceStyle;
use crate::utils::transition::{use_bool_transition, TransitionSpec, use_transition, PleasantEasing};

const HOVER_DURATION: Duration = Duration::from_millis(100);
const EXPAND_DURATION: Duration = Duration::from_millis(175);
const COLLAPSE_DURATION: Duration = Duration::from_millis(75);
const DEFAULT_CORNER_RADIUS: f32 = 8.0;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type ToggleHandler = Box<dyn Fn(bool, &mut Window, &mut App) + 'static>;

#[derive(Default)]
struct OptionsItemState {
    is_hovered: bool,
    is_expanded: bool,
}

#[derive(IntoElement)]
pub struct OptionsDisplayItem {
    id: ElementId,
    header: SharedString,
    description: Option<SharedString>,
    icon: Option<Icon>,
    action_button: Option<AnyElement>,
    content: Option<AnyElement>,
    navigates: bool,
    expands: bool,
    default_expanded: bool,
    corner_radius: Pixels,
    on_click: Option<ClickHandler>,
    on_toggle: Option<ToggleHandler>,
    style: StyleRefinement,
}

impl OptionsDisplayItem {
    pub fn new(id: impl Into<ElementId>, header: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            description: None,
            icon: None,
            action_button: None,
            content: None,
            navigates: false,
            expands: false,
            default_expanded: false,
            corner_radius: px(DEFAULT_CORNER_RADIUS),
            on_click: None,
            on_toggle: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        let text = description.into();
        if !text.is_empty() {
            self.description = Some(text);
        }
        self
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn action_button(mut self, element: impl IntoElement) -> Self {
        self.action_button = Some(element.into_any_element());
        self
    }

    pub fn content(mut self, element: impl IntoElement) -> Self {
        self.content = Some(element.into_any_element());
        self
    }

    pub fn navigates(mut self, navigates: bool) -> Self {
        self.navigates = navigates;
        self
    }

    pub fn expands(mut self, expands: bool) -> Self {
        self.expands = expands;
        self
    }

    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    pub fn corner_radius(mut self, radius: Pixels) -> Self {
        self.corner_radius = radius;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl Styled for OptionsDisplayItem {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for OptionsDisplayItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let bg_normal: Hsla = theme.colors.control_color_1().into();
        let bg_hover: Hsla = theme.colors.control_color_2().into();
        let ripple_color: Hsla = theme.colors.control_color_3().into();
        let text_primary: Hsla = theme.colors.text_color_1().into();
        let text_secondary: Hsla = theme.colors.text_color_2().into();

        let mut root_style = self.style;
        let surface_style = SurfaceStyle::take_keeping_root_corners(&mut root_style, self.corner_radius);
        let header_min_h = root_style.min_size.height.take();

        let default_expanded = self.default_expanded;
        let state = window.use_keyed_state((self.id.clone(), "options-item-state"), cx, |_, _| {
            OptionsItemState {
                is_hovered: false,
                is_expanded: default_expanded,
            }
        });

        let (is_hovered, is_expanded) = {
            let s = state.read(cx);
            (s.is_hovered, self.expands && s.is_expanded)
        };

        let header_bg = use_transition(
            (self.id.clone(), "options-hover"),
            if is_hovered { bg_hover } else { bg_normal },
            (HOVER_DURATION, PleasantEasing::EaseOut),
            window,
            cx,
        );

        let expand_progress = if self.expands {
            use_bool_transition(
                (self.id.clone(), "options-expand"),
                is_expanded,
                (EXPAND_DURATION, PleasantEasing::EaseOut),
                window,
                cx,
            )
        } else {
            0.0
        };

        let show_expanded = self.expands && self.content.is_some() && expand_progress > 0.01;
        let is_interactive = self.navigates || self.expands || self.on_click.is_some();

        let hover_state = state.clone();
        let click_state = state.clone();
        let expands = self.expands;
        let on_click = self.on_click;
        let on_toggle = self.on_toggle;

        let mut header_row = div()
            .id((self.id.clone(), "header"))
            .flex()
            .items_center()
            .w_full()
            .min_h(px(69.0))
            .px(px(12.0))
            .py(px(5.0))
            .bg(header_bg)
            .when(show_expanded, |this| this.rounded_t(self.corner_radius))
            .when(!show_expanded, |this| this.rounded(self.corner_radius))
            .when(is_interactive, |this| this.cursor_pointer())
            .on_hover(move |&hovered, _window, cx| {
                hover_state.update(cx, |s, cx| {
                    if s.is_hovered != hovered {
                        s.is_hovered = hovered;
                        cx.notify();
                    }
                });
            })
            .on_click(move |ev, window, cx| {
                if expands {
                    let next = click_state.update(cx, |s, cx| {
                        s.is_expanded = !s.is_expanded;
                        cx.notify();
                        s.is_expanded
                    });
                    if let Some(ref cb) = on_toggle {
                        cb(next, window, cx);
                    }
                }
                if let Some(ref cb) = on_click {
                    cb(ev, window, cx);
                }
            })
            .when_some(self.icon, |this, icon| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(24.0))
                        .h(px(24.0))
                        .ml(px(8.0))
                        .mr(px(14.0))
                        .my(px(4.0))
                        .text_color(text_primary)
                        .child(icon.size(px(24.0))),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_1()
                    .min_w_0()
                    .ml(px(6.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_medium()
                            .text_color(text_primary)
                            .child(self.header),
                    )
                    .when_some(self.description, |this, desc| {
                        this.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(text_secondary)
                                .child(desc),
                        )
                    }),
            )
            .when_some(self.action_button, |this, action| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .m(px(4.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(action),
                )
            })
            .when(self.expands || self.navigates, |this| {
                let angle_rad = if self.expands {
                    let expand_progress = use_bool_transition(
                        self.id.with_suffix("expand"),
                        is_expanded,
                        TransitionSpec::new(EXPAND_DURATION)
                            .with_easing(PleasantEasing::EaseOut)
                            .with_reverse((COLLAPSE_DURATION, PleasantEasing::EaseOut)),
                        window,
                        cx,
                    );
                    expand_progress * PI
                } else {
                    -PI * 0.5
                };

                this.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(16.0))
                        .h(px(16.0))
                        .ml(px(11.0))
                        .mr(px(8.0))
                        .child(chevron_icon(angle_rad, text_secondary)),
                )
            });

        let header_corners = if show_expanded {
            surface_style.corners.top_only()
        } else {
            surface_style.corners
        };
        surface_style.apply_with_corners(&mut header_row, header_corners);
        if let Some(min_h) = header_min_h {
            header_row.style().min_size.height = Some(min_h);
        }

        header_row = header_row.with_ripple(
            (self.id.clone(), "ripple"),
            RippleConfig::new(ripple_color),
            window,
            cx,
        );

        let mut root = div()
            .flex()
            .flex_col()
            .w_full()
            .child(header_row)
            .when(self.expands, |this| {
                this.when_some(self.content, |this, content| {
                    let bottom_corners = surface_style.corners.bottom_only();
                    let mut inner = div()
                        .w_full()
                        .p(px(12.0))
                        .bg(bg_normal)
                        .child(content);
                    surface_style.apply_with_corners(&mut inner, bottom_corners);

                    let mut collapse = SmoothCollapse::new((self.id.clone(), "collapse"), is_expanded)
                        .transition(
                            TransitionSpec::new(EXPAND_DURATION)
                                .with_easing(PleasantEasing::EaseOut)
                                .with_reverse((COLLAPSE_DURATION, PleasantEasing::EaseOut)),
                        )
                        .child(div().pt(px(2.0)).w_full().child(inner));
                    bottom_corners.apply_to(&mut collapse);

                    this.child(collapse)
                })
            });

        root.style().refine(&root_style);
        root
    }
}

fn chevron_icon(angle_rad: f32, color: Hsla) -> impl IntoElement {
    PleasantIcon::CHEVRON_DOWN
        .into_icon()
        .size(px(18.0))
        .text_color(color)
        .rotate(radians(angle_rad))
}