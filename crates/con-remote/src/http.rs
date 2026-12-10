//! The loopback origin behind a Cloudflare Access application.
//! The desktop owns surface registration and invokes local writes through the
//! same serialized owner used for remote input.
use std::{
    collections::HashMap,
    future::Future,
    io,
    net::Ipv4Addr,
    path::Path as FilePath,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use tokio::{
    net::TcpListener,
    sync::{Semaphore, mpsc, oneshot, watch},
};
use url::Url;
use uuid::Uuid;

use crate::{
    Authority, Capability, ClaimResult, Credential, DeviceId, PairingOffer, PairingRequest,
    Principal, Scope,
    attachment::ImageStaging,
    cloudflare::{AccessKeyCache, AccessVerifier, KeyError},
    control::{InputOwner, InputStatus},
    input::{Input, InputCommand, MAX_INPUT_JSON_BYTES},
};

mod images;
mod notifications;
mod output;
mod web;
pub use web::MobileEngineError;
mod workspace;
pub use con_terminal::remote_stream::{SurfaceOutput, SurfaceReadError};
pub use workspace::{
    CreateKind, InvalidWorkspace, LayoutRequest, SurfaceIcon, WorkspaceLayout, WorkspacePane,
    WorkspaceSurface, WorkspaceTab, WorkspaceWindow,
};

const DEVICE_COOKIE: &str = "__Host-con-remote";
const CONTROL_QUEUE_CAPACITY: usize = 8;

/// An authenticated HTTP operation waiting for the terminal owner's thread.
/// Authorization and the lease are rechecked when the owner runs it.
pub struct QueuedControl(Box<dyn FnOnce() + Send>);

impl QueuedControl {
    pub fn apply(self) {
        (self.0)();
    }
}

/// A registered terminal's nonblocking input endpoint. It must apply the
/// platform's normal key encoder and paste policy before accepting input.
/// Do not wait for UI callbacks or reenter the origin from here.
pub trait SurfaceInput: Send {
    /// Capture the terminal's current desktop input generation.
    fn claim(&mut self) -> Result<(), SurfaceWriteError> {
        Ok(())
    }

    fn apply(&mut self, input: Input) -> Result<(), SurfaceWriteError>;

    fn supports_images(&self) -> bool {
        false
    }

    fn insert_image_path(&mut self, _path: &std::path::Path) -> Result<(), SurfaceWriteError> {
        Err(SurfaceWriteError::Rejected)
    }
}

#[derive(Debug)]
pub enum SurfaceWriteError {
    LeaseLost,
    Rejected,
    ImageExpired,
    Unavailable,
}

struct Surface {
    owner: InputOwner,
    endpoint: Option<Box<dyn SurfaceInput>>,
    output: Option<output::PublishedOutput>,
    last_notice: Option<Instant>,
}

struct DesktopState {
    authority: Authority,
    surfaces: HashMap<Uuid, Surface>,
    workspace: WorkspaceLayout,
    images: ImageStaging,
    viewers: HashMap<(DeviceId, Uuid, Uuid), usize>,
}

struct RequestIdentity {
    principal: Principal,
    email: Option<String>,
    access_expiry: Option<(u64, Instant)>,
}

struct OriginState {
    public_origin: String,
    content_security_policy: HeaderValue,
    access: Option<AccessKeyCache>,
    web: web::WebAssets,
    desktop: Mutex<DesktopState>,
    layout_queue: OnceLock<mpsc::Sender<LayoutRequest>>,
    control_queue: OnceLock<mpsc::Sender<QueuedControl>>,
    output_changed: watch::Sender<()>,
    stream_slots: Arc<Semaphore>,
    upload_slots: Arc<Semaphore>,
    push: std::sync::OnceLock<crate::push::PushSender>,
    push_slots: Semaphore,
}

#[derive(Clone)]
pub struct RemoteOrigin(Arc<OriginState>);

impl RemoteOrigin {
    /// Origin must be the canonical public HTTPS origin configured in Access,
    /// without a trailing slash. Forwarded Host and Origin never configure it.
    pub fn new(
        public_origin: &str,
        verifier: impl Into<Option<AccessVerifier>>,
        device_lifetime: Duration,
    ) -> Option<Self> {
        let parsed = Url::parse(public_origin).ok()?;
        if parsed.scheme() != "https" || parsed.origin().ascii_serialization() != public_origin {
            return None;
        }
        let socket_origin = public_origin.replacen("https://", "wss://", 1);
        let content_security_policy = HeaderValue::from_str(&format!(
            "default-src 'self'; connect-src 'self' {socket_origin}; img-src 'self' blob: data: con-assets:; script-src 'self' 'wasm-unsafe-eval'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"
        )).ok()?;
        Some(Self(Arc::new(OriginState {
            public_origin: public_origin.into(),
            content_security_policy,
            access: verifier.into().map(AccessKeyCache::new).transpose().ok()?,
            web: web::WebAssets::default(),
            desktop: Mutex::new(DesktopState {
                authority: Authority::new(device_lifetime),
                surfaces: HashMap::new(),
                workspace: WorkspaceLayout::default(),
                images: ImageStaging::default(),
                viewers: HashMap::new(),
            }),
            layout_queue: OnceLock::new(),
            control_queue: OnceLock::new(),
            output_changed: watch::Sender::new(()),
            stream_slots: Arc::new(Semaphore::new(16)),
            upload_slots: Arc::new(Semaphore::new(2)),
            push: std::sync::OnceLock::new(),
            push_slots: Semaphore::new(4),
        })))
    }

    /// Open the existing device store for this Access application.
    pub fn persistent(
        public_origin: &str,
        verifier: impl Into<Option<AccessVerifier>>,
        device_lifetime: Duration,
        grants: &FilePath,
    ) -> io::Result<Self> {
        let verifier = verifier.into();
        let binding = match &verifier {
            Some(access) => access.grant_binding(public_origin),
            None => crate::digest(&format!("con-device-pairing-v1:{public_origin}")),
        };
        let origin = Self::new(public_origin, verifier, device_lifetime)
            .ok_or_else(|| io::Error::other("Could not initialize remote access"))?;
        origin
            .0
            .desktop
            .lock()
            .expect("remote desktop state")
            .authority = Authority::persistent(grants, binding, device_lifetime)?;
        Ok(origin)
    }

    /// Route claims and writes to a terminal owner that requires its own thread.
    /// Install before serving requests. Dropping the receiver stops control.
    pub fn control_requests(&self) -> Option<mpsc::Receiver<QueuedControl>> {
        let (sender, receiver) = mpsc::channel(CONTROL_QUEUE_CAPACITY);
        self.0.control_queue.set(sender).ok()?;
        Some(receiver)
    }

    /// Use a fixed trusted set for isolated hosts and deterministic tests.
    /// Expired or invalid fixed sets fail closed without a network request.
    pub fn replace_access_keys(&self, bytes: Vec<u8>, expires: Instant) {
        if let Some(access) = &self.0.access {
            access.set_fixed(&bytes, expires);
        }
    }

    pub fn begin_pairing(
        &self,
        principal: Principal,
        scope: Scope,
        capability: Capability,
    ) -> Result<Credential, getrandom::Error> {
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .authority
            .begin_pairing(principal, scope, capability, Instant::now())
    }

    pub fn offer_pairing(
        &self,
        scope: Scope,
        capability: Capability,
    ) -> Result<PairingOffer, getrandom::Error> {
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .authority
            .offer_pairing(scope, capability, Instant::now())
    }

    pub fn pairing_is_current(&self, id: Uuid) -> bool {
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .authority
            .pairing_is_current(id, Instant::now())
    }

    pub fn cancel_pairing(&self, id: Uuid) -> bool {
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .authority
            .cancel_pairing(id)
    }

    pub fn pending_pairing(&self, id: Uuid) -> Option<PairingRequest> {
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .authority
            .pending_pairing(id, Instant::now())
    }

    pub fn resolve_pairing(&self, id: Uuid, approve: bool) -> bool {
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .authority
            .resolve_pairing(id, approve, Instant::now())
    }

    pub fn paired_devices(&self) -> Vec<crate::PairedDevice> {
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .authority
            .paired_devices(Instant::now())
    }

    pub fn revoke(&self, device: DeviceId) -> io::Result<bool> {
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        let DesktopState {
            authority, images, ..
        } = &mut *desktop;
        let removed = authority.revoke(device)?;
        if removed {
            images.prune(authority, Instant::now());
            self.0.output_changed.send_replace(());
        }
        Ok(removed)
    }

    pub fn forget_devices(&self) -> io::Result<()> {
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        desktop.authority.forget_devices()?;
        desktop.images = ImageStaging::default();
        self.0.output_changed.send_replace(());
        Ok(())
    }

    /// Shut down this host instance. Durable device grants can survive quit.
    pub fn disable(&self) {
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        desktop.authority.disable();
        desktop.surfaces.clear();
        desktop.images = ImageStaging::default();
        desktop.workspace = WorkspaceLayout::default();
        self.0.output_changed.send_replace(());
    }

    pub fn register_surface(&self, endpoint: impl SurfaceInput + 'static) -> Uuid {
        self.register(Some(Box::new(endpoint)))
    }

    pub fn register_view(&self) -> Uuid {
        self.register(None)
    }

    /// Reuse a navigation ID from a private desktop session snapshot.
    /// Existing registrations retain their endpoint and lease.
    pub fn register_view_as(&self, id: Uuid) -> bool {
        self.reserve(id, None)
    }

    fn register(&self, endpoint: Option<Box<dyn SurfaceInput>>) -> Uuid {
        let id = Uuid::new_v4();
        assert!(
            self.reserve(id, endpoint),
            "generated unique terminal identity"
        );
        id
    }

    fn reserve(&self, id: Uuid, endpoint: Option<Box<dyn SurfaceInput>>) -> bool {
        if id.is_nil() {
            return false;
        }
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        let std::collections::hash_map::Entry::Vacant(entry) = desktop.surfaces.entry(id) else {
            return false;
        };
        entry.insert(Surface {
            owner: InputOwner::new(id),
            endpoint,
            output: None,
            last_notice: None,
        });
        true
    }

    pub fn unregister_surface(&self, surface: Uuid) {
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        desktop.surfaces.remove(&surface);
        desktop.images.unpublish(surface);
        self.0.output_changed.send_replace(());
    }

    /// Invalidate the phone's lease and serialize the local write with any
    /// in-flight remote write. The closure must not reenter this origin.
    pub fn with_local_input<R>(&self, surface: Uuid, write: impl FnOnce() -> R) -> R {
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        if let Some(surface) = desktop.surfaces.get_mut(&surface) {
            surface.owner.desktop_input();
        }
        write()
    }

    pub async fn bind(port: u16) -> std::io::Result<LoopbackListener> {
        TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .map(LoopbackListener)
    }

    pub async fn serve(
        self,
        listener: LoopbackListener,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> std::io::Result<()> {
        let app = Router::new()
            .route("/", get(web::index))
            .route("/mobile-worker.mjs", get(web::notification_worker))
            .route("/assets/{path}", get(web::asset))
            .route(
                "/api/pair",
                post(pair)
                    .delete(withdraw_pairing)
                    .layer(DefaultBodyLimit::max(256)),
            )
            .route("/api/workspace", post(workspace::list_workspace))
            .route(
                "/api/surfaces/{id}/create",
                post(workspace::create).layer(DefaultBodyLimit::max(128)),
            )
            .route(
                "/api/notifications/native",
                post(notifications::subscribe_native).layer(DefaultBodyLimit::max(1024)),
            )
            .route("/api/notifications/status", post(notifications::status))
            .route(
                "/api/notifications/subscription",
                post(notifications::subscribe)
                    .delete(notifications::unsubscribe)
                    .layer(DefaultBodyLimit::max(4096)),
            )
            .route("/api/surfaces/{id}/images", post(images::upload))
            .route("/api/surfaces/{id}/control", post(take_control))
            .route("/api/surfaces/{id}/stream", get(output::socket))
            .route(
                "/api/surfaces/{id}/output",
                post(output::subscribe).layer(DefaultBodyLimit::max(256)),
            )
            .route(
                "/api/surfaces/{id}/input",
                post(dispatch).layer(DefaultBodyLimit::max(MAX_INPUT_JSON_BYTES)),
            )
            .layer(axum::middleware::from_fn(request_deadline))
            .layer(axum::middleware::map_response_with_state(
                self.clone(),
                no_store,
            ))
            .with_state(self.clone());
        let maintenance = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(20));
            loop {
                interval.tick().await;
                let mut desktop = self.0.desktop.lock().expect("remote desktop state");
                let DesktopState {
                    authority, images, ..
                } = &mut *desktop;
                let now = Instant::now();
                images.prune(authority, now);
                authority.prune_expired(now);
            }
        });
        let _maintenance = AbortOnDrop(maintenance.abort_handle());
        axum::serve(listener.0, app)
            .with_graceful_shutdown(shutdown)
            .await
    }

    async fn assertion(&self, headers: &HeaderMap) -> Result<RequestIdentity, StatusCode> {
        if single_header(headers, header::ORIGIN.as_str()) != Some(&self.0.public_origin) {
            return Err(StatusCode::FORBIDDEN);
        }
        let Some(access) = &self.0.access else {
            // The device cookie authenticates this request. No forwarded header identifies a user.
            return Ok(RequestIdentity {
                principal: Principal {
                    issuer: self.0.public_origin.clone(),
                    subject: "paired-device".into(),
                },
                email: None,
                access_expiry: None,
            });
        };
        let assertion =
            single_header(headers, "cf-access-jwt-assertion").ok_or(StatusCode::UNAUTHORIZED)?;
        access
            .authenticate(assertion)
            .await
            .map(|(verified, keys)| RequestIdentity {
                principal: verified.principal,
                email: verified.email,
                access_expiry: Some((verified.expires_unix_seconds, keys)),
            })
            .map_err(|error| match error {
                KeyError::InvalidAssertion => StatusCode::UNAUTHORIZED,
                KeyError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            })
    }

    async fn authorized<R>(
        &self,
        headers: &HeaderMap,
        surface: Uuid,
        operation: impl FnOnce(
            &Authority,
            &mut ImageStaging,
            &mut Surface,
            DeviceId,
            Instant,
        ) -> Result<R, StatusCode>,
    ) -> Result<R, StatusCode> {
        let assertion = self.assertion(headers).await?;
        let credential = device_cookie(headers).ok_or(StatusCode::UNAUTHORIZED)?;
        self.authorized_device(credential, &assertion.principal, surface, operation)
    }

    async fn authorized_control<R: Send + 'static>(
        &self,
        headers: &HeaderMap,
        surface: Uuid,
        operation: impl FnOnce(
            &Authority,
            &mut ImageStaging,
            &mut Surface,
            DeviceId,
            Instant,
        ) -> Result<R, StatusCode>
        + Send
        + 'static,
    ) -> Result<R, StatusCode> {
        let Some(queue) = self.0.control_queue.get() else {
            return self.authorized(headers, surface, operation).await;
        };
        let assertion = self.assertion(headers).await?;
        let credential = device_cookie(headers)
            .ok_or(StatusCode::UNAUTHORIZED)?
            .to_owned();
        self.authorized_device(
            &credential,
            &assertion.principal,
            surface,
            |_, _, _, _, _| Ok(()),
        )?;
        let origin = self.clone();
        let (reply, result) = oneshot::channel();
        queue
            .try_send(QueuedControl(Box::new(move || {
                if reply.is_closed() {
                    return;
                }
                let response = origin.authorized_device(
                    &credential,
                    &assertion.principal,
                    surface,
                    |authority, staging, target, device, now| {
                        if reply.is_closed() {
                            return Err(StatusCode::REQUEST_TIMEOUT);
                        }
                        let unix_now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        if let Some((expires, keys_expire)) = assertion.access_expiry {
                            if unix_now >= expires {
                                return Err(StatusCode::UNAUTHORIZED);
                            }
                            if now >= keys_expire {
                                return Err(StatusCode::SERVICE_UNAVAILABLE);
                            }
                        }
                        operation(authority, staging, target, device, now)
                    },
                );
                let _ = reply.send(response);
            })))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => StatusCode::TOO_MANY_REQUESTS,
                mpsc::error::TrySendError::Closed(_) => StatusCode::SERVICE_UNAVAILABLE,
            })?;
        result.await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
    }

    fn authorized_device<R>(
        &self,
        credential: &str,
        principal: &Principal,
        surface: Uuid,
        operation: impl FnOnce(
            &Authority,
            &mut ImageStaging,
            &mut Surface,
            DeviceId,
            Instant,
        ) -> Result<R, StatusCode>,
    ) -> Result<R, StatusCode> {
        let mut desktop = self.0.desktop.lock().expect("remote desktop state");
        let DesktopState {
            authority,
            surfaces,
            images,
            ..
        } = &mut *desktop;
        let now = Instant::now();
        let device = authority
            .authenticate(credential, principal, now)
            .ok_or(StatusCode::UNAUTHORIZED)?;
        if !authority.permits(device, surface, Capability::Control, now) {
            return Err(StatusCode::FORBIDDEN);
        }
        let surface = surfaces.get_mut(&surface).ok_or(StatusCode::NOT_FOUND)?;
        operation(authority, images, surface, device, now)
    }
}

