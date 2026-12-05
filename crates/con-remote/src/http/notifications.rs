//! A push subscription belongs to the same authenticated device as terminal
//! access. Neither the subscription nor its endpoint is returned to clients.
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use serde::Serialize;
use uuid::Uuid;

use super::{DesktopState, RemoteOrigin, device_cookie};
use crate::{
    Capability, DeviceId,
    push::{Delivery, NoticeKind, PushSender, PushSubscription},
};

impl RemoteOrigin {
    pub fn install_push_sender(&self, sender: PushSender) -> bool {
        self.0.push.set(sender).is_ok()
    }

    /// Send only to devices that still hold view access to the live surface.
    pub async fn notify_terminal(&self, surface: Uuid, kind: NoticeKind) {
        let Some(sender) = self.0.push.get() else {
            return;
        };
        let Ok(_slot) = self.0.push_slots.try_acquire() else {
            return;
        };
        let (epoch, recipients): (_, Vec<_>) = {
            let mut desktop = self.0.desktop.lock().expect("remote desktop state");
            let now = Instant::now();
            let Some(published) = desktop.surfaces.get_mut(&surface) else {
                return;
            };
            if published
                .last_notice
                .is_some_and(|last| now.duration_since(last) < Duration::from_secs(5))
            {
                return;
            }
            published.last_notice = Some(now);
            let Some(epoch) = published.output.as_ref().map(|output| output.epoch) else {
                return;
            };
            let recipients = desktop
                .authority
                .subscriptions()
                .filter(|(device, subscription)| {
                    subscription.matches_host(sender.public_key())
                        && eligible(&desktop, *device, surface, epoch, now)
                })
                .map(|(device, subscription)| (device, Arc::clone(subscription)))
                .collect();
            (epoch, recipients)
        };
        futures::future::join_all(recipients.into_iter().map(
            |(device, subscription)| async move {
                {
                    let desktop = self.0.desktop.lock().expect("remote desktop state");
                    if !eligible(&desktop, device, surface, epoch, Instant::now())
                        || !current_subscription(&desktop, device, &subscription)
                    {
                        return;
                    }
                }
                if sender.send(&subscription, surface, kind).await == Delivery::Expired {
                    let mut desktop = self.0.desktop.lock().expect("remote desktop state");
                    if current_subscription(&desktop, device, &subscription) {
                        let _ = desktop.authority.set_subscription(device, None);
                    }
                }
            },
        ))
        .await;
    }

    async fn notification_device<R>(
        &self,
        headers: &HeaderMap,
        operation: impl FnOnce(&mut DesktopState, DeviceId) -> R,
    ) -> Result<R, StatusCode> {
        let assertion = self.assertion(headers).await?;
        let cookie = device_cookie(headers).ok_or(StatusCode::UNAUTHORIZED)?;
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        let device = desktop
            .authority
            .authenticate(cookie, &assertion.principal, Instant::now())
            .ok_or(StatusCode::UNAUTHORIZED)?;
        Ok(operation(&mut desktop, device))
    }
}

fn eligible(
    desktop: &DesktopState,
    device: DeviceId,
    surface: Uuid,
    epoch: Uuid,
    now: Instant,
) -> bool {
    desktop
        .surfaces
        .get(&surface)
        .and_then(|surface| surface.output.as_ref())
        .is_some_and(|output| output.epoch == epoch)
        && !desktop.viewers.contains_key(&(device, surface, epoch))
        && desktop
            .authority
            .permits(device, surface, Capability::View, now)
}

fn current_subscription(
    desktop: &DesktopState,
    device: DeviceId,
    subscription: &Arc<PushSubscription>,
) -> bool {
    desktop
        .authority
        .subscription(device)
        .is_some_and(|current| Arc::ptr_eq(current, subscription))
}

#[derive(Serialize)]
pub(super) struct NotificationStatus {
    application_server_key: Option<String>,
    subscribed: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    native: bool,
}

pub(super) async fn status(
    State(origin): State<RemoteOrigin>,
    headers: HeaderMap,
) -> Result<Json<NotificationStatus>, StatusCode> {
    origin
        .notification_device(&headers, |desktop, device| {
            let key = origin.0.push.get().map(PushSender::public_key);
            Json(NotificationStatus {
                application_server_key: key.map(str::to_owned),
                native: desktop
                    .authority
                    .subscription(device)
                    .is_some_and(|s| matches!(s.as_ref(), PushSubscription::Native { .. })),
                subscribed: desktop
                    .authority
                    .subscription(device)
                    .is_some_and(|subscription| {
                        key.is_some_and(|key| subscription.matches_host(key))
                    }),
            })
        })
        .await
}

pub(super) async fn subscribe(
    State(origin): State<RemoteOrigin>,
    headers: HeaderMap,
    Json(subscription): Json<webpush::Subscription>,
) -> Result<StatusCode, StatusCode> {
    origin
        .notification_device(&headers, |desktop, device| {
            let sender = origin.0.push.get().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
            let subscription = PushSubscription::validate(subscription, sender.public_key())
                .ok_or(StatusCode::BAD_REQUEST)?;
            desktop
                .authority
                .set_subscription(device, Some(Arc::new(subscription)))
                .map(|()| StatusCode::NO_CONTENT)
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
        })
        .await?
}

#[derive(serde::Deserialize)]
pub(super) struct NativeEnrollment {
    ticket: String,
}

pub(super) async fn subscribe_native(
    State(origin): State<RemoteOrigin>,
    headers: HeaderMap,
    Json(enrollment): Json<NativeEnrollment>,
) -> Result<StatusCode, StatusCode> {
    origin
        .notification_device(&headers, |desktop, device| {
            if origin.0.push.get().is_none() {
                return Err(StatusCode::SERVICE_UNAVAILABLE);
            }
            let subscription =
                PushSubscription::native(enrollment.ticket).ok_or(StatusCode::BAD_REQUEST)?;
            desktop
                .authority
                .set_subscription(device, Some(Arc::new(subscription)))
                .map(|()| StatusCode::NO_CONTENT)
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
        })
        .await?
}

pub(super) async fn unsubscribe(
    State(origin): State<RemoteOrigin>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    origin
        .notification_device(&headers, |desktop, device| {
            desktop
                .authority
                .set_subscription(device, None)
                .map(|()| StatusCode::NO_CONTENT)
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
        })
        .await?
}
