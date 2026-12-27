//! Modal content dialog ([`ContentDialog`]) with typed async completion ([`DialogResultFuture`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::button::PleasantButton;
//! use pleasant_gpui::controls::overlay::content_dialog::ContentDialog;
//!
//! # fn open_confirm(window: &mut Window, cx: &mut App) {
//! let _future = ContentDialog::<bool>::new()
//!     .content(|_handle, _window, _cx| "Proceed with changes?")
//!     .bottom_panel(|handle, _window, _cx| {
//!         let handle = handle.clone();
//!         PleasantButton::new("ok-btn")
//!             .accent()
//!             .label("OK")
//!             .on_click(move |_, window, cx| handle.close(true, window, cx))
//!     })
//!     .show(window, cx);
//! # }
//! ```

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context as TaskContext, Poll};
use std::time::{Duration};

use futures_channel::oneshot;
use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{CONTROL_CORNER_RADIUS, FAST_TRANSITION};
use crate::controls::overlay::{OverlayId, PleasantOverlayHost};
use crate::effects::shadow::ShadowPreset;
use crate::{impl_corner_radius, impl_styled};
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::interactive::InteractiveExt;
use crate::utils::layout::center;
use crate::utils::rem_scale::{spx, window_rem_scale, RemScale};
use crate::utils::style::{CornerRadiusExt, ResolvedCorners};
use crate::utils::transition::{DirectionalSpec, PleasantEasing, PleasantTransition, TransitionSpec};

const DEFAULT_OPEN_DURATION: Duration = Duration::from_millis(200);
const DEFAULT_MIN_WIDTH: Rems = spx(300.0);
const DEFAULT_MARGIN: Rems = spx(40.0);
const DEFAULT_BOTTOM_PANEL_HEIGHT: Rems = spx(80.0);

const BACKDROP_ALPHA: f32 = 0x3A as f32 / 255.0;

type DialogElementBuilder<T> = Rc<dyn Fn(&DialogHandle<T>, &mut Window, &mut App) -> AnyElement>;
type DialogViewFactory<T> = Box<dyn FnOnce(DialogHandle<T>, &mut Window, &mut App) -> AnyView>;
type CanClosePredicate<T> = Box<dyn Fn(Option<&T>, &mut Window, &mut App) -> bool>;
type OnOpenHandler = Box<dyn FnOnce(&mut Window, &mut App)>;
type OnCloseHandler<T> = Box<dyn FnOnce(Option<T>, &mut Window, &mut App)>;
type DialogKeyDownHandler<T> = Box<dyn Fn(&DialogHandle<T>, &KeyDownEvent, &mut Window, &mut App)>;

enum DialogContentSource<T: 'static> {
    None,
    Builder(DialogElementBuilder<T>),
    ViewFactory(DialogViewFactory<T>),
}

enum ResolvedContent<T: 'static> {
    None,
    Builder(DialogElementBuilder<T>),
    View(AnyView),
}

enum CloseDelivery<T> {
    None,
    Oneshot(oneshot::Sender<Option<T>>),
    Callback(OnCloseHandler<T>),
}

/// Future resolving to `Some(result)` when closed with a value, or `None` when dismissed.
pub struct DialogResultFuture<T> {
    rx: oneshot::Receiver<Option<T>>,
}

impl<T> Future for DialogResultFuture<T> {
    type Output = Option<T>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        match Pin::new(&mut self.rx).poll(cx) {
            Poll::Ready(Ok(value)) => Poll::Ready(value),
            Poll::Ready(Err(_)) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }
}

/// Weak handle allowing dialog content buttons to close or dismiss the owning [`ContentDialog`].
pub struct DialogHandle<T: 'static = ()> {
    view: WeakEntity<ContentDialogView<T>>,
}

impl<T: 'static> Clone for DialogHandle<T> {
    fn clone(&self) -> Self {
        Self {
            view: self.view.clone(),
        }
    }
}