struct AbortOnDrop(tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub struct LoopbackListener(TcpListener);

impl LoopbackListener {
    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.0.local_addr()
    }
}

fn single_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(first)
}

fn device_cookie(headers: &HeaderMap) -> Option<&str> {
    let mut credential = None;
    for header in headers.get_all(header::COOKIE) {
        for (name, value) in header
            .to_str()
            .ok()?
            .split(';')
            .filter_map(|pair| pair.trim().split_once('='))
        {
            if name == DEVICE_COOKIE && credential.replace(value).is_some() {
                return None;
            }
        }
    }
    credential
}

async fn request_deadline(request: Request, next: Next) -> Response {
    match tokio::time::timeout(Duration::from_secs(10), next.run(request)).await {
        Ok(response) => response,
        Err(_) => StatusCode::REQUEST_TIMEOUT.into_response(),
    }
}

async fn no_store(State(origin): State<RemoteOrigin>, mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        origin.0.content_security_policy.clone(),
    );
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairRequest {
    code: String,
    proof: Option<String>,
}

async fn withdraw_pairing(
    State(origin): State<RemoteOrigin>,
    headers: HeaderMap,
    Json(request): Json<PairRequest>,
) -> Result<StatusCode, StatusCode> {
    let identity = origin.assertion(&headers).await?;
    if origin.0.access.is_some() && identity.email.is_none() {
        return Err(StatusCode::FORBIDDEN);
    }
    let proof = request.proof.ok_or(StatusCode::BAD_REQUEST)?;
    origin
        .0
        .desktop
        .lock()
        .expect("remote desktop state")
        .authority
        .withdraw_claim(&request.code, &proof, &identity.principal, Instant::now());
    Ok(StatusCode::NO_CONTENT)
}

