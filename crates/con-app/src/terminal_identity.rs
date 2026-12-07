//! Display-only icons from local process observations and remote terminal hints.
//! These hints carry no authority for agent control.

use std::time::{Duration, Instant};

pub(crate) const TERMINAL: &str = "phosphor/terminal.svg";

fn program(name: &str) -> Option<(&'static str, u8)> {
    let name = name.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    Some(match name {
        "nvim" | "neovim" => ("program:neovim", 3),
        "vim" | "vi" | "view" | "gvim" => ("program:vim", 3),
        "emacs" | "emacsclient" => ("program:emacs", 3),
        "nano" => ("program:nano", 3),
        "pico" | "micro" | "hx" | "helix" | "kak" | "kakoune" => ("phosphor/code.svg", 3),
        "python" | "pypy" | "pypy3" | "ipython" | "ipython3" => ("program:python", 2),
        "node" | "nodejs" => ("program:node", 2),
        "npm" | "npx" | "pnpm" | "yarn" | "bun" | "deno" => ("program:javascript", 2),
        "ruby" | "irb" | "pry" | "rails" | "rake" | "bundle" => ("program:ruby", 2),
        "cargo" | "rustc" | "rustup" => ("program:rust", 2),
        "go" | "gopls" => ("program:go", 2),
        "java" | "jshell" | "javac" | "gradle" | "mvn" => ("program:java", 2),
        "lua" | "luajit" => ("program:lua", 2),
        "zig" => ("program:zig", 2),
        "docker" | "podman" => ("program:container", 1),
        "kubectl" | "helm" => ("program:kubernetes", 1),
        "terraform" | "tofu" => ("program:terraform", 1),
        "sqlite3" => ("program:sqlite", 1),
        "psql" | "mysql" | "mariadb" | "mongosh" => ("program:database", 1),
        "redis-cli" => ("program:redis", 1),
        "git" | "lazygit" | "tig" | "gh" => ("phosphor/file-code.svg", 1),
        "ssh" | "mosh" | "mosh-client" | "sftp" => ("phosphor/globe.svg", 1),
        "htop" | "top" | "btop" | "btm" | "k9s" | "glances" | "nvtop" => ("phosphor/pulse.svg", 1),
        "less" | "more" | "man" | "bat" => ("phosphor/book-open.svg", 1),
        _ if name.strip_prefix("python").is_some_and(|version| {
            !version.is_empty()
                && version
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        }) =>
        {
            ("program:python", 2)
        }
        _ => return None,
    })
}

pub(crate) fn from_processes<'a>(names: impl IntoIterator<Item = &'a str>) -> &'static str {
    let mut selected = None;
    let mut ambiguous = false;
    for (icon, rank) in names.into_iter().filter_map(program) {
        match selected {
            None => {
                selected = Some((icon, rank));
                ambiguous = false;
            }
            Some((_, previous)) if rank > previous => {
                selected = Some((icon, rank));
                ambiguous = false;
            }
            Some((old, previous)) if rank == previous && icon != old => ambiguous = true,
            _ => {}
        }
    }
    selected
        .filter(|_| !ambiguous)
        .map_or(TERMINAL, |(icon, _)| icon)
}

pub(crate) fn is_remote_transport(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().trim_end_matches(".exe"),
        "ssh" | "mosh" | "mosh-client"
    )
}

/// SSH only exposes the local transport process. Keep remote title and screen
/// hints separate from process identity, and reconsider screen evidence because
/// transitions on the remote host don't change the local foreground group.
#[derive(Default)]
pub(crate) struct RemoteIcon {
    icon: Option<&'static str>,
    last_screen_scan: Option<Instant>,
}

impl RemoteIcon {
    pub(crate) fn icon(&self) -> Option<&'static str> {
        self.icon
    }

    pub(crate) fn observe(
        &mut self,
        connected: bool,
        title: Option<&str>,
        title_agent_icon: Option<&'static str>,
        now: Instant,
        read_screen: impl FnOnce() -> Vec<String>,
    ) {
        if !connected {
            *self = Self::default();
            return;
        }
        if let Some(icon) = title_agent_icon.or_else(|| remote_title_icon(title)) {
            self.icon = Some(icon);
            self.last_screen_scan = None;
        } else if self
            .last_screen_scan
            .is_none_or(|last| now.duration_since(last) >= Duration::from_secs(2))
        {
            self.last_screen_scan = Some(now);
            self.icon = remote_screen_icon(&read_screen());
        }
    }
}