impl<T: 'static> DialogHandle<T> {
    pub fn close(&self, result: T, window: &mut Window, cx: &mut App) {
        if let Some(view) = self.view.upgrade() {
            view.update(cx, |v, cx| v.request_close(Some(result), false, window, cx));
        }
    }

    pub fn dismiss(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = self.view.upgrade() {
            view.update(cx, |v, cx| v.request_close(None, false, window, cx));
        }
    }

    pub fn force_close(&self, result: Option<T>, window: &mut Window, cx: &mut App) {
        if let Some(view) = self.view.upgrade() {
            view.update(cx, |v, cx| v.request_close(result, true, window, cx));
        }
    }

    pub fn is_closing(&self, cx: &App) -> bool {
        self.view
            .upgrade()
            .is_some_and(|view| view.read(cx).is_closing())
    }
}

/// Modal dialog card rendered inside [`PleasantOverlayHost`].
pub struct ContentDialog<T: 'static = ()> {
    content: DialogContentSource<T>,
    bottom_panel: Option<DialogElementBuilder<T>>,
    bottom_panel_height: Option<Length>,
    min_width: Length,
    max_width: Option<Length>,
    min_height: Option<Length>,
    max_height: Option<Length>,
    margin: DefiniteLength,
    corner_radius: AbsoluteLength,
    shadow: ShadowPreset,
    transition: DirectionalSpec,
    close_on_escape: bool,
    close_on_backdrop_click: bool,
    initial_focus: Option<FocusHandle>,
    can_close: Option<CanClosePredicate<T>>,
    on_open: Option<OnOpenHandler>,
    on_close: Option<OnCloseHandler<T>>,
    on_key_down: Option<DialogKeyDownHandler<T>>,
    style: StyleRefinement,
}