async fn pair(
    State(origin): State<RemoteOrigin>,
    headers: HeaderMap,
    Json(request): Json<PairRequest>,
) -> Result<Response, StatusCode> {
    let assertion = origin.assertion(&headers).await?;
    let mut desktop = origin.0.desktop.lock().expect("remote desktop state");
    let now = Instant::now();
    let (device, credential) = if let Some(proof) = request.proof {
        let email = assertion.email.as_deref();
        if origin.0.access.is_some() && email.is_none() {
            return Err(StatusCode::FORBIDDEN);
        }
        match desktop
            .authority
            .claim_pairing(&request.code, &proof, &assertion.principal, email, now)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        {
            Some(ClaimResult::Waiting(confirmation)) => {
                return Ok((
                    StatusCode::ACCEPTED,
                    Json(serde_json::json!({ "confirmation": confirmation })),
                )
                    .into_response());
            }
            Some(ClaimResult::Paired(device, credential)) => (device, credential),
            None => return Err(StatusCode::FORBIDDEN),
        }
    } else {
        desktop
            .authority
            .redeem(&request.code, &assertion.principal, now)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::FORBIDDEN)?
    };
    let mut response = Json(serde_json::json!({ "device_id": device.as_uuid() })).into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        paired_cookie(
            credential.expose(),
            desktop.authority.cookie_max_age(device),
        ),
    );
    Ok(response)
}

