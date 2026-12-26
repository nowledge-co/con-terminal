//! Opt-in portable backend host. Publication observes layouts without focusing
//! a window or retaining a PTY after its desktop entity is closed.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{Arc, Weak},
    time::Duration,
};

use anyhow::{Context as _, Result};
use con_core::config::MobileAccessConfig;
use con_ghostty::GhosttyTerminal;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use con_remote::push::NoticeKind;
use con_remote::{
    Capability, WORKSPACE_PAIRING_LIFETIME,
    cloudflare::AccessVerifier,
    http::{
        RemoteOrigin, SurfaceIcon, WorkspaceLayout, WorkspacePane, WorkspaceSurface, WorkspaceTab,
        WorkspaceWindow,
    },
    push::PushSender,
};
use gpui::BorrowAppContext;
use gpui_component::{WindowExt, notification::Notification};
use uuid::Uuid;

use super::{App, ConWorkspace, Context, EntityId, Global, Window, WorkspaceContinuity};

mod devices;
mod pairing;

const LAYOUT_REFRESH: Duration = Duration::from_millis(400);

struct MobileConfig {
    origin: url::Url,
    verifier: Option<AccessVerifier>,
    port: u16,
}

impl MobileConfig {
    fn from_settings(settings: &MobileAccessConfig) -> Result<Self> {
        let origin = url::Url::parse(&settings.origin)
            .context("Set con.mobile.origin to the HTTPS Tunnel address.")?;
        anyhow::ensure!(
            origin.scheme() == "https"
                && !origin.cannot_be_a_base()
                && origin.path() == "/"
                && origin.username().is_empty()
                && origin.password().is_none()
                && origin.query().is_none()
                && origin.fragment().is_none(),
            "Use an HTTPS application origin without a path, credentials, or query."
        );
        let verifier = if settings.access_team.is_empty() && settings.access_audience.is_empty() {
            None
        } else {
            Some(AccessVerifier::new(&settings.access_team, &settings.access_audience)
                .context("Cloudflare Access requires both a valid team domain and an application audience.")?)
        };
        anyhow::ensure!(
            settings.port != 0,
            "Choose a fixed port for the Cloudflare Tunnel origin."
        );
        Ok(Self {
            origin,
            verifier,
            port: settings.port,
        })
    }
}

pub(crate) fn validate_mobile_access_settings(settings: &MobileAccessConfig) -> Result<()> {
    MobileConfig::from_settings(settings).map(|_| ())
}

struct MobileStartupChecked;
impl Global for MobileStartupChecked {}

#[derive(Default)]
struct MobileHost(Option<DesktopRemote>);

impl Global for MobileHost {}

struct DesktopRemote {
    settings: MobileAccessConfig,
    incarnation: Uuid,
    app_url: url::Url,
    origin: RemoteOrigin,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    _runtime: Arc<tokio::runtime::Runtime>,
    #[cfg(target_os = "macos")]
    _control_owner: gpui::Task<()>,
    registry: SurfaceRegistry,
    window_ids: HashMap<EntityId, Uuid>,
}

