use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json,
    body::{Body, Bytes},
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use con_terminal::remote_stream::{Kind, Record};
use serde::Deserialize;
use tokio::sync::{OwnedSemaphorePermit, watch};
use uuid::Uuid;

use super::{Capability, DeviceId, RemoteOrigin, device_cookie};

const STREAM_LIFETIME: Duration = Duration::from_secs(30);
const REPLAY_BATCH: usize = 8;
const CONTENT_TYPE: &str = "application/vnd.con.terminal-records.v1";

#[derive(Debug)]
pub struct SurfaceReadError;

/// The checkpoint and replay methods must share the parser's mutation boundary.
/// Notify after committing output, resize, or a replay invalidation.
pub trait SurfaceOutput: Send + Sync {
    fn changes(&self) -> watch::Receiver<()>;
    fn checkpoint(&self) -> Result<Record, SurfaceReadError>;
    fn replay_after(&self, sequence: u64, limit: usize) -> Option<Vec<Record>>;
}

#[derive(Clone)]
pub(super) struct PublishedOutput {
    epoch: Uuid,
    source: Arc<dyn SurfaceOutput>,
}

impl RemoteOrigin {
    /// Replace an output source with a new epoch. Existing streams end and old
    /// watermarks cannot be mistaken for positions in the new parser.
    pub fn publish_output(&self, id: Uuid, source: Arc<dyn SurfaceOutput>) -> Option<Uuid> {
        let epoch = Uuid::new_v4();
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .surfaces
            .get_mut(&id)?
            .output = Some(PublishedOutput { epoch, source });
        self.0.output_changed.send_replace(());
        Some(epoch)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Subscription {
    resume: Option<Cursor>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    epoch: Uuid,
    sequence: String,
}

impl Subscription {
    fn resume_after(self, epoch: Uuid) -> Result<Option<u64>, StatusCode> {
        let Some(cursor) = self.resume else {
            return Ok(None);
        };
        let sequence = cursor
            .sequence
            .parse::<u64>()
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        if sequence == 0 || sequence.to_string() != cursor.sequence {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok((cursor.epoch == epoch).then_some(sequence))
    }
}

pub(super) async fn subscribe(
    State(origin): State<RemoteOrigin>,
    Path(surface): Path<Uuid>,
    headers: HeaderMap,
    Json(subscription): Json<Subscription>,
) -> Result<Response, StatusCode> {
    let assertion = origin.assertion(&headers)?;
    let max_lifetime = Duration::from_secs(assertion.expires_unix_seconds).saturating_sub(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default(),
    );
    if max_lifetime.is_zero() {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let expires = tokio::time::Instant::now() + max_lifetime.min(STREAM_LIFETIME);
    let credential = device_cookie(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let origin_changed = origin.0.output_changed.subscribe();
    let (device, output) = {
        let desktop = origin.0.desktop.lock().expect("remote desktop state");
        let now = Instant::now();
        let device = desktop
            .authority
            .authenticate(credential, &assertion.principal, now)
            .ok_or(StatusCode::UNAUTHORIZED)?;
        if !desktop
            .authority
            .permits(device, surface, Capability::View, now)
        {
            return Err(StatusCode::FORBIDDEN);
        }
        let output = desktop
            .surfaces
            .get(&surface)
            .and_then(|surface| surface.output.clone())
            .ok_or(StatusCode::NOT_FOUND)?;
        (device, output)
    };
    let slot = origin
        .0
        .stream_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let sequence = subscription.resume_after(output.epoch)?;
    let changes = output.source.changes();
    let initial = sequence.and_then(|after| output.source.replay_after(after, REPLAY_BATCH));
    let (sequence, records) = match initial {
        Some(batch) => (sequence.expect("replay has a cursor"), batch),
        None => {
            let snapshot = output
                .source
                .checkpoint()
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            if snapshot.kind != Kind::Checkpoint {
                return Err(StatusCode::SERVICE_UNAVAILABLE);
            }
            (snapshot.sequence, vec![snapshot])
        }
    };
    let epoch = output.epoch;
    let state = SubscriptionState {
        origin,
        device,
        surface,
        output,
        expires,
        changes,
        origin_changed,
        sequence,
        pending: records.into(),
        _slot: slot,
    };
    let body = Body::from_stream(futures::stream::unfold(state, SubscriptionState::next));
    let mut response = body.into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(CONTENT_TYPE));
    response.headers_mut().insert(
        "con-terminal-epoch",
        HeaderValue::from_str(&epoch.to_string()).expect("UUID header"),
    );
    Ok(response)
}

struct SubscriptionState {
    origin: RemoteOrigin,
    device: DeviceId,
    surface: Uuid,
    output: PublishedOutput,
    expires: tokio::time::Instant,
    changes: watch::Receiver<()>,
    origin_changed: watch::Receiver<()>,
    sequence: u64,
    pending: VecDeque<Record>,
    _slot: OwnedSemaphorePermit,
}

impl SubscriptionState {
    fn authorized(&self) -> bool {
        if tokio::time::Instant::now() >= self.expires {
            return false;
        }
        let desktop = self.origin.0.desktop.lock().expect("remote desktop state");
        desktop
            .authority
            .permits(self.device, self.surface, Capability::View, Instant::now())
            && desktop
                .surfaces
                .get(&self.surface)
                .and_then(|surface| surface.output.as_ref())
                .is_some_and(|published| published.epoch == self.output.epoch)
    }

    async fn next(mut self) -> Option<(Result<Bytes, std::convert::Infallible>, Self)> {
        loop {
            if !self.authorized() {
                return None;
            }
            if let Some(frame) = self.pending.pop_front() {
                self.sequence = frame.sequence;
                return Some((Ok(Bytes::from(frame.encode())), self));
            }
            // A slow reader that lost its cursor reconnects and gets a
            // checkpoint, without the host buffering every missed record.
            self.pending = self
                .output
                .source
                .replay_after(self.sequence, REPLAY_BATCH)?
                .into();
            if !self.pending.is_empty() {
                continue;
            }
            tokio::select! {
                changed = self.changes.changed() => changed.ok()?,
                changed = self.origin_changed.changed() => changed.ok()?,
                _ = tokio::time::sleep_until(self.expires) => return None,
            }
        }
    }
}