impl<T: 'static> Default for ContentDialog<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: 'static> ContentDialog<T> {
    pub fn new() -> Self {
        let transition = TransitionSpec::new(DEFAULT_OPEN_DURATION)
            .with_easing(PleasantEasing::EaseOutCubic)
            .with_reverse((FAST_TRANSITION, PleasantEasing::Linear));

        Self {
            content: DialogContentSource::None,
            bottom_panel: None,
            bottom_panel_height: Some(DEFAULT_BOTTOM_PANEL_HEIGHT.into()),
            min_width: DEFAULT_MIN_WIDTH.into(),
            max_width: None,
            min_height: None,
            max_height: None,
            margin: DEFAULT_MARGIN.into(),
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            shadow: ShadowPreset::MODAL,
            transition,
            close_on_escape: true,
            close_on_backdrop_click: false,
            initial_focus: None,
            can_close: None,
            on_open: None,
            on_close: None,
            on_key_down: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn content<E: IntoElement>(
        mut self,
        builder: impl Fn(&DialogHandle<T>, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = DialogContentSource::Builder(Rc::new(move |handle, window, cx| {
            builder(handle, window, cx).into_any_element()
        }));
        self
    }

    pub fn content_view<V: Render + 'static>(
        mut self,
        factory: impl FnOnce(DialogHandle<T>, &mut Window, &mut App) -> Entity<V> + 'static,
    ) -> Self {
        self.content = DialogContentSource::ViewFactory(Box::new(move |handle, window, cx| {
            factory(handle, window, cx).into()
        }));
        self
    }

    pub fn bottom_panel<E: IntoElement>(
        mut self,
        builder: impl Fn(&DialogHandle<T>, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.bottom_panel = Some(Rc::new(move |handle, window, cx| {
            builder(handle, window, cx).into_any_element()
        }));
        self
    }

    pub fn bottom_panel_height(mut self, height: impl Into<Length>) -> Self {
        self.bottom_panel_height = Some(height.into());
        self
    }

    pub fn bottom_panel_auto_height(mut self) -> Self {
        self.bottom_panel_height = None;
        self
    }

    pub fn min_width(mut self, width: impl Into<Length>) -> Self {
        self.min_width = width.into();
        self
    }

    pub fn max_width(mut self, width: impl Into<Length>) -> Self {
        self.max_width = Some(width.into());
        self
    }

    pub fn min_height(mut self, height: impl Into<Length>) -> Self {
        self.min_height = Some(height.into());
        self
    }

    pub fn max_height(mut self, height: impl Into<Length>) -> Self {
        self.max_height = Some(height.into());
        self
    }

    pub fn margin(mut self, margin: impl Into<DefiniteLength>) -> Self {
        self.margin = margin.into();
        self
    }

    pub fn shadow(mut self, shadow: ShadowPreset) -> Self {
        self.shadow = shadow;
        self
    }

    pub fn transition(mut self, spec: impl Into<DirectionalSpec>) -> Self {
        self.transition = spec.into();
        self
    }

    pub fn open_duration(mut self, duration: Duration) -> Self {
        self.transition.enter.duration = duration;
        self
    }

    pub fn close_duration(mut self, duration: Duration) -> Self {
        self.transition.exit.duration = duration;
        self
    }

    pub fn close_on_escape(mut self, enabled: bool) -> Self {
        self.close_on_escape = enabled;
        self
    }

    pub fn close_on_backdrop_click(mut self, enabled: bool) -> Self {
        self.close_on_backdrop_click = enabled;
        self
    }

    pub fn initial_focus(mut self, handle: FocusHandle) -> Self {
        self.initial_focus = Some(handle);
        self
    }

    pub fn can_close(
        mut self,
        predicate: impl Fn(Option<&T>, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.can_close = Some(Box::new(predicate));
        self
    }

    pub fn on_open(mut self, handler: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Box::new(handler));
        self
    }

    pub fn on_key_down(
        mut self,
        handler: impl Fn(&DialogHandle<T>, &KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_key_down = Some(Box::new(handler));
        self
    }

    pub fn on_close(
        mut self,
        handler: impl FnOnce(Option<T>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Box::new(handler));
        self
    }

    pub fn show(mut self, window: &mut Window, cx: &mut App) -> DialogResultFuture<T> {
        let (tx, rx) = oneshot::channel();
        self.on_close = None;
        self.mount(CloseDelivery::Oneshot(tx), window, cx);
        DialogResultFuture { rx }
    }

    pub fn open(mut self, window: &mut Window, cx: &mut App) {
        let delivery = self
            .on_close
            .take()
            .map_or(CloseDelivery::None, CloseDelivery::Callback);
        self.mount(delivery, window, cx);
    }

    fn mount(self, delivery: CloseDelivery<T>, window: &mut Window, cx: &mut App) {
        let Some(host) = PleasantOverlayHost::for_window(window, cx) else {
            log::error!(
                "ContentDialog: PleasantOverlayHost not found for window {:?}. \
                 Use PleasantWindow or wrap the root in PleasantOverlayRoot.",
                window.window_handle().window_id()
            );
            return;
        };

        let id = OverlayId::next();
        let previous_focus = window.focused(cx);
        let host_weak = host.downgrade();

        let dialog_view = cx.new(|cx| {
            let handle = DialogHandle {
                view: cx.entity().downgrade(),
            };
            let focus_handle = cx.focus_handle();

            let content = match self.content {
                DialogContentSource::None => ResolvedContent::None,
                DialogContentSource::Builder(b) => ResolvedContent::Builder(b),
                DialogContentSource::ViewFactory(factory) => {
                    ResolvedContent::View(factory(handle.clone(), window, cx))
                }
            };

            let focus_target = self.initial_focus.unwrap_or_else(|| focus_handle.clone());
            focus_target.focus(window, cx);

            if let Some(on_open) = self.on_open {
                on_open(window, cx);
            }

            let progress = PleasantTransition::new(0.0_f32, self.transition.enter.duration)
                .with_easing(self.transition.enter.easing);

            ContentDialogView {
                id,
                host: host_weak,
                handle,
                focus_handle,
                previous_focus,
                content,
                bottom_panel: self.bottom_panel,
                bottom_panel_height: self.bottom_panel_height,
                min_width: self.min_width,
                max_width: self.max_width,
                min_height: self.min_height,
                max_height: self.max_height,
                margin: self.margin,
                corner_radius: self.corner_radius,
                shadow: self.shadow,
                transition: self.transition,
                progress,
                last_scale: 0.0,
                closing: false,
                close_on_escape: self.close_on_escape,
                close_on_backdrop_click: self.close_on_backdrop_click,
                on_key_down: self.on_key_down,
                can_close: self.can_close,
                delivery,
                style: self.style,
                removal_scheduled: false,
            }
        });

        host.update(cx, |h, cx| {
            h.push_modal(id, dialog_view.into(), cx);
        });
    }
}

impl_styled!(ContentDialog<T: 'static>);
impl_corner_radius!(ContentDialog<T: 'static>);

pub struct ContentDialogView<T: 'static> {
    id: OverlayId,
    host: WeakEntity<PleasantOverlayHost>,
    handle: DialogHandle<T>,
    focus_handle: FocusHandle,
    previous_focus: Option<FocusHandle>,
    content: ResolvedContent<T>,
    bottom_panel: Option<DialogElementBuilder<T>>,
    bottom_panel_height: Option<Length>,
    min_width: Length,
    max_width: Option<Length>,
    min_height: Option<Length>,
    max_height: Option<Length>,
    margin: DefiniteLength,
    corner_radius: AbsoluteLength,
    shadow: ShadowPreset,
    transition: DirectionalSpec,
    progress: PleasantTransition<f32>,
    last_scale: f32,
    closing: bool,
    close_on_escape: bool,
    close_on_backdrop_click: bool,
    on_key_down: Option<DialogKeyDownHandler<T>>,
    can_close: Option<CanClosePredicate<T>>,
    delivery: CloseDelivery<T>,
    style: StyleRefinement,
    removal_scheduled: bool,
}

impl<T: 'static> ContentDialogView<T> {
    pub fn is_closing(&self) -> bool {
        self.closing
    }

    fn request_close(
        &mut self,
        result: Option<T>,
        ignore_cancel: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closing {
            return;
        }

        if !ignore_cancel
            && let Some(ref can_close) = self.can_close
            && !can_close(result.as_ref(), window, cx)
        {
            return;
        }

        self.closing = true;

        match std::mem::replace(&mut self.delivery, CloseDelivery::None) {
            CloseDelivery::Oneshot(tx) => {
                let _ = tx.send(result);
            }
            CloseDelivery::Callback(cb) => {
                cb(result, window, cx);
            }
            CloseDelivery::None => {}
        }

        if let Some(prev) = self.previous_focus.take() {
            prev.focus(window, cx);
        }

        cx.notify();
    }

    fn schedule_removal(&mut self, cx: &mut Context<Self>) {
        if self.removal_scheduled {
            return;
        }
        self.removal_scheduled = true;
        let host = self.host.clone();
        let id = self.id;
        cx.defer(move |cx| {
            if let Some(host) = host.upgrade() {
                host.update(cx, |h, cx| h.remove_modal(id, cx));
            }
        });
    }
}

impl<T: 'static> Focusable for ContentDialogView<T> {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl<T: 'static> Render for ContentDialogView<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = if self.closing {
            self.transition.exit
        } else {
            self.transition.enter
        };
        let target = if self.closing { 0.0_f32 } else { 1.0_f32 };
        let progress = self
            .progress
            .evaluate_with(target, spec.duration, spec.easing, window);

        if self.closing && progress <= 0.001 {
            self.schedule_removal(cx);
            return Empty.into_any_element();
        }

        let raw_scale = 1.0 + 0.1 * (1.0 - progress);
        let quantized_scale = (raw_scale * 100.0).round() / 100.0;

        if (quantized_scale - self.last_scale).abs() > f32::EPSILON {
            self.last_scale = quantized_scale;
            if let ResolvedContent::View(ref view) = self.content {
                let app: &mut App = cx;
                app.notify(view.entity_id());
            }
        }

        let (card_bg, card_border, card_text, bottom_bg) = {
            let colors = &cx.global::<AppTheme>().colors;
            (
                colors.background_color_1(),
                colors.control_border_color(),
                colors.text_color_1(),
                colors.background_color_2(),
            )
        };
        let is_closing = self.is_closing();
        let backdrop_color = hsla(0.0, 0.0, 0.0, BACKDROP_ALPHA * progress);

        let body_element: Option<AnyElement> = match &self.content {
            ResolvedContent::None => None,
            ResolvedContent::Builder(builder) => Some(builder(&self.handle, window, cx)),
            ResolvedContent::View(view) => Some(view.clone().into_any_element()),
        };

        let bottom_element: Option<AnyElement> = self
            .bottom_panel
            .as_ref()
            .map(|builder| builder(&self.handle, window, cx));

        let viewport = window.viewport_size();
        let base_rem = window.rem_size();
        let scaled_rem = base_rem * quantized_scale;

        let margin_x = resolve_definite_length_to_pixels(self.margin, viewport.width, base_rem);
        let margin_y = resolve_definite_length_to_pixels(self.margin, viewport.height, base_rem);
        let scaled_avail_w = (viewport.width - margin_x * 2.0).max(px(0.0)) * quantized_scale;
        let scaled_avail_h = (viewport.height - margin_y * 2.0).max(px(0.0)) * quantized_scale;

        let scaled_corner_radius = scale_absolute_length(self.corner_radius, quantized_scale);
        let scaled_style = scale_style_refinement(&self.style, quantized_scale);

        let mut card = div()
            .id(("content-dialog-card", self.id.0))
            .relative()
            .flex_shrink_0()
            .opacity(progress)
            .text_role(TextRole::Body)
            .min_w(scale_length(self.min_width, quantized_scale))
            .when_some(self.max_width, |this, w| {
                this.max_w(scale_length(w, quantized_scale))
            })
            .when_some(self.min_height, |this, h| {
                this.min_h(scale_length(h, quantized_scale))
            })
            .when_some(self.max_height, |this, h| {
                this.max_h(scale_length(h, quantized_scale))
            })
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(scaled_corner_radius)
            .bg(card_bg)
            .border_1()
            .border_color(card_border)
            .text_color(card_text)
            .shadow(
                self.shadow
                    .into_box_shadows_scaled(progress, window_rem_scale(window) * quantized_scale),
            )
            .stop_click_propagation()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(body_element),
            )
            .when_some(bottom_element, |this, bottom| {
                let bottom_corners = ResolvedCorners::from_style_adapted(
                    &scaled_style,
                    scaled_corner_radius,
                    px(1.0),
                    scaled_rem,
                )
                .bottom_only();
                this.child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .bg(bottom_bg)
                        .adapt_corners(bottom_corners)
                        .when_some(self.bottom_panel_height, |panel, h| {
                            panel.h(scale_length(h, quantized_scale))
                        })
                        .flex()
                        .items_center()
                        .child(bottom),
                )
            });

        card.style().refine(&scaled_style);

        let effective_max_w = resolve_opt_length_to_pixels(
            card.style().max_size.width,
            viewport.width,
            scaled_rem,
        )
        .map_or(scaled_avail_w, |user_max| scaled_avail_w.min(user_max));

        let effective_max_h = resolve_opt_length_to_pixels(
            card.style().max_size.height,
            viewport.height,
            scaled_rem,
        )
        .map_or(scaled_avail_h, |user_max| scaled_avail_h.min(user_max));

        card = card.max_w(effective_max_w).max_h(effective_max_h);

        let card_element = RemScale::new(quantized_scale, card);

        let close_on_escape = self.close_on_escape;
        let close_on_backdrop = self.close_on_backdrop_click;
        let host_for_esc = self.host.clone();
        let id = self.id;

        center()
            .id(("content-dialog-backdrop", self.id.0))
            .track_focus(&self.focus_handle)
            .key_context("ContentDialog")
            .absolute()
            .inset_0()
            .size_full()
            .bg(backdrop_color)
            .when(!is_closing, |this| this.occlude().cursor_default())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if close_on_backdrop && !is_closing {
                        this.request_close(None, false, window, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if is_closing {
                    return;
                }
                let is_top = host_for_esc
                    .upgrade()
                    .is_some_and(|h| h.read(cx).is_top_modal(id));
                if !is_top {
                    return;
                }

                if let Some(ref handler) = this.on_key_down {
                    let handle = this.handle.clone();
                    handler(&handle, event, window, cx);
                }

                if close_on_escape && !this.is_closing() && event.keystroke.key.as_str() == "escape" {
                    cx.stop_propagation();
                    this.request_close(None, false, window, cx);
                }
            }))
            .child(card_element)
            .into_any_element()
    }
}

