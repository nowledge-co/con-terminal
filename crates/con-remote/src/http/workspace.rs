//! Desktop-owned navigation metadata. Publishing a layout never grants access
//! to a terminal. The route builds a projection for each authenticated device.
use std::{collections::HashSet, time::Instant};

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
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
) -> Result<Json<WorkspaceListing>, StatusCode> {
    let (identity, _) = origin.assertion(&headers).await?;
    let cookie = device_cookie(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let desktop = origin.0.desktop.lock().expect("remote desktop state");
    let now = Instant::now();
    let device = desktop
        .authority
        .authenticate(cookie, &identity.principal, now)
        .ok_or(StatusCode::UNAUTHORIZED)?;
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
    Ok(Json(WorkspaceListing { windows }))
}
