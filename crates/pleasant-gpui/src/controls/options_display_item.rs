//! Settings-style option card supporting header, description, icon, action slot, and expansion.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::options_display_item::OptionsDisplayItem;
//! use pleasant_gpui::controls::toggle_switch::PleasantToggleSwitch;
//! use pleasant_gpui::icons::PleasantIcon;
//!
//! let row = OptionsDisplayItem::new("sync-option", "Cloud Sync")
//!     .description("Automatically keep workspace preferences synchronized.")
//!     .icon(PleasantIcon::ALERT_CIRCLE)
//!     .action_button(PleasantToggleSwitch::new("sync-switch").checked(true));
//! # let _ = row;
//! ```

use std::f32::consts::PI;
use std::time::Duration;

use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::constants::{CONTROL_CORNER_RADIUS, NORMAL_TRANSITION};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::effects::smooth::SmoothCollapse;
use crate::icons::{PleasantIcon, PleasantIconView};
use crate::{impl_corner_radius, impl_on_click, impl_styled};
use crate::state_layer::ControlState;
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::callbacks::{ClickHandler, ToggleHandler};
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, InteractiveExt, StatefulInteractiveExt};
use crate::utils::layout::{center, h_stack, v_stack};
use crate::utils::rem_scale::spx;
use crate::utils::style::SurfaceStyle;
use crate::utils::transition::{use_bool_transition, TransitionSpec, use_transition, PleasantEasing};

const EXPAND_DURATION: Duration = Duration::from_millis(175);
const COLLAPSE_DURATION: Duration = Duration::from_millis(75);

/// Display row for settings pages with optional navigation chevron or collapsible details.
#[derive(IntoElement)]
pub struct OptionsDisplayItem {
    id: ElementId,
    header: SharedString,
    description: Option<SharedString>,
    icon: Option<PleasantIconView>,
    action_button: Option<AnyElement>,
    content: Option<AnyElement>,
    navigates: bool,
    expands: bool,
    default_expanded: bool,
    corner_radius: AbsoluteLength,
    on_click: Option<ClickHandler>,
    on_toggle: Option<ToggleHandler>,
    style: StyleRefinement,
}

impl OptionsDisplayItem {
    /// Creates an [`OptionsDisplayItem`] with the given `id` and `header` title.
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
            corner_radius: CONTROL_CORNER_RADIUS.into(),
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

    pub fn icon(mut self, icon: impl Into<PleasantIconView>) -> Self {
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

    pub fn on_toggle(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl_styled!(OptionsDisplayItem);
impl_corner_radius!(OptionsDisplayItem);
impl_on_click!(OptionsDisplayItem);

impl RenderOnce for OptionsDisplayItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.global::<AppTheme>().colors;
        let base = colors.control_color();
        let bg_normal: Hsla = base.into();
        let bg_hover: Hsla = colors.apply_state(base, ControlState::Hover).into();
        let ripple_color: Hsla = colors.state_overlay(base, ControlState::Pressed).into();
        let text_primary: Hsla = colors.text_color_1().into();
        let text_secondary: Hsla = colors.text_color_2().into();

        let mut root_style = self.style;
        let surface_style = SurfaceStyle::take_keeping_root_corners(&mut root_style, self.corner_radius);
        let header_min_h = root_style.min_size.height.take();

        let is_interactive = self.navigates || self.expands || self.on_click.is_some();

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), !is_interactive, window, cx);

        let default_expanded = self.default_expanded;
        let expanded_state =
            window.use_keyed_state(self.id.with_suffix("expanded"), cx, |_, _| default_expanded);
        let is_expanded = self.expands && *expanded_state.read(cx);

        let header_bg = use_transition(
            self.id.with_suffix("hover"),
            if is_interactive && pointer.is_hot() {
                bg_hover
            } else {
                bg_normal
            },
            (NORMAL_TRANSITION, PleasantEasing::EaseOut),
            window,
            cx,
        );

        let expand_spec = TransitionSpec::new(EXPAND_DURATION)
            .with_easing(PleasantEasing::EaseOutExpo)
            .with_reverse((COLLAPSE_DURATION, PleasantEasing::EaseOut));

        let expand_progress = if self.expands {
            use_bool_transition(
                self.id.with_suffix("expand"),
                is_expanded,
                expand_spec,
                window,
                cx,
            )
        } else {
            0.0
        };

        let show_expanded = self.expands && self.content.is_some() && expand_progress > 0.01;

        let expands = self.expands;
        let on_click = self.on_click;
        let on_toggle = self.on_toggle;

        let mut header_row = h_stack()
            .id(self.id.with_suffix("header"))
            .w_full()
            .min_h(spx(69.0))
            .px(spx(12.0))
            .py(spx(5.0))
            .bg(header_bg)
            .when(is_interactive, |this| {
                this.cursor_pointer()
                    .track_pointer(&pointer_state)
                    .on_click(move |ev, window, cx| {
                        if expands {
                            let next = expanded_state.update(cx, |open, cx| {
                                *open = !*open;
                                cx.notify();
                                *open
                            });
                            if let Some(ref cb) = on_toggle {
                                cb(next, window, cx);
                            }
                        }
                        if let Some(ref cb) = on_click {
                            cb(ev, window, cx);
                        }
                    })
            })
            .when_some(self.icon, |this, icon| {
                this.child(
                    center()
                        .size(spx(24.0))
                        .ml(spx(8.0))
                        .mr(spx(14.0))
                        .my(spx(4.0))
                        .text_color(text_primary)
                        .child(icon.size(spx(24.0))),
                )
            })
            .child(
                v_stack()
                    .justify_center()
                    .flex_1()
                    .ml(spx(6.0))
                    .child(
                        div()
                            .text_role(TextRole::BodyStrong)
                            .text_color(text_primary)
                            .child(self.header),
                    )
                    .when_some(self.description, |this, desc| {
                        this.child(
                            div()
                                .text_role(TextRole::Caption)
                                .text_color(text_secondary)
                                .child(desc),
                        )
                    }),
            )
            .when_some(self.action_button, |this, action| {
                this.child(
                    h_stack()
                        .m(spx(4.0))
                        .stop_click_propagation()
                        .child(action),
                )
            })
            .when(self.expands || self.navigates, |this| {
                let angle_rad = if self.expands {
                    expand_progress * PI
                } else {
                    -PI * 0.5
                };

                this.child(
                    center()
                        .size(spx(16.0))
                        .ml(spx(11.0))
                        .mr(spx(8.0))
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

        if is_interactive {
            header_row = header_row.with_ripple(
                self.id.with_suffix("ripple"),
                RippleConfig::new(ripple_color),
                window,
                cx,
            );
        }

        let mut root = v_stack()
            .w_full()
            .child(header_row)
            .when(self.expands, |this| {
                this.when_some(self.content, |this, content| {
                    let bottom_corners = surface_style.corners.bottom_only();
                    let mut inner = div()
                        .w_full()
                        .p(spx(12.0))
                        .bg(bg_normal)
                        .child(content);
                    surface_style.apply_with_corners(&mut inner, bottom_corners);

                    let mut collapse =
                        SmoothCollapse::new(self.id.with_suffix("collapse"), is_expanded)
                            .transition(expand_spec)
                            .child(div().pt(spx(2.0)).w_full().child(inner));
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
        .view()
        .size(spx(18.0))
        .text_color(color)
        .rotate(radians(angle_rad))
}