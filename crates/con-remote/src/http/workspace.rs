//! Desktop-owned navigation metadata. Publishing a layout never grants access
//! to a terminal. The route builds a projection for each authenticated device.
use std::{collections::HashSet, time::Instant};

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use uuid::Uuid;

use super::{Capability, RemoteOrigin, device_cookie};
use crate::Scope;

const MAX_ITEMS: usize = 2048;
const MAX_LABEL_CHARS: usize = 160;

#[derive(Default)]
pub struct WorkspaceLayout {
    pub windows: Vec<WorkspaceWindow>,
}

pub struct WorkspaceWindow {
    pub id: Uuid,
    pub title: Option<String>,
    pub tabs: Vec<WorkspaceTab>,
}

pub struct WorkspaceTab {
    pub id: Uuid,
    pub title: Option<String>,
    pub panes: Vec<WorkspacePane>,
}

pub struct WorkspacePane {
    pub id: Uuid,
    pub surfaces: Vec<WorkspaceSurface>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceIcon {
    Asset(&'static str),
    Glyph(char),
}

pub struct WorkspaceSurface {
    pub directory: Option<String>,
    pub icon: Option<SurfaceIcon>,
    pub id: Uuid,
    pub title: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidWorkspace {
    DuplicateId,
    TooManyItems,
}

impl WorkspaceLayout {
    fn normalize(&mut self) -> Result<(), InvalidWorkspace> {
        // IDs are scoped by entity kind, independent of the parent or index.
        let mut windows = HashSet::new();
        let mut tabs = HashSet::new();
        let mut panes = HashSet::new();
        let mut surfaces = HashSet::new();
        let mut remaining = MAX_ITEMS;
        for window in &mut self.windows {
            reserve(&mut remaining, &mut windows, window.id)?;
            window.title = window.title.take().map(|title| label(&title));
            for tab in &mut window.tabs {
                reserve(&mut remaining, &mut tabs, tab.id)?;
                tab.title = tab.title.take().map(|title| label(&title));
                for pane in &mut tab.panes {
                    reserve(&mut remaining, &mut panes, pane.id)?;
                    for surface in &mut pane.surfaces {
                        reserve(&mut remaining, &mut surfaces, surface.id)?;
                        surface.title = label(&surface.title);
                        surface.directory = surface.directory.take().and_then(|dir| {
                            if dir.trim().is_empty() || dir.contains(char::is_control) {
                                return None;
                            }
                            // Keep the distinguishing tail even for deeply nested checkouts.
                            if let Some((offset, _)) =
                                dir.char_indices().rev().nth(MAX_LABEL_CHARS - 2)
                                && dir.chars().count() > MAX_LABEL_CHARS
                            {
                                return Some(format!("…{}", &dir[offset..]));
                            }
                            Some(dir)
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

fn reserve(
    remaining: &mut usize,
    seen: &mut HashSet<Uuid>,
    id: Uuid,
) -> Result<(), InvalidWorkspace> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or(InvalidWorkspace::TooManyItems)?;
    if !seen.insert(id) {
        return Err(InvalidWorkspace::DuplicateId);
    }
    Ok(())
}

fn label(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_LABEL_CHARS)
        .collect()
}

impl RemoteOrigin {
    /// Replace the host's published layout only after validating it. IDs are
    /// supplied by the desktop and survive moves and tab reordering.
    pub fn publish_workspace(&self, mut layout: WorkspaceLayout) -> Result<(), InvalidWorkspace> {
        layout.normalize()?;
        self.0
            .desktop
            .lock()
            .expect("remote desktop state")
            .workspace = layout;
        Ok(())
    }
}

#[derive(Serialize)]
pub(super) struct WorkspaceListing {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    can_create: bool,
    windows: Vec<VisibleWindow>,
}

#[derive(Serialize)]
struct VisibleWindow {
    id: Uuid,
    title: Option<String>,
    tabs: Vec<VisibleTab>,
}

#[derive(Serialize)]
struct VisibleTab {
    id: Uuid,
    title: Option<String>,
    panes: Vec<VisiblePane>,
}

#[derive(Serialize)]
struct VisiblePane {
    id: Uuid,
    surfaces: Vec<VisibleSurface>,
}

#[derive(Serialize)]
struct VisibleSurface {
    #[serde(skip_serializing_if = "Option::is_none")]
    directory: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<SurfaceIcon>,
    id: Uuid,
    title: String,
    can_control: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    can_attach_image: bool,
}

pub(super) async fn list_workspace(
    State(origin): State<RemoteOrigin>,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let rejection = |status, code| {
        (
            status,
            Json(serde_json::json!({ "connection_error": code })),
        )
            .into_response()
    };
    let identity = origin.assertion(&headers).await.map_err(|status| {
        rejection(
            status,
            if status == StatusCode::UNAUTHORIZED {
                "sign_in_required"
            } else {
                "unavailable"
            },
        )
    })?;
    let cookie = device_cookie(&headers)
        .ok_or_else(|| rejection(StatusCode::UNAUTHORIZED, "credential_missing"))?;
    let mut desktop = origin.0.desktop.lock().expect("remote desktop state");
    let now = Instant::now();
    let device = desktop
        .authority
        .authenticate(cookie, &identity.principal, now)
        .ok_or_else(|| rejection(StatusCode::UNAUTHORIZED, "grant_not_valid"))?;
    let renew = desktop
        .authority
        .renew_host_grant(device, now)
        .unwrap_or_else(|error| {
            eprintln!("Could not renew mobile device grant: {:?}", error.kind());

            false
        });
    let include_ancestor_titles = desktop
        .authority
        .devices
        .get(&device)
        .is_some_and(|grant| grant.scope == Scope::Host);
    let mut windows = Vec::new();
    for window in &desktop.workspace.windows {
        let mut tabs = Vec::new();
        for tab in &window.tabs {
            let mut panes = Vec::new();
            for pane in &tab.panes {
                let surfaces = pane
                    .surfaces
                    .iter()
                    .filter_map(|entry| {
                        let surface = desktop.surfaces.get(&entry.id)?;
                        if surface.output.is_none()
                            || !desktop
                                .authority
                                .permits(device, entry.id, Capability::View, now)
                        {
                            return None;
                        }
                        let can_control = surface.endpoint.is_some()
                            && desktop.authority.permits(
                                device,
                                entry.id,
                                Capability::Control,
                                now,
                            );
                        Some(VisibleSurface {
                            directory: entry.directory.clone(),
                            icon: entry.icon,
                            id: entry.id,
                            title: entry.title.clone(),
                            can_control,
                            can_attach_image: can_control
                                && surface
                                    .endpoint
                                    .as_ref()
                                    .is_some_and(|endpoint| endpoint.supports_images()),
                        })
                    })
                    .collect::<Vec<_>>();
                if !surfaces.is_empty() {
                    panes.push(VisiblePane {
                        id: pane.id,
                        surfaces,
                    });
                }
            }
            if !panes.is_empty() {
                tabs.push(VisibleTab {
                    id: tab.id,
                    title: include_ancestor_titles.then(|| tab.title.clone()).flatten(),
                    panes,
                });
            }
        }
        if !tabs.is_empty() {
            windows.push(VisibleWindow {
                id: window.id,
                title: include_ancestor_titles
                    .then(|| window.title.clone())
                    .flatten(),
                tabs,
            });
        }
    }
    let mut response = Json(WorkspaceListing {
        can_create: origin.0.layout_queue.get().is_some()
            && host_control(&desktop.authority, device),
        windows,
    })
    .into_response();
    if renew {
        response.headers_mut().insert(
            header::SET_COOKIE,
            super::paired_cookie(cookie, desktop.authority.cookie_max_age(device)),
        );
    }
    Ok(response)
}

fn host_control(authority: &crate::Authority, device: crate::DeviceId) -> bool {
    authority
        .devices
        .get(&device)
        .is_some_and(|grant| grant.scope == Scope::Host && grant.capability == Capability::Control)
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreateKind {
    Tab,
    SplitRight,
    SplitDown,
}

/// Recheck the device grant on the desktop thread immediately before resolving the anchor.
pub struct LayoutRequest {
    authorize: Box<dyn FnOnce() -> Result<(), StatusCode> + Send>,
    anchor: Uuid,
    kind: CreateKind,
    reply: tokio::sync::oneshot::Sender<Result<Uuid, StatusCode>>,
}

impl LayoutRequest {
    pub fn apply(self, create: impl FnOnce(Uuid, CreateKind) -> Option<Uuid>) {
        if self.reply.is_closed() {
            return;
        }
        let result = (self.authorize)()
            .and_then(|()| create(self.anchor, self.kind).ok_or(StatusCode::CONFLICT));
        let _ = self.reply.send(result);
    }
}

impl RemoteOrigin {
    pub fn layout_requests(&self) -> Option<tokio::sync::mpsc::Receiver<LayoutRequest>> {
        let (tx, rx) = tokio::sync::mpsc::channel(super::CONTROL_QUEUE_CAPACITY);
        self.0.layout_queue.set(tx).ok()?;
        Some(rx)
    }
}

pub(super) async fn create(
    State(origin): State<RemoteOrigin>,
    axum::extract::Path(anchor): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    Json(kind): Json<CreateKind>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let identity = origin.assertion(&headers).await?;
    let cookie = device_cookie(&headers)
        .ok_or(StatusCode::UNAUTHORIZED)?
        .to_owned();
    let check = {
        let origin = origin.clone();
        move || {
            if let Some((expires, keys_expire)) = identity.access_expiry {
                if super::SystemTime::now()
                    .duration_since(super::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
                    >= expires
                    || Instant::now() >= keys_expire
                {
                    return Err(StatusCode::UNAUTHORIZED);
                }
            }
            origin.authorized_device(
                &cookie,
                &identity.principal,
                anchor,
                |authority, _, surface, device, _| {
                    if host_control(authority, device) && surface.output.is_some() {
                        Ok(())
                    } else {
                        Err(StatusCode::FORBIDDEN)
                    }
                },
            )
        }
    };
    check()?;
    let queue = origin
        .0
        .layout_queue
        .get()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply, result) = tokio::sync::oneshot::channel();
    queue
        .try_send(LayoutRequest {
            authorize: Box::new(check),
            anchor,
            kind,
            reply,
        })
        .map_err(|err| match err {
            tokio::sync::mpsc::error::TrySendError::Full(_) => StatusCode::TOO_MANY_REQUESTS,
            tokio::sync::mpsc::error::TrySendError::Closed(_) => StatusCode::SERVICE_UNAVAILABLE,
        })?;
    let id = result
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)??;
    Ok(Json(serde_json::json!({ "surface_id": id })))
}