/// Scales `Pixels` by `scale` while leaving `Rems` untouched (`RemScale` scales `Rems` via `rem_size`).
fn scale_absolute_length(length: AbsoluteLength, scale: f32) -> AbsoluteLength {
    match length {
        AbsoluteLength::Pixels(px_val) => AbsoluteLength::Pixels(px_val * scale),
        AbsoluteLength::Rems(rem_val) => AbsoluteLength::Rems(rem_val),
    }
}

fn scale_definite_length(length: DefiniteLength, scale: f32) -> DefiniteLength {
    match length {
        DefiniteLength::Absolute(abs) => DefiniteLength::Absolute(scale_absolute_length(abs, scale)),
        DefiniteLength::Fraction(frac) => DefiniteLength::Fraction(frac * scale),
    }
}

fn scale_length(length: Length, scale: f32) -> Length {
    match length {
        Length::Definite(def) => Length::Definite(scale_definite_length(def, scale)),
        Length::Auto => Length::Auto,
    }
}

fn scale_size_lengths(size: &mut SizeRefinement<Length>, scale: f32) {
    size.width = size.width.map(|l| scale_length(l, scale));
    size.height = size.height.map(|l| scale_length(l, scale));
}

fn scale_edges_lengths(edges: &mut EdgesRefinement<Length>, scale: f32) {
    edges.top = edges.top.map(|l| scale_length(l, scale));
    edges.right = edges.right.map(|l| scale_length(l, scale));
    edges.bottom = edges.bottom.map(|l| scale_length(l, scale));
    edges.left = edges.left.map(|l| scale_length(l, scale));
}

