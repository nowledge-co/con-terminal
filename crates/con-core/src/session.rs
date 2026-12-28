use con_agent::ProviderKind;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const WORKSPACE_ERROR_SURFACE_OWNER: &str = "con:workspace-error";

/// Session state for persistence across restarts
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub tabs: Vec<TabState>,
    pub active_tab: usize,
    pub agent_panel_open: bool,
    #[serde(default)]
    pub agent_panel_width: Option<f32>,
    #[serde(default = "default_input_bar_visible")]
    pub input_bar_visible: bool,
    #[serde(default)]
    pub global_shell_history: Vec<CommandHistoryEntryState>,
    #[serde(default)]
    pub input_history: Vec<String>,
    #[serde(default)]
    pub conversation_id: Option<String>,
    /// User-resized width for the left sidebar panel.
    #[serde(default, alias = "vertical_tabs_width")]
    pub left_panel_width: Option<f32>,
    /// Whether vertical tabs were unfolded into the full panel.
    #[serde(default)]
    pub vertical_tabs_pinned: Option<bool>,

    // ── Code editor (Phase 1) ──────────────────────────────────────────────
    /// Active activity bar slot: "files" | "search".
    #[serde(default)]
    pub activity_slot: Option<String>,
    /// Whether the left panel is open.
    #[serde(default)]
    pub left_panel_open: Option<bool>,
    /// Height of the editor area in pixels. None / 0.0 = collapsed.
    #[serde(default)]
    pub editor_area_height: Option<f32>,
}

/// App-wide command history, stored separately from window layout so it survives
/// fresh-window starts and recoverable session-layout load failures.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlobalHistoryState {
    #[serde(default)]
    pub global_shell_history: Vec<CommandHistoryEntryState>,
    #[serde(default)]
    pub input_history: Vec<String>,
}

fn default_input_bar_visible() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabState {
    pub title: String,
    pub cwd: Option<String>,
    #[serde(default)]
    pub layout: Option<PaneLayoutState>,
    #[serde(default)]
    pub focused_pane_id: Option<usize>,
    pub panes: Vec<PaneState>,
    #[serde(default)]
    pub shell_history: Vec<PaneCommandHistoryState>,
    /// Per-tab conversation ID (persisted across restarts)
    #[serde(default)]
    pub conversation_id: Option<String>,
    /// Per-tab agent routing overrides. Global settings still provide credentials
    /// and shared behavior; tabs only persist the selected provider and model choices.
    #[serde(default)]
    pub agent_routing: AgentRoutingState,
    /// Optional user-supplied label that overrides every auto-derived name
    /// (focused-process, cwd basename, shell name) shown in the vertical
    /// tabs panel and horizontal tab strip. Set via the inline rename
    /// affordance (double-click a row in the vertical panel) or the
    /// context menu's "Rename" entry.
    #[serde(default)]
    pub user_label: Option<String>,
    /// Optional accent color for this tab, set via the tab context menu.
    #[serde(default)]
    pub color: Option<TabAccentColor>,
}

/// User-selectable accent color for a tab. Stored as a string tag so
/// future colors can be added without breaking existing sessions.
/// Unknown variants (e.g. from a newer build) deserialize to `Unknown`
/// so a downgrade never discards the whole session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabAccentColor {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    /// Catch-all for color tags added in future builds.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentRoutingState {
    pub provider: Option<ProviderKind>,
    pub model_overrides: Vec<AgentModelOverrideState>,
}