fn paired_cookie(credential: &str, max_age: Option<u64>) -> HeaderValue {
    let mut cookie =
        format!("{DEVICE_COOKIE}={credential}; Secure; HttpOnly; SameSite=Strict; Path=/");
    if let Some(seconds) = max_age {
        use std::fmt::Write as _;
        write!(&mut cookie, "; Max-Age={seconds}").expect("write cookie age");
    }
    HeaderValue::from_str(&cookie).expect("validated device cookie")
}

async fn take_control(
    State(origin): State<RemoteOrigin>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let requested_epoch = if headers.contains_key("con-output-epoch") {
        Some(
            single_header(&headers, "con-output-epoch")
                .and_then(|value| Uuid::parse_str(value).ok())
                .ok_or(StatusCode::BAD_REQUEST)?,
        )
    } else {
        None
    };
    origin
        .authorized_control(
            &headers,
            id,
            move |authority, staging, surface, device, now| {
                if let Some(epoch) = requested_epoch
                    && surface
                        .output
                        .as_ref()
                        .is_none_or(|output| output.epoch != epoch)
                {
                    return Err(StatusCode::CONFLICT);
                }
                let endpoint = surface.endpoint.as_mut().ok_or(StatusCode::FORBIDDEN)?;
                endpoint
                    .claim()
                    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
                let lease = surface
                    .owner
                    .take_control(authority, device, now)
                    .ok_or(StatusCode::FORBIDDEN)?;
                staging.discard_pending(id);
                Ok(Json(serde_json::json!({ "lease_id": lease.as_uuid() })).into_response())
            },
        )
        .await
}

