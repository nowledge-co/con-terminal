//! Select the initial request only. GPUI reports the compositor's actual
//! choice to the caption controls and falls back to CSD without xdg-decoration.
pub(super) fn prefer_server(
    wayland_display: Option<&str>,
    desktop: Option<&str>,
    niri_socket: Option<&str>,
    preference: Option<&str>,
) -> bool {
    if wayland_display.is_none_or(str::is_empty) {
        return false;
    }
    match preference.map(str::trim) {
        Some("server") => return true,
        Some("client") => return false,
        _ => {}
    }
    // A nested compositor can inherit its parent's socket. An explicit
    // desktop name takes precedence in that case.
    match desktop.filter(|s| !s.trim().is_empty()) {
        Some(names) => names
            .split(':')
            .any(|name| name.trim().eq_ignore_ascii_case("niri")),
        None => niri_socket.is_some_and(|s| !s.is_empty()),
    }
}

#[cfg(test)]
mod tests {
    use super::prefer_server;

    #[test]
    fn niri_uses_the_compositor_unless_overridden() {
        let wl = Some("wayland-1");
        assert!(prefer_server(wl, Some("Niri:GNOME"), None, None));
        assert!(prefer_server(wl, None, Some("/run/niri.sock"), None));
        assert!(!prefer_server(wl, Some("niri"), None, Some("client")));
        assert!(prefer_server(wl, Some("niri"), None, Some("unknown")));
    }

    #[test]
    fn other_desktops_and_x11_keep_the_integrated_frame() {
        let wl = Some("wayland-0");
        assert!(!prefer_server(
            wl,
            Some("KDE"),
            Some("/run/niri.sock"),
            None
        ));
        assert!(!prefer_server(wl, Some("not-niri"), None, None));
        assert!(!prefer_server(wl, None, None, None));
        assert!(prefer_server(wl, Some("sway"), None, Some("server")));
        assert!(!prefer_server(
            None,
            Some("niri"),
            Some("/run/niri.sock"),
            Some("server")
        ));
    }
}