impl AgentRoutingState {
    pub fn is_empty(&self) -> bool {
        self.provider.is_none() && self.model_overrides.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentModelOverrideState {
    pub provider: ProviderKind,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PaneLayoutState {
    Leaf {
        pane_id: usize,
        /// Backward-compatible active-surface cwd. Older session files only
        /// stored this field; newer files store every pane-local surface below.
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        active_surface_id: Option<usize>,
        #[serde(default)]
        surfaces: Vec<SurfaceState>,
    },
    Split {
        direction: PaneSplitDirection,
        ratio: f32,
        first: Box<PaneLayoutState>,
        second: Box<PaneLayoutState>,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneSplitDirection {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceState {
    /// Private navigation identity for a restored mobile terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile_id: Option<uuid::Uuid>,
    /// Reference into the current user's private program-resume store.
    /// Workspace profiles must never export this reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program_resume: Option<uuid::Uuid>,
    #[serde(default)]
    pub native_agent_session: Option<crate::native_session::NativeAgentSession>,
    #[serde(default)]
    pub surface_id: usize,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub close_pane_when_last: bool,
    /// Private restored screen text. This is app-runtime continuity state, not
    /// workspace layout intent, and must never be exported to project profiles.
    #[serde(default)]
    pub screen_text: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaneState {
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaneCommandHistoryState {
    #[serde(default)]
    pub pane_id: Option<usize>,
    #[serde(default)]
    pub entries: Vec<CommandHistoryEntryState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandHistoryEntryState {
    pub command: String,
    #[serde(default)]
    pub cwd: Option<String>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            tabs: vec![TabState {
                title: "Terminal".to_string(),
                cwd: None,
                layout: None,
                focused_pane_id: Some(0),
                panes: vec![PaneState { cwd: None }],
                shell_history: Vec::new(),
                conversation_id: None,
                agent_routing: AgentRoutingState::default(),
                user_label: None,
                color: None,
            }],
            active_tab: 0,
            agent_panel_open: false,
            agent_panel_width: None,
            input_bar_visible: true,
            global_shell_history: Vec::new(),
            input_history: Vec::new(),
            conversation_id: None,
            left_panel_width: None,
            vertical_tabs_pinned: None,
            activity_slot: None,
            left_panel_open: None,
            editor_area_height: None,
        }
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)] // Keep existing production item ordering.
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn legacy_leaf_layout_without_surfaces_still_loads() {
        let value = json!({
            "kind": "leaf",
            "pane_id": 7,
            "cwd": "/tmp/project"
        });

        let layout: PaneLayoutState = serde_json::from_value(value).unwrap();

        match layout {
            PaneLayoutState::Leaf {
                pane_id,
                cwd,
                active_surface_id,
                surfaces,
            } => {
                assert_eq!(pane_id, 7);
                assert_eq!(cwd.as_deref(), Some("/tmp/project"));
                assert_eq!(active_surface_id, None);
                assert!(surfaces.is_empty());
            }
            PaneLayoutState::Split { .. } => panic!("expected leaf"),
        }
    }

    #[test]
    fn legacy_vertical_tabs_session_fields_are_accepted() {
        let mut value = serde_json::to_value(Session::default()).unwrap();
        let object = value.as_object_mut().unwrap();
        object.remove("left_panel_width");
        object.insert("vertical_tabs_width".to_string(), json!(277.0));
        object.insert("vertical_tabs_pinned".to_string(), json!(true));

        let session: Session = serde_json::from_value(value).unwrap();

        assert_eq!(session.left_panel_width, Some(277.0));
        assert_eq!(session.vertical_tabs_pinned, Some(true));
    }

    #[test]
    fn legacy_vertical_tabs_pinned_state_is_preserved() {
        let mut value = serde_json::to_value(Session::default()).unwrap();
        let object = value.as_object_mut().unwrap();
        object.insert("vertical_tabs_pinned".to_string(), json!(false));

        let session: Session = serde_json::from_value(value).unwrap();

        assert_eq!(session.vertical_tabs_pinned, Some(false));
    }

    #[test]
    fn leaf_layout_can_store_multiple_surfaces() {
        let layout = PaneLayoutState::Leaf {
            pane_id: 3,
            cwd: Some("/tmp/project".to_string()),
            active_surface_id: Some(12),
            surfaces: vec![
                SurfaceState {
                    mobile_id: None,
                    program_resume: None,
                    native_agent_session: None,
                    surface_id: 11,
                    title: Some("Shell".to_string()),
                    owner: None,
                    cwd: Some("/tmp/project".to_string()),
                    close_pane_when_last: false,
                    screen_text: vec!["$ pwd".to_string(), "/tmp/project".to_string()],
                },
                SurfaceState {
                    mobile_id: None,
                    program_resume: None,
                    native_agent_session: None,
                    surface_id: 12,
                    title: Some("Agent".to_string()),
                    owner: Some("subagent".to_string()),
                    cwd: Some("/tmp/project/crates".to_string()),
                    close_pane_when_last: true,
                    screen_text: Vec::new(),
                },
            ],
        };

        let encoded = serde_json::to_value(&layout).unwrap();
        assert_eq!(encoded["active_surface_id"], 12);
        assert_eq!(encoded["surfaces"].as_array().unwrap().len(), 2);

        let decoded: PaneLayoutState = serde_json::from_value(encoded).unwrap();
        match decoded {
            PaneLayoutState::Leaf {
                active_surface_id,
                surfaces,
                ..
            } => {
                assert_eq!(active_surface_id, Some(12));
                assert_eq!(surfaces[1].title.as_deref(), Some("Agent"));
                assert_eq!(surfaces[1].owner.as_deref(), Some("subagent"));
                assert!(surfaces[1].close_pane_when_last);
                assert_eq!(surfaces[0].screen_text[1], "/tmp/project");
            }
            PaneLayoutState::Split { .. } => panic!("expected leaf"),
        }
    }
}

impl Session {
    pub fn save(&self) -> anyhow::Result<()> {
        self.save_with(&Self::session_path(), crate::config::write_private_atomic)
    }

    /// Validate the current file even when startup fell back to a fresh layout.
    /// The app supplies its durable atomic writer for normal saves and updates.
    pub fn save_with(
        &self,
        path: &Path,
        write_atomic: impl FnOnce(&Path, &[u8]) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        Self::read_existing(path)?;
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn load() -> anyhow::Result<Self> {
        Ok(Self::read_existing(&Self::session_path())?.unwrap_or_default())
    }

    fn read_existing(path: &Path) -> anyhow::Result<Option<Self>> {
        use anyhow::Context;
        match path.symlink_metadata() {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
            Ok(meta) => anyhow::ensure!(
                meta.is_file(),
                "Expected a regular session file at {}",
                path.display()
            ),
        }
        let bytes =
            std::fs::read(path).with_context(|| format!("Cannot read {}", path.display()))?;
        let session = serde_json::from_slice(&bytes)
            .with_context(|| format!("Cannot parse {}", path.display()))?;
        Ok(Some(session))
    }

    pub fn session_path() -> PathBuf {
        if let Some(path) = std::env::var_os("CON_SESSION_PATH") {
            return PathBuf::from(path);
        }
        con_paths::app_data_dir().join("session.json")
    }
}

impl GlobalHistoryState {
    pub fn save(&self) -> anyhow::Result<()> {
        self.save_at(&Self::history_path())
    }

    fn save_at(&self, path: &std::path::Path) -> anyhow::Result<()> {
        // Startup may have substituted an empty history after a read error.
        // Never let that fallback overwrite the only recoverable copy.
        Self::load_at(path)?;
        crate::config::write_private_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn load() -> anyhow::Result<Self> {
        Self::load_at(&Self::history_path())
    }

    fn load_at(path: &std::path::Path) -> anyhow::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err.into()),
        }
    }

    pub fn history_path() -> PathBuf {
        if let Some(path) = std::env::var_os("CON_HISTORY_PATH") {
            return PathBuf::from(path);
        }
        con_paths::app_data_dir().join("history.json")
    }
}

#[test]
fn history_replaces_valid_state_but_preserves_unreadable_originals() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let path = dir.join("history.json");
    let mut state = GlobalHistoryState::load_at(&path).unwrap();
    state.input_history.push("first".into());
    state.save_at(&path).unwrap();
    state.input_history.push("second".into());
    state.save_at(&path).unwrap();
    assert_eq!(
        GlobalHistoryState::load_at(&path).unwrap().input_history,
        state.input_history
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    for invalid in [b"{".as_slice(), b"[]invalid", b"\xff"] {
        std::fs::write(&path, invalid).unwrap();
        assert!(GlobalHistoryState::default().save_at(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), invalid);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn layout_fallback_never_replaces_invalid_state() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let path = dir.join("session.json");
    let save = || Session::default().save_with(&path, crate::config::write_private_atomic);
    assert!(Session::read_existing(&path).unwrap().is_none());
    save().unwrap();
    let original = std::fs::read(&path).unwrap();
    assert!(Session::read_existing(&path).unwrap().is_some());
    for broken in [b"{".as_slice(), b"{}", b"", b"\xff"] {
        std::fs::write(&path, broken).unwrap();
        assert!(save().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), broken);
    }
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(save().is_err());
    std::fs::remove_dir(&path).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("missing"), &path).unwrap();
        assert!(save().is_err());
        assert!(path.is_symlink());
        std::fs::remove_file(&path).unwrap();
    }
    std::fs::write(&path, original).unwrap();
    save().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
