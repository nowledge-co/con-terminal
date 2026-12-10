use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json,
    body::{Body, Bytes},
    extract::{
        Path, Query, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use con_terminal::remote_stream::{Record, SurfaceOutput};
use serde::Deserialize;
use tokio::sync::{OwnedSemaphorePermit, watch};
use uuid::Uuid;

use crate::input::{InputCommand, MAX_INPUT_JSON_BYTES};

use super::{Capability, DeviceId, RemoteOrigin, SurfaceInput, device_cookie, dispatch_input};

const STREAM_LIFETIME: Duration = Duration::from_secs(30);
const REPLAY_BATCH: usize = 8;
const CONTENT_TYPE: &str = "application/vnd.con.terminal-records.v1";
const WS_PROTOCOL: &str = "con-terminal-v1";
const PING_INTERVAL: Duration = Duration::from_secs(12);
const WRITE_DEADLINE: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub(super) struct PublishedOutput {
    pub(super) epoch: Uuid,
    source: Arc<dyn SurfaceOutput>,
}

impl RemoteOrigin {
    pub fn unpublish_output(&self, id: Uuid) {
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        if let Some(surface) = desktop.surfaces.get_mut(&id)
            && surface.output.take().is_some()
        {
            surface.endpoint = None;
            surface.owner.desktop_input();
            desktop.images.unpublish(id);
            self.0.output_changed.send_replace(());
        }
    }

    /// Replace the current parser and its writer while retaining navigation ID.
    pub fn publish_controlled_output(
        &self,
        id: Uuid,
        source: Arc<dyn SurfaceOutput>,
        endpoint: impl SurfaceInput + 'static,
    ) -> Option<Uuid> {
        self.replace_output(id, source, Some(Box::new(endpoint)))
    }

    pub fn publish_output(&self, id: Uuid, source: Arc<dyn SurfaceOutput>) -> Option<Uuid> {
        self.replace_output(id, source, None)
    }

    fn replace_output(
        &self,
        id: Uuid,
        source: Arc<dyn SurfaceOutput>,
        endpoint: Option<Box<dyn SurfaceInput>>,
    ) -> Option<Uuid> {
        let epoch = Uuid::new_v4();
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        let surface = desktop.surfaces.get_mut(&id)?;
        surface.endpoint = endpoint;
        surface.owner.desktop_input();
        surface.output = Some(PublishedOutput { epoch, source });
        surface.last_notice = None;
        desktop.images.unpublish(id);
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
    let state = start(origin, surface, &headers, subscription).await?;
    let epoch = state.output.epoch;
    let body = Body::from_stream(futures::stream::unfold(state, |mut state| async {
        let StreamItem::Record(bytes) = state.next(false).await? else {
            unreachable!("HTTP subscriptions only emit records");
        };
        Some((Ok::<_, std::convert::Infallible>(bytes), state))
    }));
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AttachQuery {
    epoch: Option<Uuid>,
    sequence: Option<String>,
    #[serde(default)]
    heartbeat: bool,
}

pub(super) async fn socket(
    State(origin): State<RemoteOrigin>,
    Path(surface): Path<Uuid>,
    Query(query): Query<AttachQuery>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Result<Response, StatusCode> {
    let upgrade = upgrade.protocols([WS_PROTOCOL]);
    if upgrade.selected_protocol().is_none() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let resume = match (query.epoch, query.sequence) {
        (Some(epoch), Some(sequence)) => Some(Cursor { epoch, sequence }),
        (None, None) => None,
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let state = start(origin, surface, &headers, Subscription { resume }).await?;
    Ok(upgrade
        .max_frame_size(MAX_INPUT_JSON_BYTES)
        .max_message_size(MAX_INPUT_JSON_BYTES)
        .write_buffer_size(0)
        .max_write_buffer_size(5 * 1024 * 1024)
        .on_upgrade(move |socket| state.send_socket(socket, headers, query.heartbeat)))
}

async fn start(
    origin: RemoteOrigin,
    surface: Uuid,
    headers: &HeaderMap,
    subscription: Subscription,
) -> Result<SubscriptionState, StatusCode> {
    let assertion = origin.assertion(headers).await?;
    let mut expires = tokio::time::Instant::now() + STREAM_LIFETIME;
    if let Some((jwt_expiry, keys_expire)) = assertion.access_expiry {
        let max_lifetime = Duration::from_secs(jwt_expiry).saturating_sub(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default(),
        );
        if max_lifetime.is_zero() {
            return Err(StatusCode::UNAUTHORIZED);
        }
        expires = (tokio::time::Instant::now() + max_lifetime.min(STREAM_LIFETIME))
            .min(keys_expire.into());
    }
    let credential = device_cookie(headers).ok_or(StatusCode::UNAUTHORIZED)?;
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
            if !snapshot.kind.is_checkpoint() {
                return Err(StatusCode::SERVICE_UNAVAILABLE);
            }
            (snapshot.sequence, vec![snapshot])
        }
    };
    Ok(SubscriptionState {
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
    })
}

enum StreamItem {
    Record(Bytes),
    CaughtUp(u64),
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

// Scope presence to the socket and source epoch, including reconnect overlap.
struct Viewer {
    origin: RemoteOrigin,
    key: (DeviceId, Uuid, Uuid),
}

impl Viewer {
    fn track(origin: RemoteOrigin, key: (DeviceId, Uuid, Uuid)) -> Self {
        {
            let mut desktop = origin.0.desktop.lock().expect("remote desktop state");
            *desktop.viewers.entry(key).or_default() += 1;
        }
        Self { origin, key }
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        let mut desktop = self.origin.0.desktop.lock().expect("remote desktop state");
        if let std::collections::hash_map::Entry::Occupied(mut entry) =
            desktop.viewers.entry(self.key)
        {
            *entry.get_mut() -= 1;
            if *entry.get() == 0 {
                entry.remove();
            }
        }
    }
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

    async fn send_socket(mut self, mut socket: WebSocket, headers: HeaderMap, heartbeat: bool) {
        let mut hello = serde_json::json!({ "epoch": self.output.epoch, "input": true });
        if heartbeat {
            hello["heartbeat"] = true.into();
        }
        let epoch = hello.to_string();
        if !self.authorized() || !send(&mut socket, Message::Text(epoch.into())).await {
            return;
        }
        let _viewer = Viewer::track(
            self.origin.clone(),
            (self.device, self.surface, self.output.epoch),
        );
        let mut ping =
            tokio::time::interval_at(tokio::time::Instant::now() + PING_INTERVAL, PING_INTERVAL);
        let mut needs_ready = true;
        loop {
            let outgoing = tokio::select! {
                frame = self.next(needs_ready) => match frame {
                    Some(StreamItem::Record(bytes)) => Message::Binary(bytes),
                    Some(StreamItem::CaughtUp(sequence)) => {
                        needs_ready = false;
                        Message::Text(serde_json::json!({ "ready": sequence.to_string() }).to_string().into())
                    }
                    None => break,
                },
                incoming = socket.recv() => match incoming {
                    Some(Ok(Message::Pong(_) | Message::Ping(_))) => continue,
                    Some(Ok(Message::Text(text))) if !needs_ready && self.authorized() => {
                        let Some(command) = InputCommand::parse(text.as_bytes()) else { break };
                        let lease = command.lease_id.as_uuid();
                        let sequence = command.sequence.to_string();
                        let apply = dispatch_input(
                            &self.origin, &headers, self.surface, Some(self.output.epoch), command,
                        );
                        let (status, result) = match tokio::time::timeout(WRITE_DEADLINE, apply).await {
                            Ok(Ok((status, result))) => (status, Some(result)),
                            Ok(Err(status)) => (status, None),
                            Err(_) => (StatusCode::SERVICE_UNAVAILABLE, None),
                        };
                        Message::Text(serde_json::json!({
                            "input_ack": { "lease_id": lease, "sequence": sequence, "status": status.as_u16(), "result": result }
                        }).to_string().into())
                    }
                    _ => break,
                },
                _ = ping.tick() => {
                    if heartbeat && !needs_ready {
                        Message::Text(r#"{"heartbeat":true}"#.into())
                    } else {
                        Message::Ping(Bytes::new())
                    }
                },
            };
            if !self.authorized() || !send(&mut socket, outgoing).await {
                break;
            }
        }
        let _ = send(&mut socket, Message::Close(None)).await;
    }

    async fn next(&mut self, report_ready: bool) -> Option<StreamItem> {
        loop {
            if !self.authorized() {
                return None;
            }
            if let Some(frame) = self.pending.pop_front() {
                self.sequence = frame.sequence;
                return Some(StreamItem::Record(Bytes::from(frame.encode())));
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
            if report_ready {
                return Some(StreamItem::CaughtUp(self.sequence));
            }
            tokio::select! {
                changed = self.changes.changed() => changed.ok()?,
                changed = self.origin_changed.changed() => changed.ok()?,
                _ = tokio::time::sleep_until(self.expires) => return None,
            }
        }
    }
}

async fn send(socket: &mut WebSocket, message: Message) -> bool {
    matches!(
        tokio::time::timeout(WRITE_DEADLINE, socket.send(message)).await,
        Ok(Ok(()))
    )
}

#[cfg(test)]
#[test]
fn overlapping_reconnects_keep_presence_until_the_last_socket_closes() {
    let origin = RemoteOrigin::new(
        "https://mobile.example",
        crate::cloudflare::AccessVerifier::new("fixture", "fixture").unwrap(),
        Duration::from_secs(60),
    )
    .unwrap();
    let key = (
        DeviceId::from_uuid(Uuid::new_v4()),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let first = Viewer::track(origin.clone(), key);
    let reconnect = Viewer::track(origin.clone(), key);
    let viewers = || origin.0.desktop.lock().unwrap().viewers.get(&key).copied();
    assert_eq!(viewers(), Some(2));
    drop(first);
    assert_eq!(viewers(), Some(1));
    drop(reconnect);
    assert_eq!(viewers(), None);
}
