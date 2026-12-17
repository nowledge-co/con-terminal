//! Resolve at click time. Tab positions, pane IDs and even the owning window
//! can all change while a notification sits in Notification Center.
use super::*;
use uuid::Uuid;

fn source(terminal: &con_ghostty::GhosttyTerminal) -> Option<Uuid> {
    #[cfg(target_os = "macos")]
    return Some(terminal.notification_source());
    #[cfg(not(target_os = "macos"))]
    terminal.remote_source_id()
}

#[cfg(any(target_os = "linux", test))]
fn notification_target(tag: &str) -> Option<Uuid> {
    let (source, notice) = tag
        .strip_prefix("co.nowledge.con.terminal.")?
        .split_once('.')?;
    Uuid::parse_str(notice).ok()?;
    Uuid::parse_str(source).ok().filter(|id| !id.is_nil())
}

fn locate<'a>(
    trees: impl Iterator<Item = &'a PaneTree>,
    matches: impl Fn(&TerminalPane) -> bool,
) -> Option<(usize, usize)> {
    trees.enumerate().find_map(|(tab, tree)| {
        tree.surface_infos(None)
            .into_iter()
            .find(|s| matches(&s.terminal))
            .map(|s| (tab, s.surface_id))
    })
}

// GPUI tracks its own prompts on Window, but a native Save sheet lives
// outside that stack. Check every editor in the destination window only.
fn prompt_owns_focus<'a>(
    trees: impl Iterator<Item = &'a PaneTree>,
    window: &Window,
    cx: &App,
) -> bool {
    window.has_active_prompt()
        || trees
            .flat_map(PaneTree::editor_views)
            .any(|editor| editor.read(cx).close_prompt_pending())
}

impl ConWorkspace {
    #[cfg(target_os = "macos")]
    pub(crate) fn listen_for_notifications(cx: &mut App) {
        let mut clicks = con_ghostty::terminal::notification_activations();
        cx.spawn(async move |cx| {
            while let Some(id) = clicks.recv().await {
                cx.update(|cx| Self::activate_notification(id, cx));
            }
        })
        .detach();
    }