fn remote_title_icon(title: Option<&str>) -> Option<&'static str> {
    let title = title?
        .trim_start_matches(|ch: char| ch.is_whitespace() || "·✢✳✶✻✽".contains(ch))
        .trim_end()
        .to_ascii_lowercase();
    if title.contains(['/', '\\']) {
        return None;
    }
    match title.as_str() {
        "claude" | "claude code" => Some("agents/claude.svg"),
        "agy" | "antigravity cli" => Some("agents/antigravity.svg"),
        // Match a complete known command, avoiding hostnames like top.example.
        name if !is_remote_transport(name) => program(name).map(|(icon, _)| icon),
        _ => None,
    }
}

fn remote_screen_icon(lines: &[String]) -> Option<&'static str> {
    // Match htop's default meter labels together. Its function-key bar can
    // be hidden, and a lone task count can come from unrelated shell output.
    let mut tasks = false;
    let mut load = false;
    let mut uptime = false;
    for line in lines {
        tasks |= line.contains("Tasks:") && line.contains("thr") && line.contains(" running");
        load |= line.contains("Load average:");
        uptime |= line.contains("Uptime:");
    }
    (tasks && load && uptime).then_some("phosphor/pulse.svg")
}

/// Existing bundled Nerd Font identities, also used by the file tree. No
/// installed terminal font, network lookup or new icon pack is required.
pub(crate) fn glyph(icon: &str) -> Option<char> {
    Some(match icon {
        "program:neovim" => '\u{e6ae}',
        "program:vim" => '\u{e62b}',
        "program:emacs" => '\u{e632}',
        "program:nano" => '\u{e838}',
        "program:python" => '\u{e606}',
        "program:node" => '\u{e719}',
        "program:javascript" => '\u{e60c}',
        "program:ruby" => '\u{e605}',
        "program:rust" => '\u{e68b}',
        "program:go" => '\u{e627}',
        "program:java" => '\u{e66d}',
        "program:lua" => '\u{e620}',
        "program:zig" => '\u{e6a9}',
        "program:container" => '\u{e7b0}',
        "program:kubernetes" => '\u{e81d}',
        "program:terraform" => '\u{e8bd}',
        "program:sqlite" => '\u{e7c4}',
        "program:database" => '\u{e64d}',
        "program:redis" => '\u{e76d}',
        _ => return None,
    })
}

pub(crate) fn color(icon: &str) -> gpui::Hsla {
    gpui::rgb(match icon {
        "program:vim" | "program:neovim" => 0x328d5b,
        "program:emacs" | "program:terraform" => 0x8963b4,
        "program:python" | "program:nano" => 0x3d79ac,
        "program:node" => 0x408b46,
        "program:javascript" => 0xa58024,
        "program:ruby" | "program:redis" => 0xbf5158,
        "program:rust" | "program:java" => 0xb16f45,
        "program:go" => 0x258d9e,
        "program:zig" => 0xad7b35,
        _ => 0x4d83b6,
    })
    .into()
}