fn scale_style_refinement(style: &StyleRefinement, scale: f32) -> StyleRefinement {
    let mut scaled = style.clone();
    if (scale - 1.0).abs() <= f32::EPSILON {
        return scaled;
    }

    scale_size_lengths(&mut scaled.size, scale);
    scale_size_lengths(&mut scaled.min_size, scale);
    scale_size_lengths(&mut scaled.max_size, scale);
    scale_edges_lengths(&mut scaled.inset, scale);
    scale_edges_lengths(&mut scaled.margin, scale);

    scaled.padding.top = scaled.padding.top.map(|l| scale_definite_length(l, scale));
    scaled.padding.right = scaled.padding.right.map(|l| scale_definite_length(l, scale));
    scaled.padding.bottom = scaled.padding.bottom.map(|l| scale_definite_length(l, scale));
    scaled.padding.left = scaled.padding.left.map(|l| scale_definite_length(l, scale));

    scaled.gap.width = scaled.gap.width.map(|l| scale_definite_length(l, scale));
    scaled.gap.height = scaled.gap.height.map(|l| scale_definite_length(l, scale));

    scaled.corner_radii.top_left = scaled.corner_radii.top_left.map(|l| scale_absolute_length(l, scale));
    scaled.corner_radii.top_right = scaled.corner_radii.top_right.map(|l| scale_absolute_length(l, scale));
    scaled.corner_radii.bottom_right = scaled.corner_radii.bottom_right.map(|l| scale_absolute_length(l, scale));
    scaled.corner_radii.bottom_left = scaled.corner_radii.bottom_left.map(|l| scale_absolute_length(l, scale));

    scaled.flex_basis = scaled.flex_basis.map(|l| scale_length(l, scale));

    scaled
}