    fn activate_notification(id: Uuid, cx: &mut App) {
        let Some(registry) = cx.try_global::<WorkspaceContinuity>() else {
            return;
        };
        let Some((entity, tab, surface)) = registry
            .workspaces
            .iter()
            .filter_map(WeakEntity::upgrade)
            .find_map(|entity| {
                let ws = entity.read(cx);
                if ws.window_close_prepared {
                    return None;
                }
                let (tab, surface) = locate(ws.tabs.iter().map(|t| &t.pane_tree), |terminal| {
                    terminal
                        .surface_instance(cx)
                        .and_then(|weak| weak.upgrade())
                        .and_then(|instance| source(&instance))
                        == Some(id)
                })?;
                Some((entity, tab, surface))
            })
        else {
            return;
        };
        let handle = entity.read(cx).window_handle;
        cx.activate(true);
        let _ = handle.update(cx, |_, window, cx| {
            entity.update(cx, |ws, cx| {
                #[cfg(target_os = "macos")]
                if ws.is_quick_terminal {
                    crate::quick_terminal::reveal_existing(cx);
                }
                window.activate_window();
                if ws.is_modal_open(cx)
                    || prompt_owns_focus(ws.tabs.iter().map(|tab| &tab.pane_tree), window, cx)
                {
                    return;
                }
                if ws.active_tab == tab {
                    ws.focus_surface_in_active_tab(surface, window, cx);
                    ws.focus_terminal(window, cx);
                } else {
                    // Choose the stack member before activate_tab schedules
                    // native focus and reveals the incoming tab.
                    ws.tabs[tab].pane_tree.focus_surface(surface);
                    ws.activate_tab(tab, window, cx);
                }
            });
        });
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) fn on_terminal_desktop_notification(
        &mut self,
        entity: &Entity<GhosttyView>,
        event: &GhosttyDesktopNotification,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        Self::notify_mobile_terminal(
            entity.entity_id(),
            con_remote::push::NoticeKind::Attention,
            cx,
        );
        let title = if event.0.title.is_empty() {
            "con".to_owned()
        } else {
            event.0.title.clone()
        };
        let body = event.0.body.clone();
        let target = entity
            .read(cx)
            .terminal()
            .and_then(|terminal| source(terminal));

        #[cfg(target_os = "linux")]
        portal::post(title, body, target, cx);

        #[cfg(target_os = "windows")]
        {
            use gpui_component::{WindowExt as _, notification::Notification};
            let mut notice = Notification::new().title(title).message(body);
            if let Some(id) = target {
                notice = notice.on_click(move |_, _, cx| {
                    // Finish dispatch in the toast's window before updating its owner.
                    cx.defer(move |cx| Self::activate_notification(id, cx));
                });
            }
            _window.push_notification(notice, cx);
            if !_window.is_window_active() {
                flash_windows_taskbar(_window);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod portal {
    use super::*;
    use ashpd::desktop::notification::{Notification, NotificationProxy};
    use futures::StreamExt;

    // One subscription on the same portal connection as AddNotification.
    // No per-notification waiter to leak when a banner is dismissed.
    type Notice = (String, String, Option<Uuid>);
    struct Outbox(tokio::sync::mpsc::UnboundedSender<Notice>);
    impl Global for Outbox {}

    pub(super) fn post(title: String, body: String, target: Option<Uuid>, cx: &mut App) {
        if cx
            .try_global::<Outbox>()
            .is_none_or(|outbox| outbox.0.is_closed())
        {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Notice>();
            cx.set_global(Outbox(tx));
            cx.spawn(async move |cx| {
                let proxy = match NotificationProxy::new().await {
                    Ok(proxy) => proxy,
                    Err(err) => {
                        log::warn!("Failed to connect to desktop notification portal: {err}");
                        return;
                    }
                };
                let mut actions = match proxy.receive_action_invoked().await {
                    Ok(actions) => actions.boxed_local(),
                    Err(err) => {
                        log::warn!("Notification clicks unavailable: {err}");
                        futures::stream::pending().boxed_local()
                    }
                };
                loop {
                    tokio::select! {
                        Some(action) = actions.next() => {
                            if action.name() == "focus-terminal"
                                && let Some(id) = notification_target(action.id()) {
                                cx.update(|cx| ConWorkspace::activate_notification(id, cx));
                            }
                        }
                        notice = rx.recv() => {
                            let Some((title, body, target)) = notice else { break };
                            let id = format!("co.nowledge.con.terminal.{}.{}", target.unwrap_or_default(), Uuid::new_v4());
                            let notification = Notification::new(&title)
                                .body((!body.is_empty()).then_some(body.as_str()))
                                .default_action(target.map(|_| "focus-terminal"));
                            if let Err(err) = proxy.add_notification(&id, notification).await {
                                log::warn!("Failed to show desktop notification: {err}");
                            }
                        }
                    }
                }
            }).detach();
        }
        let _ = cx.global::<Outbox>().0.send((title, body, target));
    }
}

#[cfg(target_os = "windows")]
fn flash_windows_taskbar(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx,
    };

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let info = FLASHWINFO {
        cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
        hwnd: HWND(handle.hwnd.get() as *mut std::ffi::c_void),
        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
        uCount: 0,
        dwTimeout: 0,
    };
    unsafe {
        let _ = FlashWindowEx(&info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[gpui::test]
    fn editor_save_prompt_blocks_notification_focus_only_until_cancel(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, "original").unwrap();
        let (editor, cx) = cx.add_window_view(|_, cx| EditorView::new_with_font_size(14.0, cx));
        let tree = PaneTree::new_editor(editor.clone());
        editor.update(cx, |editor, cx| editor.open_file(file, cx));
        cx.run_until_parked();
        editor.update_in(cx, |editor, window, cx| {
            editor.insert_text("draft", cx);
            editor.close_tab(0, window, cx);
        });
        cx.update(|window, cx| {
            assert!(!window.has_active_prompt());
            assert!(prompt_owns_focus([&tree].into_iter(), window, cx));
            assert!(!prompt_owns_focus(std::iter::empty(), window, cx));
        });
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(!prompt_owns_focus([&tree].into_iter(), window, cx));
            assert!(editor.read(cx).tab_summaries()[0].1);
        });
    }

    #[test]
    fn accepts_only_terminal_notification_identifiers() {
        let source = Uuid::new_v4();
        let request = Uuid::new_v4();
        assert_eq!(
            notification_target(&format!(
                "co.nowledge.con.terminal.{}.{request}",
                source.to_string().to_uppercase()
            )),
            Some(source)
        );
        assert_eq!(notification_target(&format!("{request}")), None);
        assert_eq!(
            notification_target(&format!("co.nowledge.con.terminal.{source}.bad")),
            None
        );
        assert_eq!(
            notification_target(&format!(
                "co.nowledge.con.terminal.{}.{request}",
                Uuid::nil()
            )),
            None
        );
    }

    #[gpui::test]
    fn notification_follows_hidden_surface_across_tab_move_and_zoom(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let app = std::sync::Arc::new(
            con_ghostty::GhosttyApp::new(
                None, None, None, None, None, None, None, None, None, None, None, None, None, false,
            )
            .unwrap(),
        );
        cx.update(|cx| {
            let terminal = |cx: &mut App| {
                TerminalPane::new(cx.new(|cx| {
                    GhosttyView::new(
                        app.clone(),
                        None,
                        None,
                        #[cfg(target_os = "linux")]
                        None,
                        14.0,
                        cx,
                    )
                }))
            };
            let target = terminal(cx);
            let mut owner = PaneTree::new(target.clone());
            owner
                .create_surface_in_pane(0, terminal(cx), SurfaceCreateOptions::plain(None))
                .unwrap();
            owner.split(SplitDirection::Horizontal, terminal(cx));
            owner.toggle_zoom_focused();
            let other = PaneTree::new(terminal(cx));
            let matches = |t: &TerminalPane| t.entity_id() == target.entity_id();
            assert_eq!(locate([&other].into_iter(), matches), None);
            let (tab, surface) = locate([&other, &owner].into_iter(), matches).unwrap();
            assert_eq!(tab, 1);
            assert_eq!(
                locate([&owner, &other].into_iter(), matches),
                Some((0, surface))
            );
            assert!(owner.focus_surface(surface));
            assert_eq!(owner.focused_terminal_entity_id(), Some(target.entity_id()));
            assert_eq!(owner.zoomed_pane_id(), None);
        });
    }
}