impl Drop for DesktopRemote {
    fn drop(&mut self) {
        self.origin.disable();
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

struct RegisteredSurface {
    id: Uuid,
    source: Option<Uuid>,
}

#[derive(Default)]
struct SurfaceRegistry {
    entries: HashMap<EntityId, RegisteredSurface>,
}

impl SurfaceRegistry {
    fn observe(
        &mut self,
        origin: &RemoteOrigin,
        id: EntityId,
        identity: &Cell<Uuid>,
        terminal: Option<Weak<GhosttyTerminal>>,
    ) -> Uuid {
        let wanted = identity.get();
        if self
            .entries
            .get(&id)
            .is_some_and(|entry| entry.id != wanted)
            && let Some(stale) = self.entries.remove(&id)
        {
            origin.unregister_surface(stale.id);
        }
        let entry = self.entries.entry(id).or_insert_with(|| {
            let id = if origin.register_view_as(wanted) {
                wanted
            } else {
                let fresh = origin.register_view();
                identity.set(fresh);
                fresh
            };
            RegisteredSurface { id, source: None }
        });
        let instance = terminal
            .and_then(|terminal| terminal.upgrade())
            .filter(|terminal| terminal.is_alive());
        let source = instance.as_ref().and_then(|terminal| source_id(terminal));
        if entry.source == source {
            return entry.id;
        }
        if entry.source.take().is_some() {
            origin.unpublish_output(entry.id);
        }
        if let Some(instance) = instance {
            entry.source = publish_terminal(origin, entry.id, &instance);
        }
        entry.id
    }

    fn remove_absent(&mut self, live: &HashSet<EntityId>, origin: &RemoteOrigin) {
        self.entries.retain(|id, surface| {
            let keep = live.contains(id);
            if !keep {
                origin.unregister_surface(surface.id);
            }
            keep
        });
    }
}

fn source_id(terminal: &GhosttyTerminal) -> Option<Uuid> {
    terminal.remote_source_id()
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn publish_terminal(
    origin: &RemoteOrigin,
    id: Uuid,
    terminal: &Arc<GhosttyTerminal>,
) -> Option<Uuid> {
    let target = terminal.open_remote_terminal().ok()?;
    origin.publish_controlled_output(id, Arc::new(target.output), PortableControl(target.input))?;
    Some(target.source_id)
}

#[cfg(target_os = "macos")]
fn publish_terminal(
    origin: &RemoteOrigin,
    id: Uuid,
    terminal: &Arc<GhosttyTerminal>,
) -> Option<Uuid> {
    let source_id = terminal.remote_source_id()?;
    let output = terminal.open_remote_output()?;
    if let Some(input) = terminal.open_remote_input() {
        origin.publish_controlled_output(id, output, NativeControl(input))?;
    } else {
        origin.publish_output(id, output)?;
    }
    Some(source_id)
}

#[cfg(target_os = "macos")]
struct NativeControl(con_ghostty::terminal::NativeRemoteInput);

#[cfg(target_os = "macos")]
impl con_remote::http::SurfaceInput for NativeControl {
    fn claim(&mut self) -> Result<(), con_remote::http::SurfaceWriteError> {
        self.0.claim().map_err(native_input_error)
    }

    fn supports_images(&self) -> bool {
        true
    }

    fn insert_image_path(
        &mut self,
        path: &std::path::Path,
    ) -> Result<(), con_remote::http::SurfaceWriteError> {
        let text = crate::terminal_paste::quoted_paths_text(&[path.to_path_buf()])
            .ok_or(con_remote::http::SurfaceWriteError::Rejected)?;
        self.0.paste(&text).map_err(native_input_error)
    }

    fn apply(
        &mut self,
        input: con_remote::input::Input,
    ) -> Result<(), con_remote::http::SurfaceWriteError> {
        use con_remote::input::Input;

        match input {
            Input::Text(text) => self.0.text(&text),
            Input::Paste(text) => self.0.paste(&text),
            Input::Key { key, modifiers } => {
                use con_ghostty::ffi::{
                    GHOSTTY_MODS_ALT, GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT, GHOSTTY_MODS_SUPER,
                };
                let mods = i32::from(modifiers.shift) * GHOSTTY_MODS_SHIFT
                    | i32::from(modifiers.ctrl) * GHOSTTY_MODS_CTRL
                    | i32::from(modifiers.alt) * GHOSTTY_MODS_ALT
                    | i32::from(modifiers.meta) * GHOSTTY_MODS_SUPER;
                self.0.key(&key.browser_name(), mods)
            }
            Input::Tap {
                column,
                row,
                columns,
                rows,
            } => self.0.tap(column, row, columns, rows),
            Input::Scroll {
                column,
                row,
                columns,
                rows,
                lines,
            } => self.0.scroll(column, row, columns, rows, lines),
            Input::Attachment(_) => return Err(con_remote::http::SurfaceWriteError::Rejected),
        }
        .map_err(native_input_error)
    }
}

#[cfg(target_os = "macos")]
fn native_input_error(
    error: con_ghostty::terminal::NativeRemoteInputError,
) -> con_remote::http::SurfaceWriteError {
    use con_ghostty::terminal::NativeRemoteInputError;
    use con_remote::http::SurfaceWriteError;
    match error {
        NativeRemoteInputError::LeaseLost => SurfaceWriteError::LeaseLost,
        NativeRemoteInputError::Rejected => SurfaceWriteError::Rejected,
        NativeRemoteInputError::Unavailable => SurfaceWriteError::Unavailable,
    }
}

struct LocalSurface {
    directory: Option<String>,
    icon: Option<SurfaceIcon>,
    entity: EntityId,
    identity: Rc<Cell<Uuid>>,
    terminal: Option<Weak<GhosttyTerminal>>,
    title: String,
}

fn mobile_surface_icon(icon: &'static str) -> Option<SurfaceIcon> {
    if icon == crate::terminal_identity::TERMINAL {
        return None;
    }
    if let Some(glyph) = crate::terminal_identity::glyph(icon) {
        return Some(SurfaceIcon::Glyph(glyph));
    }
    icon.rsplit_once('/')
        .map(|(_, file)| SurfaceIcon::Asset(file))
}

struct LocalPane {
    id: Uuid,
    surfaces: Vec<LocalSurface>,
}

struct LocalTab {
    id: Uuid,
    title: Option<String>,
    panes: Vec<LocalPane>,
}

struct LocalWindow {
    entity: EntityId,
    tabs: Vec<LocalTab>,
}

fn snapshot(cx: &App) -> Vec<LocalWindow> {
    let Some(continuity) = cx.try_global::<WorkspaceContinuity>() else {
        return Vec::new();
    };
    continuity
        .workspaces
        .iter()
        .filter_map(|handle| {
            let entity = handle.upgrade()?;
            let workspace = entity.read(cx);
            if workspace.is_quick_terminal || workspace.window_close_prepared {
                return None;
            }
            let tabs = workspace
                .tabs
                .iter()
                .map(|tab| {
                    let mut panes: Vec<LocalPane> = Vec::new();
                    for surface in tab.pane_tree.surface_infos(None) {
                        let Some(id) = tab.pane_tree.remote_pane_id(surface.pane_id) else {
                            continue;
                        };
                        let term = &surface.terminal;
                        if panes.last().is_none_or(|pane| pane.id != id) {
                            panes.push(LocalPane {
                                id,
                                surfaces: Vec::new(),
                            });
                        }
                        panes
                            .last_mut()
                            .expect("current pane")
                            .surfaces
                            .push(LocalSurface {
                                directory: super::tab_presentation::cwd_subtitle(
                                    term.current_dir(cx).as_deref(),
                                ),
                                icon: mobile_surface_icon(term.presentation_icon()),
                                entity: term.entity_id(),
                                identity: Rc::clone(&term.mobile_id),
                                terminal: term
                                    .is_alive(cx)
                                    .then(|| term.surface_instance(cx))
                                    .flatten(),
                                title: surface
                                    .title
                                    .or_else(|| term.title_name(cx))
                                    .filter(|title| !title.trim().is_empty())
                                    .unwrap_or_else(|| "Terminal".into()),
                            });
                    }
                    LocalTab {
                        id: *tab.remote_id.get_or_init(Uuid::new_v4),
                        // Generated tab titles can contain shell commands from a different pane.
                        title: tab.user_label.clone(),
                        panes,
                    }
                })
                .collect();
            Some(LocalWindow {
                entity: entity.entity_id(),
                tabs,
            })
        })
        .collect()
}

fn local_surfaces(windows: &[LocalWindow]) -> impl Iterator<Item = &LocalSurface> {
    windows
        .iter()
        .flat_map(|window| &window.tabs)
        .flat_map(|tab| &tab.panes)
        .flat_map(|pane| &pane.surfaces)
}

fn reject_duplicate_surface_ids(windows: &[LocalWindow]) {
    let mut seen = HashSet::new();
    let duplicate: HashSet<_> = local_surfaces(windows)
        .map(|surface| surface.identity.get())
        .filter(|&id| !seen.insert(id))
        .collect();
    if !duplicate.is_empty() {
        for surface in
            local_surfaces(windows).filter(|surface| duplicate.contains(&surface.identity.get()))
        {
            surface.identity.set(Uuid::new_v4());
        }
    }
}

impl DesktopRemote {
    fn start(
        settings: &MobileAccessConfig,
        runtime: Arc<tokio::runtime::Runtime>,
        grants: &std::path::Path,
        only_paired: bool,
        #[cfg(target_os = "macos")] spawn_control_owner: impl FnOnce(
            tokio::sync::mpsc::Receiver<con_remote::http::QueuedControl>,
        ) -> gpui::Task<()>,
    ) -> Result<Option<Self>> {
        let config = MobileConfig::from_settings(settings)?;
        let public_origin = config.origin.origin().ascii_serialization();
        let origin = RemoteOrigin::persistent(
            &public_origin,
            config.verifier,
            WORKSPACE_PAIRING_LIFETIME,
            grants,
        )
        .context("Could not open the paired device store.")?;
        if only_paired && origin.paired_devices().is_empty() {
            return Ok(None);
        }
        let wasm =
            con_ghostty::mobile_engine().context("This build has no portable Ghostty engine.")?;
        let push_key = con_paths::app_data_dir().join("mobile-push.key");
        let listener = runtime
            .block_on(RemoteOrigin::bind(config.port))
            .context("Could not bind the mobile loopback port.")?;
        origin
            .install_mobile_engine(wasm)
            .map_err(|_| anyhow::anyhow!("The Ghostty VT engine is invalid."))?;
        match PushSender::load_or_create(&push_key, "https://con.nowledge.co") {
            Ok(sender) => {
                origin.install_push_sender(sender);
            }
            Err(error) => log::warn!("Mobile notifications unavailable: {:?}", error.kind()),
        }
        #[cfg(target_os = "macos")]
        let control_owner = {
            let controls = origin
                .control_requests()
                .context("Could not attach the mobile control queue.")?;
            spawn_control_owner(controls)
        };
        let (stop, shutdown) = tokio::sync::oneshot::channel();
        let server = origin.clone();
        runtime.spawn(async move {
            if let Err(error) = server
                .serve(listener, async move {
                    let _ = shutdown.await;
                })
                .await
            {
                log::warn!("Mobile access listener exited: {error}");
            }
        });
        Ok(Some(Self {
            settings: settings.clone(),
            incarnation: Uuid::new_v4(),
            app_url: config.origin,
            origin,
            stop: Some(stop),
            _runtime: runtime,
            #[cfg(target_os = "macos")]
            _control_owner: control_owner,
            registry: SurfaceRegistry::default(),
            window_ids: HashMap::new(),
        }))
    }

    fn publish(&mut self, windows: Vec<LocalWindow>) {
        let mut live_windows = HashSet::new();
        reject_duplicate_surface_ids(&windows);
        let live_surfaces = local_surfaces(&windows)
            .map(|surface| surface.entity)
            .collect();
        self.registry.remove_absent(&live_surfaces, &self.origin);
        let layout = WorkspaceLayout {
            windows: windows
                .into_iter()
                .map(|window| {
                    live_windows.insert(window.entity);
                    let id = *self
                        .window_ids
                        .entry(window.entity)
                        .or_insert_with(Uuid::new_v4);
                    WorkspaceWindow {
                        id,
                        title: None,
                        tabs: window
                            .tabs
                            .into_iter()
                            .map(|tab| WorkspaceTab {
                                id: tab.id,
                                title: tab.title,
                                panes: tab
                                    .panes
                                    .into_iter()
                                    .map(|pane| WorkspacePane {
                                        id: pane.id,
                                        surfaces: pane
                                            .surfaces
                                            .into_iter()
                                            .map(|surface| WorkspaceSurface {
                                                icon: surface.icon,
                                                id: self.registry.observe(
                                                    &self.origin,
                                                    surface.entity,
                                                    &surface.identity,
                                                    surface.terminal,
                                                ),
                                                title: surface.title,
                                                directory: surface.directory,
                                            })
                                            .collect(),
                                    })
                                    .collect(),
                            })
                            .collect(),
                    }
                })
                .collect(),
        };
        self.window_ids.retain(|id, _| live_windows.contains(id));
        if let Err(error) = self.origin.publish_workspace(layout) {
            log::warn!("Mobile workspace publication failed: {error:?}");
        }
    }
}

impl ConWorkspace {
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub(super) fn notify_mobile_terminal(entity: EntityId, kind: NoticeKind, cx: &Context<Self>) {
        let Some(host) = cx
            .try_global::<MobileHost>()
            .and_then(|host| host.0.as_ref())
        else {
            return;
        };
        let Some(surface) = host
            .registry
            .entries
            .get(&entity)
            .filter(|entry| entry.source.is_some())
        else {
            return;
        };
        let id = surface.id;
        let origin = host.origin.clone();
        host._runtime.spawn(async move {
            origin.notify_terminal(id, kind).await;
        });
    }

    pub(super) fn handle_mobile_access_request(
        &mut self,
        request: crate::settings_panel::MobileAccessRequested,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match request {
            crate::settings_panel::MobileAccessRequested::Invite(capability) => {
                self.pair_mobile_device(capability, window, cx)
            }
            crate::settings_panel::MobileAccessRequested::ManageDevices => {
                self.open_mobile_devices(window, cx)
            }
        }
    }

    pub(super) fn pair_mobile_device(
        &mut self,
        capability: Capability,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.ensure_mobile_host(false, cx).and_then(|()| {
            let host = cx
                .global::<MobileHost>()
                .0
                .as_ref()
                .expect("remote host started");
            let base = host.app_url.clone();
            pairing::open(host.incarnation, host.origin.clone(), &base, capability, cx)
        });
        if let Err(error) = result {
            window.push_notification(
                Notification::new()
                    .title("Mobile access unavailable")
                    .message(error.to_string()),
                cx,
            );
        }
    }

    fn mobile_anchor(&self, anchor: Uuid) -> Option<(usize, usize)> {
        self.tabs.iter().enumerate().find_map(|(i, tab)| {
            tab.pane_tree
                .surface_infos(None)
                .into_iter()
                .find(|s| s.terminal.mobile_id.get() == anchor)
                .map(|s| (i, s.surface_id))
        })
    }

    fn create_from_phone(
        &mut self,
        anchor: Uuid,
        kind: con_remote::http::CreateKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Uuid> {
        use con_remote::http::CreateKind;
        if self.close_confirmation.is_some() {
            return None;
        }
        let (tab_idx, source) = self.mobile_anchor(anchor)?;
        if self.active_tab != tab_idx {
            self.activate_tab(tab_idx, window, cx);
        }
        self.focus_surface_in_active_tab(source, window, cx);
        match kind {
            CreateKind::Tab => self.create_tab(false, window, cx),
            CreateKind::SplitRight | CreateKind::SplitDown => {
                let direction = match kind {
                    CreateKind::SplitDown => super::SplitDirection::Vertical,
                    _ => super::SplitDirection::Horizontal,
                };
                self.split_pane(direction, super::SplitPlacement::After, window, cx);
            }
        }
        let terminal = self.try_active_terminal()?;
        let tree = &self.tabs[self.active_tab].pane_tree;
        let content = self
            .pane_content_bounds
            .lock()
            .ok()
            .and_then(|b| *b)
            .unwrap_or_else(|| gpui::Bounds::new(Default::default(), window.viewport_size()));
        if let Some((_, bounds)) = tree
            .pane_bounds(content)
            .into_iter()
            .find(|(pane, _)| *pane == tree.focused_pane_id())
        {
            terminal.prepare_mobile_output(bounds, window, cx);
        }
        Some(terminal.mobile_id.get())
    }

    fn ensure_mobile_host(&self, only_paired: bool, cx: &mut Context<Self>) -> Result<()> {
        anyhow::ensure!(
            con_ghostty::mobile_host_supported(),
            "This build does not include mobile terminal access."
        );
        if let Some(host) = cx
            .try_global::<MobileHost>()
            .and_then(|host| host.0.as_ref())
        {
            anyhow::ensure!(
                host.settings.same_connection(&self.config.mobile),
                "Mobile access is using different settings. Stop it before creating a new pairing."
            );
            return Ok(());
        }
        let grants = con_paths::mobile_device_store()
            .context("No user data directory for paired phones.")?;
        let Some(desktop) = DesktopRemote::start(
            &self.config.mobile,
            self.harness.runtime_handle(),
            &grants,
            only_paired,
            #[cfg(target_os = "macos")]
            |mut controls| {
                cx.spawn(async move |_, _| {
                    while let Some(request) = controls.recv().await {
                        request.apply();
                    }
                })
            },
        )?
        else {
            return Ok(());
        };
        let mut requests = desktop
            .origin
            .layout_requests()
            .context("Could not install mobile layout actions.")?;
        let incarnation = desktop.incarnation;
        cx.spawn(async move |_, cx| {
            while let Some(request) = requests.recv().await {
                cx.update(|cx| {
                    request.apply(|anchor, kind| {
                        let host = cx.try_global::<MobileHost>()?.0.as_ref()?;
                        if host.incarnation != incarnation {
                            return None;
                        }
                        let windows = &cx.try_global::<WorkspaceContinuity>()?.workspaces;
                        let entity = windows.iter().filter_map(|w| w.upgrade()).find(|e| {
                            let ws = e.read(cx);
                            !ws.is_quick_terminal
                                && !ws.window_close_prepared
                                && ws.mobile_anchor(anchor).is_some()
                        })?;
                        let window = entity.read(cx).window_handle;
                        window
                            .update(cx, |_, window, cx| {
                                entity.update(cx, |ws, cx| {
                                    ws.create_from_phone(anchor, kind, window, cx)
                                })
                            })
                            .ok()
                            .flatten()
                    })
                });
            }
        })
        .detach();
        cx.set_global(MobileHost(Some(desktop)));
        cx.spawn(async move |_, cx| {
            loop {
                let keep = cx.update(|cx| {
                    if !cx
                        .try_global::<MobileHost>()
                        .and_then(|host| host.0.as_ref())
                        .is_some_and(|host| host.incarnation == incarnation)
                    {
                        return false;
                    }
                    let windows = snapshot(cx);
                    if let Some(host) = cx.global_mut::<MobileHost>().0.as_mut() {
                        host.publish(windows);
                    }
                    true
                });
                if !keep {
                    break;
                }
                cx.background_executor().timer(LAYOUT_REFRESH).await;
            }
        })
        .detach();
        Ok(())
    }

    pub(super) fn restore_mobile_access(&self, cx: &mut Context<Self>) {
        if !con_ghostty::mobile_host_supported()
            || self.is_quick_terminal
            || self.window_close_prepared
            || !self.config.mobile.start_on_launch
            || cx.has_global::<MobileStartupChecked>()
        {
            return;
        }
        cx.set_global(MobileStartupChecked);
        if let Err(error) = self.ensure_mobile_host(true, cx) {
            log::warn!("Could not restore mobile access: {error:#}");
        }
    }

    pub(super) fn start_mobile_access(&self, window: &mut Window, cx: &mut Context<Self>) {
        let notice = match self.ensure_mobile_host(false, cx) {
            Ok(()) => Notification::new()
                .title("Mobile access started")
                .message("Paired phones can reconnect."),
            Err(error) => Notification::new()
                .title("Mobile access unavailable")
                .message(error.to_string()),
        };
        window.push_notification(notice, cx);
    }

    pub(super) fn open_mobile_devices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(origin) = cx
            .try_global::<MobileHost>()
            .and_then(|state| state.0.as_ref())
            .map(|host| host.origin.clone())
        else {
            return;
        };
        if let Err(error) = devices::open(origin, cx) {
            log::warn!("Could not open mobile devices: {error}");
            window.push_notification(
                Notification::new().title("Could not open Mobile Devices"),
                cx,
            );
        }
    }

    pub(crate) fn mobile_host_running(cx: &App) -> bool {
        cx.try_global::<MobileHost>()
            .is_some_and(|host| host.0.is_some())
    }

    pub(super) fn stop_mobile_access(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if Self::mobile_host_running(cx) {
            let host = cx
                .global_mut::<MobileHost>()
                .0
                .take()
                .expect("running mobile host");
            let forgotten = host.origin.forget_devices();
            drop(host);
            let notice = if forgotten.is_ok() {
                Notification::new().title("Mobile access stopped")
            } else {
                Notification::new()
                    .title("Mobile access stopped")
                    .message("Paired devices could not be cleared from disk.")
            };
            window.push_notification(notice, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_launch_without_approved_devices_leaves_the_port_unbound() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let settings = MobileAccessConfig {
            origin: "https://mobile.example.com".into(),
            access_team: "example-team".into(),
            access_audience: "example-audience".into(),
            port: taken.local_addr().unwrap().port(),
            start_on_launch: true,
        };
        let profile = tempfile::tempdir().unwrap();
        let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let store = profile.path().join("devices.json");
        let restored = DesktopRemote::start(
            &settings,
            runtime,
            &store,
            true,
            #[cfg(target_os = "macos")]
            |_| panic!("a host without paired devices must not start a control owner"),
        )
        .unwrap();
        assert!(restored.is_none());
        assert!(!store.exists());
    }

    #[test]
    fn remote_configuration_requires_a_https_origin_and_fixed_port() {
        let configured = MobileAccessConfig {
            origin: "https://mobile.example.com".into(),
            access_team: "example-team".into(),
            access_audience: "example-audience".into(),
            ..MobileAccessConfig::default()
        };
        let valid = MobileConfig::from_settings(&configured).unwrap();
        assert_eq!(valid.port, 7846);
        for origin in [
            "http://mobile.example.com",
            "https://mobile.example.com/path",
            "https://person@mobile.example.com",
            "https://mobile.example.com/?key=secret",
        ] {
            let mut settings = configured.clone();
            settings.origin = origin.into();
            assert!(MobileConfig::from_settings(&settings).is_err(), "{origin}");
        }
        let mut ephemeral = configured;
        ephemeral.port = 0;
        assert!(MobileConfig::from_settings(&ephemeral).is_err());
    }

    #[test]
    fn remote_workspace_moves_a_surface_without_replacing_its_registration() {
        let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut desktop = DesktopRemote {
            settings: MobileAccessConfig::default(),
            incarnation: Uuid::new_v4(),
            app_url: url::Url::parse("https://con.example").unwrap(),
            origin: RemoteOrigin::new(
                "https://con.example",
                AccessVerifier::new("fixture", "app").unwrap(),
                WORKSPACE_PAIRING_LIFETIME,
            )
            .unwrap(),
            stop: None,
            _runtime: runtime,
            #[cfg(target_os = "macos")]
            _control_owner: gpui::Task::ready(()),
            registry: SurfaceRegistry::default(),
            window_ids: HashMap::new(),
        };
        let terminal_entity = EntityId::from(111_u64);
        let pane_id = Uuid::new_v4();
        let tab_id = Uuid::new_v4();
        let location = |window_id, terminal_entity, identity| LocalWindow {
            entity: EntityId::from(window_id),
            tabs: vec![LocalTab {
                id: tab_id,
                title: Some("Project".into()),
                panes: vec![LocalPane {
                    id: pane_id,
                    surfaces: vec![LocalSurface {
                        icon: None,
                        entity: terminal_entity,
                        identity,
                        terminal: None,
                        title: "Terminal".into(),
                        directory: None,
                    }],
                }],
            }],
        };
        let identity = Rc::new(Cell::new(Uuid::new_v4()));
        desktop.publish(vec![location(1, terminal_entity, Rc::clone(&identity))]);
        let id = desktop.registry.entries[&terminal_entity].id;
        desktop.publish(vec![location(2, terminal_entity, Rc::clone(&identity))]);
        assert_eq!(desktop.registry.entries[&terminal_entity].id, id);
        assert!(!desktop.window_ids.contains_key(&EntityId::from(1_u64)));
        desktop.publish(Vec::new());
        assert!(!desktop.registry.entries.contains_key(&terminal_entity));

        let restored = EntityId::from(222_u64);
        desktop.publish(vec![location(2, restored, Rc::new(Cell::new(id)))]);
        assert_eq!(desktop.registry.entries[&restored].id, id);

        // A duplicate in an imported/corrupt snapshot must not resolve an
        // old phone link to whichever restored terminal appeared first.
        desktop.publish(vec![
            location(2, restored, Rc::new(Cell::new(id))),
            location(3, terminal_entity, Rc::new(Cell::new(id))),
        ]);
        let first = desktop.registry.entries[&restored].id;
        let second = desktop.registry.entries[&terminal_entity].id;
        assert_ne!(first, id);
        assert_ne!(second, id);
        assert_ne!(first, second);
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
struct PortableControl(con_ghostty::vt::RemoteVtInput);

#[cfg(any(target_os = "windows", target_os = "linux"))]
impl con_remote::http::SurfaceInput for PortableControl {
    fn claim(&mut self) -> Result<(), con_remote::http::SurfaceWriteError> {
        self.0.claim().map_err(input_error)
    }

    fn supports_images(&self) -> bool {
        true
    }

    fn insert_image_path(
        &mut self,
        path: &std::path::Path,
    ) -> Result<(), con_remote::http::SurfaceWriteError> {
        let text = crate::terminal_paste::quoted_paths_text(&[path.to_path_buf()])
            .ok_or(con_remote::http::SurfaceWriteError::Rejected)?;
        self.0.paste(&text).map_err(input_error)
    }

    fn apply(
        &mut self,
        input: con_remote::input::Input,
    ) -> Result<(), con_remote::http::SurfaceWriteError> {
        use con_remote::input::Input;
        match input {
            Input::Text(text) => self.0.text(&text),
            Input::Paste(text) => self.0.paste(&text),
            Input::Key { key, modifiers } => send_portable_key(&self.0, key, modifiers),
            Input::Tap {
                column,
                row,
                columns,
                rows,
            } => self.0.tap(column, row, columns, rows),
            Input::Scroll {
                column,
                row,
                columns,
                rows,
                lines,
            } => self.0.scroll(column, row, columns, rows, lines),
            Input::Attachment(_) => return Err(con_remote::http::SurfaceWriteError::Rejected),
        }
        .map_err(input_error)
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn input_error(error: con_ghostty::vt::RemoteVtInputError) -> con_remote::http::SurfaceWriteError {
    use con_ghostty::vt::RemoteVtInputError;
    use con_remote::http::SurfaceWriteError;
    match error {
        RemoteVtInputError::LeaseLost => SurfaceWriteError::LeaseLost,
        RemoteVtInputError::RejectedPaste => SurfaceWriteError::Rejected,
        RemoteVtInputError::WriteFailed => SurfaceWriteError::Unavailable,
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn send_portable_key(
    writer: &con_ghostty::vt::RemoteVtInput,
    key: con_remote::input::Key,
    modifiers: con_remote::input::Modifiers,
) -> Result<(), con_ghostty::vt::RemoteVtInputError> {
    use con_ghostty::vt::{VtKeyAction, VtKeyEvent, VtKeyModifiers};
    use con_remote::input::Key;

    let mut utf8 = [0; 4];
    let function;
    let (name, text, unshifted_codepoint) = match key {
        Key::Character(ch) => {
            let text: &str = ch.encode_utf8(&mut utf8);
            (text, text, Some(ch.to_ascii_lowercase()))
        }
        Key::Function(number) => {
            function = format!("f{number}");
            (function.as_str(), "", None)
        }
        named => {
            let name = match named {
                Key::Enter => "enter",
                Key::Escape => "escape",
                Key::Tab => "tab",
                Key::Backspace => "backspace",
                Key::Delete => "delete",
                Key::ArrowUp => "up",
                Key::ArrowDown => "down",
                Key::ArrowLeft => "left",
                Key::ArrowRight => "right",
                Key::Home => "home",
                Key::End => "end",
                Key::PageUp => "pageup",
                Key::PageDown => "pagedown",
                Key::Insert => "insert",
                Key::Character(_) | Key::Function(_) => unreachable!(),
            };
            (name, "", None)
        }
    };
    writer.key(VtKeyEvent {
        key: name,
        text,
        unshifted_codepoint,
        action: VtKeyAction::Press,
        modifiers: VtKeyModifiers {
            shift: modifiers.shift,
            control: modifiers.ctrl,
            alt: modifiers.alt,
            platform: modifiers.meta,
        },
        consumed_modifiers: VtKeyModifiers::default(),
    })
}