async fn dispatch(
    State(origin): State<RemoteOrigin>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, StatusCode> {
    let command = InputCommand::parse(&body).ok_or(StatusCode::BAD_REQUEST)?;
    let (status, result) = dispatch_input(&origin, &headers, id, None, command).await?;
    Ok((status, Json(result)).into_response())
}

async fn dispatch_input(
    origin: &RemoteOrigin,
    headers: &HeaderMap,
    id: Uuid,
    epoch: Option<Uuid>,
    command: InputCommand,
) -> Result<(StatusCode, InputStatus), StatusCode> {
    // Both HTTP and WebSocket use the same grant, lease and owning-window checks.
    origin
        .authorized_control(
            headers,
            id,
            move |authority, staging, surface, device, now| {
                if let Some(epoch) = epoch
                    && surface
                        .output
                        .as_ref()
                        .is_none_or(|output| output.epoch != epoch)
                {
                    return Err(StatusCode::CONFLICT);
                }
                let endpoint = surface.endpoint.as_mut().ok_or(StatusCode::FORBIDDEN)?;
                let scope = crate::attachment::ImageScope {
                    owner: device,
                    surface: id,
                    lease: command.lease_id,
                };
                let status =
                    match surface
                        .owner
                        .dispatch(authority, device, command, now, |input| match input {
                            Input::Attachment(ticket) => {
                                let image = staging
                                    .take(scope, ticket, now)
                                    .ok_or(SurfaceWriteError::ImageExpired)?;
                                endpoint.insert_image_path(image.path())?;
                                staging.delivered(scope, image, now);
                                Ok(())
                            }
                            other => endpoint.apply(other),
                        }) {
                        Ok(status) => status,
                        Err(SurfaceWriteError::LeaseLost) => InputStatus::LeaseLost,
                        Err(SurfaceWriteError::Rejected) => {
                            return Err(StatusCode::UNPROCESSABLE_ENTITY);
                        }
                        Err(SurfaceWriteError::ImageExpired) => return Err(StatusCode::GONE),
                        Err(SurfaceWriteError::Unavailable) => {
                            return Err(StatusCode::SERVICE_UNAVAILABLE);
                        }
                    };
                let http_status = match status {
                    InputStatus::Applied | InputStatus::Duplicate => StatusCode::OK,
                    InputStatus::Unauthorized => StatusCode::FORBIDDEN,
                    InputStatus::LeaseLost | InputStatus::OutOfOrder => StatusCode::CONFLICT,
                };
                Ok((http_status, status))
            },
        )
        .await
}
