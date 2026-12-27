//! Window title bar variants ([`TitleBarType`]) and custom Pleasant chrome header.

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::controls::chrome::caption_buttons::PleasantCaptionButtons;
use crate::native::menu::show_windows_system_menu;
use crate::utils::rem_scale::spx;

pub(crate) const MACOS_TRAFFIC_LIGHTS_INSET: Pixels = px(76.0);
const NAV_VIEW_LEFT_OFFSET: Pixels = px(45.0);

/// Chrome title bar height and padding preset passed to [`PleasantWindowOptions`](crate::controls::chrome::PleasantWindowOptions).
///
/// # Example
///
/// ```rust
/// use pleasant_gpui::controls::chrome::title_bar::TitleBarType;
///
/// let bar = TitleBarType::ClassicExtended;
/// assert!(!bar.is_compact());
/// assert!(f32::from(bar.height()) >= 36.0);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TitleBarType {
    /// Standard window title bar (`32px` Windows / `24px` macOS).
    #[default]
    Classic,
    /// Taller title bar (`44px` Windows / `36px` macOS) suitable for tabs or search inputs.
    ClassicExtended,
    /// Extended title bar reserving left offset for a navigation view toggle button.
    NavigationViewClassicExtended,
    /// Compact utility title bar (`27px` Windows / `23px` macOS).
    Compact,
}

impl TitleBarType {
    /// Returns the OS-appropriate title bar height in device-independent [`Pixels`].
    pub fn height(self) -> Pixels {
        let is_macos = cfg!(target_os = "macos");
        match self {
            Self::Classic => {
                if is_macos { px(24.0) } else { px(32.0) }
            }
            Self::ClassicExtended | Self::NavigationViewClassicExtended => {
                if is_macos { px(36.0) } else { px(44.0) }
            }
            Self::Compact => {
                if is_macos { px(23.0) } else { px(27.0) }
            }
        }
    }

    /// Returns `true` for [`TitleBarType::Compact`].
    pub fn is_compact(self) -> bool {
        matches!(self, Self::Compact)
    }

    /// Additional left inset reserved for navigation chrome when applicable.
    pub fn left_offset(self) -> Pixels {
        match self {
            Self::NavigationViewClassicExtended => NAV_VIEW_LEFT_OFFSET,
            _ => px(0.0),
        }
    }
}

#[derive(IntoElement)]
pub(crate) struct PleasantTitleBar {
    id: ElementId,
    title_bar_type: TitleBarType,
    extends_content: bool,
    icon: Option<AnyElement>,
    title: Option<AnyElement>,
    subtitle: Option<SharedString>,
    left_content: Option<AnyElement>,
    center_content: Option<AnyElement>,
    show_minimize: bool,
    show_maximize: bool,
    show_close: bool,
}

impl PleasantTitleBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title_bar_type: TitleBarType::Classic,
            extends_content: false,
            icon: None,
            title: None,
            subtitle: None,
            left_content: None,
            center_content: None,
            show_minimize: true,
            show_maximize: true,
            show_close: true,
        }
    }

    pub fn title_bar_type(mut self, kind: TitleBarType) -> Self {
        self.title_bar_type = kind;
        self
    }

    pub fn extends_content(mut self, extends: bool) -> Self {
        self.extends_content = extends;
        self
    }

    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    pub fn title_element(mut self, element: impl IntoElement) -> Self {
        self.title = Some(element.into_any_element());
        self
    }

    pub fn title(self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.title_element(
            div()
                .text_role(TextRole::Caption)
                .font_weight(FontWeight::MEDIUM)
                .child(text),
        )
    }

    pub fn subtitle(mut self, text: impl Into<SharedString>) -> Self {
        self.subtitle = Some(text.into());
        self
    }

    pub fn left_content(mut self, element: impl IntoElement) -> Self {
        self.left_content = Some(element.into_any_element());
        self
    }

    pub fn center_content(mut self, element: impl IntoElement) -> Self {
        self.center_content = Some(element.into_any_element());
        self
    }

    pub fn show_minimize(mut self, show: bool) -> Self {
        self.show_minimize = show;
        self
    }

    pub fn show_maximize(mut self, show: bool) -> Self {
        self.show_maximize = show;
        self
    }

    pub fn show_close(mut self, show: bool) -> Self {
        self.show_close = show;
        self
    }
}

impl RenderOnce for PleasantTitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let is_active = window.is_window_active();
        
        let height = self.title_bar_type.height();
        let has_title_panel =
            self.icon.is_some() || self.title.is_some() || self.subtitle.is_some();

        let title_panel_ml = if self.title_bar_type.is_compact() {
            spx(0.0)
        } else {
            spx(5.0)
        };

        let left_offset = self.title_bar_type.left_offset();
        let macos_inset = if cfg!(target_os = "macos") {
            MACOS_TRAFFIC_LIGHTS_INSET
        } else {
            px(0.0)
        };

        div()
            .id(self.id.clone())
            .relative()
            .w_full()
            .h(height)
            .pl(left_offset + macos_inset)
            .flex()
            .flex_row()
            .items_stretch()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(
                        div()
                            .id((self.id.clone(), "drag-area"))
                            .absolute()
                            .inset_0()
                            .window_control_area(WindowControlArea::Drag)
                            .on_mouse_down(MouseButton::Left, |event, window, _| {
                                if event.click_count == 2 {
                                    window.titlebar_double_click();
                                }
                            })
                            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                #[cfg(target_os = "windows")]
                                show_windows_system_menu(window, event.position, cx);

                                #[cfg(not(target_os = "windows"))]
                                window.show_window_menu(event.position);
                            }),
                    )
                    .when_some(self.left_content, |this, left| {
                        this.child(div().relative().flex().items_center().h_full().child(left))
                    })
                    .when(has_title_panel, |this| {
                        let inactive_opacity = if is_active { 1.0 } else { 0.7 };
                        this.child(
                            div()
                                .relative()
                                .ml(title_panel_ml)
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(spx(5.0))
                                .when_some(self.icon, |row, icon_src| {
                                    row.child(
                                        div()
                                            .w(spx(16.0))
                                            .h(spx(16.0))
                                            .ml(spx(10.0))
                                            .mr(spx(5.0))
                                            .opacity(inactive_opacity)
                                            .child(icon_src)
                                    )
                                })
                                .when_some(self.title, |row, title_el| {
                                    row.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .text_color(theme.colors.text_color_1())
                                            .opacity(inactive_opacity)
                                            .child(title_el),
                                    )
                                })
                                .when_some(self.subtitle, |row, subtitle| {
                                    row.child(
                                        div()
                                            .ml(spx(3.0))
                                            .text_role(TextRole::Caption)
                                            .text_color(theme.colors.text_color_3())
                                            .child(subtitle),
                                    )
                                }),
                        )
                    })
                    .when_some(self.center_content, |this, center| {
                        this.child(
                            div()
                                .relative()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .flex()
                                .items_center()
                                .child(center),
                        )
                    }),
            )
            .child(
                PleasantCaptionButtons::new((self.id.clone(), "caption-buttons"))
                    .show_minimize(self.show_minimize)
                    .show_maximize(self.show_maximize)
                    .show_close(self.show_close),
            )
    }
}