/// Match the optical inset of the bitmap identities, not the font's advance
/// cell. Parse the bundled face once; this does not inspect installed fonts.
pub(crate) fn glyph_geometry(
    glyph: char,
    slot: gpui::Pixels,
) -> Option<(gpui::Pixels, gpui::Bounds<gpui::Pixels>)> {
    static FACE: std::sync::OnceLock<ttf_parser::Face<'static>> = std::sync::OnceLock::new();
    let face = FACE.get_or_init(|| {
        ttf_parser::Face::parse(
            include_bytes!("../../../assets/fonts/IoskeleyMono-Regular.ttf"),
            0,
        )
        .expect("bundled icon font")
    });
    let bounds = face.glyph_bounding_box(face.glyph_index(glyph)?)?;
    let extent = f32::from(bounds.width().max(bounds.height()));
    if extent <= 0.0 {
        return None;
    }
    let scale = slot.as_f32() * 0.80 / extent;
    Some((
        gpui::px(f32::from(face.units_per_em()) * scale),
        gpui::Bounds::new(
            gpui::point(
                gpui::px(f32::from(bounds.x_min) * scale),
                gpui::px(f32::from(bounds.y_min) * scale),
            ),
            gpui::size(
                gpui::px(f32::from(bounds.width()) * scale),
                gpui::px(f32::from(bounds.height()) * scale),
            ),
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_icon_follows_title_monitor_screen_and_disconnect() {
        let mut remote = RemoteIcon::default();
        let now = Instant::now();
        remote.observe(true, Some("✳ Claude Code"), None, now, || {
            panic!("a known title should not read the screen")
        });
        assert_eq!(remote.icon(), Some("agents/claude.svg"));

        let htop = [
            "  1[|     0.7%]   Tasks: 86, 261 thr, 0 kthr; 1 running",
            "  2[|     1.9%]   Load average: 0.76 0.82 0.90",
            "  Mem[         ]   Uptime: 3 days, 01:12:03",
        ];
        remote.observe(true, Some("user@host:~"), None, now, || {
            htop.map(str::to_owned).to_vec()
        });
        assert_eq!(remote.icon(), Some("phosphor/pulse.svg"));
        remote.observe(true, None, None, now, || panic!("throttled"));
        remote.observe(true, None, None, now + Duration::from_secs(2), || {
            vec![htop[0].into(), "user@host:~$".into()]
        });
        assert_eq!(remote.icon(), None);

        remote.observe(true, Some("Antigravity CLI"), None, now, Vec::new);
        assert_eq!(remote.icon(), Some("agents/antigravity.svg"));
        remote.observe(false, Some("Antigravity CLI"), None, now, || {
            panic!("a disconnected terminal should not read the screen")
        });
        assert_eq!(remote.icon(), None);
    }

    #[test]
    fn remote_title_does_not_confuse_dirs_or_hostnames_with_commands() {
        for title in ["ssh", "work@htop:~", "htop.example.org", "/home/user/htop"] {
            assert_eq!(remote_title_icon(Some(title)), None, "{title}");
        }
    }

    #[test]
    fn process_aliases_are_exact_and_platform_independent() {
        for (name, icon) in [
            ("/opt/homebrew/bin/nvim", "program:neovim"),
            (r"C:\Tools\VIM.EXE", "program:vim"),
            ("python3.12", "program:python"),
            ("node.exe", "program:node"),
            ("irb", "program:ruby"),
            ("emacsclient", "program:emacs"),
            ("nano", "program:nano"),
        ] {
            assert_eq!(from_processes([name]), icon);
        }
        for name in [
            "python-notes",
            "node_modules",
            "nvim README.md",
            "python3.bad",
            "zsh",
        ] {
            assert_eq!(from_processes([name]), TERMINAL);
        }
    }

    #[test]
    fn editors_outrank_plugin_runtimes_and_conflicts_stay_generic() {
        assert_eq!(
            from_processes(["node", "nvim", "python3"]),
            "program:neovim"
        );
        assert_eq!(
            from_processes(["python3", "nvim", "node"]),
            "program:neovim"
        );
        assert_eq!(from_processes(["python", "node"]), TERMINAL);
        assert_eq!(from_processes(["python", "python3.12"]), "program:python");
        assert_eq!(from_processes([]), TERMINAL);
    }

    #[test]
    fn bundled_font_contains_every_program_identity() {
        let font = ttf_parser::Face::parse(
            include_bytes!("../../../assets/fonts/IoskeleyMono-Regular.ttf"),
            0,
        )
        .unwrap();
        for name in [
            "neovim",
            "vim",
            "emacs",
            "python",
            "node",
            "ruby",
            "rust",
            "go",
            "java",
            "lua",
            "zig",
            "container",
            "nano",
            "kubernetes",
            "terraform",
            "sqlite",
            "database",
            "redis",
            "javascript",
        ] {
            let glyph = glyph(&format!("program:{name}")).unwrap();
            for size in [12.0, 18.0, 24.0] {
                let (_, ink) = glyph_geometry(glyph, gpui::px(size)).unwrap();
                assert!((ink.size.width.max(ink.size.height).as_f32() - size * 0.8).abs() < 0.001);
            }
            let bounds = font
                .glyph_bounding_box(font.glyph_index(glyph).unwrap())
                .unwrap();
            assert!(
                bounds.width() > 0 && bounds.height() > 0,
                "missing {name} glyph"
            );
        }
    }
}