fn resolve_definite_length_to_pixels(
    length: DefiniteLength,
    container_axis: Pixels,
    rem_size: Pixels,
) -> Pixels {
    match length {
        DefiniteLength::Absolute(abs) => abs.to_pixels(rem_size),
        DefiniteLength::Fraction(frac) => container_axis * frac,
    }
}

fn resolve_opt_length_to_pixels(
    length: Option<Length>,
    container_axis: Pixels,
    rem_size: Pixels,
) -> Option<Pixels> {
    match length? {
        Length::Auto => None,
        Length::Definite(def) => Some(resolve_definite_length_to_pixels(def, container_axis, rem_size)),
    }
}

#[cfg(test)]
mod tests {
    use gpui::{px, relative, size, DefiniteLength, Length, StyleRefinement};

    use super::{
        resolve_definite_length_to_pixels, resolve_opt_length_to_pixels, scale_length,
        scale_style_refinement,
    };
    use crate::utils::rem_scale::spx;

    #[test]
    fn scale_helpers_scale_pixels_and_fractions_without_double_scaling_rems() {
        assert_eq!(scale_length(px(400.0).into(), 1.1), Length::from(px(440.0)));
        assert_eq!(
            scale_length(relative(0.5).into(), 1.1),
            Length::from(relative(0.55))
        );
        assert_eq!(scale_length(spx(300.0).into(), 1.1), Length::from(spx(300.0)));
        assert_eq!(scale_length(Length::Auto, 1.1), Length::Auto);
    }

