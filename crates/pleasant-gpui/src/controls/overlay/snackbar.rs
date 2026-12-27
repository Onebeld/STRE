//! Queued floating toast/snackbar notifications ([`PleasantSnackbar`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::overlay::snackbar::{NotificationType, PleasantSnackbar};
//!
//! # fn notify(window: &mut Window, cx: &mut App) {
//! let _handle = PleasantSnackbar::new("Settings saved")
//!     .notification_type(NotificationType::Success)
//!     .show(window, cx);
//! # }
//! ```

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::{FAST_TRANSITION, NORMAL_TRANSITION};
use crate::controls::button::PleasantButton;
use crate::controls::overlay::{OverlayAlignment, OverlayId, PleasantOverlayHost};
use crate::effects::shadow::ShadowPreset;
use crate::icons::PleasantIcon;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::color::ColorExt;
use crate::utils::layout::center;
use crate::utils::rem_scale::{spx, window_rem_scale, RemScaleExt};
use crate::utils::transition::{PleasantEasing, PleasantTransition};

const DEFAULT_DURATION: Duration = Duration::from_secs(3);
const ENTER_DURATION: Duration = Duration::from_millis(200);
const EXPAND_DURATION: Duration = Duration::from_millis(300);

const MIN_PILL_SIZE: f32 = 40.0;
const MAX_SNACKBAR_WIDTH: f32 = 480.0;
const DEFAULT_MARGIN: f32 = 20.0;

type ButtonActionHandler = Box<dyn FnOnce(&mut App)>;
type CustomActionBuilder = Rc<dyn Fn(&SnackbarHandle, &mut Window, &mut App) -> AnyElement>;
type ClosingHandler = Box<dyn Fn(SnackbarCloseReason, &mut Window, &mut App) -> bool>;
type ClosedHandler = Box<dyn FnOnce(SnackbarCloseReason, &mut App)>;

/// Semantic severity category determining icon and accent stripe of [`PleasantSnackbar`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NotificationType {
    #[default]
    Information,
    Success,
    Warning,
    Error,
}

impl NotificationType {
    fn fill_color(self, theme: &AppTheme) -> Rgba {
        match self {
            Self::Information => theme.colors.neutral_color(),
            Self::Success => theme.colors.success_color(),
            Self::Warning => theme.colors.caution_color(),
            Self::Error => theme.colors.critical_color(),
        }
    }

    fn default_icon(self) -> PleasantIcon {
        match self {
            Self::Information => PleasantIcon::ALERT_CIRCLE,
            Self::Success => PleasantIcon::CHECK,
            Self::Warning => PleasantIcon::ALERT_CIRCLE,
            Self::Error => PleasantIcon::ALERT_CIRCLE,
        }
    }
}

/// Reason a [`PleasantSnackbar`] closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnackbarCloseReason {
    Timeout,
    CloseButton,
    UserDismiss,
    Programmatic,
}

/// Handle allowing programmatic dismissal of a queued or visible [`PleasantSnackbar`].
#[derive(Clone)]
pub struct SnackbarHandle {
    id: OverlayId,
    window_id: WindowId,
    view: WeakEntity<PleasantSnackbarView>,
}

impl SnackbarHandle {
    pub fn close(&self, window: &mut Window, cx: &mut App) {
        self.close_with_reason(SnackbarCloseReason::Programmatic, window, cx);
    }

    pub fn dismiss(&self, window: &mut Window, cx: &mut App) {
        self.close_with_reason(SnackbarCloseReason::UserDismiss, window, cx);
    }

    pub fn close_with_reason(
        &self,
        reason: SnackbarCloseReason,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(view) = self.view.upgrade() {
            view.update(cx, |v, cx| v.request_close(reason, None, window, cx));
        } else {
            SnackbarQueueRegistry::cancel_queued(self.window_id, self.id, cx);
        }
    }
}

/// Queued, animated floating notification banner rendered through [`PleasantOverlayHost`].
pub struct PleasantSnackbar {
    message: SharedString,
    title: Option<SharedString>,
    icon: Option<PleasantIcon>,
    notification_type: NotificationType,
    alignment: OverlayAlignment,
    duration: Option<Duration>,
    is_closable: bool,
    dismiss_on_click: bool,
    button_text: Option<SharedString>,
    button_action: Option<ButtonActionHandler>,
    action_button: Option<CustomActionBuilder>,
    on_closing: Option<ClosingHandler>,
    on_closed: Option<ClosedHandler>,
    max_width: f32,
    margin: f32,
}