    #[test]
    fn scale_style_refinement_scales_non_rem_constraints() {
        let mut style = StyleRefinement::default();
        style.size.width = Some(px(500.0).into());
        style.max_size.height = Some(px(300.0).into());
        style.min_size.width = Some(spx(200.0).into());
        style.padding.top = Some(px(20.0).into());

        let scaled = scale_style_refinement(&style, 1.1);
        assert_eq!(scaled.size.width, Some(px(550.0).into()));
        assert_eq!(scaled.max_size.height, Some(px(330.0).into()));
        assert_eq!(scaled.min_size.width, Some(spx(200.0).into()));
        assert_eq!(scaled.padding.top, Some(px(22.0).into()));
    }

    #[test]
    fn viewport_margin_and_user_max_size_both_expand_with_scale() {
        let viewport = size(px(900.0), px(620.0));
        let base_rem = px(16.0);
        let scale = 1.1;
        let scaled_rem = base_rem * scale;
        let margin: DefiniteLength = spx(50.0).into();

        let mx = resolve_definite_length_to_pixels(margin, viewport.width, base_rem);
        let my = resolve_definite_length_to_pixels(margin, viewport.height, base_rem);
        let scaled_avail_w = (viewport.width - mx * 2.0).max(px(0.0)) * scale;
        let scaled_avail_h = (viewport.height - my * 2.0).max(px(0.0)) * scale;

        assert!((f32::from(scaled_avail_w) - 880.0).abs() < 0.01);
        assert!((f32::from(scaled_avail_h) - 572.0).abs() < 0.01);

        let user_max_h = resolve_opt_length_to_pixels(
            Some(scale_length(px(400.0).into(), scale)),
            viewport.height,
            scaled_rem,
        )
        .unwrap();
        let effective_max_h = scaled_avail_h.min(user_max_h);
        assert!((f32::from(effective_max_h) - 440.0).abs() < 0.01);

        let user_max_spx = resolve_opt_length_to_pixels(
            Some(scale_length(spx(700.0).into(), scale)),
            viewport.height,
            scaled_rem,
        )
        .unwrap();
        let effective_clamped_h = scaled_avail_h.min(user_max_spx);
        assert!((f32::from(effective_clamped_h) - 572.0).abs() < 0.01);
    }
}