impl PleasantSnackbar {
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            message: message.into(),
            title: None,
            icon: None,
            notification_type: NotificationType::Information,
            alignment: OverlayAlignment::BottomCenter,
            duration: Some(DEFAULT_DURATION),
            is_closable: false,
            dismiss_on_click: true,
            button_text: None,
            button_action: None,
            action_button: None,
            on_closing: None,
            on_closed: None,
            max_width: MAX_SNACKBAR_WIDTH,
            margin: DEFAULT_MARGIN,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        let title = title.into();
        self.title = (!title.is_empty()).then_some(title);
        self
    }

    pub fn icon(mut self, icon: PleasantIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn notification_type(mut self, kind: NotificationType) -> Self {
        self.notification_type = kind;
        self
    }

    pub fn info(self) -> Self {
        self.notification_type(NotificationType::Information)
    }

    pub fn success(self) -> Self {
        self.notification_type(NotificationType::Success)
    }

    pub fn warning(self) -> Self {
        self.notification_type(NotificationType::Warning)
    }

    pub fn error(self) -> Self {
        self.notification_type(NotificationType::Error)
    }

    pub fn alignment(mut self, alignment: OverlayAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(if duration.is_zero() {
            DEFAULT_DURATION
        } else {
            duration
        });
        self
    }

    pub fn persistent(mut self) -> Self {
        self.duration = None;
        self
    }

    pub fn closable(mut self, closable: bool) -> Self {
        self.is_closable = closable;
        self
    }

    pub fn dismiss_on_click(mut self, enabled: bool) -> Self {
        self.dismiss_on_click = enabled;
        self
    }

    pub fn button(
        mut self,
        text: impl Into<SharedString>,
        action: impl FnOnce(&mut App) + 'static,
    ) -> Self {
        self.button_text = Some(text.into());
        self.button_action = Some(Box::new(action));
        self
    }

    pub fn action_button<E: IntoElement>(
        mut self,
        builder: impl Fn(&SnackbarHandle, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.action_button = Some(Rc::new(move |handle, window, cx| {
            builder(handle, window, cx).into_any_element()
        }));
        self
    }

    pub fn on_closing(
        mut self,
        handler: impl Fn(SnackbarCloseReason, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.on_closing = Some(Box::new(handler));
        self
    }

    pub fn on_closed(
        mut self,
        handler: impl FnOnce(SnackbarCloseReason, &mut App) + 'static,
    ) -> Self {
        self.on_closed = Some(Box::new(handler));
        self
    }

    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = width.max(MIN_PILL_SIZE);
        self
    }

    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    pub fn show(self, window: &Window, cx: &mut App) -> Option<SnackbarHandle> {
        let Some(host) = PleasantOverlayHost::for_window(window, cx) else {
            log::error!(
                "PleasantSnackbar: PleasantOverlayHost not found for window {:?}. \
                 Use PleasantWindow or wrap the root in PleasantOverlayRoot.",
                window.window_handle().window_id()
            );
            return None;
        };

        let window_id = window.window_handle().window_id();
        let id = OverlayId::next();
        let alignment = self.alignment;

        let view = cx.new(|cx| {
            let handle = SnackbarHandle {
                id,
                window_id,
                view: cx.entity().downgrade(),
            };
            PleasantSnackbarView::new(id, window_id, host.downgrade(), handle, self)
        });

        let handle = SnackbarHandle {
            id,
            window_id,
            view: view.downgrade(),
        };

        SnackbarQueueRegistry::enqueue(
            window_id,
            host,
            QueuedSnackbar {
                id,
                alignment,
                view,
            },
            cx,
        );

        Some(handle)
    }
}

struct QueuedSnackbar {
    id: OverlayId,
    alignment: OverlayAlignment,
    view: Entity<PleasantSnackbarView>,
}

struct ActiveSnackbar {
    id: OverlayId,
    floating_id: OverlayId,
}

#[derive(Default)]
struct WindowSnackbarQueue {
    active: Option<ActiveSnackbar>,
    pending: VecDeque<QueuedSnackbar>,
}

#[derive(Default)]
pub(super) struct SnackbarQueueRegistry {
    queues: HashMap<WindowId, WindowSnackbarQueue>,
}

impl Global for SnackbarQueueRegistry {}

impl SnackbarQueueRegistry {
    pub(super) fn clear_window(window_id: WindowId, cx: &mut App) {
        if cx.has_global::<Self>() {
            cx.update_global::<Self, _>(|reg, _| {
                reg.queues.remove(&window_id);
            });
        }
    }
    fn ensure_global(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn enqueue(
        window_id: WindowId,
        host: Entity<PleasantOverlayHost>,
        item: QueuedSnackbar,
        cx: &mut App,
    ) {
        Self::ensure_global(cx);

        let item_to_mount = cx.update_global::<Self, _>(|reg, _| {
            let queue = reg.queues.entry(window_id).or_default();
            if queue.active.is_none() {
                Some(item)
            } else {
                queue.pending.push_back(item);
                None
            }
        });

        if let Some(item) = item_to_mount {
            Self::mount_item(window_id, host, item, cx);
        }
    }

    fn mount_item(
        window_id: WindowId,
        host: Entity<PleasantOverlayHost>,
        item: QueuedSnackbar,
        cx: &mut App,
    ) {
        let floating_id = host.update(cx, |h, cx| {
            h.push_floating(item.alignment, item.view.into(), cx)
        });

        cx.update_global::<Self, _>(|reg, _| {
            let queue = reg.queues.entry(window_id).or_default();
            queue.active = Some(ActiveSnackbar {
                id: item.id,
                floating_id,
            });
        });
    }

    fn finish_active(
        window_id: WindowId,
        id: OverlayId,
        host: WeakEntity<PleasantOverlayHost>,
        cx: &mut App,
    ) {
        if !cx.has_global::<Self>() {
            return;
        }

        let (floating_to_remove, next_item) = cx.update_global::<Self, _>(|reg, _| {
            let Some(queue) = reg.queues.get_mut(&window_id) else {
                return (None, None);
            };
            let removed = match queue.active {
                Some(ref active) if active.id == id => queue.active.take().map(|a| a.floating_id),
                _ => None,
            };
            let next = if queue.active.is_none() {
                queue.pending.pop_front()
            } else {
                None
            };
            if queue.active.is_none() && queue.pending.is_empty() {
                reg.queues.remove(&window_id);
            }
            (removed, next)
        });

        let Some(host) = host.upgrade() else {
            cx.update_global::<Self, _>(|reg, _| {
                reg.queues.remove(&window_id);
            });
            return;
        };

        if let Some(floating_id) = floating_to_remove {
            host.update(cx, |h, cx| h.remove_floating(floating_id, cx));
        }

        if let Some(next) = next_item {
            Self::mount_item(window_id, host, next, cx);
        }
    }

    fn cancel_queued(window_id: WindowId, id: OverlayId, cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        cx.update_global::<Self, _>(|reg, _| {
            if let Some(queue) = reg.queues.get_mut(&window_id) {
                queue.pending.retain(|item| item.id != id);
                if queue.active.is_none() && queue.pending.is_empty() {
                    reg.queues.remove(&window_id);
                }
            }
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SnackbarPhase {
    Measuring,
    Entering,
    Expanding,
    Open,
    Closing,
    Closed,
}

pub struct PleasantSnackbarView {
    id: OverlayId,
    window_id: WindowId,
    host: WeakEntity<PleasantOverlayHost>,
    handle: SnackbarHandle,

    message: SharedString,
    title: Option<SharedString>,
    icon: PleasantIcon,
    notification_type: NotificationType,
    is_closable: bool,
    dismiss_on_click: bool,
    button_text: Option<SharedString>,
    button_action: Option<ButtonActionHandler>,
    action_button: Option<CustomActionBuilder>,
    on_closing: Option<ClosingHandler>,
    on_closed: Option<ClosedHandler>,
    max_width: f32,
    margin: f32,

    phase: SnackbarPhase,
    target_width: f32,
    target_height: f32,
    enter_progress: PleasantTransition<f32>,
    expand_progress: PleasantTransition<f32>,
    content_fade: PleasantTransition<f32>,
    close_progress: PleasantTransition<f32>,

    hovered: bool,
    remaining_duration: Option<Duration>,
    timer_started_at: Option<Instant>,
    timer_generation: u64,

    close_reason: SnackbarCloseReason,
    pending_action: Option<ButtonActionHandler>,
    finish_scheduled: bool,
}

impl PleasantSnackbarView {
    fn new(
        id: OverlayId,
        window_id: WindowId,
        host: WeakEntity<PleasantOverlayHost>,
        handle: SnackbarHandle,
        builder: PleasantSnackbar,
    ) -> Self {
        let icon = builder
            .icon
            .unwrap_or_else(|| builder.notification_type.default_icon());

        Self {
            id,
            window_id,
            host,
            handle,
            message: builder.message,
            title: builder.title,
            icon,
            notification_type: builder.notification_type,
            is_closable: builder.is_closable,
            dismiss_on_click: builder.dismiss_on_click,
            button_text: builder.button_text,
            button_action: builder.button_action,
            action_button: builder.action_button,
            on_closing: builder.on_closing,
            on_closed: builder.on_closed,
            max_width: builder.max_width,
            margin: builder.margin,
            phase: SnackbarPhase::Measuring,
            target_width: MIN_PILL_SIZE,
            target_height: MIN_PILL_SIZE,
            enter_progress: PleasantTransition::new(0.0, ENTER_DURATION)
                .with_easing(PleasantEasing::EaseOutCubic),
            expand_progress: PleasantTransition::new(0.0, EXPAND_DURATION)
                .with_easing(PleasantEasing::EaseInOut),
            content_fade: PleasantTransition::new(0.0, NORMAL_TRANSITION)
                .with_easing(PleasantEasing::EaseOut),
            close_progress: PleasantTransition::new(1.0, FAST_TRANSITION)
                .with_easing(PleasantEasing::Linear),
            hovered: false,
            remaining_duration: builder.duration,
            timer_started_at: None,
            timer_generation: 0,
            close_reason: SnackbarCloseReason::Programmatic,
            pending_action: None,
            finish_scheduled: false,
        }
    }

    fn on_measured(
        &mut self,
        measured: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.phase != SnackbarPhase::Measuring {
            return;
        }
        let rem_scale = window_rem_scale(window);
        self.target_width =
            (f32::from(measured.width) / rem_scale).clamp(MIN_PILL_SIZE, self.max_width);
        self.target_height = (f32::from(measured.height) / rem_scale).max(MIN_PILL_SIZE);
        self.phase = SnackbarPhase::Entering;
        self.enter_progress = PleasantTransition::new(0.0, ENTER_DURATION)
            .with_easing(PleasantEasing::EaseOutCubic);
        cx.notify();
        window.request_animation_frame();
    }

    fn arm_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.phase != SnackbarPhase::Open || self.hovered {
            return;
        }
        let Some(remaining) = self.remaining_duration else {
            return;
        };
        if remaining.is_zero() {
            self.request_close(SnackbarCloseReason::Timeout, None, window, cx);
            return;
        }

        self.timer_generation = self.timer_generation.wrapping_add(1);
        let generation = self.timer_generation;
        self.timer_started_at = Some(Instant::now());

        let entity = cx.entity().downgrade();
        window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(remaining).await;
                let _ = cx.update(|window, cx| {
                    if let Some(view) = entity.upgrade() {
                        view.update(cx, |this, cx| {
                            if this.timer_generation == generation
                                && !this.hovered
                                && this.phase == SnackbarPhase::Open
                            {
                                this.remaining_duration = Some(Duration::ZERO);
                                this.timer_started_at = None;
                                this.request_close(SnackbarCloseReason::Timeout, None, window, cx);
                            }
                        });
                    }
                });
            })
            .detach();
    }

    fn pause_timer(&mut self) {
        self.timer_generation = self.timer_generation.wrapping_add(1);
        if let (Some(started), Some(remaining)) =
            (self.timer_started_at.take(), self.remaining_duration)
        {
            let elapsed = Instant::now().saturating_duration_since(started);
            self.remaining_duration = Some(remaining.saturating_sub(elapsed));
        }
    }

    fn set_hovered(&mut self, hovered: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.hovered == hovered {
            return;
        }
        self.hovered = hovered;
        if self.phase == SnackbarPhase::Open {
            if hovered {
                self.pause_timer();
            } else {
                self.arm_timer(window, cx);
            }
        }
    }

    fn request_close(
        &mut self,
        reason: SnackbarCloseReason,
        action: Option<ButtonActionHandler>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.phase, SnackbarPhase::Closing | SnackbarPhase::Closed) {
            return;
        }

        if let Some(ref on_closing) = self.on_closing
            && !on_closing(reason, window, cx)
        {
            return;
        }

        self.pause_timer();
        self.close_reason = reason;
        self.pending_action = action;
        self.phase = SnackbarPhase::Closing;
        self.close_progress = PleasantTransition::new(1.0, FAST_TRANSITION)
            .with_easing(PleasantEasing::Linear);
        cx.notify();
    }

    fn schedule_finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.finish_scheduled {
            return;
        }
        self.finish_scheduled = true;

        let window_id = self.window_id;
        let id = self.id;
        let host = self.host.clone();
        let reason = self.close_reason;
        let action = self.pending_action.take();
        let on_closed = self.on_closed.take();

        window.request_animation_frame();

        cx.defer(move |cx| {
            if let Some(action) = action {
                action(cx);
            }
            if let Some(on_closed) = on_closed {
                on_closed(reason, cx);
            }
            SnackbarQueueRegistry::finish_active(window_id, id, host, cx);
        });
    }
}

impl Render for PleasantSnackbarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.phase == SnackbarPhase::Closed {
            self.schedule_finish(window, cx);
            return Empty.into_any_element();
        }

        let (pill_opacity, pill_scale, content_opacity, fixed_size) = match self.phase {
            SnackbarPhase::Measuring => (0.0_f32, 1.0_f32, 0.0_f32, None),
            SnackbarPhase::Entering => {
                let p = self.enter_progress.evaluate(1.0, window);
                let scale = 1.5 - 0.5 * p;
                if p >= 0.999 {
                    if self.target_width <= MIN_PILL_SIZE + 0.5
                        && self.target_height <= MIN_PILL_SIZE + 0.5
                    {
                        self.phase = SnackbarPhase::Open;
                        self.content_fade = PleasantTransition::new(0.0, NORMAL_TRANSITION)
                            .with_easing(PleasantEasing::EaseOut);
                        self.arm_timer(window, cx);
                    } else {
                        self.phase = SnackbarPhase::Expanding;
                        self.expand_progress = PleasantTransition::new(0.0, EXPAND_DURATION)
                            .with_easing(PleasantEasing::EaseInOut);
                    }
                    window.request_animation_frame();
                }
                (p, scale, 0.0_f32, Some((MIN_PILL_SIZE, MIN_PILL_SIZE)))
            }
            SnackbarPhase::Expanding => {
                let p = self.expand_progress.evaluate(1.0, window);
                let cur_w = MIN_PILL_SIZE + (self.target_width - MIN_PILL_SIZE) * p;
                let cur_h = MIN_PILL_SIZE + (self.target_height - MIN_PILL_SIZE) * p;
                if p >= 0.999 {
                    self.phase = SnackbarPhase::Open;
                    self.content_fade = PleasantTransition::new(0.0, NORMAL_TRANSITION)
                        .with_easing(PleasantEasing::EaseOut);
                    self.arm_timer(window, cx);
                    window.request_animation_frame();
                }
                (1.0_f32, 1.0_f32, 0.0_f32, Some((cur_w, cur_h)))
            }
            SnackbarPhase::Open => {
                let content_p = self.content_fade.evaluate(1.0, window);
                (1.0_f32, 1.0_f32, content_p, None)
            }
            SnackbarPhase::Closing => {
                let p = self.close_progress.evaluate(0.0, window);
                let scale = 1.0 + 0.1 * (1.0 - p);
                if p <= 0.001 {
                    self.phase = SnackbarPhase::Closed;
                    self.schedule_finish(window, cx);
                    return Empty.into_any_element();
                }
                (p, scale, 1.0_f32, None)
            }
            SnackbarPhase::Closed => return Empty.into_any_element(),
        };

        let theme = cx.global::<AppTheme>().clone();
        let accent = *cx.global::<SystemAccent>();
        let icon_bg = self.notification_type.fill_color(&theme);
        let icon_fg = icon_bg.contrast_foreground();

        let is_measuring = self.phase == SnackbarPhase::Measuring;
        let is_interactive = matches!(
            self.phase,
            SnackbarPhase::Entering | SnackbarPhase::Expanding | SnackbarPhase::Open
        );
        let is_open = self.phase == SnackbarPhase::Open;
        let show_body = matches!(
            self.phase,
            SnackbarPhase::Measuring | SnackbarPhase::Open | SnackbarPhase::Closing
        );
        let has_title = self.title.is_some();

        let action_child: Option<AnyElement> = if let Some(ref builder) = self.action_button {
            Some(builder(&self.handle, window, cx))
        } else {
            self.button_text.as_ref().map(|btn_text| {
                PleasantButton::new(("snackbar-action", self.id.0))
                    .app_bar()
                    .label(btn_text.clone())
                    .rounded_full()
                    .h(spx(28.0))
                    .px(spx(10.0))
                    .text_color(accent.light_3)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let action = this.button_action.take();
                        this.request_close(
                            SnackbarCloseReason::UserDismiss,
                            action,
                            window,
                            cx,
                        );
                    }))
                    .into_any_element()
            })
        };

        let action_element = action_child.map(|child| {
            div()
                .ml(spx(5.0))
                .flex_shrink_0()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(child)
        });

        let close_button = self.is_closable.then(|| {
            div()
                .ml(spx(5.0))
                .flex_shrink_0()
                .opacity(content_opacity)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    PleasantButton::new(("snackbar-close", self.id.0))
                        .close()
                        .icon(
                            PleasantIcon::CLOSE
                                .view()
                                .size(spx(10.0)),
                        )
                        .rounded_full()
                        .size(spx(28.0))
                        .p_0()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.request_close(SnackbarCloseReason::CloseButton, None, window, cx);
                        })),
                )
        });

        let weak_for_measure = cx.entity().downgrade();
        let measure_probe = is_measuring.then(|| {
            canvas(
                move |bounds, window, cx| {
                    if let Some(view) = weak_for_measure.upgrade() {
                        view.update(cx, |this, cx| this.on_measured(bounds.size, window, cx));
                    }
                },
                |_, _, _, _| {},
            )
                .absolute()
                .inset_0()
                .size_full()
        });

        let dismiss_on_click = self.dismiss_on_click;

        let pill = div()
            .id(("pleasant-snackbar", self.id.0))
            .relative()
            .opacity(pill_opacity)
            .text_role(TextRole::Body)
            .text_color(theme.colors.text_color_1())
            .bg(theme.colors.background_color_1())
            .rounded(spx(99.0))
            .p(spx(5.0))
            .overflow_hidden()
            .shadow(
                ShadowPreset::SMALL
                    .into_box_shadows_scaled(pill_opacity, crate::utils::rem_scale::window_rem_scale(window)),
            )
            .flex()
            .flex_row()
            .items_center()
            .map(|this| match fixed_size {
                Some((w, h)) => this.w(spx(w)).h(spx(h)),
                None => this
                    .min_w(spx(MIN_PILL_SIZE))
                    .max_w(spx(self.max_width))
                    .min_h(spx(MIN_PILL_SIZE)),
            })
            .when(is_interactive, |this| {
                this.occlude()
                    .on_hover(cx.listener(|this, &hovered, window, cx| {
                        this.set_hovered(hovered, window, cx);
                    }))
                    .when(dismiss_on_click, |d| {
                        d.cursor_pointer().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.request_close(
                                    SnackbarCloseReason::UserDismiss,
                                    None,
                                    window,
                                    cx,
                                );
                            }),
                        )
                    })
            })
            .children(measure_probe)
            .child(
                center()
                    .size(spx(30.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(icon_bg)
                    .child(
                        self.icon
                            .view()
                            .size(spx(16.0))
                            .text_color(icon_fg),
                    ),
            )
            .when(show_body, |this| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mx(spx(8.0))
                        .opacity(content_opacity)
                        .flex()
                        .flex_row()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .when(has_title, |col| col.justify_start())
                                .when(!has_title, |col| col.justify_center())
                                .when_some(self.title.clone(), |col, title| {
                                    col.child(
                                        div()
                                            .text_size(spx(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .whitespace_nowrap()
                                            .child(title),
                                    )
                                })
                                .child(
                                    div()
                                        .when(!is_open && !is_measuring, |msg| msg.whitespace_nowrap())
                                        .child(self.message.clone()),
                                ),
                        )
                        .children(action_element),
                )
                    .children(close_button)
            });

        div()
            .p(spx(self.margin))
            .child(pill.rem_scale(pill_scale))
            .into_any_element()
    }
}