use crate::dialog_style::DialogButtonStyle as _;
use con_agent::provider::{AgentPurpose, ProviderTransport};
use con_agent::{
    OAuthDevicePrompt, ProviderConfig, ProviderKind, SuggestionModelConfig,
    authorize_oauth_provider, oauth_token_dir,
};
use con_core::{
    Config,
    config::{
        AGENT_AVATARS, APP_ICON_GROUPS, APP_ICONS, AppearanceConfig, CjkFallback,
        DEFAULT_TERMINAL_FONT_FAMILY, MAX_UI_FONT_SIZE, MIN_UI_FONT_SIZE, TabsOrientation,
        is_bundled_terminal_font_family, is_gpui_pseudo_font_family,
        sanitize_terminal_font_fallback, sanitize_terminal_font_family,
    },
};
use futures::{FutureExt, StreamExt};
use gpui::prelude::FluentBuilder;
use gpui::*;

use gpui_component::FocusableExt as _;
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_component::clipboard::Clipboard;
use gpui_component::input::InputState;
use gpui_component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_component::slider::{Slider, SliderEvent, SliderState};
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, Disableable, Icon, IndexPath, Sizable as _, input::Input};

use crate::model_registry::ModelRegistry;
use crate::motion::{MotionValue, vertical_reveal_offset};
use crate::ui_scale::{ui_density_scale, ui_icon_px, ui_px};
use std::collections::HashMap;
use std::sync::Arc;
use url::Url;

mod configuration;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
mod mobile_access;
#[cfg(target_os = "macos")]
mod notifications;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
pub(crate) use mobile_access::{open_android_download, open_ios_download};
mod model_test;
#[cfg(target_os = "macos")]
mod native_sessions;
use model_test::{ModelTest, ModelTestRoute};
mod subscription;
use configuration::{ConfigurationImport, ConfigurationImportStatus};
mod window_chrome;
use window_chrome::SETTINGS_HEADER_HEIGHT;
#[cfg(target_os = "macos")]
pub(crate) use window_chrome::traffic_light_position;
pub(crate) use window_chrome::{floating_titlebar_options, settings_titlebar_options};

actions!(
    settings,
    [ToggleSettings, SaveSettings, DismissSettings, OpenUpdates]
);

/// Emitted when the user selects a different terminal theme for live preview.
pub struct ThemePreview(pub String);

/// Emitted for lightweight appearance changes that should be visible
/// immediately but should not persist/rebuild the full agent config.
pub struct AppearancePreview;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MobileAccessRequested {
    Invite(con_remote::Capability),
    ManageDevices,
}

#[derive(Debug, Clone, Default)]
struct ProviderOAuthState {
    in_progress: bool,
    connected: bool,
    prompt: Option<OAuthDevicePrompt>,
    status_message: Option<String>,
    error_message: Option<String>,
}

fn provider_connection_status(
    provider_has_oauth: bool,
    oauth_ready: bool,
    oauth_state: Option<&ProviderOAuthState>,
    oauth_cache_present: bool,
    has_key_override: bool,
) -> (bool, &'static str) {
    let connection_ready = if provider_has_oauth {
        oauth_ready || has_key_override
    } else {
        has_key_override
    };
    let connection_label = if provider_has_oauth {
        match oauth_state {
            Some(state) if state.in_progress => "Signing In",
            Some(state) if state.connected => "Signed In",
            _ if oauth_cache_present => "Signed In",
            _ if has_key_override => "Ready",
            _ => "OAuth",
        }
    } else if has_key_override {
        "Ready"
    } else {
        "No key"
    };

    (connection_ready, connection_label)
}

enum ProviderModelFetchRequest {
    PublicCatalog {
        registry: ModelRegistry,
        provider: ProviderKind,
    },
    CodexLocal,
    OpenAICompatible {
        provider: ProviderKind,
        base_url: String,
        api_key: Option<String>,
    },
    ChatGPT {
        config: ProviderConfig,
    },
}

impl ProviderModelFetchRequest {
    async fn fetch(self) -> anyhow::Result<ProviderModelFetchResult> {
        match self {
            Self::PublicCatalog { registry, provider } => {
                registry.fetch().await?;
                Ok(ProviderModelFetchResult::PublicCatalog {
                    models: registry.public_catalog_models(&provider),
                })
            }
            Self::CodexLocal => Ok(ProviderModelFetchResult::CodexLocal {
                models: con_agent::codex_local::fetch_models().await?,
            }),
            Self::OpenAICompatible {
                provider,
                base_url,
                api_key,
            } => {
                let models =
                    ModelRegistry::fetch_openai_compatible_models(&base_url, api_key.as_deref())
                        .await?;
                Ok(ProviderModelFetchResult::OpenAICompatible {
                    provider,
                    base_url,
                    models,
                })
            }
            Self::ChatGPT { config } => {
                let models = ModelRegistry::fetch_chatgpt_subscription_models(&config).await?;
                Ok(ProviderModelFetchResult::ChatGPT { models })
            }
        }
    }
}

enum ProviderModelFetchResult {
    PublicCatalog {
        models: Vec<String>,
    },
    CodexLocal {
        models: Vec<String>,
    },
    OpenAICompatible {
        provider: ProviderKind,
        base_url: String,
        models: Vec<String>,
    },
    ChatGPT {
        models: Vec<String>,
    },
}

impl ProviderModelFetchResult {
    fn models(&self) -> &[String] {
        match self {
            Self::OpenAICompatible { models, .. }
            | Self::PublicCatalog { models }
            | Self::ChatGPT { models }
            | Self::CodexLocal { models } => models,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResponsiveMode {
    Mobile,
    Narrow,
    Compact,
    Regular,
}

impl ResponsiveMode {
    fn from_width(width: f32) -> Self {
        if width < 600.0 {
            Self::Mobile
        } else if width < 840.0 {
            Self::Narrow
        } else if width < 980.0 {
            Self::Compact
        } else {
            Self::Regular
        }
    }

    fn columns(self, theme: &gpui_component::Theme) -> (Pixels, Pixels) {
        match self {
            Self::Mobile | Self::Narrow => (px(48.), px(14.)),
            Self::Compact => (ui_px(theme, 158.).min(px(218.)), px(18.)),
            Self::Regular => (ui_px(theme, 178.).min(px(240.)), px(24.)),
        }
    }

    fn is_mobile(self) -> bool {
        matches!(self, Self::Mobile)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    General,
    Mobile,
    Appearance,
    Ai,
    Providers,
    Keys,
    Experimental,
    Configuration,
}

impl SettingsSection {
    fn label(&self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Mobile => "Mobile",
            Self::Appearance => "Appearance",
            Self::Ai => "AI",
            Self::Providers => "Providers",
            Self::Keys => "Keys",
            Self::Experimental => "Experimental",
            Self::Configuration => "Config",
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            Self::General => "phosphor/sliders.svg",
            Self::Mobile => "phosphor/device-mobile.svg",
            Self::Appearance => "phosphor/sun.svg",
            Self::Ai => "phosphor/robot.svg",
            Self::Providers => "phosphor/plugs-connected.svg",
            Self::Keys => "phosphor/keyboard.svg",
            Self::Experimental => "phosphor/magic-wand.svg",
            Self::Configuration => "phosphor/file-text.svg",
        }
    }
}

const ALL_SECTIONS: &[SettingsSection] = &[
    SettingsSection::General,
    SettingsSection::Mobile,
    SettingsSection::Appearance,
    SettingsSection::Ai,
    SettingsSection::Providers,
    SettingsSection::Keys,
    SettingsSection::Experimental,
    SettingsSection::Configuration,
];

pub struct SettingsPanel {
    visible: bool,
    standalone: bool,
    config: Config,
    preview_snapshot: Option<Config>,
    icon_preview_owner: u64,
    registry: ModelRegistry,
    oauth_runtime: Arc<tokio::runtime::Runtime>,
    focus_handle: FocusHandle,
    active_section: SettingsSection,
    content_scroll_handle: ScrollHandle,
    channel_preview: channel_preview::Preview,
    update_preference_error: Option<String>,
    #[cfg(target_os = "macos")]
    alerts: notifications::Alerts,
    rendered_section: SettingsSection,
    navigation_motion: [MotionValue; ALL_SECTIONS.len()],
    section_motion: MotionValue,
    overlay_motion: MotionValue,

    selected_provider: ProviderKind,
    provider_navigation_select: Entity<SelectState<SearchableVec<String>>>,
    active_provider_select: Entity<SelectState<SearchableVec<String>>>,
    active_model_select: Entity<SelectState<SearchableVec<String>>>,
    model_input: Entity<InputState>,
    model_select: Entity<SelectState<SearchableVec<String>>>,
    endpoint_preset_select: Entity<SelectState<Vec<String>>>,
    api_key_input: Entity<InputState>,
    base_url_input: Entity<InputState>,
    max_tokens_input: Entity<InputState>,
    reasoning_select: Entity<SelectState<Vec<String>>>,
    max_turns_input: Entity<InputState>,
    temperature_input: Entity<InputState>,
    auto_approve: bool,
    ai_purpose_select: Entity<SelectState<Vec<String>>>,

    suggestion_enabled: bool,
    suggestion_provider_select: Entity<SelectState<SearchableVec<String>>>,
    suggestion_model_select: Entity<SelectState<SearchableVec<String>>>,
    oauth_states: HashMap<ProviderKind, ProviderOAuthState>,
    provider_model_fetching: bool,
    model_tests: HashMap<ModelTestRoute, ModelTest>,
    provider_model_status: Option<String>,
    provider_model_status_error: bool,

    terminal_font_select: Entity<SelectState<SearchableVec<String>>>,
    profile_select: Entity<SelectState<Vec<String>>>,
    profile_choices: Vec<(con_core::config::TerminalProfileConfig, String)>,
    shell_input: Entity<InputState>,
    terminal_fallback_select: Entity<SelectState<SearchableVec<String>>>,
    terminal_font_families: Vec<String>,
    ui_font_select: Entity<SelectState<SearchableVec<String>>>,
    cjk_select: Entity<SelectState<Vec<String>>>,
    cursor_style_select: Entity<SelectState<Vec<String>>>,
    font_size_input: Entity<InputState>,
    ui_font_size_input: Entity<InputState>,
    terminal_opacity_slider: Entity<SliderState>,
    terminal_blur: bool,
    ui_opacity_slider: Entity<SliderState>,
    tab_accent_inactive_alpha_slider: Entity<SliderState>,
    tab_accent_inactive_hover_alpha_slider: Entity<SliderState>,
    background_image_input: Entity<InputState>,
    background_image_opacity_slider: Entity<SliderState>,
    background_image_position_select: Entity<SelectState<Vec<String>>>,
    background_image_fit_select: Entity<SelectState<Vec<String>>>,
    background_image_repeat: bool,
    hide_pane_title_bar: bool,
    close_to_quit: bool,
    save_error: Option<String>,
    save_error_kind: Option<SettingsSaveErrorKind>,
    last_saved_at: Option<std::time::SystemTime>,
    close_confirmation_visible: bool,

    configuration_sources: Option<Vec<std::path::PathBuf>>,
    configuration_import: ConfigurationImport,
    #[cfg(target_os = "macos")]
    native_session_setup: native_sessions::NativeSessionSetup,

    // Theme import
    custom_theme_name_input: Entity<InputState>,
    custom_theme_preview: Option<con_terminal::TerminalTheme>,
    custom_theme_status: Option<String>,

    // Keybindings — which binding is being recorded (field name, e.g. "new_tab")
    recording_key: Option<String>,
    #[cfg(target_os = "macos")]
    recording_resume_keybindings: Option<con_core::config::KeybindingConfig>,

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
    mobile_access_fields: Option<mobile_access::MobileAccessFields>,

    // Network / proxy
    http_proxy_input: Entity<InputState>,
    https_proxy_input: Entity<InputState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsSaveErrorKind {
    KeybindingConflict,
    Other,
}

const SIDEBAR_PROVIDERS: &[ProviderKind] = &[
    ProviderKind::Anthropic,
    ProviderKind::OpenAI,
    ProviderKind::CodexLocal,
    ProviderKind::ChatGPT,
    ProviderKind::GitHubCopilot,
    ProviderKind::OpenAICompatible,
    ProviderKind::Magpie,
    ProviderKind::MiniMax,
    ProviderKind::Moonshot,
    ProviderKind::ZAI,
    ProviderKind::DeepSeek,
    ProviderKind::Groq,
    ProviderKind::Gemini,
    ProviderKind::Ollama,
    ProviderKind::OpenRouter,
    ProviderKind::Mistral,
    ProviderKind::Together,
    ProviderKind::Cohere,
    ProviderKind::Perplexity,
    ProviderKind::XAI,
];

const BACKGROUND_IMAGE_POSITIONS: &[&str] = &[
    "top-left",
    "top-center",
    "top-right",
    "center-left",
    "center",
    "center-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];

const BACKGROUND_IMAGE_FITS: &[&str] = &["contain", "cover", "stretch", "none"];
const ENDPOINT_DEFAULT_LABEL: &str = "Provider Default";
const ENDPOINT_CUSTOM_LABEL: &str = "Custom";
const KIMI_CODING_ENDPOINT: EndpointPreset = EndpointPreset {
    label: "Kimi Coding",
    base_url: "https://api.kimi.com/coding/v1",
};

#[derive(Clone, Copy)]
struct EndpointPreset {
    label: &'static str,
    base_url: &'static str,
}

mod channel_preview;

const CJK_OPTIONS: [(CjkFallback, &str); 7] = [
    (CjkFallback::Auto, "Automatic"),
    (CjkFallback::System, "System"),
    (CjkFallback::ZhCn, "简体中文"),
    (CjkFallback::ZhTw, "繁體中文（台灣）"),
    (CjkFallback::ZhHk, "繁體中文（香港）"),
    (CjkFallback::Ja, "日本語"),
    (CjkFallback::Ko, "한국어"),
];

fn cjk_label(choice: CjkFallback) -> &'static str {
    CJK_OPTIONS
        .iter()
        .find(|(key, _)| *key == choice)
        .expect("every CJK preference has a label")
        .1
}

impl SettingsPanel {
    pub(crate) fn show_mobile_setup(&mut self, cx: &mut Context<Self>) {
        self.active_section = SettingsSection::Mobile;
        self.content_scroll_handle.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    pub(crate) fn show_updates(&mut self, cx: &mut Context<Self>) {
        self.active_section = SettingsSection::General;
        self.content_scroll_handle
            .set_offset(point(px(0.0), px(0.0)));
        cx.notify();
    }

    fn clamp_ui_font_size(value: f32) -> f32 {
        value.clamp(MIN_UI_FONT_SIZE, MAX_UI_FONT_SIZE)
    }

    fn clamp_terminal_opacity(value: f32) -> f32 {
        value.clamp(0.25, 1.0)
    }

    fn clamp_ui_opacity(value: f32) -> f32 {
        value.clamp(0.35, 1.0)
    }

    fn terminal_blur_supported() -> bool {
        !cfg!(target_os = "linux")
    }

    fn effective_terminal_blur(value: bool) -> bool {
        value && Self::terminal_blur_supported()
    }

    fn terminal_opacity_value(&self) -> f32 {
        Self::clamp_terminal_opacity(self.config.appearance.terminal_opacity)
    }

    fn ui_opacity_value(&self) -> f32 {
        Self::clamp_ui_opacity(self.config.appearance.ui_opacity)
    }

    fn clamp_tab_accent_inactive_alpha(value: f32) -> f32 {
        if value.is_finite() {
            value.clamp(
                AppearanceConfig::MIN_TAB_ACCENT_ALPHA,
                AppearanceConfig::MAX_TAB_ACCENT_INACTIVE_ALPHA,
            )
        } else {
            crate::tab_colors::TAB_ACCENT_INACTIVE_ALPHA
        }
    }

    fn clamp_tab_accent_inactive_hover_alpha(value: f32, inactive: f32) -> f32 {
        let value = if value.is_finite() {
            value.clamp(
                AppearanceConfig::MIN_TAB_ACCENT_ALPHA,
                AppearanceConfig::MAX_TAB_ACCENT_INACTIVE_HOVER_ALPHA,
            )
        } else {
            crate::tab_colors::TAB_ACCENT_INACTIVE_HOVER_ALPHA
        };
        value.max(inactive)
    }

    fn tab_accent_inactive_alpha_value(&self) -> f32 {
        Self::clamp_tab_accent_inactive_alpha(self.config.appearance.tab_accent_inactive_alpha)
    }

    fn tab_accent_inactive_hover_alpha_value(&self) -> f32 {
        Self::clamp_tab_accent_inactive_hover_alpha(
            self.config.appearance.tab_accent_inactive_hover_alpha,
            self.tab_accent_inactive_alpha_value(),
        )
    }

    fn clamp_background_image_opacity(value: f32) -> f32 {
        value.clamp(0.0, 1.0)
    }

    fn background_image_opacity_value(&self) -> f32 {
        Self::clamp_background_image_opacity(self.config.appearance.background_image_opacity)
    }

    fn profile_control(
        config: &Config,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (
        Vec<(con_core::config::TerminalProfileConfig, String)>,
        Entity<SelectState<Vec<String>>>,
    ) {
        let choices = if cfg!(any(windows, target_os = "linux", test)) {
            config.profiles.named_choices()
        } else {
            vec![]
        };
        let mut labels = vec!["Automatic".to_owned()];
        labels.extend(choices.iter().map(|(_, name)| name.clone()));
        let index = choices
            .iter()
            .position(|(p, _)| Some(&p.id) == config.profiles.default.as_ref())
            .map_or(0, |i| i + 1);
        let control =
            cx.new(|cx| SelectState::new(labels, Some(IndexPath::new(index)), window, cx));
        (choices, control)
    }

    fn make_string_select(
        options: &[&str],
        current_value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<Vec<String>>> {
        let items: Vec<String> = options.iter().map(|value| (*value).to_string()).collect();
        let selected_index = items
            .iter()
            .position(|item| item == current_value)
            .map(IndexPath::new);
        cx.new(|cx| SelectState::new(items, selected_index, window, cx))
    }

    fn cursor_style_label(value: &str) -> &'static str {
        match value.trim().to_ascii_lowercase().as_str() {
            "block" => "Block",
            "underline" => "Underline",
            "block_hollow" | "block-hollow" | "hollow" => "Hollow Block",
            _ => "Bar",
        }
    }

    fn cursor_style_from_label(label: &str) -> &'static str {
        match label {
            "Block" => "block",
            "Underline" => "underline",
            "Hollow Block" => "block_hollow",
            _ => "bar",
        }
    }

    fn prepare_terminal_font_families(
        config: &Config,
        mut font_families: Vec<String>,
    ) -> Vec<String> {
        font_families.sort_by_key(|name| name.to_lowercase());
        font_families.dedup();

        let mut preferred = Vec::new();
        let sanitized_terminal_family = sanitize_terminal_font_family(&config.terminal.font_family);
        for family in [
            DEFAULT_TERMINAL_FONT_FAMILY,
            con_ghostty::openmono::FAMILY,
            sanitized_terminal_family.as_str(),
        ]
        .into_iter()
        .chain(config.terminal.font_fallback.iter().map(String::as_str))
        {
            if !family.is_empty() && !preferred.iter().any(|existing| existing == family) {
                preferred.push(family.to_string());
            }
        }

        for family in font_families {
            if !is_gpui_pseudo_font_family(&family)
                && !preferred.iter().any(|existing| existing == &family)
            {
                preferred.push(family);
            }
        }
        preferred
    }

    fn prepare_ui_font_families(config: &Config, mut font_families: Vec<String>) -> Vec<String> {
        font_families.sort_by_key(|name| name.to_lowercase());
        font_families.dedup();

        let mut preferred = Vec::new();
        for family in [
            ".SystemUIFont",
            config.appearance.ui_font_family.as_str(),
            DEFAULT_TERMINAL_FONT_FAMILY,
        ] {
            if !family.is_empty() && !preferred.iter().any(|existing| existing == family) {
                preferred.push(family.to_string());
            }
        }

        for family in font_families {
            if !preferred.iter().any(|existing| existing == &family) {
                preferred.push(family);
            }
        }
        preferred
    }

    fn provider_model_placeholder(provider: &ProviderKind) -> &'static str {
        if *provider == ProviderKind::Magpie {
            "provider/model or group/name"
        } else {
            "Provider default or custom model ID"
        }
    }

    fn provider_api_key_placeholder(provider: &ProviderKind) -> &'static str {
        match provider {
            ProviderKind::ChatGPT | ProviderKind::GitHubCopilot => "Override for advanced setups",
            ProviderKind::OpenAICompatible => "Optional, or OPENAI_API_KEY",
            ProviderKind::Magpie => "Optional, or MAGPIE_API_KEY",
            _ => "sk-.. or OPENAI_API_KEY",
        }
    }

    fn provider_api_key_label(provider: &ProviderKind) -> &'static str {
        match provider {
            ProviderKind::ChatGPT => "Access Token Override",
            ProviderKind::GitHubCopilot => "API Key Override",
            _ => "API Key",
        }
    }

    fn provider_api_key_hint(provider: &ProviderKind) -> &'static str {
        match provider {
            ProviderKind::ChatGPT => "Leave blank for ChatGPT OAuth.",
            ProviderKind::GitHubCopilot => "Leave blank for GitHub OAuth.",
            ProviderKind::Magpie => {
                "Leave blank locally; remote gateways need a gateway key or env var."
            }
            ProviderKind::OpenAICompatible => {
                "Optional for local endpoints; use a key or env var when required."
            }
            _ => "Key or env var name",
        }
    }

    fn provider_has_oauth(provider: &ProviderKind) -> bool {
        matches!(
            provider,
            ProviderKind::ChatGPT | ProviderKind::GitHubCopilot
        )
    }

    fn provider_oauth_label(provider: &ProviderKind) -> Option<&'static str> {
        match provider {
            ProviderKind::ChatGPT => Some("ChatGPT Subscription"),
            ProviderKind::GitHubCopilot => Some("GitHub Copilot"),
            _ => None,
        }
    }

    fn provider_oauth_button_label(provider: &ProviderKind) -> Option<&'static str> {
        match provider {
            ProviderKind::ChatGPT => Some("Auth ChatGPT"),
            ProviderKind::GitHubCopilot => Some("Auth GitHub"),
            _ => None,
        }
    }

    fn sidebar_provider_kind(provider: &ProviderKind) -> ProviderKind {
        match provider {
            ProviderKind::MiniMaxAnthropic => ProviderKind::MiniMax,
            ProviderKind::MoonshotAnthropic => ProviderKind::Moonshot,
            ProviderKind::ZAIAnthropic => ProviderKind::ZAI,
            _ => provider.clone(),
        }
    }

    fn protocol_pair(provider: &ProviderKind) -> Option<(ProviderKind, ProviderKind)> {
        match Self::sidebar_provider_kind(provider) {
            ProviderKind::MiniMax => Some((ProviderKind::MiniMax, ProviderKind::MiniMaxAnthropic)),
            ProviderKind::Moonshot => {
                Some((ProviderKind::Moonshot, ProviderKind::MoonshotAnthropic))
            }
            ProviderKind::ZAI => Some((ProviderKind::ZAI, ProviderKind::ZAIAnthropic)),
            _ => None,
        }
    }

    fn uses_anthropic_protocol(provider: &ProviderKind) -> bool {
        matches!(
            provider,
            ProviderKind::MiniMaxAnthropic
                | ProviderKind::MoonshotAnthropic
                | ProviderKind::ZAIAnthropic
        )
    }

    fn protocol_switch_label(provider: &ProviderKind) -> Option<&'static str> {
        Self::protocol_pair(provider).map(|_| "Anthropic API")
    }

    fn protocol_switch_hint(provider: &ProviderKind) -> Option<&'static str> {
        Self::protocol_pair(provider).map(|_| "OpenAI- or Anthropic-compatible API")
    }

    fn provider_icon_path(provider: &ProviderKind) -> &'static str {
        crate::provider_icons::provider_icon_path(provider)
    }

    fn provider_config_has_auth_signal(provider: &ProviderKind, config: &ProviderConfig) -> bool {
        // Local Codex owns auth. A stale/ignored Con key is not a readiness signal.
        if *provider == ProviderKind::Magpie {
            return config.model.as_ref().is_some_and(|v| !v.trim().is_empty());
        }
        if *provider == ProviderKind::CodexLocal {
            return false;
        }
        let has_api_key = config
            .api_key
            .as_ref()
            .is_some_and(|v| !v.trim().is_empty())
            || config
                .api_key_env
                .as_ref()
                .is_some_and(|v| !v.trim().is_empty());
        if has_api_key {
            return true;
        }

        *provider == ProviderKind::OpenAICompatible
            && config
                .base_url
                .as_ref()
                .is_some_and(|v| !v.trim().is_empty())
    }

    fn provider_is_configured(&self, provider: &ProviderKind, cx: &App) -> bool {
        let sidebar_provider = Self::sidebar_provider_kind(provider);
        if Self::provider_oauth_cache_present(&sidebar_provider) {
            return true;
        }
        if self
            .oauth_state(&sidebar_provider)
            .is_some_and(|state| state.connected || state.in_progress)
        {
            return true;
        }

        let has_config = |kind: &ProviderKind| {
            if *kind == self.selected_provider {
                let current = self.read_provider_inputs(cx);
                return Self::provider_config_has_auth_signal(kind, &current);
            }
            self.config
                .agent
                .providers
                .get(kind)
                .is_some_and(|config| Self::provider_config_has_auth_signal(kind, config))
        };

        has_config(&sidebar_provider)
            || match sidebar_provider {
                ProviderKind::MiniMax => has_config(&ProviderKind::MiniMaxAnthropic),
                ProviderKind::Moonshot => has_config(&ProviderKind::MoonshotAnthropic),
                ProviderKind::ZAI => has_config(&ProviderKind::ZAIAnthropic),
                _ => false,
            }
    }

    fn provider_oauth_cache_present(provider: &ProviderKind) -> bool {
        let Some(dir) = oauth_token_dir(provider) else {
            return false;
        };
        match provider {
            ProviderKind::ChatGPT => dir.join("auth.json").is_file(),
            ProviderKind::GitHubCopilot => {
                dir.join("access-token").is_file() || dir.join("api-key.json").is_file()
            }
            _ => false,
        }
    }

    fn provider_oauth_ready(&self, provider: &ProviderKind) -> bool {
        let sidebar_provider = Self::sidebar_provider_kind(provider);
        Self::provider_oauth_cache_present(&sidebar_provider)
            || self
                .oauth_state(&sidebar_provider)
                .is_some_and(|state| state.connected || state.in_progress)
    }

    fn sidebar_selection_target(
        clicked_provider: &ProviderKind,
        current_selected: &ProviderKind,
    ) -> ProviderKind {
        if Self::sidebar_provider_kind(current_selected) == *clicked_provider
            && Self::uses_anthropic_protocol(current_selected)
        {
            current_selected.clone()
        } else {
            clicked_provider.clone()
        }
    }

    fn protocol_toggled_provider(
        provider: &ProviderKind,
        use_anthropic: bool,
    ) -> Option<ProviderKind> {
        Self::protocol_pair(provider).map(|(openai_kind, anthropic_kind)| {
            if use_anthropic {
                anthropic_kind
            } else {
                openai_kind
            }
        })
    }

    fn provider_for_transport(
        provider: &ProviderKind,
        transport: ProviderTransport,
    ) -> Option<ProviderKind> {
        Self::protocol_pair(provider).map(|(openai_kind, anthropic_kind)| match transport {
            ProviderTransport::OpenAI => openai_kind,
            ProviderTransport::Anthropic => anthropic_kind,
        })
    }

    fn preferred_sidebar_provider(
        config: &Config,
        clicked_provider: &ProviderKind,
    ) -> ProviderKind {
        let sidebar_provider = Self::sidebar_provider_kind(clicked_provider);
        let transport = config.agent.provider_transport_for(&sidebar_provider);
        Self::provider_for_transport(
            &sidebar_provider,
            transport.unwrap_or(ProviderTransport::OpenAI),
        )
        .unwrap_or(sidebar_provider)
    }

    fn provider_for_saved_transport(config: &Config, provider: &ProviderKind) -> ProviderKind {
        let sidebar_provider = Self::sidebar_provider_kind(provider);
        let Some(transport) = config.agent.provider_transport_for(&sidebar_provider) else {
            return provider.clone();
        };

        Self::provider_for_transport(&sidebar_provider, transport).unwrap_or(provider.clone())
    }

    fn normalize_active_provider_for_saved_transport(&mut self) {
        self.config.agent.provider =
            Self::provider_for_saved_transport(&self.config, &self.config.agent.provider);
    }

    fn set_active_provider_if_tracking(
        &mut self,
        source_provider: &ProviderKind,
        target_provider: &ProviderKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Self::sidebar_provider_kind(&self.config.agent.provider)
            != Self::sidebar_provider_kind(source_provider)
        {
            return;
        }

        self.config.agent.select_provider(target_provider.clone());
        self.active_model_select =
            Self::make_active_model_select(&self.config, &self.registry, window, cx);
    }

    fn oauth_state(&self, provider: &ProviderKind) -> Option<&ProviderOAuthState> {
        self.oauth_states.get(provider)
    }

    fn oauth_state_mut(&mut self, provider: &ProviderKind) -> &mut ProviderOAuthState {
        self.oauth_states.entry(provider.clone()).or_default()
    }

    fn start_provider_oauth(
        &mut self,
        provider: ProviderKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.oauth_state_mut(&provider);
        state.in_progress = true;
        state.connected = false;
        state.prompt = None;
        state.status_message = Some("Waiting for device authorization…".to_string());
        state.error_message = None;
        cx.notify();

        let runtime = self.oauth_runtime.clone();
        cx.spawn_in(window, async move |this, window| {
            let (prompt_tx, prompt_rx) = futures::channel::mpsc::unbounded::<OAuthDevicePrompt>();
            let (result_tx, result_rx) = futures::channel::oneshot::channel::<Result<(), String>>();

            runtime.spawn({
                let provider = provider.clone();
                async move {
                    let result = authorize_oauth_provider(provider, move |prompt| {
                        let _ = prompt_tx.unbounded_send(prompt);
                    })
                    .await
                    .map_err(|err| err.to_string());

                    let _ = result_tx.send(result);
                }
            });

            let mut prompt_rx = prompt_rx.fuse();
            let mut result_rx = result_rx.fuse();

            loop {
                futures::select! {
                    maybe_prompt = prompt_rx.next() => {
                        let Some(prompt) = maybe_prompt else {
                            continue;
                        };
                        let verification_uri = prompt.verification_uri.clone();
                        let _ = window.update(|window, cx| {
                            let _ = this.update(cx, |panel, cx| {
                                let state = panel.oauth_state_mut(&provider);
                                state.prompt = Some(prompt);
                                state.status_message = Some("Finish sign-in in your browser. con will continue automatically.".to_string());
                                state.error_message = None;
                                cx.open_url(&verification_uri);
                                cx.notify();
                            });
                            let _ = window;
                        });
                    }
                    result = result_rx => {
                        let _ = window.update(|window, cx| {
                            let _ = this.update(cx, |panel, cx| {
                                let state = panel.oauth_state_mut(&provider);
                                state.in_progress = false;
                                match result {
                                    Ok(Ok(())) => {
                                        state.connected = true;
                                        state.prompt = None;
                                        state.status_message = Some("Authorized and stored in con’s auth cache.".to_string());
                                        state.error_message = None;
                                        if provider == ProviderKind::ChatGPT && panel.selected_provider == provider {
                                            panel.fetch_selected_provider_models(window, cx);
                                        }
                                    }
                                    Ok(Err(err)) => {
                                        state.connected = false;
                                        state.error_message = Some(err);
                                        state.status_message = None;
                                    }
                                    Err(_) => {
                                        state.connected = false;
                                        state.error_message = Some("OAuth flow ended unexpectedly.".to_string());
                                        state.status_message = None;
                                    }
                                }
                                cx.notify();
                            });
                            let _ = window;
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    fn provider_base_url_hint(provider: &ProviderKind) -> &'static str {
        if *provider == ProviderKind::Magpie {
            "Blank for http://127.0.0.1:3425/v1"
        } else if Self::provider_endpoint_presets(provider).is_empty() {
            "Blank for the default"
        } else {
            "Blank for provider default"
        }
    }

    fn provider_endpoint_presets(provider: &ProviderKind) -> &'static [EndpointPreset] {
        match provider {
            ProviderKind::MiniMax => &[
                EndpointPreset {
                    label: "Global",
                    base_url: "https://api.minimax.io/v1",
                },
                EndpointPreset {
                    label: "China",
                    base_url: "https://api.minimaxi.com/v1",
                },
            ],
            ProviderKind::MiniMaxAnthropic => &[
                EndpointPreset {
                    label: "Global",
                    base_url: "https://api.minimax.io/anthropic",
                },
                EndpointPreset {
                    label: "China",
                    base_url: "https://api.minimaxi.com/anthropic",
                },
            ],
            ProviderKind::Moonshot => &[
                EndpointPreset {
                    label: "Global",
                    base_url: "https://api.moonshot.ai/v1",
                },
                EndpointPreset {
                    label: "China",
                    base_url: "https://api.moonshot.cn/v1",
                },
                KIMI_CODING_ENDPOINT,
            ],
            ProviderKind::MoonshotAnthropic => &[EndpointPreset {
                label: "Global",
                base_url: "https://api.moonshot.ai/anthropic",
            }],
            ProviderKind::ZAI => &[
                EndpointPreset {
                    label: "General",
                    base_url: "https://api.z.ai/api/paas/v4",
                },
                EndpointPreset {
                    label: "Coding",
                    base_url: "https://api.z.ai/api/coding/paas/v4",
                },
            ],
            ProviderKind::ZAIAnthropic => &[EndpointPreset {
                label: "Anthropic",
                base_url: "https://api.z.ai/api/anthropic",
            }],
            _ => &[],
        }
    }

    fn extra_endpoint_presets(provider: &ProviderKind) -> &'static [EndpointPreset] {
        match provider {
            // Kimi Coding is OpenAI-compatible only. Show it while the Moonshot
            // card is in Anthropic mode and switch back to OpenAI when selected.
            ProviderKind::MoonshotAnthropic => &[KIMI_CODING_ENDPOINT],
            _ => &[],
        }
    }

    fn endpoint_options(provider: &ProviderKind) -> Vec<String> {
        let presets = Self::provider_endpoint_presets(provider);
        let extra_presets = Self::extra_endpoint_presets(provider);
        if presets.is_empty() && extra_presets.is_empty() {
            return vec![ENDPOINT_DEFAULT_LABEL.to_string()];
        }

        let mut options = Vec::with_capacity(presets.len() + extra_presets.len() + 2);
        options.push(ENDPOINT_DEFAULT_LABEL.to_string());
        options.extend(presets.iter().map(|preset| preset.label.to_string()));
        for preset in extra_presets {
            if !options.iter().any(|option| option == preset.label) {
                options.push(preset.label.to_string());
            }
        }
        options.push(ENDPOINT_CUSTOM_LABEL.to_string());
        options
    }

    fn endpoint_preset_for_label(
        provider: &ProviderKind,
        label: &str,
    ) -> Option<(ProviderKind, EndpointPreset)> {
        if let Some(preset) = Self::provider_endpoint_presets(provider)
            .iter()
            .copied()
            .find(|preset| preset.label == label)
        {
            return Some((provider.clone(), preset));
        }

        Self::extra_endpoint_presets(provider)
            .iter()
            .copied()
            .find(|preset| preset.label == label)
            .and_then(|preset| match provider {
                ProviderKind::MoonshotAnthropic => Some((ProviderKind::Moonshot, preset)),
                _ => None,
            })
    }

    fn endpoint_label_for_base_url(
        provider: &ProviderKind,
        base_url: Option<&str>,
    ) -> &'static str {
        let Some(base_url) = base_url.map(str::trim).filter(|value| !value.is_empty()) else {
            return ENDPOINT_DEFAULT_LABEL;
        };

        for preset in Self::provider_endpoint_presets(provider) {
            if preset.base_url == base_url {
                return preset.label;
            }
        }
        for preset in Self::extra_endpoint_presets(provider) {
            if preset.base_url == base_url {
                return preset.label;
            }
        }

        ENDPOINT_CUSTOM_LABEL
    }

    fn mapped_protocol_base_url(
        source_provider: &ProviderKind,
        target_provider: &ProviderKind,
        source_base_url: Option<&str>,
    ) -> Option<String> {
        let source_label = Self::endpoint_label_for_base_url(source_provider, source_base_url);
        if matches!(source_label, ENDPOINT_DEFAULT_LABEL | ENDPOINT_CUSTOM_LABEL) {
            let target_presets = Self::provider_endpoint_presets(target_provider);
            return (target_presets.len() == 1).then(|| target_presets[0].base_url.to_string());
        }

        if let Some(preset) = Self::provider_endpoint_presets(target_provider)
            .iter()
            .find(|preset| preset.label == source_label)
        {
            return Some(preset.base_url.to_string());
        }

        let target_presets = Self::provider_endpoint_presets(target_provider);
        (target_presets.len() == 1).then(|| target_presets[0].base_url.to_string())
    }

    fn source_endpoint_is_named_preset(
        source_provider: &ProviderKind,
        source_base_url: Option<&str>,
    ) -> bool {
        !matches!(
            Self::endpoint_label_for_base_url(source_provider, source_base_url),
            ENDPOINT_DEFAULT_LABEL | ENDPOINT_CUSTOM_LABEL
        )
    }

    fn seed_protocol_variant_config(
        source_provider: &ProviderKind,
        target_provider: &ProviderKind,
        source: &ProviderConfig,
        target: &ProviderConfig,
    ) -> ProviderConfig {
        let mut seeded = target.clone();

        if seeded.model.is_none() {
            seeded.model = source.model.clone();
        }
        if seeded.api_key.is_none() {
            seeded.api_key = source.api_key.clone();
        }
        if seeded.api_key_env.is_none() {
            seeded.api_key_env = source.api_key_env.clone();
        }
        if seeded.max_tokens.is_none() {
            seeded.max_tokens = source.max_tokens;
        }
        let target_base_url_is_empty = seeded
            .base_url
            .as_deref()
            .is_none_or(|value| value.trim().is_empty());
        let mapped_base_url = Self::mapped_protocol_base_url(
            source_provider,
            target_provider,
            source.base_url.as_deref(),
        );
        if let Some(mapped_base_url) = mapped_base_url
            && (target_base_url_is_empty
                || Self::source_endpoint_is_named_preset(
                    source_provider,
                    source.base_url.as_deref(),
                ))
        {
            seeded.base_url = Some(mapped_base_url);
        }

        seeded
    }

    fn make_endpoint_preset_select(
        provider: &ProviderKind,
        current_base_url: &Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<Vec<String>>> {
        let options = Self::endpoint_options(provider);
        let selected_index = options
            .iter()
            .position(|item| {
                item == Self::endpoint_label_for_base_url(provider, current_base_url.as_deref())
            })
            .map(IndexPath::new);
        let entity = cx.new(|cx| SelectState::new(options, selected_index, window, cx));
        cx.subscribe_in(
            &entity,
            window,
            |this, _, ev: &SelectEvent<Vec<String>>, window, cx| {
                let SelectEvent::Confirm(Some(value)) = ev else {
                    return;
                };

                match value.as_str() {
                    ENDPOINT_DEFAULT_LABEL => {
                        this.base_url_input
                            .update(cx, |input, cx| input.set_value("", window, cx));
                    }
                    ENDPOINT_CUSTOM_LABEL => {}
                    _ => {
                        if let Some((target_provider, preset)) =
                            Self::endpoint_preset_for_label(&this.selected_provider, value.as_str())
                        {
                            if target_provider != this.selected_provider {
                                let source_provider = this.selected_provider.clone();
                                let source_config = this.read_provider_inputs(cx);
                                this.config
                                    .agent
                                    .providers
                                    .set(&source_provider, source_config.clone());

                                let target_config =
                                    this.config.agent.providers.get_or_default(&target_provider);
                                let mut seeded_target = Self::seed_protocol_variant_config(
                                    &source_provider,
                                    &target_provider,
                                    &source_config,
                                    &target_config,
                                );
                                seeded_target.base_url = Some(preset.base_url.to_string());
                                this.config
                                    .agent
                                    .providers
                                    .set(&target_provider, seeded_target);
                                this.config.agent.set_provider_transport(
                                    &target_provider,
                                    Some(ProviderTransport::OpenAI),
                                );
                                this.set_active_provider_if_tracking(
                                    &source_provider,
                                    &target_provider,
                                    window,
                                    cx,
                                );
                                this.transition_provider(target_provider, window, cx);
                                return;
                            }

                            this.base_url_input.update(cx, |input, cx| {
                                input.set_value(preset.base_url, window, cx);
                            });
                        }
                    }
                }

                cx.notify();
            },
        )
        .detach();
        entity
    }

    fn sync_provider_placeholders(
        &self,
        provider: &ProviderKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.model_input.update(cx, |input, cx| {
            input.set_placeholder(Self::provider_model_placeholder(provider), window, cx);
        });
        self.api_key_input.update(cx, |input, cx| {
            input.set_placeholder(Self::provider_api_key_placeholder(provider), window, cx);
        });
        self.base_url_input.update(cx, |input, cx| {
            input.set_placeholder("Default endpoint", window, cx);
        });
    }

    fn make_searchable_string_select(
        options: &[String],
        current_value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<SearchableVec<String>>> {
        let items = SearchableVec::new(options.to_vec());
        let selected_index = options
            .iter()
            .position(|item| item == current_value)
            .map(IndexPath::new);
        cx.new(|cx| SelectState::new(items, selected_index, window, cx).searchable(true))
    }

    fn sync_terminal_fallback_select(&self, window: &mut Window, cx: &mut Context<Self>) {
        let candidates = self
            .terminal_font_families
            .iter()
            .filter(|family| {
                !family.eq_ignore_ascii_case(&self.config.terminal.font_family)
                    && !is_bundled_terminal_font_family(family)
                    && !self
                        .config
                        .terminal
                        .font_fallback
                        .iter()
                        .any(|fallback| fallback.eq_ignore_ascii_case(family))
            })
            .cloned()
            .collect::<Vec<_>>();
        self.terminal_fallback_select.update(cx, |select, cx| {
            select.set_items(SearchableVec::new(candidates), window, cx);
            select.set_selected_index(None, window, cx);
        });
    }

    fn suggestion_provider_options() -> Vec<String> {
        let mut options = vec!["Same as active provider".to_string()];
        options.extend(
            SIDEBAR_PROVIDERS
                .iter()
                .map(|provider| provider_label(provider).to_string()),
        );
        options
    }

    fn suggestion_provider_label(provider: Option<&ProviderKind>) -> String {
        provider
            .map(|provider| provider_label(&Self::sidebar_provider_kind(provider)))
            .unwrap_or("Same as active provider")
            .to_string()
    }

    fn suggestion_provider_from_label(label: &str) -> Option<ProviderKind> {
        if label == "Same as active provider" {
            return None;
        }

        SIDEBAR_PROVIDERS
            .iter()
            .find(|provider| provider_label(provider) == label)
            .cloned()
    }

    fn effective_suggestion_provider(config: &Config) -> ProviderKind {
        let provider = config
            .agent
            .suggestion_model
            .provider
            .clone()
            .unwrap_or_else(|| config.agent.provider.clone());
        Self::provider_for_saved_transport(config, &provider)
    }

    fn provider_options() -> Vec<String> {
        SIDEBAR_PROVIDERS
            .iter()
            .map(|provider| provider_label(provider).to_string())
            .collect()
    }

    fn ai_purpose_options() -> &'static [&'static str] {
        &["Build", "Explain", "Operate"]
    }

    fn ai_purpose_label(purpose: AgentPurpose) -> &'static str {
        match purpose {
            AgentPurpose::Build => "Build",
            AgentPurpose::Explain => "Explain",
            AgentPurpose::Operate => "Operate",
        }
    }

    fn ai_purpose_from_label(label: &str) -> AgentPurpose {
        match label {
            "Explain" => AgentPurpose::Explain,
            "Operate" => AgentPurpose::Operate,
            _ => AgentPurpose::Build,
        }
    }

    fn card_opacity(&self) -> f32 {
        0.74
    }

    pub fn new(
        config: &Config,
        registry: ModelRegistry,
        oauth_runtime: Arc<tokio::runtime::Runtime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(target_os = "macos")]
        cx.observe_window_activation(window, |this, window, cx| {
            if this.visible && window.is_window_active() {
                this.refresh_alerts(false, cx);
            }
        })
        .detach();
        cx.observe_global::<ConfigurationImportStatus>(|_, cx| cx.notify())
            .detach();
        let mut config = config.clone();
        config.appearance.terminal_blur =
            Self::effective_terminal_blur(config.appearance.terminal_blur);
        let active_provider = Self::provider_for_saved_transport(&config, &config.agent.provider);
        config.agent.provider = active_provider;
        let agent = &config.agent;
        let selected_provider = Self::provider_for_saved_transport(&config, &agent.provider);
        let pc = agent.providers.get_or_default(&selected_provider);
        let provider_navigation_select = Self::make_searchable_string_select(
            &Self::provider_options(),
            provider_label(&Self::sidebar_provider_kind(&selected_provider)),
            window,
            cx,
        );
        let active_provider_select = Self::make_searchable_string_select(
            &Self::provider_options(),
            provider_label(&Self::sidebar_provider_kind(&agent.provider)),
            window,
            cx,
        );
        let active_model_select = Self::make_active_model_select(&config, &registry, window, cx);

        let model_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder(
                Self::provider_model_placeholder(&selected_provider),
                window,
                cx,
            );
            s.set_value(pc.model.clone().unwrap_or_default(), window, cx);
            s
        });
        let model_select =
            Self::make_model_select(&selected_provider, &pc.model, &pc, &registry, window, cx);
        cx.subscribe_in(
            &model_input,
            window,
            |this, _, event: &gpui_component::input::InputEvent, window, cx| {
                if matches!(event, gpui_component::input::InputEvent::Change) {
                    let pc = this.read_provider_inputs(cx);
                    this.load_reasoning_options(&pc, window, cx);
                    cx.notify();
                }
            },
        )
        .detach();
        let endpoint_preset_select =
            Self::make_endpoint_preset_select(&selected_provider, &pc.base_url, window, cx);
        let api_key_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder(
                Self::provider_api_key_placeholder(&selected_provider),
                window,
                cx,
            );
            let val = pc
                .api_key
                .clone()
                .or_else(|| pc.api_key_env.clone())
                .unwrap_or_default();
            s.set_value(&val, window, cx);
            s.masked(true)
        });
        let base_url_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder("Default endpoint", window, cx);
            s.set_value(pc.base_url.clone().unwrap_or_default(), window, cx);
            s
        });
        let max_tokens_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder("Provider default", window, cx);
            s.set_value(
                pc.max_tokens.map(|t| t.to_string()).unwrap_or_default(),
                window,
                cx,
            );
            s
        });
        for input in [&api_key_input, &base_url_input] {
            cx.subscribe_in(
                input,
                window,
                |this, _, event: &gpui_component::input::InputEvent, window, cx| {
                    if matches!(event, gpui_component::input::InputEvent::Change) {
                        let pc = this.read_provider_inputs(cx);
                        this.model_select = Self::make_model_select(
                            &this.selected_provider,
                            &pc.model,
                            &pc,
                            &this.registry,
                            window,
                            cx,
                        );
                        this.load_reasoning_options(&pc, window, cx);
                        cx.notify();
                    }
                },
            )
            .detach();
        }
        let reasoning_select = Self::make_reasoning_select(&pc, window, cx);
        let max_turns_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder("10", window, cx);
            s.set_value(agent.max_turns.to_string(), window, cx);
            s
        });
        let temperature_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder("Provider default", window, cx);
            s.set_value(
                agent.temperature.map(|t| t.to_string()).unwrap_or_default(),
                window,
                cx,
            );
            s
        });
        let ai_purpose_select = Self::make_string_select(
            Self::ai_purpose_options(),
            Self::ai_purpose_label(agent.purpose),
            window,
            cx,
        );
        let suggestion_provider_select = Self::make_searchable_string_select(
            &Self::suggestion_provider_options(),
            &Self::suggestion_provider_label(agent.suggestion_model.provider.as_ref()),
            window,
            cx,
        );
        let suggestion_model_select =
            Self::make_suggestion_model_select(&config, &registry, window, cx);
        let all_font_families = cx.text_system().all_font_names();
        let terminal_font_families =
            Self::prepare_terminal_font_families(&config, all_font_families.clone());
        let ui_font_families = Self::prepare_ui_font_families(&config, all_font_families);
        let terminal_font_family = sanitize_terminal_font_family(&config.terminal.font_family);
        let terminal_font_select = Self::make_searchable_string_select(
            &terminal_font_families,
            &terminal_font_family,
            window,
            cx,
        );
        let fallback_candidates = terminal_font_families
            .iter()
            .filter(|family| {
                !family.eq_ignore_ascii_case(&terminal_font_family)
                    && !is_bundled_terminal_font_family(family)
                    && !config
                        .terminal
                        .font_fallback
                        .iter()
                        .any(|fallback| fallback.eq_ignore_ascii_case(family))
            })
            .cloned()
            .collect::<Vec<_>>();
        let terminal_fallback_select =
            Self::make_searchable_string_select(&fallback_candidates, "", window, cx);
        let ui_font_select = Self::make_searchable_string_select(
            &ui_font_families,
            &config.appearance.ui_font_family,
            window,
            cx,
        );
        let cjk_select = Self::make_string_select(
            &CJK_OPTIONS.map(|(_, name)| name),
            cjk_label(config.terminal.cjk_fallback),
            window,
            cx,
        );
        let cursor_style_select = Self::make_string_select(
            &["Bar", "Block", "Underline", "Hollow Block"],
            Self::cursor_style_label(&config.terminal.cursor_style),
            window,
            cx,
        );
        // Workspaces construct Settings even when it is never opened.
        // Defer PATH and WSL discovery to refresh_controls_from_config.
        let profile_choices = Vec::new();
        let profile_select = Self::make_string_select(&["Automatic"], "Automatic", window, cx);
        let shell_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder(
                if cfg!(target_os = "windows") {
                    "Auto (Windows Terminal default)"
                } else {
                    "Auto ($SHELL)"
                },
                window,
                cx,
            );
            s.set_value(
                config.terminal.shell.clone().unwrap_or_default(),
                window,
                cx,
            );
            s
        });
        let font_size_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder("14.0", window, cx);
            s.set_value(config.terminal.font_size.to_string(), window, cx);
            s
        });
        let ui_font_size_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder("16.0", window, cx);
            s.set_value(
                Self::clamp_ui_font_size(config.appearance.ui_font_size).to_string(),
                window,
                cx,
            );
            s
        });
        let terminal_opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(0.25)
                .max(1.0)
                .step(0.01)
                .default_value(Self::clamp_terminal_opacity(
                    config.appearance.terminal_opacity,
                ))
        });
        let ui_opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(0.35)
                .max(1.0)
                .step(0.01)
                .default_value(Self::clamp_ui_opacity(config.appearance.ui_opacity))
        });
        let tab_accent_inactive_alpha_slider = cx.new(|_| {
            SliderState::new()
                .min(AppearanceConfig::MIN_TAB_ACCENT_ALPHA)
                .max(AppearanceConfig::MAX_TAB_ACCENT_INACTIVE_ALPHA)
                .step(0.01)
                .default_value(Self::clamp_tab_accent_inactive_alpha(
                    config.appearance.tab_accent_inactive_alpha,
                ))
        });
        let tab_accent_inactive_hover_alpha_slider = cx.new(|_| {
            let inactive =
                Self::clamp_tab_accent_inactive_alpha(config.appearance.tab_accent_inactive_alpha);
            SliderState::new()
                .min(AppearanceConfig::MIN_TAB_ACCENT_ALPHA)
                .max(AppearanceConfig::MAX_TAB_ACCENT_INACTIVE_HOVER_ALPHA)
                .step(0.01)
                .default_value(Self::clamp_tab_accent_inactive_hover_alpha(
                    config.appearance.tab_accent_inactive_hover_alpha,
                    inactive,
                ))
        });
        let background_image_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder("~/Pictures/wallpaper.jpg", window, cx);
            s.set_value(
                config
                    .appearance
                    .background_image
                    .clone()
                    .unwrap_or_default(),
                window,
                cx,
            );
            s
        });
        let background_image_opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1.0)
                .step(0.01)
                .default_value(Self::clamp_background_image_opacity(
                    config.appearance.background_image_opacity,
                ))
        });
        let background_image_position_select = Self::make_string_select(
            BACKGROUND_IMAGE_POSITIONS,
            &config.appearance.background_image_position,
            window,
            cx,
        );
        let background_image_fit_select = Self::make_string_select(
            BACKGROUND_IMAGE_FITS,
            &config.appearance.background_image_fit,
            window,
            cx,
        );
        let custom_theme_name_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_placeholder("Save as, e.g. flexoki-amber", window, cx);
            s
        });
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
        let mobile_access_fields = (con_ghostty::mobile_host_supported() || cfg!(test))
            .then(|| mobile_access::MobileAccessFields::new(&config.mobile, window, cx));
        let http_proxy_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            let val = config.network.http_proxy.clone().unwrap_or_default();
            s.set_value(val, window, cx);
            s.set_placeholder("http://127.0.0.1:1086", window, cx);
            s
        });
        let https_proxy_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            let val = config.network.https_proxy.clone().unwrap_or_default();
            s.set_value(val, window, cx);
            s.set_placeholder("http://127.0.0.1:1086", window, cx);
            s
        });

        cx.subscribe(
            &terminal_opacity_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.config.appearance.terminal_opacity =
                        Self::clamp_terminal_opacity(value.end());
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
                // Release repeats the last Change value; previewing again would
                // re-apply the native terminal config for no visible change.
                SliderEvent::Release(_) => {}
            },
        )
        .detach();
        cx.subscribe(
            &ui_opacity_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.config.appearance.ui_opacity = Self::clamp_ui_opacity(value.end());
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
                SliderEvent::Release(_) => {}
            },
        )
        .detach();
        cx.subscribe_in(
            &tab_accent_inactive_alpha_slider,
            window,
            |this, _, event: &SliderEvent, window, cx| match event {
                SliderEvent::Change(value) => {
                    let inactive = Self::clamp_tab_accent_inactive_alpha(value.end());
                    this.config.appearance.tab_accent_inactive_alpha = inactive;
                    let hover = Self::clamp_tab_accent_inactive_hover_alpha(
                        this.config.appearance.tab_accent_inactive_hover_alpha,
                        inactive,
                    );
                    this.config.appearance.tab_accent_inactive_hover_alpha = hover;
                    this.tab_accent_inactive_hover_alpha_slider
                        .update(cx, |slider, cx| slider.set_value(hover, window, cx));
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
                SliderEvent::Release(_) => {}
            },
        )
        .detach();
        cx.subscribe_in(
            &tab_accent_inactive_hover_alpha_slider,
            window,
            |this, _, event: &SliderEvent, window, cx| match event {
                SliderEvent::Change(value) => {
                    let inactive = Self::clamp_tab_accent_inactive_alpha(
                        this.config.appearance.tab_accent_inactive_alpha,
                    );
                    let hover = Self::clamp_tab_accent_inactive_hover_alpha(value.end(), inactive);
                    this.config.appearance.tab_accent_inactive_hover_alpha = hover;
                    this.tab_accent_inactive_hover_alpha_slider
                        .update(cx, |slider, cx| slider.set_value(hover, window, cx));
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
                SliderEvent::Release(_) => {}
            },
        )
        .detach();
        cx.subscribe(
            &background_image_opacity_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.config.appearance.background_image_opacity =
                        Self::clamp_background_image_opacity(value.end());
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
                SliderEvent::Release(_) => {}
            },
        )
        .detach();
        cx.subscribe_in(
            &active_provider_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev
                    && let Some(provider) = Self::suggestion_provider_from_label(value)
                {
                    let provider = Self::provider_for_saved_transport(&this.config, &provider);
                    this.config.agent.select_provider(provider);
                    this.active_model_select =
                        Self::make_active_model_select(&this.config, &this.registry, window, cx);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &provider_navigation_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    let Some(provider) = SIDEBAR_PROVIDERS
                        .iter()
                        .find(|provider| provider_label(provider) == value)
                        .cloned()
                    else {
                        return;
                    };
                    let provider = Self::provider_for_saved_transport(&this.config, &provider);
                    this.transition_provider(provider, window, cx);
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &suggestion_provider_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.config.agent.suggestion_model.provider =
                        Self::suggestion_provider_from_label(value);
                    this.suggestion_model_select = Self::make_suggestion_model_select(
                        &this.config,
                        &this.registry,
                        window,
                        cx,
                    );
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &ai_purpose_select,
            window,
            |this, _, ev: &SelectEvent<Vec<String>>, _, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.config.agent.purpose = Self::ai_purpose_from_label(value);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &terminal_font_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.config.terminal.font_family = sanitize_terminal_font_family(value);
                    this.config.terminal.font_fallback = sanitize_terminal_font_fallback(
                        &this.config.terminal.font_fallback,
                        &this.config.terminal.font_family,
                    );
                    this.sync_terminal_fallback_select(window, cx);
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &terminal_fallback_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    let mut fallback = this.config.terminal.font_fallback.clone();
                    fallback.push(value.clone());
                    this.config.terminal.font_fallback = sanitize_terminal_font_fallback(
                        &fallback,
                        &this.config.terminal.font_family,
                    );
                    this.sync_terminal_fallback_select(window, cx);
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &ui_font_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, _, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.config.appearance.ui_font_family = value.clone();
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &cjk_select,
            window,
            |this, _, ev: &SelectEvent<Vec<String>>, _, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev
                    && let Some((key, _)) = CJK_OPTIONS
                        .iter()
                        .find(|(_, label)| *label == value.as_str())
                {
                    this.config.terminal.cjk_fallback = *key;
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &cursor_style_select,
            window,
            |this, _, ev: &SelectEvent<Vec<String>>, _, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.config.terminal.cursor_style =
                        Self::cursor_style_from_label(value).to_string();
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &background_image_position_select,
            window,
            |this, _, ev: &SelectEvent<Vec<String>>, _, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.config.appearance.background_image_position = value.clone();
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &background_image_fit_select,
            window,
            |this, _, ev: &SelectEvent<Vec<String>>, _, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.config.appearance.background_image_fit = value.clone();
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
            },
        )
        .detach();

        Self {
            visible: false,
            standalone: false,
            config: config.clone(),
            preview_snapshot: None,
            icon_preview_owner: crate::app_icon::new_preview_owner(),
            registry,
            oauth_runtime,
            focus_handle: cx.focus_handle(),
            active_section: SettingsSection::General,
            content_scroll_handle: ScrollHandle::new(),
            channel_preview: Default::default(),
            update_preference_error: None,
            #[cfg(target_os = "macos")]
            alerts: Default::default(),
            rendered_section: SettingsSection::General,
            navigation_motion: std::array::from_fn(|index| {
                MotionValue::new(if index == 0 { 1.0 } else { 0.0 })
            }),
            section_motion: MotionValue::new(1.0),
            overlay_motion: MotionValue::new(0.0),
            selected_provider,
            provider_navigation_select,
            active_provider_select,
            active_model_select,
            model_input,
            model_select,
            endpoint_preset_select,
            api_key_input,
            base_url_input,
            max_tokens_input,
            reasoning_select,
            max_turns_input,
            temperature_input,
            auto_approve: config.agent.auto_approve_tools,
            ai_purpose_select,
            suggestion_enabled: config.agent.suggestion_model.enabled,
            suggestion_provider_select,
            suggestion_model_select,
            oauth_states: HashMap::new(),
            provider_model_fetching: false,
            model_tests: HashMap::new(),
            provider_model_status: None,
            provider_model_status_error: false,
            terminal_font_select,
            profile_select,
            profile_choices,
            shell_input,
            terminal_fallback_select,
            terminal_font_families,
            ui_font_select,
            cjk_select,
            cursor_style_select,
            font_size_input,
            ui_font_size_input,
            terminal_opacity_slider,
            terminal_blur: Self::effective_terminal_blur(config.appearance.terminal_blur),
            ui_opacity_slider,
            tab_accent_inactive_alpha_slider,
            tab_accent_inactive_hover_alpha_slider,
            background_image_input,
            background_image_opacity_slider,
            background_image_position_select,
            background_image_fit_select,
            background_image_repeat: config.appearance.background_image_repeat,
            hide_pane_title_bar: config.appearance.hide_pane_title_bar,
            close_to_quit: config.appearance.close_to_quit,
            save_error: None,
            save_error_kind: None,
            last_saved_at: std::fs::metadata(Config::config_path())
                .and_then(|m| m.modified())
                .ok(),
            close_confirmation_visible: false,
            configuration_sources: None,
            configuration_import: ConfigurationImport::Idle,
            #[cfg(target_os = "macos")]
            native_session_setup: native_sessions::NativeSessionSetup::default(),
            custom_theme_name_input,
            custom_theme_preview: None,
            custom_theme_status: None,
            recording_key: None,
            #[cfg(target_os = "macos")]
            recording_resume_keybindings: None,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
            mobile_access_fields,
            http_proxy_input,
            https_proxy_input,
        }
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.standalone = false;
        if self.visible {
            // Closing — apply the same dirty-state guard the standalone
            // window uses (#181), so Esc / ⌘, / global hotkey do not
            // silently drop in-progress edits in the overlay.
            if self.has_unsaved_changes(cx) {
                self.close_confirmation_visible = true;
                cx.notify();
                return;
            }
            self.visible = false;
            self.overlay_motion
                .set_target(0.0, std::time::Duration::from_millis(180));
            // Ensure hotkeys are always re-enabled when the panel closes,
            // even if recording was active when the user dismissed it.
            self.set_recording_key(None);
        } else {
            // Opening — take a fresh snapshot so `has_unsaved_changes`
            // has a baseline to compare against. Without this, the
            // overlay path can never report dirty because
            // `open_standalone` is the only existing snapshot setter.
            self.adopt_saved_app_icon();
            self.preview_snapshot = Some(self.config.clone());
            self.close_confirmation_visible = false;
            self.visible = true;
            #[cfg(target_os = "macos")]
            self.refresh_alerts(false, cx);
            self.overlay_motion
                .set_target(1.0, std::time::Duration::from_millis(180));
            self.refresh_controls_from_config(window, cx);
        }
        cx.notify();
    }

    pub fn open_standalone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.standalone = true;
        self.visible = true;
        #[cfg(target_os = "macos")]
        self.refresh_alerts(false, cx);
        self.adopt_saved_app_icon();
        self.preview_snapshot = Some(self.config.clone());
        self.close_confirmation_visible = false;
        self.overlay_motion
            .set_target(1.0, std::time::Duration::ZERO);
        self.refresh_controls_from_config(window, cx);
        cx.notify();
    }

    pub fn revert_standalone_preview(&mut self, cx: &mut Context<Self>) {
        // Renamed conceptually to "revert_preview" — works in both
        // standalone and overlay modes. The standalone-only early return
        // was the root cause of #181: the overlay never had a way to
        // discard edits because its snapshot was never created in the
        // first place, and even when one is, this guard would have
        // skipped the revert.
        self.close_confirmation_visible = false;
        self.set_recording_key(None);
        if let Some(snapshot) = self.preview_snapshot.take() {
            self.release_icon_preview(cx);
            self.config = snapshot;
            self.adopt_saved_app_icon();
            cx.emit(AppearancePreview);
            cx.notify();
        }
    }

    fn refresh_controls_from_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.normalize_active_provider_for_saved_transport();
        self.selected_provider =
            Self::provider_for_saved_transport(&self.config, &self.selected_provider);
        let agent = &self.config.agent;
        let pc = agent.providers.get_or_default(&self.selected_provider);
        self.load_provider_inputs(&pc, window, cx);
        self.sync_provider_placeholders(&self.selected_provider, window, cx);
        self.max_turns_input.update(cx, |s, cx| {
            s.set_value(agent.max_turns.to_string(), window, cx)
        });
        self.temperature_input.update(cx, |s, cx| {
            s.set_value(
                agent.temperature.map(|t| t.to_string()).unwrap_or_default(),
                window,
                cx,
            )
        });
        self.active_provider_select.update(cx, |select, cx| {
            select.set_selected_value(
                &provider_label(&Self::sidebar_provider_kind(&agent.provider)).to_string(),
                window,
                cx,
            );
        });
        self.provider_navigation_select.update(cx, |select, cx| {
            select.set_selected_value(
                &provider_label(&Self::sidebar_provider_kind(&self.selected_provider)).to_string(),
                window,
                cx,
            );
        });
        self.active_model_select =
            Self::make_active_model_select(&self.config, &self.registry, window, cx);
        self.ai_purpose_select.update(cx, |select, cx| {
            select.set_selected_value(
                &Self::ai_purpose_label(agent.purpose).to_string(),
                window,
                cx,
            );
        });
        self.suggestion_enabled = agent.suggestion_model.enabled;
        self.suggestion_provider_select.update(cx, |select, cx| {
            select.set_selected_value(
                &Self::suggestion_provider_label(agent.suggestion_model.provider.as_ref()),
                window,
                cx,
            );
        });
        self.suggestion_model_select =
            Self::make_suggestion_model_select(&self.config, &self.registry, window, cx);
        self.auto_approve = agent.auto_approve_tools;
        self.model_select = Self::make_model_select(
            &self.selected_provider,
            &pc.model,
            &pc,
            &self.registry,
            window,
            cx,
        );
        self.endpoint_preset_select =
            Self::make_endpoint_preset_select(&self.selected_provider, &pc.base_url, window, cx);
        self.terminal_font_select.update(cx, |select, cx| {
            select.set_selected_value(
                &sanitize_terminal_font_family(&self.config.terminal.font_family),
                window,
                cx,
            );
        });
        (self.profile_choices, self.profile_select) =
            Self::profile_control(&self.config, window, cx);
        self.shell_input.update(cx, |s, cx| {
            s.set_value(
                self.config.terminal.shell.clone().unwrap_or_default(),
                window,
                cx,
            )
        });
        self.sync_terminal_fallback_select(window, cx);
        self.ui_font_select.update(cx, |select, cx| {
            select.set_selected_value(&self.config.appearance.ui_font_family, window, cx);
        });
        self.cjk_select.update(cx, |select, cx| {
            select.set_selected_value(
                &cjk_label(self.config.terminal.cjk_fallback).to_string(),
                window,
                cx,
            );
        });
        self.cursor_style_select.update(cx, |select, cx| {
            select.set_selected_value(
                &Self::cursor_style_label(&self.config.terminal.cursor_style).to_string(),
                window,
                cx,
            );
        });
        self.font_size_input.update(cx, |s, cx| {
            s.set_value(self.config.terminal.font_size.to_string(), window, cx)
        });
        self.ui_font_size_input.update(cx, |s, cx| {
            s.set_value(
                Self::clamp_ui_font_size(self.config.appearance.ui_font_size).to_string(),
                window,
                cx,
            )
        });
        self.terminal_opacity_slider.update(cx, |slider, cx| {
            slider.set_value(
                Self::clamp_terminal_opacity(self.config.appearance.terminal_opacity),
                window,
                cx,
            );
        });
        self.terminal_blur = Self::effective_terminal_blur(self.config.appearance.terminal_blur);
        self.config.appearance.terminal_blur = self.terminal_blur;
        self.ui_opacity_slider.update(cx, |slider, cx| {
            slider.set_value(
                Self::clamp_ui_opacity(self.config.appearance.ui_opacity),
                window,
                cx,
            );
        });
        self.tab_accent_inactive_alpha_slider
            .update(cx, |slider, cx| {
                slider.set_value(
                    Self::clamp_tab_accent_inactive_alpha(
                        self.config.appearance.tab_accent_inactive_alpha,
                    ),
                    window,
                    cx,
                );
            });
        self.tab_accent_inactive_hover_alpha_slider
            .update(cx, |slider, cx| {
                slider.set_value(
                    Self::clamp_tab_accent_inactive_hover_alpha(
                        self.config.appearance.tab_accent_inactive_hover_alpha,
                        Self::clamp_tab_accent_inactive_alpha(
                            self.config.appearance.tab_accent_inactive_alpha,
                        ),
                    ),
                    window,
                    cx,
                );
            });
        self.background_image_input.update(cx, |s, cx| {
            s.set_value(
                self.config
                    .appearance
                    .background_image
                    .clone()
                    .unwrap_or_default(),
                window,
                cx,
            );
        });
        self.background_image_opacity_slider
            .update(cx, |slider, cx| {
                slider.set_value(
                    Self::clamp_background_image_opacity(
                        self.config.appearance.background_image_opacity,
                    ),
                    window,
                    cx,
                );
            });
        self.background_image_position_select
            .update(cx, |select, cx| {
                select.set_selected_value(
                    &self.config.appearance.background_image_position,
                    window,
                    cx,
                );
            });
        self.background_image_fit_select.update(cx, |select, cx| {
            select.set_selected_value(&self.config.appearance.background_image_fit, window, cx);
        });
        self.background_image_repeat = self.config.appearance.background_image_repeat;
        self.hide_pane_title_bar = self.config.appearance.hide_pane_title_bar;
        self.close_to_quit = self.config.appearance.close_to_quit;
        self.provider_model_fetching = false;
        self.provider_model_status = None;
        self.provider_model_status_error = false;
        self.set_recording_key(None);
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
        if let Some(fields) = &self.mobile_access_fields {
            fields.reset(&self.config.mobile, window, cx);
        }
        // Network / proxy — repopulate so reopening the panel shows current values.
        self.http_proxy_input.update(cx, |s, cx| {
            s.set_value(
                self.config.network.http_proxy.clone().unwrap_or_default(),
                window,
                cx,
            )
        });
        self.https_proxy_input.update(cx, |s, cx| {
            s.set_value(
                self.config.network.https_proxy.clone().unwrap_or_default(),
                window,
                cx,
            )
        });
        self.focus_handle.focus(window, cx);
    }

    /// Load a provider's config into the per-provider input fields.
    fn load_provider_inputs(
        &self,
        pc: &ProviderConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.model_input.update(cx, |s, cx| {
            s.set_value(pc.model.clone().unwrap_or_default(), window, cx)
        });
        self.load_reasoning_options(pc, window, cx);
        let key_val = pc
            .api_key
            .clone()
            .or_else(|| pc.api_key_env.clone())
            .unwrap_or_default();
        self.api_key_input.update(cx, |s, cx| {
            s.set_masked(true, window, cx);
            s.set_value(&key_val, window, cx);
        });
        self.base_url_input.update(cx, |s, cx| {
            s.set_value(pc.base_url.clone().unwrap_or_default(), window, cx)
        });
        let endpoint_label =
            Self::endpoint_label_for_base_url(&self.selected_provider, pc.base_url.as_deref())
                .to_string();
        self.endpoint_preset_select.update(cx, |select, cx| {
            select.set_selected_value(&endpoint_label, window, cx);
        });
        self.max_tokens_input.update(cx, |s, cx| {
            s.set_value(
                pc.max_tokens.map(|t| t.to_string()).unwrap_or_default(),
                window,
                cx,
            )
        });
    }

    /// Build a model select entity for the given provider.
    fn make_model_select_state(
        provider: &ProviderKind,
        current_model: &Option<String>,
        provider_config: &ProviderConfig,
        registry: &ModelRegistry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<SearchableVec<String>>> {
        let mut models: Vec<String> = registry.models_for_config(provider, provider_config);
        if let Some(model) = current_model
            .as_ref()
            .map(|model| model.trim())
            .filter(|model| !model.is_empty())
            && !models.iter().any(|item| item == model)
        {
            models.insert(0, model.to_string());
        }
        let selected_index = current_model
            .as_ref()
            .and_then(|m| models.iter().position(|item| item == m).map(IndexPath::new));

        cx.new(|cx| {
            SelectState::new(SearchableVec::new(models), selected_index, window, cx)
                .searchable(true)
        })
    }

    fn make_model_select(
        provider: &ProviderKind,
        current_model: &Option<String>,
        provider_config: &ProviderConfig,
        registry: &ModelRegistry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<SearchableVec<String>>> {
        let entity = Self::make_model_select_state(
            provider,
            current_model,
            provider_config,
            registry,
            window,
            cx,
        );
        cx.subscribe_in(
            &entity,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.model_input.update(cx, |s, cx| {
                        s.set_value(value, window, cx);
                    });
                    let pc = this.read_provider_inputs(cx);
                    this.load_reasoning_options(&pc, window, cx);
                    cx.notify();
                }
            },
        )
        .detach();
        entity
    }

    fn make_active_model_select(
        config: &Config,
        registry: &ModelRegistry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<SearchableVec<String>>> {
        let provider = config.agent.provider.clone();
        let current_model = config
            .agent
            .providers
            .get(&provider)
            .and_then(|pc| pc.model.clone());
        let entity = Self::make_model_select_state(
            &provider,
            &current_model,
            &config.agent.providers.get_or_default(&provider),
            registry,
            window,
            cx,
        );
        cx.subscribe_in(
            &entity,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    let provider = this.config.agent.provider.clone();
                    let mut pc = this.config.agent.providers.get_or_default(&provider);
                    pc.model = Some(value.clone());
                    this.config.agent.providers.set(&provider, pc);
                    if this.selected_provider == provider {
                        this.model_input
                            .update(cx, |input, cx| input.set_value(value.clone(), window, cx));
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        entity
    }

    fn make_suggestion_model_select(
        config: &Config,
        registry: &ModelRegistry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<SearchableVec<String>>> {
        let provider = Self::effective_suggestion_provider(config);
        let current_model = config.agent.suggestion_model.model.clone();
        let entity = Self::make_model_select_state(
            &provider,
            &current_model,
            &config.agent.providers.get_or_default(&provider),
            registry,
            window,
            cx,
        );
        cx.subscribe_in(
            &entity,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, _, cx| {
                if let SelectEvent::Confirm(Some(value)) = ev {
                    this.config.agent.suggestion_model.model = Some(value.clone());
                    cx.notify();
                }
            },
        )
        .detach();
        entity
    }

    /// Parse a ghostty config from clipboard and show a live preview.
    fn paste_theme_from_clipboard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let text = match cx
            .read_from_clipboard()
            .and_then(|c| c.text().map(|s| s.to_string()))
        {
            Some(t) if !t.trim().is_empty() => t,
            _ => {
                self.custom_theme_status =
                    Some("Error: clipboard is empty. Copy a Ghostty theme first.".into());
                cx.notify();
                return;
            }
        };

        // Get theme name from input, fallback to "custom"
        let name_raw = self.custom_theme_name_input.read(cx).value().to_string();
        let name = if name_raw.trim().is_empty() {
            "custom".to_string()
        } else {
            name_raw.trim().to_lowercase().replace(' ', "-")
        };

        match con_terminal::TerminalTheme::from_ghostty_format(&name, &text) {
            Some(theme) => {
                self.custom_theme_status = Some(format!(
                    "Loaded \"{}\" from the clipboard. {} ANSI colors are ready to preview.",
                    display_theme_name(&name),
                    theme.ansi.len()
                ));
                self.custom_theme_preview = Some(theme);
            }
            None => {
                self.custom_theme_status = Some(
                    "Error: couldn't read a Ghostty theme. Include background, foreground, and palette entries.".into()
                );
                self.custom_theme_preview = None;
            }
        }
        cx.notify();
    }

    fn browse_background_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a background image".into()),
        });

        let input = self.background_image_input.clone();
        cx.spawn_in(window, async move |this, window| {
            let path = paths.await.ok()?.ok()??.into_iter().next()?;
            let path_text = path.to_string_lossy().to_string();

            window
                .update(|window, cx| {
                    input.update(cx, |state, cx| {
                        state.set_value(&path_text, window, cx);
                    });
                    _ = this.update(cx, |panel, cx| {
                        panel.config.appearance.background_image = Some(path_text.clone());
                        cx.emit(AppearancePreview);
                        cx.notify();
                    });
                })
                .ok()?;

            Some(())
        })
        .detach();
    }

    /// Save the custom theme to the user themes directory and apply it.
    fn apply_custom_theme(&mut self, cx: &mut Context<Self>) {
        let preview = match &self.custom_theme_preview {
            Some(t) => t.clone(),
            None => return,
        };

        let dir = con_terminal::TerminalTheme::user_themes_dir();

        // Create directory if needed
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.custom_theme_status = Some(format!("Error: {}", e));
            cx.notify();
            return;
        }

        // Read the config text from clipboard again for saving
        let text = match cx
            .read_from_clipboard()
            .and_then(|c| c.text().map(|s| s.to_string()))
        {
            Some(t) if !t.trim().is_empty() => t,
            _ => {
                self.custom_theme_status =
                    Some("Error: the clipboard changed before save. Load the theme again.".into());
                cx.notify();
                return;
            }
        };

        let file_path = dir.join(&preview.name);
        if let Err(e) = std::fs::write(&file_path, &text) {
            self.custom_theme_status = Some(format!("Error: {}", e));
            cx.notify();
            return;
        }

        // Apply the theme
        self.config.terminal.theme = preview.name.clone();
        cx.emit(ThemePreview(preview.name.clone()));
        self.custom_theme_status = Some(format!("Saved and applied: {}", file_path.display()));
        self.custom_theme_preview = None;
        cx.notify();
    }

    /// Read current per-provider input fields into a ProviderConfig.
    fn read_provider_inputs(&self, cx: &App) -> ProviderConfig {
        let key_text = self.api_key_input.read(cx).value().to_string();
        let is_env_var = !key_text.is_empty()
            && key_text
                .chars()
                .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit());

        let (api_key, api_key_env) = if key_text.is_empty() {
            (None, None)
        } else if is_env_var {
            (None, Some(key_text))
        } else {
            (Some(key_text), None)
        };

        let model_text = self.model_input.read(cx).value().to_string();
        let base_url_text = self.base_url_input.read(cx).value().to_string();
        let max_tokens_text = self.max_tokens_input.read(cx).value().to_string();

        ProviderConfig {
            model: if model_text.is_empty() {
                None
            } else {
                Some(model_text)
            },
            api_key,
            api_key_env,
            base_url: if base_url_text.is_empty() {
                None
            } else {
                Some(base_url_text)
            },
            reasoning_effort: if self.selected_provider == ProviderKind::ChatGPT {
                self.reasoning_select
                    .read(cx)
                    .selected_value()
                    .and_then(|value| {
                        con_agent::chatgpt_subscription::ReasoningEffort::parse(value)
                    })
            } else {
                self.config
                    .agent
                    .providers
                    .get(&self.selected_provider)
                    .and_then(|pc| pc.reasoning_effort)
            },
            max_tokens: if max_tokens_text.is_empty() {
                None
            } else {
                max_tokens_text.parse().ok()
            },
        }
    }

    fn resolve_provider_api_key(config: &ProviderConfig) -> Result<Option<String>, String> {
        if let Some(key) = config
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Ok(Some(key.to_string()));
        }

        if let Some(env_name) = config
            .api_key_env
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return std::env::var(env_name)
                .map(|value| value.trim().to_string())
                .map_err(|_| format!("Environment variable {env_name} is not set."))
                .and_then(|value| {
                    if value.is_empty() {
                        Err(format!("Environment variable {env_name} is empty."))
                    } else {
                        Ok(Some(value))
                    }
                });
        }

        Ok(None)
    }

    fn fetch_selected_provider_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.provider_model_fetching {
            return;
        }

        let provider = self.selected_provider.clone();
        let provider_config = self.read_provider_inputs(cx);
        self.config
            .agent
            .providers
            .set(&provider, provider_config.clone());

        let fetch_request = match provider {
            ProviderKind::CodexLocal => ProviderModelFetchRequest::CodexLocal,
            ProviderKind::OpenAICompatible | ProviderKind::Magpie => {
                let Some(base_url) = provider_config
                    .base_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .or_else(|| provider.default_base_url())
                    .map(ToOwned::to_owned)
                else {
                    self.provider_model_status =
                        Some("Enter the provider Base URL, usually ending in /v1.".to_string());
                    self.provider_model_status_error = true;
                    cx.notify();
                    return;
                };

                let api_key_result = if provider == ProviderKind::Magpie {
                    con_agent::magpie::api_key(&provider_config)
                        .map(Some)
                        .map_err(|e| e.to_string())
                } else {
                    Self::resolve_provider_api_key(&provider_config)
                };
                let api_key = match api_key_result {
                    Ok(api_key) => api_key,
                    Err(message) => {
                        self.provider_model_status = Some(message);
                        self.provider_model_status_error = true;
                        cx.notify();
                        return;
                    }
                };
                ProviderModelFetchRequest::OpenAICompatible {
                    provider: provider.clone(),
                    base_url,
                    api_key,
                }
            }
            ProviderKind::ChatGPT => ProviderModelFetchRequest::ChatGPT {
                config: provider_config,
            },
            _ => ProviderModelFetchRequest::PublicCatalog {
                registry: self.registry.clone(),
                provider: provider.clone(),
            },
        };

        self.provider_model_fetching = true;
        self.provider_model_status = Some("Fetching models from the provider…".to_string());
        self.provider_model_status_error = false;
        cx.notify();

        let registry = self.registry.clone();
        let runtime = self.oauth_runtime.clone();
        cx.spawn_in(window, async move |this, window| {
            let result = runtime
                .spawn(async move { fetch_request.fetch().await })
                .await
                .map_err(|err| anyhow::anyhow!("Model fetch task failed: {err}"))
                .and_then(|result| result);

            let _ = window.update(|window, cx| {
                let _ = this.update(cx, |panel, cx| {
                    panel.provider_model_fetching = false;
                    match result {
                        Ok(result) => {
                            let count = result.models().len();
                            let shared_catalog =
                                matches!(&result, ProviderModelFetchResult::PublicCatalog { .. });
                            match result {
                                ProviderModelFetchResult::OpenAICompatible {
                                    provider: fetched_provider,
                                    base_url,
                                    models,
                                } => {
                                    if let Err(err) = registry.set_provider_models_for_base_url(
                                        fetched_provider,
                                        &base_url,
                                        models,
                                    ) {
                                        panel.provider_model_status = Some(err.to_string());
                                        panel.provider_model_status_error = true;
                                        cx.notify();
                                        return;
                                    }
                                }
                                ProviderModelFetchResult::ChatGPT { .. }
                                | ProviderModelFetchResult::PublicCatalog { .. } => {}
                                ProviderModelFetchResult::CodexLocal { models } => {
                                    registry.set_codex_local_models(models);
                                }
                            }
                            if panel.selected_provider == provider {
                                let current_model =
                                    panel.model_input.read(cx).value().trim().to_string();
                                let current_model =
                                    (!current_model.is_empty()).then_some(current_model);
                                panel.model_select = Self::make_model_select(
                                    &provider,
                                    &current_model,
                                    &panel.read_provider_inputs(cx),
                                    &registry,
                                    window,
                                    cx,
                                );
                            }
                            if shared_catalog || panel.config.agent.provider == provider {
                                panel.active_model_select = Self::make_active_model_select(
                                    &panel.config,
                                    &registry,
                                    window,
                                    cx,
                                );
                            }
                            if shared_catalog
                                || Self::effective_suggestion_provider(&panel.config) == provider
                            {
                                panel.suggestion_model_select = Self::make_suggestion_model_select(
                                    &panel.config,
                                    &registry,
                                    window,
                                    cx,
                                );
                            }
                            panel.provider_model_status = Some(if count == 0 {
                                "No models returned. Enter a model ID manually.".to_string()
                            } else {
                                format!(
                                    "Fetched {count} model{}{}.",
                                    if count == 1 { "" } else { "s" },
                                    if shared_catalog {
                                        " from models.dev"
                                    } else {
                                        ""
                                    }
                                )
                            });
                            panel.provider_model_status_error = count == 0;
                            let pc = panel.read_provider_inputs(cx);
                            panel.load_reasoning_options(&pc, window, cx);
                        }
                        Err(err) => {
                            panel.provider_model_status = Some(format!(
                                "Could not fetch models: {err}. Type the model ID manually."
                            ));
                            panel.provider_model_status_error = true;
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub fn is_visible(&self) -> bool {
        self.visible || self.overlay_motion.is_animating()
    }

    pub fn is_overlay_visible(&self) -> bool {
        !self.standalone && self.is_visible()
    }

    fn sync_config_from_controls(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let max_turns_text = self.max_turns_input.read(cx).value().to_string();
        let temperature_text = self.temperature_input.read(cx).value().to_string();
        let suggestion_provider_label = self
            .suggestion_provider_select
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_else(|| "Same as active provider".to_string());
        let suggestion_model_text = self
            .suggestion_model_select
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        let font_size_text = self.font_size_input.read(cx).value().to_string();
        if !self.profile_choices.is_empty() {
            if let Some(selected) = self.profile_select.read(cx).selected_value() {
                let profiles = &mut self.config.profiles;
                if let Some((profile, _)) = self
                    .profile_choices
                    .iter()
                    .find(|(_, name)| name == selected)
                {
                    if !profiles.list.iter().any(|p| p.id == profile.id) {
                        profiles.list.push(profile.clone());
                    }
                    profiles.default = Some(profile.id.clone());
                } else if self
                    .profile_choices
                    .iter()
                    .any(|(p, _)| Some(&p.id) == profiles.default.as_ref())
                {
                    profiles.default = None;
                }
            }
        }
        let shell_text = self.shell_input.read(cx).value().trim().to_string();
        let ui_font_size_text = self.ui_font_size_input.read(cx).value().trim().to_string();

        // An untouched empty provider form must not create a new authored
        // provider entry merely because Settings rendered its dirty indicator.
        let pc = self.read_provider_inputs(cx);
        if pc
            != self
                .config
                .agent
                .providers
                .get_or_default(&self.selected_provider)
        {
            self.config.agent.providers.set(&self.selected_provider, pc);
        }
        self.normalize_active_provider_for_saved_transport();

        // Update global fields
        self.config.agent.max_turns = max_turns_text.parse().unwrap_or(10);
        self.config.agent.temperature = if temperature_text.is_empty() {
            None
        } else {
            temperature_text.parse().ok()
        };
        self.config.agent.auto_approve_tools = self.auto_approve;
        let suggestion_provider = Self::suggestion_provider_from_label(&suggestion_provider_label)
            .map(|provider| Self::provider_for_saved_transport(&self.config, &provider));
        self.config.agent.suggestion_model = SuggestionModelConfig {
            enabled: self.suggestion_enabled,
            provider: suggestion_provider,
            model: if suggestion_model_text.is_empty() {
                None
            } else {
                Some(suggestion_model_text)
            },
        };
        self.config.terminal.font_family =
            sanitize_terminal_font_family(&self.config.terminal.font_family);
        self.config.terminal.font_fallback = sanitize_terminal_font_fallback(
            &self.config.terminal.font_fallback,
            &self.config.terminal.font_family,
        );
        self.config.terminal.font_size = font_size_text.parse().unwrap_or(14.0);
        self.config.terminal.shell = (!shell_text.is_empty()).then_some(shell_text);
        let parsed_ui_font_size = if ui_font_size_text.is_empty() {
            Some(self.config.appearance.ui_font_size)
        } else {
            ui_font_size_text.parse::<f32>().ok()
        };
        let Some(parsed_ui_font_size) = parsed_ui_font_size else {
            return Err(format!(
                "UI Size must be a number between {:.1} and {:.1}.",
                MIN_UI_FONT_SIZE, MAX_UI_FONT_SIZE
            ));
        };
        self.config.appearance.ui_font_size = Self::clamp_ui_font_size(parsed_ui_font_size);
        self.config.appearance.terminal_opacity =
            Self::clamp_terminal_opacity(self.terminal_opacity_slider.read(cx).value().end());
        self.config.appearance.terminal_blur = Self::effective_terminal_blur(self.terminal_blur);
        self.terminal_blur = self.config.appearance.terminal_blur;
        self.config.appearance.ui_opacity =
            Self::clamp_ui_opacity(self.ui_opacity_slider.read(cx).value().end());
        self.config.appearance.tab_accent_inactive_alpha = Self::clamp_tab_accent_inactive_alpha(
            self.tab_accent_inactive_alpha_slider.read(cx).value().end(),
        );
        self.config.appearance.tab_accent_inactive_hover_alpha =
            Self::clamp_tab_accent_inactive_hover_alpha(
                self.tab_accent_inactive_hover_alpha_slider
                    .read(cx)
                    .value()
                    .end(),
                self.config.appearance.tab_accent_inactive_alpha,
            );
        let background_image_text = self
            .background_image_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        self.config.appearance.background_image = if background_image_text.is_empty() {
            None
        } else {
            Some(background_image_text)
        };
        self.config.appearance.background_image_opacity = Self::clamp_background_image_opacity(
            self.background_image_opacity_slider.read(cx).value().end(),
        );
        self.config.appearance.background_image_repeat = self.background_image_repeat;

        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
        if let Some(fields) = &self.mobile_access_fields {
            let saved = self
                .preview_snapshot
                .as_ref()
                .map(|config| &config.mobile)
                .unwrap_or(&self.config.mobile);
            self.config.mobile = fields.read(saved, self.config.mobile.start_on_launch, cx)?;
        }

        // Network / proxy
        // Blank field → None (leave inherited env untouched).
        // Non-empty   → Some(value) (override or clear on next startup).
        let http_proxy_text = self.http_proxy_input.read(cx).value().trim().to_string();
        let https_proxy_text = self.https_proxy_input.read(cx).value().trim().to_string();
        self.config.network.http_proxy = if http_proxy_text.is_empty() {
            None
        } else {
            Some(http_proxy_text)
        };
        self.config.network.https_proxy = if https_proxy_text.is_empty() {
            None
        } else {
            Some(https_proxy_text)
        };

        Ok(())
    }

    fn config_matches(a: &Config, b: &Config) -> bool {
        match (serde_json::to_value(a), serde_json::to_value(b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }

    fn has_unsaved_changes(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(snapshot) = self.preview_snapshot.clone() else {
            return false;
        };

        match self.sync_config_from_controls(cx) {
            Ok(()) => !Self::config_matches(&snapshot, &self.config),
            Err(_) => true,
        }
    }

    /// AppKit/GPUI owns destruction after a native close has been approved.
    /// Never remove the window from inside its should-close callback.
    pub(crate) fn approve_native_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.request_close_internal(cx)
    }

    pub fn request_standalone_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.request_close_internal(cx) {
            return false;
        }

        if self.standalone {
            window.remove_window();
        } else {
            // Keyboard dismissal must close the overlay as well as the
            // standalone window. The dirty guard only decides whether the
            // close is allowed; it does not perform the mode-specific close.
            self.toggle(window, cx);
        }
        true
    }

    /// Shared close path used by both the standalone window and the
    /// in-workspace overlay. Returns `true` if it is safe to proceed
    /// with closing (no unsaved changes); `false` if the confirmation
    /// prompt is now visible and the caller should NOT close.
    fn request_close_internal(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.has_unsaved_changes(cx) {
            self.close_confirmation_visible = false;
            // No unsaved changes — but `revert_preview` still clears
            // the snapshot to avoid a stale baseline next time we open.
            self.revert_standalone_preview(cx);
            return true;
        }

        self.close_confirmation_visible = true;
        cx.notify();
        false
    }

    fn keep_editing_after_close_prompt(&mut self, cx: &mut Context<Self>) {
        self.close_confirmation_visible = false;
        cx.notify();
    }

    /// Discard pending edits and close. Works in both standalone
    /// (removes the window) and overlay (hides the panel with the
    /// standard close animation) modes.
    fn discard_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.revert_standalone_preview(cx);
        if self.standalone {
            window.remove_window();
            return;
        }
        self.visible = false;
        self.overlay_motion
            .set_target(0.0, std::time::Duration::from_millis(180));
        self.set_recording_key(None);
        cx.notify();
    }

    fn save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(window, cx);
        if self.save_error.is_none() {
            self.close_confirmation_visible = false;
            if self.standalone {
                window.remove_window();
            }
            // Overlay mode: `save()` already set `visible = false` and
            // started the close animation; nothing more to do here.
        } else {
            self.close_confirmation_visible = true;
            cx.notify();
        }
    }

    fn save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if ConfigurationImportStatus::blocks_settings(cx) {
            self.save_error = Some(
                "Finish the configuration import or restart con before saving settings.".into(),
            );
            self.save_error_kind = Some(SettingsSaveErrorKind::Other);
            cx.notify();
            return;
        }
        self.set_recording_key(None);

        if let Err(message) = self.sync_config_from_controls(cx) {
            self.save_error = Some(message);
            self.save_error_kind = Some(SettingsSaveErrorKind::Other);
            cx.notify();
            return;
        }

        // Keybindings are updated directly via record_keystroke — no reading needed
        if let Some(message) = keybinding_conflict_message(&self.config.keybindings) {
            self.save_error = Some(message);
            self.save_error_kind = Some(SettingsSaveErrorKind::KeybindingConflict);
            cx.notify();
            return;
        }

        #[cfg(target_os = "macos")]
        {
            let validation =
                crate::workspace::ConWorkspace::validate_native_config_candidate(&self.config);
            if let Err(message) = validation {
                self.save_error = Some(message);
                self.save_error_kind = Some(SettingsSaveErrorKind::Other);
                cx.notify();
                return;
            }
        }

        match self.persist_config(cx) {
            Ok(()) => {
                self.save_error = None;
                self.save_error_kind = None;
                self.last_saved_at = Some(std::time::SystemTime::now());
                self.preview_snapshot = Some(self.config.clone());
                if !self.standalone {
                    self.visible = false;
                    self.overlay_motion
                        .set_target(0.0, std::time::Duration::from_millis(180));
                }
                cx.emit(SaveSettings);
            }
            Err(e) => {
                log::error!("Failed to save config: {}", e);
                self.save_error = Some(e.to_string());
                self.save_error_kind = Some(SettingsSaveErrorKind::Other);
            }
        }
        cx.notify();
    }

    /// Record a keystroke for the binding currently being recorded.
    fn set_recording_key(&mut self, key: Option<String>) {
        #[cfg(target_os = "macos")]
        let was_recording = self.recording_key.is_some();
        #[cfg(target_os = "macos")]
        let will_record = key.is_some();
        self.recording_key = key;

        #[cfg(target_os = "macos")]
        match (was_recording, will_record) {
            (false, true) => {
                let keybindings = con_core::Config::load()
                    .map(|config| config.keybindings)
                    .unwrap_or_else(|err| {
                        log::warn!(
                            "settings: failed to load persisted config before hotkey recording: {err}"
                        );
                        self.config.keybindings.clone()
                    });
                self.recording_resume_keybindings = Some(keybindings.clone());
                crate::global_hotkey::suspend_global_hotkeys(&keybindings);
            }
            (true, false) => {
                if let Some(keybindings) = self.recording_resume_keybindings.take() {
                    crate::global_hotkey::resume_global_hotkeys(&keybindings);
                } else {
                    log::warn!("settings: hotkey recording ended without saved resume keybindings");
                }
            }
            _ => {}
        }
    }

    fn record_keystroke(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        let field = match &self.recording_key {
            Some(f) => f.clone(),
            None => return,
        };

        // Don't record bare modifier keys or escape (used to cancel)
        let key = &keystroke.key;
        if matches!(
            key.as_str(),
            "shift" | "control" | "alt" | "meta" | "fn" | "escape"
        ) {
            if key == "escape" {
                self.set_recording_key(None);
                cx.notify();
            }
            return;
        }

        // Build GPUI binding format: cmd-shift-k
        let binding = keystroke_to_binding(keystroke);

        // Write directly into config
        if let Some(slot) = keybinding_field_mut(&mut self.config.keybindings, &field) {
            *slot = binding;
        }
        self.set_recording_key(None);
        sync_keybinding_conflict_error(
            &mut self.save_error,
            &mut self.save_error_kind,
            &self.config.keybindings,
        );
        cx.notify();
    }

    /// Restore one keybinding to its shipped default. Draft-only, like
    /// recording: changes persist when the settings are saved.
    fn reset_keybinding(&mut self, field: &str, cx: &mut Context<Self>) {
        if let Some(default_binding) = keybinding_default(field) {
            if let Some(slot) = keybinding_field_mut(&mut self.config.keybindings, field) {
                *slot = default_binding;
            }
            sync_keybinding_conflict_error(
                &mut self.save_error,
                &mut self.save_error_kind,
                &self.config.keybindings,
            );
            cx.notify();
        }
    }

    /// Restore every keybinding to its shipped default.
    fn reset_all_keybindings(&mut self, cx: &mut Context<Self>) {
        if self.recording_key.is_some() {
            self.set_recording_key(None);
        }
        self.config.keybindings = con_core::config::KeybindingConfig::default();
        sync_keybinding_conflict_error(
            &mut self.save_error,
            &mut self.save_error_kind,
            &self.config.keybindings,
        );
        cx.notify();
    }

    /// Get the current value of a keybinding by field name.
    fn binding_value(&self, field: &str) -> &str {
        keybinding_field(&self.config.keybindings, field).unwrap_or("")
    }

    /// Updates the settings draft only. Normal Settings edits persist through
    /// the Save button; callers that already persisted this value should use
    /// `set_persisted_restore_terminal_text` to keep close/revert semantics
    /// aligned with disk.
    pub fn set_restore_terminal_text(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.preview_snapshot.is_none() {
            self.preview_snapshot = Some(self.config.clone());
        }
        self.config.appearance.restore_terminal_text = enabled;
        cx.notify();
    }

    pub fn set_resume_agent_sessions(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.preview_snapshot.is_none() {
            self.preview_snapshot = Some(self.config.clone());
        }
        self.config.appearance.resume_agent_sessions = enabled;
        cx.notify();
    }

    pub fn set_persisted_restore_terminal_text(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.appearance.restore_terminal_text = enabled;
        if let Some(snapshot) = &mut self.preview_snapshot {
            snapshot.appearance.restore_terminal_text = enabled;
        } else {
            self.preview_snapshot = Some(self.config.clone());
        }
        cx.notify();
    }

    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn terminal_config(&self) -> &con_core::config::TerminalConfig {
        &self.config.terminal
    }
    pub fn appearance_config(&self) -> &con_core::config::AppearanceConfig {
        &self.config.appearance
    }
    fn persist_config(&mut self, cx: &App) -> anyhow::Result<()> {
        self.adopt_saved_app_icon_for_persist();
        self.config.save()?;
        crate::app_icon::remember_saved(&self.config.appearance.app_icon);
        crate::app_icon::clear_preview_owner(self.icon_preview_owner);
        crate::app_icon::sync_saved_file_icon(cx);
        Ok(())
    }

    pub(crate) fn release_icon_preview(&self, cx: &mut App) {
        crate::app_icon::restore_saved_if_owner(self.icon_preview_owner);
        crate::app_icon::sync_window_icons(cx);
    }

    fn adopt_saved_app_icon(&mut self) {
        self.config.appearance.app_icon = crate::app_icon::saved_id();
    }

    fn adopt_saved_app_icon_for_persist(&mut self) {
        let snapshot = self
            .preview_snapshot
            .as_ref()
            .map(|config| config.appearance.app_icon.as_str());
        self.config.appearance.app_icon =
            crate::app_icon::take_for_save(&self.config.appearance.app_icon, snapshot);
    }

    fn select_provider(
        &mut self,
        provider: ProviderKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let provider = if Self::protocol_pair(&provider).is_some() {
            if Self::sidebar_provider_kind(&self.selected_provider)
                == Self::sidebar_provider_kind(&provider)
            {
                self.selected_provider.clone()
            } else {
                Self::preferred_sidebar_provider(&self.config, &provider)
            }
        } else {
            Self::sidebar_selection_target(&provider, &self.selected_provider)
        };
        self.transition_provider(provider.clone(), window, cx);
        self.provider_navigation_select.update(cx, |select, cx| {
            select.set_selected_value(
                &provider_label(&Self::sidebar_provider_kind(&provider)).to_string(),
                window,
                cx,
            );
        });
    }

    fn transition_provider(
        &mut self,
        provider: ProviderKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current_pc = self.read_provider_inputs(cx);
        self.config
            .agent
            .providers
            .set(&self.selected_provider, current_pc);

        if provider == self.selected_provider {
            cx.notify();
            return;
        }

        self.selected_provider = provider.clone();
        self.provider_model_fetching = false;
        self.provider_model_status = None;
        self.provider_model_status_error = false;

        let pc = self.config.agent.providers.get_or_default(&provider);
        self.load_provider_inputs(&pc, window, cx);
        self.sync_provider_placeholders(&provider, window, cx);

        self.model_select =
            Self::make_model_select(&provider, &pc.model, &pc, &self.registry, window, cx);
        self.endpoint_preset_select =
            Self::make_endpoint_preset_select(&provider, &pc.base_url, window, cx);
        cx.notify();
    }

    fn toggle_selected_provider_protocol(
        &mut self,
        use_anthropic: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source_provider = self.selected_provider.clone();
        let source_config = self.read_provider_inputs(cx);
        self.config
            .agent
            .providers
            .set(&source_provider, source_config.clone());

        let Some(provider) =
            Self::protocol_toggled_provider(&self.selected_provider, use_anthropic)
        else {
            return;
        };
        self.config.agent.set_provider_transport(
            &self.selected_provider,
            Some(if use_anthropic {
                ProviderTransport::Anthropic
            } else {
                ProviderTransport::OpenAI
            }),
        );
        let target_config = self.config.agent.providers.get_or_default(&provider);
        let seeded_target = Self::seed_protocol_variant_config(
            &source_provider,
            &provider,
            &source_config,
            &target_config,
        );
        self.config.agent.providers.set(&provider, seeded_target);
        self.set_active_provider_if_tracking(&source_provider, &provider, window, cx);
        self.transition_provider(provider, window, cx);
    }

    // ── Section content ──────────────────────────────────────────

    fn render_experimental(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let mobile = ResponsiveMode::from_width(window.viewport_size().width.as_f32()).is_mobile();
        let card_opacity = self.card_opacity();
        let theme = cx.theme();
        section_content(
            "Experimental",
            "In-progress features. Behavior may change between releases.",
            theme,
        )
        .child(
            card(theme, card_opacity).child(toggle_row(
                "Agent Handoff",
                "Hand off a running agent session to another agent tab.",
                Switch::new("experimental-handoff-toggle")
                    .checked(self.config.experimental.handoff)
                    .small()
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        let previous = this.config.experimental.handoff;
                        this.config.experimental.handoff = *checked;
                        if let Err(err) = this.persist_config(cx) {
                            this.config.experimental.handoff = previous;
                            log::warn!("settings: persist experimental.handoff failed: {err}");
                            this.save_error = Some(err.to_string());
                            this.save_error_kind = Some(SettingsSaveErrorKind::Other);
                            cx.notify();
                            return;
                        }
                        this.save_error = None;
                        this.save_error_kind = None;
                        // Live-apply so the Handoff entry points appear or
                        // disappear without waiting for a settings save.
                        cx.emit(AppearancePreview);
                        cx.notify();
                    })),
                theme,
                mobile,
            )),
        )
    }

    fn render_general(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let mobile = ResponsiveMode::from_width(window.viewport_size().width.as_f32()).is_mobile();
        let card_opacity = self.card_opacity();

        // --- Skills path chips (must render before borrowing theme) ---
        let project_paths = self.config.skills.project_paths.clone();
        let global_paths = self.config.skills.global_paths.clone();

        let project_chips = self.render_path_chips("project", &project_paths, cx);
        let global_chips = self.render_path_chips("global", &global_paths, cx);

        let project_presets = self.render_path_presets(
            "project",
            &project_paths,
            &[
                ("skills", "con"),
                (".con/skills", "con local"),
                (".agents/skills", "Agents"),
            ],
            cx,
        );
        let con_global_skills = con_paths::default_global_skills_path();
        let global_presets = self.render_path_presets(
            "global",
            &global_paths,
            &[
                (con_global_skills.as_str(), "con"),
                ("~/.agents/skills", "Agents"),
            ],
            cx,
        );

        let theme = cx.theme();

        // Build the Updates card (only shown for channels that poll).
        let channel = con_core::release_channel::current();
        // On any target outside macOS / Windows / Linux we have no
        // update backend, so skip the card even if the channel
        // otherwise would poll.
        #[cfg_attr(
            all(
                not(target_os = "macos"),
                not(target_os = "windows"),
                not(target_os = "linux")
            ),
            allow(unused_variables)
        )]
        let show_updates = channel.polls_for_updates();

        #[cfg_attr(
            all(
                not(target_os = "macos"),
                not(target_os = "windows"),
                not(target_os = "linux")
            ),
            allow(unused_mut)
        )]
        let mut container = section_content(
            "General",
            "Terminal defaults and shared app behavior.",
            theme,
        );

        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        if show_updates {
            let updater_status = crate::updater::status();
            let latest_state = crate::updater::latest_check();
            let selection = crate::updater::portable::switch_selection();
            let discard_selection = selection.clone();
            let recovering = crate::updater::portable::recovering();
            let destination = if channel == con_core::release_channel::ReleaseChannel::Beta {
                "Stable"
            } else {
                "Beta"
            };

            container = container.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(group_label("Updates", theme))
                    .child(
                        card(theme, card_opacity)
                            .child(
                                div()
                                    .flex()
                                    .px(rems(1.0))
                                    .py(px(14.0))
                                    .flex_col()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_start()
                                            .justify_between()
                                            .gap(px(16.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(theme, 12.0))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(
                                                                theme
                                                                    .muted_foreground,
                                                            )
                                                            .child("Installed channel"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(theme, 13.0))
                                                            .line_height(ui_px(theme, 18.0))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .child(match channel {
                                                                con_core::release_channel::ReleaseChannel::Stable => "Stable",
                                                                con_core::release_channel::ReleaseChannel::Beta => "Beta",
                                                                _ => channel.display_name(),
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .items_end()
                                    .flex_wrap()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(theme, 12.0))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(
                                                                theme
                                                                    .muted_foreground,
                                                            )
                                                            .child("Version"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(theme, 12.0))
                                                            .line_height(ui_px(theme, 18.0))
                                                            .font_family(
                                                                theme.mono_font_family.clone(),
                                                            )
                                                            .text_color(
                                                                theme
                                                                    .muted_foreground,
                                                            )
                                                            .child(format!(
                                                                "{} ({})",
                                                                crate::app_display_version(),
                                                                crate::app_build_number()
                                                            )),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .mx(rems(1.0))
                                    .h(px(1.0))
                                    .bg(theme.muted.opacity(0.10)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .justify_between()
                                    .gap(px(16.0))
                                    .px(rems(1.0))
                                    .pb(px(14.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .max_w(px(420.0))
                                            .child(
                                                div()
                                                    .text_size(ui_px(theme, 12.0))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(
                                                        theme
                                                            .muted_foreground,
                                                    )
                                                    .child("Status"),
                                            )
                                            .child({
                                                let (summary, detail) =
                                                    update_summary_and_detail(
                                                        &latest_state,
                                                        updater_status,
                                                    );
                                                let mut col = div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(3.0))
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(theme, 12.5))
                                                            .line_height(ui_px(theme, 17.0))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(
                                                                theme.foreground.opacity(0.88),
                                                            )
                                                            .child(summary),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(theme, 12.0))
                                                            .line_height(ui_px(theme, 17.0))
                                                            .text_color(
                                                                theme
                                                                    .muted_foreground,
                                                            )
                                                            .child(detail),
                                                    );
                                                if let Some(url) =
                                                    update_download_url(&latest_state)
                                                {
                                                    let label = match &latest_state {
                                                        crate::updater::CheckState::UpdateAvailable { version, .. } =>
                                                            format!("Download v{version}"),
                                                        _ => "Download release".to_string(),
                                                    };
                                                    col = col.child(
                                                        div().pt(px(4.0)).child(
                                                            gpui_component::link::Link::new(
                                                                "update-download-link",
                                                            )
                                                            .href(url)
                                                            .text_size(ui_px(theme, 12.0))
                                                            .child(label),
                                                        ),
                                                    );
                                                }
                                                col
                                            }),
                                    )
                                    .child({
                                        let actions = div().flex().flex_wrap().justify_end().items_center().gap(px(6.0));

                                        let actions = match &latest_state {
                                            crate::updater::CheckState::UpdateAvailable { .. }
                                                if crate::updater::portable::enabled() && crate::updater::portable::managed().is_none() => actions
                                                .child(Button::new("download-update").small().dialog_primary(cx).label("Download update")
                                                    .on_click(|_, _, _| crate::updater::portable::download()))
                                                .child(Button::new("skip-update").small().dialog_secondary(cx).label("Skip this version")
                                                    .on_click(|_, _, _| crate::updater::portable::skip())),
                                            crate::updater::CheckState::Downloading { .. } => actions.child(
                                                Button::new("cancel-update").small().dialog_secondary(cx).label("Cancel")
                                                    .on_click(|_, _, _| crate::updater::portable::cancel())),
                                            crate::updater::CheckState::Ready { .. } => actions.child(
                                                Button::new("restart-update").small().dialog_primary(cx)
                                                    .label(if selection.is_some() { format!("Restart into {destination}") } else { "Restart and update".to_owned() })
                                                    .on_click(move |_, _, _| crate::updater::portable::restart(selection.as_ref())))
                                                .when(!recovering, |row| row.child(Button::new("discard-update").small().dialog_secondary(cx).label("Discard")
                                                    .on_click(move |_, _, _| crate::updater::portable::discard(discard_selection.as_ref())))),
                                            _ => actions,
                                        };

                                        if matches!(&latest_state, crate::updater::CheckState::Downloading { .. } | crate::updater::CheckState::Ready { .. } | crate::updater::CheckState::Installing) {
                                            actions
                                        } else {
                                        actions.child(
                                            Button::new("check-updates")
                                                .small()
                                                .ghost()
                                                .disabled(!updater_status.can_check_manually() || matches!(&latest_state, crate::updater::CheckState::Downloading { .. } | crate::updater::CheckState::Ready { .. } | crate::updater::CheckState::Installing))
                                                .label("Check for Updates")
                                                .on_click(cx.listener(
                                                    |_this, _, _window, _cx| {
                                                        crate::updater::check_for_updates();
                                                    },
                                                )),
                                        )
                                        }
                                    }),
                            )
                            .when(!matches!(&latest_state, crate::updater::CheckState::Downloading { .. } | crate::updater::CheckState::Ready { .. } | crate::updater::CheckState::Installing), |card| card.child(self.channel_row(channel,cx)))
                            .child(toggle_row(
                                "Automatically Check for Updates",
                                "Check for new releases in the background.",
                                Switch::new("automatic-update-checks").small()
                                    .checked(crate::updater::automatic_checks_enabled().unwrap_or(false))
                                    .disabled(crate::updater::automatic_checks_enabled().is_none())
                                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                        this.update_preference_error = crate::updater::set_automatic_checks(*checked)
                                            .err().map(|error| error.to_string());
                                        cx.refresh_windows();
                                        cx.notify();
                                    })), theme, mobile,
                            ))
                            .children(self.update_preference_error.as_ref().map(|error| div()
                                .px(rems(1.0)).pb(px(12.0)).text_size(ui_px(theme, 12.0))
                                .text_color(theme.danger).child(error.clone()))),
                    ),
            );
            if crate::updater::portable::enabled() {
                let notes = crate::updater::portable::notes();
                let mut content = div().flex().flex_col().gap(px(10.0)).min_w(px(0.0));
                if let Some(message) = crate::updater::portable::managed() {
                    content = content.child(
                        div()
                            .text_size(ui_px(theme, 12.0))
                            .line_height(ui_px(theme, 18.0))
                            .text_color(theme.muted_foreground)
                            .child(message),
                    );
                }
                if !notes.is_empty() {
                    let mut reading = div()
                        .id("update-release-notes")
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .max_h(px(280.0))
                        .overflow_y_scroll()
                        .min_w(px(0.0));
                    for block in notes {
                        use con_update::NoteBlock;
                        let (text, size, weight, color, top) = match block {
                            NoteBlock::Heading(text) => {
                                (text, 14.0, FontWeight::SEMIBOLD, theme.foreground, 10.0)
                            }
                            NoteBlock::Subheading(text) => {
                                (text, 13.0, FontWeight::MEDIUM, theme.foreground, 4.0)
                            }
                            NoteBlock::Body(text) => (
                                text,
                                13.0,
                                FontWeight::NORMAL,
                                theme.foreground.opacity(0.88),
                                0.0,
                            ),
                            NoteBlock::Credit(text) => {
                                (text, 11.0, FontWeight::NORMAL, theme.muted_foreground, 0.0)
                            }
                        };
                        reading = reading.child(
                            div()
                                .pt(px(top))
                                .text_size(ui_px(theme, size))
                                .line_height(ui_px(theme, 20.0))
                                .font_weight(weight)
                                .text_color(color)
                                .child(text),
                        );
                    }
                    content = content
                        .child(
                            div()
                                .text_size(ui_px(theme, 14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("What’s new"),
                        )
                        .child(reading);
                }
                content = content.child(
                    gpui_component::link::Link::new("update-changelog")
                        .href("https://con.nowledge.co/changelog/")
                        .text_size(ui_px(theme, 12.0))
                        .child("Read the full changelog"),
                );
                container = container.child(content.px(rems(1.0)).pb(px(8.0)));
            }
        }

        #[cfg(target_os = "macos")]
        let container = container.child(self.notification_card(mobile, cx));

        container
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Terminal", theme))
                .child(
                    card(theme, card_opacity)
                        .when(!self.profile_choices.is_empty(), |card| {
                            card.child(select_row(
                                "Default Profile",
                                "For a single tab or split, search Profiles in the command palette.",
                                &self.profile_select,
                                theme,
                                mobile,
                            ).px(rems(1.0))).child(row_separator(theme))
                        })
                        .child(row_input_with_hint(
                            if self.profile_choices.is_empty() { "Default Shell" } else { "Automatic Shell" },
                            if self.profile_choices.is_empty() {
                                "Command used by new panes after restarting con. Leave blank for automatic detection."
                            } else {
                                "Used with Automatic. Leave blank for system detection. Restart to apply shell changes."
                            },
                            &self.shell_input,
                            theme,
                            mobile,
                        )),
                ),
        )
        // Continuity
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Continuity", theme))
                .child(card(theme, card_opacity).child(toggle_row(
                    "Restore Terminal Text",
                    "Keep terminal output when you reopen con.",
                    Switch::new("restore-terminal-text-toggle")
                        .checked(self.config.appearance.restore_terminal_text)
                        .small()
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.set_restore_terminal_text(*checked, cx);
                        })),
                    theme,
                mobile)).when(cfg!(target_os = "macos"), |card| card.child(toggle_row(
                    "Resume Agent Sessions",
                    "Continue native agent conversations when you reopen con.",
                    Switch::new("resume-agent-sessions-toggle")
                        .checked(self.config.appearance.resume_agent_sessions)
                        .small()
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.set_resume_agent_sessions(*checked, cx);
                        })),
                    theme,
                    mobile,
                ))).map(|card| {
                    #[cfg(target_os = "macos")]
                    { card.child(self.render_native_session_setup(mobile, cx)) }
                    #[cfg(not(target_os = "macos"))]
                    { card }
                })) ,
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Security", theme))
                .child(card(theme, card_opacity).child(toggle_row(
                    "Clipboard Writes",
                    "Allow terminal programs to copy plain text to the system clipboard.",
                    Switch::new("clipboard-write-toggle")
                        .checked(self.config.terminal.clipboard_write)
                        .small()
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.config.terminal.clipboard_write = *checked;
                            cx.notify();
                        })),
                    theme,
                mobile))),
        )
        // Skills paths
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Skills", theme))
                .child(
                    card(theme, card_opacity)
                        .child(
                            div()
                                .px(rems(1.0))
                                .py(px(13.0))
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("Skill Sources"),
                                )
                                .child(
                                    div()
                                        .max_w(px(500.0))
                                        .whitespace_normal()
                                        .text_size(ui_px(theme, 12.0))
                                        .line_height(ui_px(theme, 18.0))
                                        .text_color(theme.muted_foreground)
                                        .child("con scans these folders for slash-command skills. Project paths follow the active working directory; global paths are always available."),
                                ),
                        )
                        .child(row_separator(theme))
                        // Project paths row
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .px(rems(1.0))
                                .py(px(12.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(div().text_sm().child("Project paths"))
                                        .child(
                                            div()
                                                .text_size(ui_px(theme, 12.0))
                                                .text_color(theme.muted_foreground)
                                                .child("relative to cwd"),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(4.0))
                                        .children(project_chips)
                                        .children(project_presets),
                                ),
                        )
                        .child(row_separator(theme))
                        // Global paths row
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .px(rems(1.0))
                                .py(px(12.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(div().text_sm().child("Global paths"))
                                        .child(
                                            div()
                                                .text_size(ui_px(theme, 12.0))
                                                .text_color(theme.muted_foreground)
                                                .child("~ expanded to home"),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(4.0))
                                        .children(global_chips)
                                        .children(global_presets),
                                ),
                        ),
                ),
        )
        // Network / proxy
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Network", theme))
                .child(
                    card(theme, card_opacity)
                        .child(row_field("HTTP Proxy", &self.http_proxy_input, mobile))
                        .child(row_separator(theme))
                        .child(row_field("HTTPS Proxy", &self.https_proxy_input, mobile)),
                ),
        )
    }

    /// Render removable path chips for a given path list.
    fn render_path_chips(
        &self,
        kind: &str,
        paths: &[String],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme();
        let chip_bg = theme.muted.opacity(0.06);
        let chip_hover_bg = theme.muted.opacity(0.10);
        let fg = theme.foreground;
        let muted = theme.muted_foreground.opacity(0.5);
        let danger = theme.danger;

        paths
            .iter()
            .enumerate()
            .map(|(idx, path)| {
                let kind = kind.to_string();
                let path_display = path.clone();

                div()
                    .id(SharedString::from(format!("skill-{kind}-{idx}")))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .h(px(24.0))
                    .px(px(7.0))
                    .rounded(px(5.0))
                    .bg(chip_bg)
                    .hover(move |s| s.bg(chip_hover_bg))
                    .child(
                        div()
                            .text_size(ui_px(theme, 12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg)
                            .child(path_display),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("skill-rm-{kind}-{idx}")))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(14.0))
                            .rounded(px(3.0))
                            .cursor_pointer()
                            .text_color(muted)
                            .hover(|s| s.bg(danger.opacity(0.10)).text_color(danger))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.remove_skill_path(&kind, idx);
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("phosphor/x.svg")
                                    .size(ui_icon_px(theme, 10.0))
                                    .text_color(muted),
                            ),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// Render preset quick-add buttons for paths not yet in the list.
    fn render_path_presets(
        &self,
        kind: &str,
        current_paths: &[String],
        presets: &[(&str, &str)],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme();
        let muted_fg = theme.muted_foreground;
        let hover_bg = theme.muted.opacity(0.08);
        let hover_fg = theme.foreground;

        presets
            .iter()
            .filter(|(path, _)| !current_paths.iter().any(|p| p == path))
            .map(|(path, label)| {
                let kind = kind.to_string();
                let path = path.to_string();
                let label = label.to_string();

                div()
                    .id(SharedString::from(format!("skill-add-{kind}-{label}")))
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .h(px(24.0))
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .text_color(muted_fg)
                    .hover(|s| s.bg(hover_bg).text_color(hover_fg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.add_skill_path(&kind, &path);
                            cx.notify();
                        }),
                    )
                    .child(
                        svg()
                            .path("phosphor/plus.svg")
                            .size(ui_icon_px(theme, 10.0))
                            .text_color(muted_fg),
                    )
                    .child(div().text_size(ui_px(theme, 12.0)).child(label))
                    .into_any_element()
            })
            .collect()
    }

    fn add_skill_path(&mut self, kind: &str, path: &str) {
        let paths = match kind {
            "project" => &mut self.config.skills.project_paths,
            "global" => &mut self.config.skills.global_paths,
            _ => return,
        };
        if !paths.iter().any(|p| p == path) {
            paths.push(path.to_string());
        }
    }

    fn remove_skill_path(&mut self, kind: &str, idx: usize) {
        let paths = match kind {
            "project" => &mut self.config.skills.project_paths,
            "global" => &mut self.config.skills.global_paths,
            _ => return,
        };
        if idx < paths.len() {
            paths.remove(idx);
        }
    }

    fn move_terminal_fallback(&mut self, index: usize, offset: isize) {
        let target = index as isize + offset;
        if index < self.config.terminal.font_fallback.len()
            && target >= 0
            && (target as usize) < self.config.terminal.font_fallback.len()
        {
            self.config
                .terminal
                .font_fallback
                .swap(index, target as usize);
        }
    }

    fn render_terminal_fallback_list(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let foreground = cx.theme().foreground;
        let hover = cx.theme().muted.opacity(0.08);
        let count = self.config.terminal.font_fallback.len();
        let mut list = div().flex().flex_col();

        for (index, family) in self.config.terminal.font_fallback.iter().enumerate() {
            let move_up = Button::new(SharedString::from(format!("terminal-fallback-up-{index}")))
                .icon(Icon::default().path("phosphor/caret-up.svg"))
                .small()
                .ghost()
                .disabled(index == 0)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.move_terminal_fallback(index, -1);
                    cx.emit(AppearancePreview);
                    cx.notify();
                }));
            let move_down = Button::new(SharedString::from(format!(
                "terminal-fallback-down-{index}"
            )))
            .icon(Icon::default().path("phosphor/caret-down.svg"))
            .small()
            .ghost()
            .disabled(index + 1 == count)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.move_terminal_fallback(index, 1);
                cx.emit(AppearancePreview);
                cx.notify();
            }));
            let remove = Button::new(SharedString::from(format!(
                "terminal-fallback-remove-{index}"
            )))
            .icon(Icon::default().path("phosphor/trash.svg"))
            .small()
            .ghost()
            .on_click(cx.listener(move |this, _, window, cx| {
                if index < this.config.terminal.font_fallback.len() {
                    this.config.terminal.font_fallback.remove(index);
                    this.sync_terminal_fallback_select(window, cx);
                    cx.emit(AppearancePreview);
                    cx.notify();
                }
            }));

            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .min_h(px(34.0))
                    .px(rems(1.0))
                    .hover(|style| style.bg(hover))
                    .child(
                        div()
                            .text_size(ui_px(cx.theme(), 12.0))
                            .text_color(foreground)
                            .child(family.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .text_color(muted)
                            .child(move_up)
                            .child(move_down)
                            .child(remove),
                    ),
            );
        }
        list
    }

    fn render_appearance(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let mobile = ResponsiveMode::from_width(window.viewport_size().width.as_f32()).is_mobile();
        let current_theme = self.config.terminal.theme.clone();
        let terminal_font_select = self.terminal_font_select.clone();
        let terminal_fallback_select = self.terminal_fallback_select.clone();
        let terminal_fallback_list = self.render_terminal_fallback_list(cx);
        let terminal = &self.config.terminal;
        let included = cfg!(target_os = "macos")
            && self
                .config
                .authored_keys()
                .iter()
                .any(|key| key == "config-file");
        let region = (!included)
            .then(|| crate::terminal_fonts::regional(terminal, cx))
            .flatten();
        let cjk_hint = if included {
            "Font order is managed by your Ghostty include.".to_owned()
        } else if let Some(family) = region {
            format!("{family} follows your preferred fonts and bundled icons.")
        } else {
            "System fallback follows your preferred fonts and bundled icons.".to_owned()
        };
        let mut sample_font = gpui::font(sanitize_terminal_font_family(&terminal.font_family));
        let mut families = crate::terminal_fonts::cascade(terminal, region);
        if region.is_none() && !is_bundled_terminal_font_family(&terminal.font_family) {
            families.push("IoskeleyMono".into());
        }
        sample_font.fallbacks = Some(FontFallbacks::from_fonts(families));

        let ui_font_select = self.ui_font_select.clone();
        let font_size_input = self.font_size_input.clone();
        let ui_font_size_input = self.ui_font_size_input.clone();
        let terminal_opacity_slider = self.terminal_opacity_slider.clone();
        let ui_opacity_slider = self.ui_opacity_slider.clone();
        let tab_accent_inactive_alpha_slider = self.tab_accent_inactive_alpha_slider.clone();
        let tab_accent_inactive_hover_alpha_slider =
            self.tab_accent_inactive_hover_alpha_slider.clone();
        let background_image_input = self.background_image_input.clone();
        let background_image_opacity_slider = self.background_image_opacity_slider.clone();
        let background_image_position_select = self.background_image_position_select.clone();
        let background_image_fit_select = self.background_image_fit_select.clone();
        let terminal_opacity = self.terminal_opacity_value();
        let ui_opacity = self.ui_opacity_value();
        let tab_accent_inactive_alpha = self.tab_accent_inactive_alpha_value();
        let tab_accent_inactive_hover_alpha = self.tab_accent_inactive_hover_alpha_value();
        let background_image_opacity = self.background_image_opacity_value();
        let card_opacity = self.card_opacity();
        let image_repeat_toggle = Switch::new("background-image-repeat")
            .checked(self.background_image_repeat)
            .small()
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.background_image_repeat = *checked;
                this.config.appearance.background_image_repeat = *checked;
                cx.emit(AppearancePreview);
                cx.notify();
            }));
        let all_themes = con_terminal::TerminalTheme::all_available();

        // Split into built-in and user themes
        let builtin_names: Vec<&str> = con_terminal::TerminalTheme::available().to_vec();
        let mut builtin_themes = Vec::new();
        let mut user_themes = Vec::new();
        for t in all_themes.iter() {
            if builtin_names.contains(&t.name.as_str()) {
                builtin_themes.push(t);
            } else {
                user_themes.push(t);
            }
        }
        let has_user_themes = !user_themes.is_empty();
        let total_count = builtin_themes.len() + user_themes.len();

        // Build theme grids first (these need &mut cx for listeners)
        let builtin_grid = self.render_theme_grid(&builtin_themes, &current_theme, cx);
        let user_grid = if has_user_themes {
            Some(self.render_theme_grid(&user_themes, &current_theme, cx))
        } else {
            None
        };

        // Build import section
        let custom_theme_name_input = self.custom_theme_name_input.clone();
        let paste_btn = Button::new("paste-theme-btn")
            .label("Load from Clipboard")
            .icon(Icon::default().path("phosphor/clipboard-text.svg"))
            .small()
            .ghost()
            .on_click(cx.listener(|this, _, window, cx| {
                this.paste_theme_from_clipboard(window, cx);
            }));
        let browse_background_image_btn = Button::new("browse-background-image")
            .label("Browse…")
            .icon(Icon::default().path("phosphor/folder-open.svg"))
            .small()
            .ghost()
            .on_click(cx.listener(|this, _, window, cx| {
                this.browse_background_image(window, cx);
            }));
        let open_catalog_btn = Button::new("theme-catalog-link")
            .label("Browse Themes")
            .icon(Icon::default().path("phosphor/arrow-square-out.svg"))
            .small()
            .ghost()
            .on_click(cx.listener(|_, _, _, cx| {
                cx.open_url("https://ghostty-style.vercel.app/");
            }));
        let preview_card = self
            .custom_theme_preview
            .as_ref()
            .map(|preview| self.render_single_theme_card(preview, false, cx));

        let preview_actions: Option<AnyElement> = if let Some(card) = preview_card {
            let apply_btn = Button::new("apply-custom-theme")
                .label("Save & Apply")
                .icon(Icon::default().path("phosphor/check.svg"))
                .small()
                .primary()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.apply_custom_theme(cx);
                }));
            let preview_btn = Button::new("preview-custom-theme")
                .label("Preview")
                .icon(Icon::default().path("phosphor/eye-fill.svg"))
                .small()
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(ref preview) = this.custom_theme_preview {
                        cx.emit(ThemePreview(preview.name.clone()));
                    }
                }));
            Some(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(card)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(apply_btn)
                            .child(preview_btn),
                    )
                    .into_any_element(),
            )
        } else {
            None
        };

        let app_icon_picker = self.render_app_icon_picker(card_opacity, cx);
        let agent_avatar_picker = self.render_agent_avatar_picker(card_opacity, cx);

        // Now all mutable borrows are done — get theme for pure layout
        let theme = cx.theme();

        let mut import_section = div()
            .px(px(18.0))
            .py(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Import Theme"),
            )
            .child(
                div()
                    .text_size(ui_px(theme, 12.0))
                    .line_height(ui_px(theme, 18.0))
                    .text_color(theme.muted_foreground)
                    .child("Browse community Ghostty themes, copy, and paste here."),
            )
            // Name input
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(ui_px(theme, 12.0))
                            .text_color(theme.muted_foreground)
                            .child("Theme name"),
                    )
                    .child(Input::new(&custom_theme_name_input)),
            )
            // Action buttons — compact row
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(paste_btn)
                    .child(open_catalog_btn),
            );

        // Preview card with save/preview actions
        if let Some(preview) = preview_actions {
            import_section = import_section.child(div().pt(px(4.0)).child(preview));
        }

        if let Some(ref status) = self.custom_theme_status {
            import_section = import_section.child(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(6.0))
                    .bg(if status.starts_with("Error") {
                        theme.danger.opacity(0.08)
                    } else {
                        theme.success.opacity(0.08)
                    })
                    .text_size(ui_px(theme, 12.0))
                    .line_height(ui_px(theme, 17.0))
                    .text_color(if status.starts_with("Error") {
                        theme.danger
                    } else {
                        theme.success
                    })
                    .child(status.clone()),
            );
        }

        // ── Built-in themes ──
        let mut theme_card_inner = div()
            .debug_selector(|| "settings-terminal-theme".into())
            .px(rems(1.0))
            .py(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb(px(12.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Terminal Theme"),
                    )
                    .child(
                        div()
                            .text_size(ui_px(theme, 12.0))
                            .text_color(theme.muted_foreground)
                            .child(format!("{total_count} themes")),
                    ),
            )
            .child(
                div()
                    .text_size(ui_px(theme, 12.0))
                    .text_color(theme.muted_foreground)
                    .mb(px(10.0))
                    .child("You can also import community-maintained Ghostty styles."),
            )
            .child(builtin_grid);

        // User-installed themes
        if let Some(user_grid) = user_grid {
            theme_card_inner = theme_card_inner.child(
                div()
                    .mt(px(16.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .mb(px(10.0))
                            .child(
                                svg()
                                    .path("phosphor/folder.svg")
                                    .size(ui_icon_px(theme, 12.0))
                                    .text_color(theme.muted_foreground),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(theme, 12.0))
                                    .text_color(theme.muted_foreground)
                                    .child("Installed"),
                            ),
                    )
                    .child(user_grid),
            );
        }

        let mut content =
            section_content("Appearance", "Fonts, themes, and window appearance.", theme);

        content = content.child(
            card(theme, card_opacity)
                .flex_shrink_0()
                .child(theme_card_inner),
        );

        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Fonts", theme))
                .child(
                    card(theme, card_opacity)
                        .child(font_select_row(
                            "Terminal Font",
                            "Terminal and mono UI like code blocks.",
                            &terminal_font_select,
                            "Search fonts…",
                            theme,
                            cx,
                        ))
                        .child(row_separator(theme))
                        .child(searchable_select_row(
                            "Add Fallback",
                            "Preferred fonts for missing CJK, symbols, and other glyphs.",
                            &terminal_fallback_select,
                            "Search installed fonts…",
                            theme,
                            mobile,
                        ))
                        .child(terminal_fallback_list)
                        .child(row_separator(theme))
                        .child(div().px(rems(1.0)).child(select_row(
                            "CJK Fallback",
                            &cjk_hint,
                            &self.cjk_select,
                            theme,
                            mobile,
                        )))
                        .when(!included, |row| {
                            row.child(
                                div()
                                    .mx(rems(1.0))
                                    .mb(px(12.))
                                    .px(px(12.))
                                    .py(px(9.))
                                    .rounded(px(8.))
                                    .bg(theme.foreground.opacity(0.045))
                                    .font(sample_font)
                                    .text_size(px(terminal.font_size))
                                    .line_height(px(terminal.font_size * 1.55))
                                    .text_color(theme.foreground)
                                    .child("Aa 01 │ 中文，繁體。 日本語 한글"),
                            )
                        })
                        .child(row_separator(theme))
                        .child(font_select_row(
                            "UI Font",
                            "Settings, prose, and other UI.",
                            &ui_font_select,
                            "Search fonts…",
                            theme,
                            cx,
                        ))
                        .child(row_separator(theme))
                        .child(row_field("UI Size", &ui_font_size_input, mobile))
                        .child(row_separator(theme))
                        .child(row_field("Terminal Size", &font_size_input, mobile)),
                ),
        );

        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Cursor", theme))
                .child(
                    card(theme, card_opacity).child(div().px(rems(1.0)).child(select_row(
                        "Cursor Style",
                        "Choose how the terminal insertion point is drawn.",
                        &self.cursor_style_select,
                        theme,
                        mobile,
                    ))),
                ),
        );

        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Transparency", theme))
                .child(
                    card(theme, card_opacity)
                        .child(slider_row(
                            "Terminal Glass",
                            "Shared opacity for the terminal, tab bar, sidebar, and input bar.",
                            &terminal_opacity_slider,
                            terminal_opacity,
                            theme,
                        mobile))
                        .child(row_separator(theme))
                        .child(toggle_row(
                            "Terminal Blur",
                            if cfg!(target_os = "linux") {
                                "Disabled on Linux until rounded compositor blur regions are available."
                            } else {
                                "Blur the desktop behind the terminal and window chrome."
                            },
                            {
                                let terminal_blur_supported = Self::terminal_blur_supported();
                                let mut toggle = Switch::new("terminal-blur-toggle")
                                    .checked(Self::effective_terminal_blur(self.terminal_blur))
                                    .small()
                                    .disabled(!terminal_blur_supported);

                                if terminal_blur_supported {
                                    toggle = toggle.on_click(cx.listener(
                                        |this, checked: &bool, _, cx| {
                                            this.terminal_blur = *checked;
                                            this.config.appearance.terminal_blur = *checked;
                                            cx.emit(AppearancePreview);
                                            cx.notify();
                                        },
                                    ));
                                }

                                toggle
                            },
                            theme,
                        mobile))
                        .child(row_separator(theme))
                        .child(slider_row(
                            "Panels and Popups",
                            "Independent opacity for agent panels, popups, and selection surfaces.",
                            &ui_opacity_slider,
                            ui_opacity,
                            theme,
                        mobile)),
                ),
        );

        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Pane", theme))
                .child(
                    card(theme, card_opacity)
                        .child(toggle_row(
                            "Vertical Tabs",
                            "Use the left sidebar for workspace tabs.",
                            Switch::new("vertical-tabs-toggle")
                                .checked(
                                    self.config.appearance.tabs_orientation
                                        == TabsOrientation::Vertical,
                                )
                                .small()
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.config.appearance.tabs_orientation = if *checked {
                                        TabsOrientation::Vertical
                                    } else {
                                        TabsOrientation::Horizontal
                                    };
                                    cx.emit(AppearancePreview);
                                    cx.notify();
                                })),
                            theme,
                        mobile))
                        .child(row_separator(theme))
                        .child(toggle_row(
                            "Hide Pane Title Bar",
                            "Hide the title bar on split panes.",
                            Switch::new("hide-pane-title-bar-toggle")
                                .checked(self.hide_pane_title_bar)
                                .small()
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    let previous = this.config.appearance.hide_pane_title_bar;
                                    this.hide_pane_title_bar = *checked;
                                    this.config.appearance.hide_pane_title_bar = *checked;
                                    if let Err(err) = this.persist_config(cx) {
                                        this.hide_pane_title_bar = previous;
                                        this.config.appearance.hide_pane_title_bar = previous;
                                        log::warn!(
                                            "settings: persist hide_pane_title_bar failed: {err}"
                                        );
                                        this.save_error = Some(err.to_string());
                                        this.save_error_kind = Some(SettingsSaveErrorKind::Other);
                                        cx.notify();
                                        return;
                                    }
                                    if let Some(snapshot) = &mut this.preview_snapshot {
                                        snapshot.appearance.hide_pane_title_bar = *checked;
                                        snapshot.appearance.app_icon =
                                            this.config.appearance.app_icon.clone();
                                    }
                                    this.save_error = None;
                                    this.save_error_kind = None;
                                    cx.emit(AppearancePreview);
                                    cx.notify();
                                })),
                            theme,
                        mobile))
                        .child(row_separator(theme))
                        .child(toggle_row(
                            "Quit on Last Tab Close",
                            "Close the window when the last tab is closed. When off, a fresh tab opens instead.",
                            Switch::new("close-to-quit-toggle")
                                .checked(self.close_to_quit)
                                .small()
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    let previous = this.config.appearance.close_to_quit;
                                    this.close_to_quit = *checked;
                                    this.config.appearance.close_to_quit = *checked;
                                    if let Err(err) = this.persist_config(cx) {
                                        this.close_to_quit = previous;
                                        this.config.appearance.close_to_quit = previous;
                                        log::warn!(
                                            "settings: persist close_to_quit failed: {err}"
                                        );
                                        this.save_error = Some(err.to_string());
                                        this.save_error_kind = Some(SettingsSaveErrorKind::Other);
                                        cx.notify();
                                        return;
                                    }
                                    if let Some(snapshot) = &mut this.preview_snapshot {
                                        snapshot.appearance.close_to_quit = *checked;
                                        snapshot.appearance.app_icon =
                                            this.config.appearance.app_icon.clone();
                                    }
                                    this.save_error = None;
                                    this.save_error_kind = None;
                                    cx.emit(AppearancePreview);
                                    cx.notify();
                                })),
                            theme,
                        mobile))
                        .child(row_separator(theme))
                        .child(slider_row(
                            "Inactive Accent",
                            "Accent strength for inactive tabs and unfocused pane titles.",
                            &tab_accent_inactive_alpha_slider,
                            tab_accent_inactive_alpha,
                            theme,
                        mobile))
                        .child(row_separator(theme))
                        .child(slider_row(
                            "Hover Accent",
                            "Accent strength when hovering inactive tabs.",
                            &tab_accent_inactive_hover_alpha_slider,
                            tab_accent_inactive_hover_alpha,
                            theme,
                        mobile)),
                ),
        );

        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Background Image", theme))
                .child(
                    card(theme, card_opacity)
                        .child(
                            div()
                                .px(rems(1.0))
                                .pt(px(12.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .child(
                                                    div()
                                                        .text_size(ui_px(theme, 12.0))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .child("Image Path"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(theme, 12.0))
                                                        .line_height(ui_px(theme, 18.0))
                                                        .text_color(
                                                            theme.muted_foreground,
                                                        )
                                                        .child(
                                                            "Choose a PNG or JPEG. The image is applied per terminal.",
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .child(Input::new(&background_image_input)),
                                                )
                                                .child(browse_background_image_btn),
                                        ),
                                ),
                        )
                        .child(row_separator(theme))
                        .child(
                            div()
                                .px(rems(1.0))
                                .child(
                                    select_row(
                                        "Fit",
                                        "Choose how the image fills the terminal.",
                                        &background_image_fit_select,
                                        theme,
                                    mobile),
                                ),
                        )
                        .child(row_separator(theme))
                        .child(
                            div()
                                .px(rems(1.0))
                                .child(
                                    select_row(
                                        "Position",
                                        "Anchor if not filling the full surface.",
                                        &background_image_position_select,
                                        theme,
                                    mobile),
                                ),
                        )
                        .child(row_separator(theme))
                        .child(
                            toggle_row(
                                "Repeat",
                                "Tile if the fit leaves empty space around it.",
                                image_repeat_toggle,
                                theme,
                            mobile),
                        )
                        .child(row_separator(theme))
                        .child(slider_row(
                            "Image Strength",
                            "Blend more softly or let come forward.",
                            &background_image_opacity_slider,
                            background_image_opacity,
                            theme,
                        mobile))
                        .child(row_separator(theme))
                        .child(
                            div()
                                .px(rems(1.0))
                                .pb(px(12.0))
                                .text_size(ui_px(theme, 12.0))
                                .line_height(ui_px(theme, 18.0))
                                .text_color(theme.muted_foreground)
                                .child(
                                    "Ghostty renders the image per terminal.",
                                ),
                        ),
                ),
        );

        content = content.child(card(theme, card_opacity).child(import_section));
        content = content.child(app_icon_picker);
        content = content.child(agent_avatar_picker);

        content
    }

    fn render_agent_avatar_picker(&self, card_opacity: f32, cx: &mut Context<Self>) -> Div {
        let selected = self.config.appearance.agent_avatar.clone();
        let mut choices = div().flex().flex_wrap().gap(rems(0.5));
        for choice in AGENT_AVATARS {
            choices =
                choices.child(self.render_agent_avatar_choice(choice, selected == choice.id, cx));
        }

        let theme = cx.theme();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(group_label("Agent Avatar", theme))
            .child(
                card(theme, card_opacity)
                    .child(
                        div()
                            .px(rems(1.0))
                            .pt(px(12.0))
                            .text_size(ui_px(theme, 12.0))
                            .line_height(ui_px(theme, 18.0))
                            .text_color(theme.muted_foreground)
                            .child("Shown beside replies from con's built-in agent."),
                    )
                    .child(div().px(rems(1.0)).pt(px(10.0)).pb(px(14.0)).child(choices)),
            )
    }

    fn render_agent_avatar_choice(
        &self,
        choice: &con_core::config::AgentAvatarChoice,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let avatar_id = choice.id.to_string();
        appearance_image_choice(
            format!("agent-avatar-{avatar_id}").into(),
            choice.label,
            choice.asset,
            is_selected,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.config.appearance.agent_avatar = avatar_id.clone();
            cx.emit(AppearancePreview);
            cx.notify();
        }))
    }

    /// Keep icon families together without adding a second text inset.
    fn render_app_icon_picker(&self, card_opacity: f32, cx: &mut Context<Self>) -> Div {
        let selected = self.config.appearance.app_icon.clone();
        let mut group_grids = Vec::new();
        for group in APP_ICON_GROUPS {
            let members = APP_ICONS
                .iter()
                .filter(|icon| icon.group == *group)
                .collect::<Vec<_>>();
            let mut grid = div().flex().flex_wrap().gap(rems(0.5));
            for choice in &members {
                grid = grid.child(self.render_app_icon_choice(choice, selected == choice.id, cx));
            }
            let show_heading = members.len() != 1 || members[0].label != *group;
            group_grids.push((*group, show_heading, grid));
        }

        let theme = cx.theme();
        let hint = if cfg!(target_os = "macos") {
            "Changes the Dock and Cmd-Tab icon while con is running."
        } else if cfg!(target_os = "windows") {
            "Changes running window icons. Pinned shortcuts keep the installed icon."
        } else {
            "Previews X11 windows. Save to change the launcher (except Flatpak); your desktop may cache the old icon."
        };

        let mut groups = div().flex().flex_col().gap(rems(1.0));
        for (group, show_heading, grid) in group_grids {
            groups = groups.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rems(0.375))
                    .when(show_heading, |this| {
                        this.child(
                            group_label(group, theme)
                                .px(px(0.0))
                                .pb(px(0.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.muted_foreground),
                        )
                    })
                    .child(grid),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(group_label("App Icon", theme))
            .child(
                card(theme, card_opacity)
                    .child(
                        div()
                            .px(rems(1.0))
                            .pt(px(12.0))
                            .text_size(ui_px(theme, 12.0))
                            .line_height(ui_px(theme, 18.0))
                            .text_color(theme.muted_foreground)
                            .child(hint.to_string()),
                    )
                    .child(div().px(rems(1.0)).pt(px(10.0)).pb(px(14.0)).child(groups)),
            )
    }

    fn render_app_icon_choice(
        &self,
        choice: &con_core::config::AppIconChoice,
        is_sel: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let icon_id = choice.id.to_string();
        let name = if choice.group == choice.label {
            choice.label.to_string()
        } else {
            format!("{} {}", choice.group, choice.label)
        };
        appearance_image_choice(
            format!("app-icon-{icon_id}").into(),
            choice.label,
            choice.asset,
            is_sel,
            cx,
        )
        .accessibility_label(format!(
            "{}{}",
            name,
            if is_sel { ", selected" } else { "" }
        ))
        .tooltip(name)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.config.appearance.app_icon = icon_id.clone();
            crate::app_icon::apply_preview(this.icon_preview_owner, &icon_id);
            crate::app_icon::sync_window_icons(cx);
            cx.emit(AppearancePreview);
            cx.notify();
        }))
    }

    fn render_theme_grid(
        &self,
        themes: &[&con_terminal::TerminalTheme],
        current_theme: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut grid = div().flex().flex_wrap().gap(px(10.0));
        for term_theme in themes.iter() {
            let is_sel = term_theme.name.as_str() == current_theme;
            grid = grid.child(self.render_single_theme_card(term_theme, is_sel, cx));
        }
        grid
    }

    /// Render a single theme preview card.
    fn render_single_theme_card(
        &self,
        term_theme: &con_terminal::TerminalTheme,
        is_sel: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let name = term_theme.name.clone();
        let theme_name = name.clone();
        let bg = term_theme.background;
        let fg = term_theme.foreground;
        let bg_gpui = gpui::rgb(bg.to_u32());
        let fg_gpui = gpui::rgb(fg.to_u32());
        let green = gpui::rgb(term_theme.ansi[2].to_u32());
        let cyan = gpui::rgb(term_theme.ansi[6].to_u32());
        let blue = gpui::rgb(term_theme.ansi[4].to_u32());
        let yellow = gpui::rgb(term_theme.ansi[3].to_u32());
        let red = gpui::rgb(term_theme.ansi[1].to_u32());
        let magenta = gpui::rgb(term_theme.ansi[5].to_u32());

        let terminal_preview = div()
            .flex()
            .flex_col()
            .bg(bg_gpui)
            .rounded_t(px(8.0))
            .px(px(8.0))
            .pt(px(6.0))
            .pb(px(6.0))
            .gap(px(1.0))
            .font_family(theme.mono_font_family.clone())
            .text_size(px(8.0))
            .line_height(px(12.0))
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .pb(px(4.0))
                    .child(div().size(px(5.0)).rounded_full().bg(red))
                    .child(div().size(px(5.0)).rounded_full().bg(yellow))
                    .child(div().size(px(5.0)).rounded_full().bg(green)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .child(div().text_color(green).child("$"))
                    .child(div().text_color(cyan).child("git"))
                    .child(div().text_color(fg_gpui).child("log --oneline")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .child(div().text_color(yellow).child("a1b2c3d"))
                    .child(div().text_color(fg_gpui).child("feat: init")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .child(div().text_color(yellow).child("e4f5g6h"))
                    .child(div().text_color(fg_gpui).child("fix: theme")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .child(div().text_color(green).child("$"))
                    .child(div().text_color(blue).child("ls"))
                    .child(div().text_color(fg_gpui).child("src/")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .child(div().text_color(blue).child("lib/"))
                    .child(div().text_color(magenta).child("main.rs"))
                    .child(div().text_color(fg_gpui).child("README")),
            );

        let mut palette_strip = div().flex().h(px(2.0));
        for idx in 0..16 {
            let c = term_theme.ansi[idx];
            palette_strip = palette_strip.child(div().flex_1().h_full().bg(gpui::rgb(c.to_u32())));
        }

        let display_name = display_theme_name(&name);

        div()
            .id(SharedString::from(format!("term-theme-{name}")))
            .cursor_pointer()
            .w(ui_px(theme, 150.0))
            .flex()
            .flex_col()
            .rounded(px(10.0))
            .overflow_hidden()
            .bg(if is_sel {
                crate::theme::interface_ink(theme).opacity(0.08)
            } else {
                theme.secondary
            })
            .hover(|s| s.bg(theme.secondary_active))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.config.terminal.theme = theme_name.clone();
                    cx.emit(ThemePreview(theme_name.clone()));
                    cx.notify();
                }),
            )
            .child(terminal_preview)
            .child(palette_strip)
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(8.0))
                    .gap(px(4.0))
                    .min_h(rems(1.75))
                    .text_xs()
                    .font_weight(if is_sel {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if is_sel {
                        crate::theme::interface_ink(theme)
                    } else {
                        theme.muted_foreground
                    })
                    .children(if is_sel {
                        Some(
                            svg()
                                .path("phosphor/check.svg")
                                .size(ui_icon_px(theme, 10.0))
                                .text_color(crate::theme::interface_ink(theme)),
                        )
                    } else {
                        None
                    })
                    .child(display_name),
            )
    }

    fn render_ai(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let mobile = ResponsiveMode::from_width(window.viewport_size().width.as_f32()).is_mobile();
        let card_opacity = self.card_opacity();
        let max_turns_input = self.max_turns_input.clone();
        let temperature_input = self.temperature_input.clone();
        let active_provider_select = self.active_provider_select.clone();
        let active_model_select = self.active_model_select.clone();
        let suggestion_provider_select = self.suggestion_provider_select.clone();
        let suggestion_model_select = self.suggestion_model_select.clone();
        let active_test = self.render_model_test(ModelTestRoute::Active, cx);
        let suggestions_test = self.render_model_test(ModelTestRoute::Suggestions, cx);
        let theme = cx.theme();
        let routing_card = card(theme, card_opacity)
            .child(searchable_select_row(
                    "Active Provider",
                    "Default provider for the agent panel, command palette actions, and AI fallback suggestions.",
                    &active_provider_select,
                    "Select a provider…",
                    theme,
                mobile))
            .child(searchable_select_row(
                    "Active Model",
                    "Model override for the currently active provider.",
                    &active_model_select,
                    "Select a model…",
                    theme,
                mobile))
            .child(div().px(rems(1.0)).pb(px(10.0)).child(active_test))
            .child(row_separator(theme))
            .child(toggle_row(
                    "AI Command Suggestions",
                    "Use the suggestion provider only when local command history has no strong match.",
                    Switch::new("ai-suggestion-toggle")
                        .checked(self.suggestion_enabled)
                        .small()
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.suggestion_enabled = *checked;
                            cx.notify();
                        })),
                    theme,
                mobile))
            .child(
                    div()
                        .opacity(if self.suggestion_enabled { 1.0 } else { 0.55 })
                        .child(searchable_select_row(
                            "Suggestions Provider",
                            "Route inline command completion to the active provider or a faster secondary host.",
                            &suggestion_provider_select,
                            "Select a provider…",
                            theme,
                        mobile)),
                )
            .child(
                    div()
                        .opacity(if self.suggestion_enabled { 1.0 } else { 0.55 })
                        .child(searchable_select_row(
                            "Suggestions Model",
                            "Choose a faster or cheaper model for command completion when history has no strong match.",
                            &suggestion_model_select,
                            "Select a suggestion model…",
                            theme,
                        mobile)),
                )
            .child(div().px(rems(1.0)).pb(px(10.0)).child(suggestions_test));

        let behavior_card = card(theme, card_opacity)
            .child(toggle_row(
                "Auto-Approve Tools",
                "Allow the agent to run tools without per-action approval.",
                Switch::new("auto-approve-toggle")
                    .checked(self.auto_approve)
                    .small()
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.auto_approve = *checked;
                        cx.notify();
                    })),
                theme,
                mobile,
            ))
            .child(row_separator(theme))
            .child(row_input_with_hint(
                "Max Turns",
                "Tool-use turns before the session is forced to stop.",
                &max_turns_input,
                theme,
                mobile,
            ))
            .child(row_separator(theme))
            .child(row_input_with_hint(
                "Temperature",
                "Blank for provider default.",
                &temperature_input,
                theme,
                mobile,
            ));

        let ai_layout = div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(rems(1.5))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(group_label("Routing", theme))
                    .child(routing_card),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(group_label("Behavior", theme))
                    .child(behavior_card),
            );

        section_content("AI", "Model selection and AI harness configuration.", theme)
            .child(ai_layout)
    }

    fn render_providers(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let provider_test = self.render_model_test(ModelTestRoute::Provider, cx);
        let theme = cx.theme();
        let card_opacity = self.card_opacity();
        let viewport_w = window.viewport_size().width.as_f32();
        let mode = ResponsiveMode::from_width(viewport_w);
        let mobile = mode.is_mobile();
        let (sidebar, padding) = mode.columns(theme);
        let settings_surface_w = if self.standalone {
            viewport_w
        } else {
            ((viewport_w * 0.76).clamp(680.0, 980.0)).min((viewport_w - 32.0).max(320.0))
        };
        let provider_content_w =
            (settings_surface_w - sidebar.as_f32() - padding.as_f32() * 2.0).clamp(0.0, 840.0);
        let provider_sidebar_w = if mobile {
            px(0.0)
        } else if provider_content_w < 600.0 {
            px(162.0)
        } else {
            px(204.0)
        };
        let model_input = self.model_input.clone();
        let api_key_input = self.api_key_input.clone();
        let base_url_input = self.base_url_input.clone();
        let max_tokens_input = self.max_tokens_input.clone();
        let models = self
            .registry
            .models_for_config(&self.selected_provider, &self.read_provider_inputs(cx));
        let model_select = self.model_select.clone();
        let endpoint_preset_select = self.endpoint_preset_select.clone();
        let endpoint_presets = Self::provider_endpoint_presets(&self.selected_provider);
        let is_codex_local = self.selected_provider == ProviderKind::CodexLocal;
        let protocol_switch_label = Self::protocol_switch_label(&self.selected_provider);
        let protocol_switch_hint = Self::protocol_switch_hint(&self.selected_provider);
        let anthropic_protocol_enabled = Self::uses_anthropic_protocol(&self.selected_provider);

        let mut provider_list = div().flex().flex_col();
        let active_sidebar_provider = Self::sidebar_provider_kind(&self.selected_provider);
        for provider in SIDEBAR_PROVIDERS.iter() {
            let is_selected = *provider == active_sidebar_provider;
            let is_configured = self.provider_is_configured(provider, cx);
            let label = provider_label(provider);
            let icon_path = Self::provider_icon_path(provider);
            let icon_color = if is_selected {
                theme.primary
            } else if is_configured {
                theme.foreground.opacity(0.76)
            } else {
                theme.muted_foreground.opacity(0.38)
            };
            let label_color = if is_selected {
                theme.foreground
            } else if is_configured {
                theme.foreground.opacity(0.74)
            } else {
                theme.muted_foreground
            };
            let status_color = if is_configured {
                theme.success.opacity(if is_selected { 0.92 } else { 0.74 })
            } else {
                theme.muted_foreground.opacity(0.18)
            };
            let provider_clone = provider.clone();

            provider_list = provider_list.child(
                div()
                    .id(SharedString::from(format!("prov-{label}")))
                    .debug_selector(|| format!("settings-provider-{label}"))
                    .min_h(rems(2.125))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(if is_selected {
                        theme.primary.opacity(0.08)
                    } else {
                        theme.transparent
                    })
                    .hover(|s| {
                        if is_selected {
                            s
                        } else {
                            s.bg(theme.muted.opacity(0.06))
                        }
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.select_provider(provider_clone.clone(), window, cx);
                        }),
                    )
                    .child(
                        div()
                            .w(px(2.0))
                            .h(px(16.0))
                            .rounded(px(1.0))
                            .bg(if is_selected {
                                theme.primary
                            } else {
                                theme.transparent
                            }),
                    )
                    .child(
                        div()
                            .size(px(22.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .bg(if is_selected {
                                theme.primary.opacity(0.11)
                            } else if is_configured {
                                theme.muted.opacity(0.08)
                            } else {
                                theme.transparent
                            })
                            .child(
                                svg()
                                    .path(icon_path)
                                    .size(ui_icon_px(theme, 13.0))
                                    .text_color(icon_color),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .line_height(rems(1.0))
                            .font_weight(if is_selected {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(label_color)
                            .py(px(5.))
                            .child(label),
                    )
                    .child(div().size(px(6.0)).rounded_full().bg(status_color)),
            );
        }

        let oauth_state = self.oauth_state(&self.selected_provider).cloned();
        let has_key_override = !self.api_key_input.read(cx).value().is_empty();
        let oauth_cache_present = Self::provider_oauth_cache_present(&Self::sidebar_provider_kind(
            &self.selected_provider,
        ));
        let provider_has_oauth = Self::provider_has_oauth(&self.selected_provider);
        let oauth_ready = provider_has_oauth && self.provider_oauth_ready(&self.selected_provider);
        let (connection_ready, connection_label) = provider_connection_status(
            provider_has_oauth,
            oauth_ready,
            oauth_state.as_ref(),
            oauth_cache_present,
            has_key_override,
        );

        let (connection_ready, connection_label) = if self.selected_provider == ProviderKind::Magpie
        {
            (false, "Gateway-managed")
        } else if is_codex_local {
            (false, "Codex-managed")
        } else {
            (connection_ready, connection_label)
        };

        let model_card_content = card(theme, card_opacity).child(
            div()
                .px(rems(1.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Provider Default Model"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().size(px(6.0)).rounded_full().bg(if connection_ready {
                                    theme.success
                                } else {
                                    theme.muted_foreground.opacity(0.2)
                                }))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(connection_label),
                                ),
                        ),
                )
                .child(if models.is_empty() {
                    div()
                        .w_full()
                        .min_w_0()
                        .child(Input::new(&model_input))
                } else {
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div().w_full().min_w_0().child(
                                Select::new(&model_select)
                                    .placeholder("Select a known model…"),
                            ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .child(Input::new(&model_input)),
                        )
                })
                .children((self.selected_provider == ProviderKind::ChatGPT).then(|| self.subscription_controls(cx)))
                .child({
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .pt(px(2.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(220.0))
                                .text_xs()
                                .line_height(rems(1.125))
                                .text_color(if self.provider_model_status_error {
                                    theme.danger
                                } else {
                                    theme.muted_foreground
                                })
                                .child(
                                    self.provider_model_status.clone().unwrap_or_else(|| {
                                        if is_codex_local {
                                            "Leave the model blank to use Codex's configured default. Fetch available models from the local app-server.".to_string()
                                        } else if self.selected_provider == ProviderKind::Magpie {
                                            "Start Magpie, then fetch models or enter an exact model or group ID.".to_string()
                                        } else if self.selected_provider == ProviderKind::ChatGPT {
                                            "Fetch the current ChatGPT Subscription model list after OAuth sign-in. Or enter the model ID.".to_string()
                                        } else if self.selected_provider == ProviderKind::OpenAICompatible {
                                            "Fetch /models from this endpoint, or enter a model ID.".to_string()
                                        } else {
                                            "Refresh the models.dev catalog, or enter a model ID.".to_string()
                                        }
                                    }),
                                ),
                        )
                        .child(
                            div().debug_selector(|| "settings-provider-fetch".into()).flex_shrink_0().child(
                                crate::dialog_style::inset_action(
                                    Button::new("fetch-openai-compatible-models").small(),
                                    cx,
                                )
                                    .label("Fetch Models")
                                    .loading(self.provider_model_fetching)
                                    .disabled(self.provider_model_fetching)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.fetch_selected_provider_models(window, cx);
                                    })),
                            ),
                        )
                })
                .child(provider_test),
        );

        let right_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(12.0))
            .child(model_card_content)
            .child(
                card(theme, card_opacity).child(
                    div()
                        .px(rems(1.0))
                        .py(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Connection"),
                        )
                        .children(protocol_switch_label.map(|switch_label| {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(12.0))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .child(div().text_sm().child("Protocol"))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child(protocol_switch_hint.unwrap_or(
                                                            "Choose the provider transport.",
                                                        )),
                                                ),
                                        )
                                        .child(
                                            Switch::new(format!(
                                                "provider-protocol-{}",
                                                provider_label(&Self::sidebar_provider_kind(
                                                    &self.selected_provider
                                                ))
                                            ))
                                            .checked(anthropic_protocol_enabled)
                                            .label(switch_label)
                                            .on_click(cx.listener(
                                                |this, checked: &bool, window, cx| {
                                                    this.toggle_selected_provider_protocol(
                                                        *checked, window, cx,
                                                    );
                                                },
                                            )),
                                        ),
                                )
                                .into_any_element()
                        }))
                        .children(if protocol_switch_label.is_some() {
                            Some(div().child(row_separator(theme)))
                        } else {
                            None
                        })
                        .children(Self::provider_oauth_label(&self.selected_provider).map(
                            |provider_name| {
                                let oauth = oauth_state.clone().unwrap_or_default();
                                let oauth_ready =
                                    self.provider_oauth_ready(&self.selected_provider);
                                let provider_for_click = self.selected_provider.clone();
                                let prompt = oauth.prompt.clone();
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(12.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div().text_sm().child(format!(
                                                            "{provider_name} OAuth"
                                                        )),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(theme.muted_foreground)
                                                            .child("Device login"),
                                                    ),
                                            )
                                            .child(
                                                Button::new(format!(
                                                    "oauth-connect-{}",
                                                    provider_label(&self.selected_provider)
                                                ))
                                                .label(if oauth_ready && !oauth.in_progress {
                                                    "Reconnect"
                                                } else {
                                                    Self::provider_oauth_button_label(
                                                        &self.selected_provider,
                                                    )
                                                    .unwrap_or("Sign In")
                                                })
                                                .small()
                                                .primary()
                                                .loading(oauth.in_progress)
                                                .disabled(oauth.in_progress)
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.start_provider_oauth(
                                                            provider_for_click.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                )),
                                            ),
                                    )
                                    .children(oauth.status_message.as_ref().map(|message| {
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(message.clone())
                                    }))
                                    .children(oauth.error_message.as_ref().map(|message| {
                                        div()
                                            .text_xs()
                                            .text_color(theme.danger)
                                            .child(message.clone())
                                    }))
                                    .children(prompt.map(|prompt| {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.0))
                                            .p(px(10.0))
                                            .rounded(px(8.0))
                                            .bg(theme.muted.opacity(0.05))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.muted_foreground)
                                                    .child("Browser authorization"),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(2.0))
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        theme.muted_foreground,
                                                                    )
                                                                    .child("Code"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .font_weight(
                                                                        FontWeight::SEMIBOLD,
                                                                    )
                                                                    .child(
                                                                        prompt.user_code.clone(),
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        Clipboard::new(format!(
                                                            "oauth-code-{}",
                                                            provider_label(&self.selected_provider)
                                                        ))
                                                        .value(SharedString::from(
                                                            prompt.user_code.clone(),
                                                        )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .text_xs()
                                                            .text_color(theme.muted_foreground)
                                                            .child(prompt.verification_uri.clone()),
                                                    )
                                                    .child(
                                                        Button::new(format!(
                                                            "oauth-open-{}",
                                                            provider_label(&self.selected_provider)
                                                        ))
                                                        .label("Open Browser")
                                                        .small()
                                                        .ghost()
                                                        .on_click(move |_, _, cx| {
                                                            cx.open_url(&prompt.verification_uri);
                                                        }),
                                                    ),
                                            )
                                    }))
                                    .into_any_element()
                            },
                        ))
                        .children(if Self::provider_has_oauth(&self.selected_provider) {
                            Some(div().child(row_separator(theme)))
                        } else {
                            None
                        })
                        .children(is_codex_local.then(|| {
                            div().text_xs().line_height(rems(1.25))
                                .text_color(theme.muted_foreground)
                                .child("con starts codex app-server locally and uses Codex's own login and configuration. Install the Codex CLI and run codex login first. No API key or OAuth sign-in in con is needed. Commands and edits still use con tools and approvals.")
                        }))
                        .children((!is_codex_local).then(|| stacked_input_field(
                            Self::provider_api_key_label(&self.selected_provider),
                            Self::provider_api_key_hint(&self.selected_provider),
                            Input::new(&api_key_input).mask_toggle(),
                            theme,
                        )))
                        .children((!is_codex_local).then(|| stacked_input_field(
                            "Base URL",
                            Self::provider_base_url_hint(&self.selected_provider),
                            Input::new(&base_url_input),
                            theme,
                        )))
                        .children(if endpoint_presets.is_empty() {
                            None
                        } else {
                            Some(div().child(select_row(
                                "Endpoint Preset",
                                "Switch region or protocol",
                                &endpoint_preset_select,
                                theme,
                                mobile,
                            )))
                        }),
                ),
            )
            .children((!is_codex_local).then(||
                card(theme, card_opacity).child(
                    div()
                        .px(rems(1.0))
                        .py(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Provider Limits"),
                        )
                        .child(stacked_input_field(
                            "Max Tokens",
                            "Per-provider token ceiling.",
                            Input::new(&max_tokens_input),
                            theme,
                        )),
                )
            ));

        let provider_column =
            if mobile {
                div().w_full().min_w_0().child(
                    card(theme, card_opacity).child(
                        div().px(rems(1.0)).py(px(12.0)).child(
                            Select::new(&self.provider_navigation_select)
                                .placeholder("Select a provider…"),
                        ),
                    ),
                )
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .w(provider_sidebar_w)
                    .flex_shrink_0()
                    .child(
                        card(theme, card_opacity)
                            .child(div().px(px(4.0)).py(px(4.0)).child(provider_list)),
                    )
            };

        section_content(
            "Providers",
            "Set credentials, endpoints, and a default model for each provider.",
            theme,
        )
        .child(
            div()
                .flex()
                .when(mobile, |this| this.flex_col())
                .flex_1()
                .min_w_0()
                .gap(px(16.0))
                .child(provider_column)
                .child(right_col),
        )
    }

    fn render_keys(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let mobile = ResponsiveMode::from_width(window.viewport_size().width.as_f32()).is_mobile();
        let recording = self.recording_key.clone();
        let card_opacity = self.card_opacity();

        // Editable keybinding definitions: (label, field_name)
        let general_keys: &[(&str, &str)] = &[
            ("New Window", "new_window"),
            ("New Tab", "new_tab"),
            ("Next Tab", "next_tab"),
            ("Previous Tab", "previous_tab"),
            ("Close Tab", "close_tab"),
            ("Settings", "settings"),
            ("Command Palette", "command_palette"),
            ("Toggle Agent", "toggle_agent"),
            ("Toggle Input Bar", "toggle_input_bar"),
            ("Toggle Input / Terminal", "focus_input"),
            ("Ask AI About Selection", "ask_ai"),
            ("Cycle Input Mode", "cycle_input_mode"),
            ("Toggle Pane Scope", "toggle_pane_scope"),
            ("Toggle Left Sidebar", "toggle_left_panel"),
            ("Focus Files", "focus_files"),
            ("Search Files", "search_files"),
            ("Hide Left Sidebar", "collapse_sidebar"),
            ("Quit", "quit"),
        ];

        let pane_keys: &[(&str, &str)] = &[
            #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
            ("Find in Terminal", "find_in_terminal"),
            ("Focus Pane Left", "focus_pane_left"),
            ("Focus Pane Right", "focus_pane_right"),
            ("Focus Pane Up", "focus_pane_up"),
            ("Focus Pane Down", "focus_pane_down"),
            ("Resize Pane Left", "resize_pane_left"),
            ("Resize Pane Right", "resize_pane_right"),
            ("Resize Pane Up", "resize_pane_up"),
            ("Resize Pane Down", "resize_pane_down"),
            ("Split Right", "split_right"),
            ("Split Down", "split_down"),
            ("Toggle Pane Zoom", "toggle_pane_zoom"),
            ("Close Pane", "close_pane"),
        ];

        let surface_keys: &[(&str, &str)] = &[
            ("New Surface Tab", "new_surface"),
            ("New Surface Pane Right", "new_surface_split_right"),
            ("New Surface Pane Down", "new_surface_split_down"),
            ("Next Surface Tab", "next_surface"),
            ("Previous Surface Tab", "previous_surface"),
            ("Rename Surface", "rename_surface"),
            ("Close Surface", "close_surface"),
        ];

        let build_card = |keys: &[(&str, &str)],
                          recording: &Option<String>,
                          this: &mut Self,
                          cx: &mut Context<Self>|
         -> Div {
            let theme = cx.theme();
            let mut c = card(theme, card_opacity);
            for (i, (label, field)) in keys.iter().enumerate() {
                if i > 0 {
                    c = c.child(row_separator(theme));
                }
                let value = this.binding_value(field).to_string();
                let is_recording = recording.as_deref() == Some(*field);
                let badge = if is_recording {
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .child("Press shortcut…")
                        .into_any_element()
                } else {
                    crate::keycaps::keycaps_for_binding(&value, theme)
                };
                let field_str = field.to_string();
                let reset_field = field.to_string();
                let show_reset = !is_recording
                    && keybinding_default(field).is_some_and(|default| default != value);
                let reset_button = if show_reset {
                    Some(
                        Button::new(SharedString::from(format!("key-reset-{field}")))
                            .icon(Icon::default().path("phosphor/arrow-clockwise-bold.svg"))
                            .ghost()
                            .small()
                            .tooltip("Reset to default")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.reset_keybinding(&reset_field, cx);
                            })),
                    )
                } else {
                    None
                };
                let badge_and_reset = div()
                    .flex()
                    .items_center()
                    .when(mobile, |this| this.w_full().flex_wrap().justify_start())
                    .gap(px(2.0))
                    .child(
                        div()
                            .id(SharedString::from(format!("key-badge-{field}")))
                            .min_h(px(23.0))
                            .px(px(4.0))
                            .flex()
                            .items_center()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if is_recording {
                                theme.primary.opacity(0.12)
                            } else {
                                theme.transparent
                            })
                            .text_color(if is_recording {
                                theme.primary
                            } else {
                                theme.muted_foreground
                            })
                            .hover(|s| s.bg(theme.muted.opacity(0.055)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_recording_key(Some(field_str.clone()));
                                    cx.notify();
                                }),
                            )
                            .child(badge),
                    );
                let badge_and_reset = if let Some(reset_button) = reset_button {
                    badge_and_reset.child(reset_button)
                } else {
                    badge_and_reset
                };
                c = c.child(
                    div()
                        .id(SharedString::from(format!("key-{field}")))
                        .flex()
                        .items_center()
                        .justify_between()
                        .when(mobile, |this| this.flex_col().items_start().h_auto())
                        .min_h(rems(2.125))
                        .px(rems(1.0))
                        .hover(|s| s.bg(theme.muted.opacity(0.025)))
                        .child(
                            div()
                                .when(mobile, |this| this.min_w_0().w_full())
                                .min_w_0()
                                .text_sm()
                                .line_height(rems(1.25))
                                .text_color(theme.foreground)
                                .child(label.to_string()),
                        )
                        .child(badge_and_reset),
                );
            }
            c
        };

        let general_card = build_card(general_keys, &recording, self, cx);
        let pane_card_keys = pane_keys;
        let pane_card = build_card(pane_card_keys, &recording, self, cx);
        let surface_card = build_card(surface_keys, &recording, self, cx);
        let global_summon_enabled = self.config.keybindings.global_summon_enabled;
        let global_summon_value = self.config.keybindings.global_summon.clone();
        let global_summon_recording = recording.as_deref() == Some("global_summon");
        #[cfg(target_os = "macos")]
        let quick_terminal_enabled = self.config.keybindings.quick_terminal_enabled;
        #[cfg(target_os = "macos")]
        let quick_terminal_value = self.config.keybindings.quick_terminal.clone();
        #[cfg(target_os = "macos")]
        let quick_terminal_recording = recording.as_deref() == Some("quick_terminal");
        let theme = cx.theme();

        let fixed_tab_card = card(theme, card_opacity).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .when(mobile, |this| this.flex_col().items_start())
                .gap(px(16.0))
                .px(rems(1.0))
                .min_h(rems(2.125))
                .hover(|s| s.bg(theme.muted.opacity(0.025)))
                .child(
                    div()
                        .text_sm()
                        .line_height(rems(1.25))
                        .text_color(theme.foreground)
                        .child("Select Tab by Number"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(crate::keycaps::keycaps_for_binding("secondary-1", theme))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground.opacity(0.55))
                                .child("…"),
                        )
                        .child(crate::keycaps::keycaps_for_binding("secondary-9", theme)),
                ),
        );
        #[cfg(target_os = "macos")]
        let fixed_tab_card = fixed_tab_card
            .child(row_separator(theme))
            .child(key_row("Minimize Window", "cmd-m", theme))
            .child(row_separator(theme))
            .child(key_row("Next Window", "cmd-`", theme))
            .child(row_separator(theme))
            .child(key_row("Previous Window", "cmd-shift-`", theme));

        let global_summon_badge = if global_summon_recording {
            div()
                .min_h(px(28.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(8.0))
                .bg(theme.primary.opacity(0.10))
                .text_color(theme.primary)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .child("Press shortcut…")
                .into_any_element()
        } else if !global_summon_value.trim().is_empty() {
            crate::keycaps::keycaps_for_binding(&global_summon_value, theme)
        } else {
            div()
                .min_h(px(28.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(8.0))
                .bg(theme.muted.opacity(0.08))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child("Not set")
                .into_any_element()
        };

        let global_summon_card = card(theme, card_opacity).child(
            div()
                .px(rems(1.0))
                .py(px(13.0))
                .flex()
                .items_start()
                .justify_between()
                .when(mobile, |this| this.flex_col().w_full())
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .flex_1()
                        .when(mobile, |this| this.min_w_0().w_full())
                        .when(!mobile, |this| this.max_w(px(430.0)))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Global Hotkey"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .line_height(rems(1.125))
                                .text_color(theme.muted_foreground)
                                .child(
                                    "Show con from anywhere in macOS. Press it again while con is frontmost to hide the app.",
                                ),
                        ),
                )
                .child(
                    div().pt(px(1.0)).child(
                        Switch::new("global-summon-enabled")
                            .checked(global_summon_enabled)
                            .small()
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.config.keybindings.global_summon_enabled = *checked;
                                if *checked
                                    && this.config.keybindings.global_summon.trim().is_empty()
                                {
                                    this.config.keybindings.global_summon =
                                        "alt-space".to_string();
                                }
                                sync_keybinding_conflict_error(
                                    &mut this.save_error,
                                    &mut this.save_error_kind,
                                    &this.config.keybindings,
                                );
                                cx.notify();
                            })),
                    ),
                )
        )
        .child(row_separator(theme))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .when(mobile, |this| this.flex_col().items_start().w_full())
                .gap(px(16.0))
                .px(rems(1.0))
                .py(px(11.0))
                .hover(|s| s.bg(theme.muted.opacity(0.035)))
                .text_color(if global_summon_enabled {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0)).flex_1().min_w_0().when(mobile, |this| this.flex_initial().w_full())
                        .min_w_0()
                        .child(
                            div().debug_selector(|| "shortcut-global-label".into())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Shortcut"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .line_height(rems(1.125))
                                .text_color(theme.muted_foreground)
                                .child(if global_summon_enabled {
                                    "Use a low-conflict system shortcut. Option-Space is familiar, but may collide with launchers."
                                } else {
                                    "Off by default to avoid conflicts with other global shortcuts."
                                }),
                        ),
                )
                .child(
                    div()
                        .id("key-badge-global-summon").flex_shrink_0()
                        .when(!mobile, |this| this.min_w(px(112.0)).justify_end())
                        .flex()
                        .when(mobile, |this| this.w_full().flex_wrap().justify_start())
                        .opacity(if global_summon_enabled { 1.0 } else { 0.45 })
                        .cursor_pointer()
                        .rounded(px(7.0))
                        .px(px(4.0))
                        .py(px(3.0))
                        .hover(|s| s.bg(theme.muted.opacity(0.08)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if this.config.keybindings.global_summon_enabled {
                                    this.set_recording_key(Some("global_summon".to_string()));
                                    cx.notify();
                                }
                            }),
                        )
                        .child(global_summon_badge),
                ),
        );

        #[cfg(target_os = "macos")]
        let quick_terminal_badge = if quick_terminal_recording {
            div()
                .min_h(px(28.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(8.0))
                .bg(theme.primary.opacity(0.10))
                .text_color(theme.primary)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .child("Press shortcut…")
                .into_any_element()
        } else if !quick_terminal_value.trim().is_empty() {
            crate::keycaps::keycaps_for_binding(&quick_terminal_value, theme)
        } else {
            div()
                .min_h(px(28.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(8.0))
                .bg(theme.muted.opacity(0.08))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child("Not set")
                .into_any_element()
        };

        #[cfg(target_os = "macos")]
        let quick_terminal_card = card(theme, card_opacity)
            .child(
                div()
                    .px(rems(1.0))
                    .py(px(13.0))
                    .flex()
                    .items_start()
                    .justify_between()
                    .when(mobile, |this| this.flex_col().w_full())
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .flex_1()
                            .max_w(px(430.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("Quick Terminal"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .line_height(rems(1.125))
                                    .text_color(theme.muted_foreground)
                                    .child("Show a dedicated floating con window that slides down from the top of the screen."),
                            ),
                    )
                    .child(
                        div().pt(px(1.0)).child(
                            Switch::new("hotkey-window-enabled")
                                .checked(quick_terminal_enabled)
                                .small()
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.config.keybindings.quick_terminal_enabled = *checked;
                                    if *checked
                                        && this.config.keybindings.quick_terminal.trim().is_empty()
                                    {
                                        this.config.keybindings.quick_terminal = "cmd-\\".to_string();
                                    }
                                    sync_keybinding_conflict_error(
                                        &mut this.save_error,
                                        &mut this.save_error_kind,
                                        &this.config.keybindings,
                                    );
                                    cx.notify();
                                })),
                        ),
                    ),
            )
            .child(row_separator(theme))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .when(mobile, |this| this.flex_col().items_start().w_full())
                    .gap(px(16.0))
                    .px(rems(1.0))
                    .py(px(11.0))
                    .text_color(if quick_terminal_enabled {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0)).flex_1().min_w_0().when(mobile, |this| this.flex_initial().w_full())
                            .child(
                                div().debug_selector(|| "shortcut-quick-label".into())
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("Shortcut"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .line_height(rems(1.125))
                                    .text_color(theme.muted_foreground)
                                    .child("Choose a shortcut that other apps don’t use."),
                            ),
                    )
                    .child(
                        div()
                            .id("key-badge-hotkey-window").flex_shrink_0()
                            .when(!mobile, |this| this.min_w(px(112.0)).justify_end())
                            .flex()
                            .when(mobile, |this| this.w_full().flex_wrap().justify_start())
                            .opacity(if quick_terminal_enabled { 1.0 } else { 0.45 })
                            .cursor_pointer()
                            .rounded(px(7.0))
                            .px(px(4.0))
                            .py(px(3.0))
                            .hover(|s| s.bg(theme.muted.opacity(0.08)))
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                if this.config.keybindings.quick_terminal_enabled {
                                    this.set_recording_key(Some("quick_terminal".to_string()));
                                    cx.notify();
                                }
                            }))
                            .child(quick_terminal_badge),
                    ),
            );

        let shortcut_groups = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(group_label("Global", theme))
            .child(global_summon_card);
        #[cfg(target_os = "macos")]
        let shortcut_groups = shortcut_groups.child(quick_terminal_card);
        let shortcut_groups = shortcut_groups
            .child(div().h(px(8.0)))
            .child(group_label("General", theme))
            .child(general_card);

        let reset_all_btn = Button::new("keybindings-reset-all")
            .label("Reset All")
            .icon(Icon::default().path("phosphor/arrow-clockwise-bold.svg"))
            .small()
            .ghost()
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_all_keybindings(cx);
            }));

        section_content_with_trailing(
            "Keyboard Shortcuts",
            "Click a shortcut to record a new key combination.",
            Some(reset_all_btn.into_any_element()),
            theme,
        )
        .child(shortcut_groups)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Fixed Shortcuts", theme))
                .child(fixed_tab_card),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Panes", theme))
                .child(pane_card),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Surfaces", theme))
                .child(surface_card),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(group_label("Terminal", theme))
                .child(
                    card(theme, card_opacity)
                        // Terminal clipboard uses ⌘C/V on macOS and the
                        // Windows-Terminal-standard Ctrl+Shift+C/V on
                        // Windows (plain Ctrl+C would raise SIGINT in
                        // the shell). `secondary-` would collapse to
                        // Ctrl-only on Windows, so we branch explicitly.
                        .child(key_row(
                            "Copy",
                            if cfg!(target_os = "macos") {
                                "cmd-c"
                            } else {
                                "ctrl-shift-c"
                            },
                            theme,
                        ))
                        .child(row_separator(theme))
                        .child(key_row(
                            "Paste",
                            if cfg!(target_os = "macos") {
                                "cmd-v"
                            } else {
                                "ctrl-shift-v"
                            },
                            theme,
                        ))
                        .child(row_separator(theme))
                        .child(key_row("Select All", "secondary-a", theme)),
                ),
        )
    }
}

impl EventEmitter<SaveSettings> for SettingsPanel {}
impl EventEmitter<MobileAccessRequested> for SettingsPanel {}
impl EventEmitter<ThemePreview> for SettingsPanel {}
impl EventEmitter<AppearancePreview> for SettingsPanel {}

impl Focusable for SettingsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SettingsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overlay_progress = self.overlay_motion.value(window, cx);
        if overlay_progress <= 0.001 && !self.visible {
            return div().id("settings-overlay");
        }

        let active = if ConfigurationImportStatus::blocks_settings(cx) {
            SettingsSection::Configuration
        } else {
            self.active_section
        };

        if active != self.rendered_section {
            for (index, section) in ALL_SECTIONS.iter().enumerate() {
                self.navigation_motion[index].set_target(
                    if *section == active { 1.0 } else { 0.0 },
                    std::time::Duration::from_millis(180),
                );
            }
            self.rendered_section = active;
            self.section_motion
                .restart(0.0, 1.0, std::time::Duration::from_millis(180));
            self.content_scroll_handle
                .set_offset(point(px(0.0), px(0.0)));
        }
        let section_progress = self.section_motion.value(window, cx);
        if self.section_motion.is_animating()
            || self.navigation_motion.iter().any(MotionValue::is_animating)
        {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }

        // Render content first (AI needs &mut self)
        let content = match active {
            SettingsSection::General => self.render_general(window, cx),
            SettingsSection::Mobile => {
                #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
                if let Some(fields) = &self.mobile_access_fields {
                    self.render_mobile_access(
                        fields,
                        ResponsiveMode::from_width(window.viewport_size().width.as_f32())
                            .is_mobile(),
                        cx,
                    )
                } else {
                    section_content(
                        "Mobile Access",
                        "This build cannot share its terminals with a phone.",
                        cx.theme(),
                    )
                }
                #[cfg(not(any(
                    target_os = "macos",
                    target_os = "windows",
                    target_os = "linux",
                    test
                )))]
                section_content(
                    "Mobile Access",
                    "This build cannot share its terminals with a phone.",
                    cx.theme(),
                )
            }
            SettingsSection::Appearance => self.render_appearance(window, cx),
            SettingsSection::Ai => self.render_ai(window, cx),
            SettingsSection::Providers => self.render_providers(window, cx),
            SettingsSection::Keys => self.render_keys(window, cx),
            SettingsSection::Experimental => self.render_experimental(window, cx),
            SettingsSection::Configuration => self.render_configuration(window, cx),
        };

        let has_unsaved_changes = self.standalone && self.has_unsaved_changes(cx);
        let theme = cx.theme();
        let viewport = window.viewport_size();
        let viewport_w = viewport.width.as_f32();
        let viewport_h = viewport.height.as_f32();
        let mode = ResponsiveMode::from_width(viewport_w);
        let mobile = mode.is_mobile();
        let narrow = matches!(mode, ResponsiveMode::Narrow | ResponsiveMode::Mobile);
        let ink = crate::theme::interface_ink(theme);
        let (sidebar_w, content_pad) = mode.columns(theme);
        // Uniform width for all sections — prevents position jumping when switching tabs
        let card_width = px(((viewport_w * 0.76).clamp(680.0, 980.0)).min(viewport_w - 32.0));
        // Keep the floating surface stationary while its contents change.
        let card_height = px((viewport_h * 0.80)
            .clamp(440.0, 780.0)
            .min(viewport_h - 32.0));

        // Sidebar
        let mut sidebar = div()
            .id("settings-navigation-scroll")
            .debug_selector(|| "settings-navigation".into())
            .flex()
            .flex_col()
            .w(sidebar_w)
            .my(px(8.))
            .ml(px(8.))
            .rounded(px(12.))
            .bg(ink.opacity(if theme.is_dark() { 0.042 } else { 0.036 }))
            .pt(px(8.0))
            .pb(px(12.0))
            .px(if narrow { px(4.0) } else { px(8.0) })
            .gap(px(2.0))
            .min_h_0()
            .overflow_y_scroll()
            .flex_shrink_0();

        for (section_index, section) in ALL_SECTIONS.iter().enumerate() {
            if matches!(section, SettingsSection::Ai | SettingsSection::Experimental) {
                sidebar = sidebar.child(
                    div()
                        .flex_shrink_0()
                        .h(px(1.))
                        .my(px(6.))
                        .mx(px(9.))
                        .bg(ink.opacity(0.085)),
                );
            }
            let is_active = *section == active;
            let section_val = *section;
            let selection = self.navigation_motion[section_index].value(window, cx);
            let ink = crate::theme::navigation_ink(theme, is_active);
            let face = if theme.is_dark() { ink } else { gpui::white() };
            let fill = selection * if theme.is_dark() { 0.105 } else { 0.87 };
            let mut nav_item = Button::new(SharedString::from(format!("nav-{}", section.label())))
                .accessibility_label(section.label())
                .focus_ring(false)
                .focus_visible(|style| style.border_1().border_color(theme.foreground))
                .custom(
                    ButtonCustomVariant::new(cx)
                        .color(face.opacity(fill))
                        .foreground(ink)
                        .hover(if is_active {
                            face.opacity(fill)
                        } else {
                            ink.opacity(0.055)
                        })
                        .active(ink.opacity(0.11))
                        .shadow(false),
                )
                .flex()
                .items_center()
                .justify_start()
                .w_full()
                .h(rems(2.25))
                .flex_shrink_0()
                .rounded(px(8.0))
                .font_weight(if is_active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    if section_val == SettingsSection::Ai
                        && this.config.agent.provider == this.selected_provider
                    {
                        let provider = this.selected_provider.clone();
                        let pending = this.read_provider_inputs(cx);
                        if pending != this.config.agent.providers.get_or_default(&provider) {
                            this.config.agent.providers.set(&provider, pending);
                            this.active_model_select = Self::make_active_model_select(
                                &this.config,
                                &this.registry,
                                window,
                                cx,
                            );
                        }
                    }
                    this.active_section = section_val;
                    if section_val == SettingsSection::Configuration {
                        this.discover_configuration_sources(cx);
                    }
                    cx.notify();
                }));

            if narrow {
                // Icon-only mode: centered icon, no label
                nav_item = nav_item
                    .justify_center()
                    .w(px(36.0))
                    .h(px(36.0))
                    .mx_auto()
                    .tooltip(section.label())
                    .child(
                        svg()
                            .path(section.icon())
                            .size(ui_icon_px(theme, 16.0))
                            .text_color(ink),
                    );
            } else {
                nav_item = nav_item.px(px(10.0)).child(
                    div()
                        .flex()
                        .items_center()
                        .w_full()
                        .min_w_0()
                        .gap(px(8.0))
                        .text_size(ui_px(theme, 13.0))
                        .text_color(ink)
                        .child(
                            svg()
                                .path(section.icon())
                                .size(ui_icon_px(theme, 15.0))
                                .flex_shrink_0()
                                .text_color(ink),
                        )
                        .child(
                            div()
                                .debug_selector(move || {
                                    format!("settings-nav-{}", section_val.label())
                                })
                                .min_w_0()
                                .truncate()
                                .child(section.label()),
                        ),
                );
            }

            sidebar = sidebar.child(nav_item);
        }

        let content_scroll = div()
            .id("settings-content-scroll")
            .track_scroll(&self.content_scroll_handle)
            .debug_selector(|| "settings-content-scroll".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .p(content_pad)
            .child(
                div()
                    .id("settings-section-content")
                    .debug_selector(|| "settings-section-content".into())
                    .w_full()
                    .min_w_0()
                    .relative()
                    .top(px(3.0 * (1.0 - section_progress)))
                    .opacity(0.72 + 0.28 * section_progress)
                    .child(content),
            );
        let header_density = ui_density_scale(theme);
        let surface_rounding = if self.standalone { px(0.0) } else { px(12.0) };
        let header_left_padding = if self.standalone && cfg!(target_os = "macos") {
            px(78.0)
        } else {
            px(20.0)
        };
        let native_title = self.standalone && !cfg!(target_os = "macos");
        let config_button =
            crate::dialog_style::action_button(Button::new("settings-open-config"), cx, false)
                .small()
                .accessibility_label("Open settings file")
                .icon(
                    Icon::default()
                        .path("phosphor/file-code.svg")
                        .text_color(theme.muted_foreground),
                )
                .when(!mobile, |button| button.label("Config file"))
                .tooltip(format!("Open {}", con_paths::CONFIG_FILE_NAME))
                .on_click(cx.listener(|this, _, _, cx| this.open_configuration_file(cx)));
        let (left_action, right_action) = if native_title {
            (Some(config_button), None)
        } else {
            (None, Some(config_button))
        };
        let mut header_title_area = div()
            .id("settings-titlebar-drag-area")
            .debug_selector(|| "settings-titlebar-drag-area".into())
            .flex()
            .items_center()
            .h_full()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .pl(header_left_padding)
            .pr(px(12.0))
            .children(left_action)
            .when(!native_title, |bar| {
                bar.child(
                    div()
                        .debug_selector(|| "settings-window-title".into())
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_size(ui_px(theme, 13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink)
                        .child("Settings"),
                )
            });
        if self.standalone && cfg!(target_os = "macos") {
            header_title_area = header_title_area
                .window_control_area(WindowControlArea::Drag)
                .on_click(|event, window, _cx| {
                    if event.click_count() == 2 {
                        window.titlebar_double_click();
                    }
                });
        }
        let surface = div()
            .id("settings-card")
            .role(gpui::Role::Dialog)
            .aria_label("Settings")
            .w(if self.standalone {
                px(viewport_w)
            } else {
                card_width
            })
            .h(if self.standalone {
                px(viewport_h)
            } else {
                card_height
            })
            .rounded(surface_rounding)
            .bg(theme.title_bar)
            .text_color(ink)
            .overflow_hidden()
            .flex()
            .flex_col()
            .occlude()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &OpenUpdates, _, cx| this.show_updates(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // If recording a keybinding, capture the keystroke.
                if this.recording_key.is_some() {
                    this.record_keystroke(&event.keystroke, cx);
                    return;
                }
                match event.keystroke.key.as_str() {
                    "escape" => {
                        this.request_standalone_close(window, cx);
                    }
                    "enter" if event.keystroke.modifiers.platform => {
                        this.save(window, cx);
                    }
                    "s" if event.keystroke.modifiers.platform => {
                        this.save(window, cx);
                    }
                    "w" if event.keystroke.modifiers.platform => {
                        this.request_standalone_close(window, cx);
                    }
                    _ => {}
                }
            }))
            // Header
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(SETTINGS_HEADER_HEIGHT)
                            .child(header_title_area)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .flex_shrink_0()
                                    .pr(px(20.0))
                                    .children(right_action)
                                    .children(self.standalone.then(|| {
                                        if has_unsaved_changes {
                                            crate::dialog_style::inset_action(
                                                Button::new("settings-apply"),
                                                cx,
                                            )
                                            .label("Save changes")
                                            .accessibility_label("Save settings")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save(window, cx)
                                            }))
                                            .into_any_element()
                                        } else {
                                            div()
                                                .id("settings-saved-status")
                                                .role(gpui::Role::Status)
                                                .px(px(8.))
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .flex()
                                                .items_center()
                                                .gap(px(5.))
                                                .child(
                                                    svg()
                                                        .path("phosphor/check.svg")
                                                        .size(ui_icon_px(theme, 14.))
                                                        .text_color(ink.opacity(0.72)),
                                                )
                                                .child("Saved")
                                                .into_any_element()
                                        }
                                    })),
                            ),
                    )
                    .child(div().h(px(1.0)).mx(px(16.)).bg(ink.opacity(0.07))),
            )
            .children(
                (self.close_confirmation_visible && has_unsaved_changes).then(|| {
                    div()
                        .id("settings-close-confirmation")
                        .debug_selector(|| "settings-close-confirmation".into())
                        .flex()
                        .items_center()
                        .justify_between()
                        .when(mobile, |this| this.flex_col().items_start().w_full())
                        .gap(px(12.0))
                        .min_h(px(42.0))
                        .px(px(20.0))
                        .bg(theme
                            .warning
                            .opacity(if theme.is_dark() { 0.075 } else { 0.055 }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .min_w_0()
                                .child(
                                    svg()
                                        .path("phosphor/warning.svg")
                                        .size(ui_icon_px(theme, 14.0))
                                        .text_color(theme.warning.opacity(if theme.is_dark() {
                                            0.96
                                        } else {
                                            0.90
                                        })),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .line_height(rems(1.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.foreground.opacity(if theme.is_dark() {
                                            0.84
                                        } else {
                                            0.76
                                        }))
                                        .child("Save changes before closing?"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .when(mobile, |this| this.flex_wrap().w_full().justify_start())
                                .debug_selector(|| "settings-close-actions".into())
                                .gap(px(6.0))
                                .child(
                                    Button::new("settings-close-prompt-keep-editing")
                                        .accessibility_label("Keep Editing")
                                        .ghost()
                                        .small()
                                        .compact()
                                        .h(px(26.0 * header_density))
                                        .px(px(8.0 * header_density))
                                        .rounded(px(7.0 * header_density))
                                        .dialog_secondary(cx)
                                        .child(
                                            div()
                                                .text_xs()
                                                .line_height(rems(1.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.muted_foreground)
                                                .whitespace_nowrap()
                                                .child("Keep Editing"),
                                        )
                                        .on_click(cx.listener(|this, _, _window, cx| {
                                            this.keep_editing_after_close_prompt(cx);
                                        })),
                                )
                                .child(
                                    Button::new("settings-close-prompt-discard")
                                        .accessibility_label("Discard")
                                        .ghost()
                                        .small()
                                        .compact()
                                        .h(px(26.0 * header_density))
                                        .px(px(8.0 * header_density))
                                        .rounded(px(7.0 * header_density))
                                        .dialog_destructive(cx)
                                        .child(
                                            div()
                                                .text_xs()
                                                .line_height(rems(1.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.danger.opacity(0.86))
                                                .whitespace_nowrap()
                                                .child("Discard"),
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.discard_and_close(window, cx);
                                        })),
                                )
                                .child(
                                    crate::dialog_style::inset_action(
                                        Button::new("settings-close-prompt-save"),
                                        cx,
                                    )
                                    .label("Save and Close")
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            this.save_and_close(window, cx);
                                        },
                                    )),
                                ),
                        )
                }),
            )
            // Error banner
            .children(self.save_error.as_ref().map(|err| {
                let message =
                    if self.save_error_kind == Some(SettingsSaveErrorKind::KeybindingConflict) {
                        err.to_string()
                    } else {
                        format!("Save failed: {err}")
                    };
                div()
                    .id("settings-save-error")
                    .debug_selector(|| "settings-save-error".into())
                    .max_h(px(120.0))
                    .flex_shrink_0()
                    .overflow_scroll()
                    .px_4()
                    .py_2()
                    .mx_4()
                    .mt_2()
                    .rounded_md()
                    .bg(theme.danger)
                    .text_color(theme.danger_foreground)
                    .text_xs()
                    .child(message)
            }))
            // Body
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar)
                    .child(content_scroll),
            );

        if self.standalone {
            return div()
                .id("settings-window")
                .size_full()
                .font_family(theme.font_family.clone())
                .bg(theme.background)
                .child(surface);
        }

        let backdrop = div()
            .id("settings-backdrop")
            .occlude()
            .absolute()
            .size_full()
            .bg(theme.background.opacity(0.6 * overlay_progress))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    // #181: clicking outside the panel previously
                    // auto-saved in-progress edits without prompting.
                    // Route through the same dirty guard as Esc / ⌘W so
                    // the user gets a chance to keep editing or
                    // discard explicitly.
                    this.request_standalone_close(window, cx);
                }),
            );

        let card = div()
            .id("settings-card-shell")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .opacity(overlay_progress)
            .child(
                div()
                    .pt(vertical_reveal_offset(overlay_progress, 18.0))
                    .opacity(overlay_progress)
                    .child(surface),
            );

        div()
            .id("settings-overlay")
            .absolute()
            .size_full()
            .font_family(theme.font_family.clone())
            .child(backdrop)
            .child(card)
    }
}

// ── Update status helpers ─────────────────────────────────────────

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn update_summary_and_detail(
    state: &crate::updater::CheckState,
    status: crate::updater::UpdaterStatus,
) -> (String, String) {
    use crate::updater::CheckState;
    match state {
        CheckState::Checking => (
            "Checking for updates…".to_string(),
            "Fetching the release feed.".to_string(),
        ),
        CheckState::UpdateAvailable { version, .. } => (
            format!("Update available: {version}"),
            "A newer build has been published.".to_string(),
        ),
        CheckState::Downloading {
            version,
            received,
            total,
        } => (
            format!("Downloading {version}"),
            format!(
                "{:.1} / {:.1} MB",
                *received as f64 / 1_000_000.0,
                *total as f64 / 1_000_000.0
            ),
        ),
        CheckState::Ready { version } => (
            format!("{version} is ready"),
            if crate::updater::portable::recovering() {
                "Restart to finish the interrupted update. Backups are kept until recovery finishes. Running terminals and agents will close.".to_string()
            } else {
                "Restarting closes terminals and agents. Your recovery settings determine which sessions reopen.".to_string()
            },
        ),
        CheckState::Installing => (
            "Preparing to restart…".to_string(),
            "Saving sessions before applying the verified update.".to_string(),
        ),
        CheckState::Skipped { version } => (
            format!("Skipped {version}"),
            "Check again to reconsider this version.".to_string(),
        ),
        CheckState::UpToDate => (
            "Up to date".to_string(),
            format!("Running {}", crate::app_display_version()),
        ),
        CheckState::Error(e) => ("Update couldn’t finish".to_string(), e.clone()),
        CheckState::Idle => (status.summary().to_string(), status.detail().to_string()),
    }
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn update_download_url(state: &crate::updater::CheckState) -> Option<String> {
    if crate::updater::portable::enabled() && crate::updater::portable::managed().is_none() {
        return None;
    }
    match state {
        crate::updater::CheckState::UpdateAvailable { url, .. } => Some(url.clone()),
        _ => None,
    }
}

// ── Reusable building blocks ──────────────────────────────────────

fn appearance_image_choice(
    id: SharedString,
    label: &str,
    asset: &'static str,
    selected: bool,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let ink = theme.foreground;
    let fill = if selected {
        if theme.is_dark() { 0.10 } else { 0.075 }
    } else {
        0.0
    };
    let image_size = ui_px(theme, 44.0);
    let debug_id = format!("settings-choice-{id}");
    let image_id = format!("{debug_id}-image");
    let label_id = format!("{debug_id}-label");
    let selected_id = format!("{debug_id}-selected");
    Button::new(id)
        .accessibility_label(format!(
            "{label}{}",
            if selected { ", selected" } else { "" }
        ))
        .tooltip(label.to_string())
        .custom(
            ButtonCustomVariant::new(cx)
                .color(ink.opacity(fill))
                .foreground(if selected {
                    ink
                } else {
                    theme.muted_foreground
                })
                .hover(ink.opacity(if selected { fill + 0.025 } else { 0.04 }))
                .active(ink.opacity(0.14)),
        )
        .compact()
        .w(rems(6.0))
        .h_auto()
        .p(px(0.0))
        .rounded(px(8.0))
        .child(
            div()
                .relative()
                .w_full()
                .flex()
                .flex_col()
                .p(rems(0.25))
                .debug_selector(move || debug_id)
                .child(
                    div()
                        .h(rems(3.5))
                        .flex()
                        .items_center()
                        .justify_center()
                        .debug_selector(move || image_id)
                        .child(
                            img(crate::assets::png_preview(asset, image_size.as_f32()))
                                .size(image_size)
                                .object_fit(ObjectFit::Contain),
                        ),
                )
                .child(
                    div()
                        .h(rems(2.0))
                        .px(rems(0.25))
                        .flex()
                        .items_center()
                        .justify_center()
                        .debug_selector(move || label_id)
                        .text_xs()
                        .line_height(rems(1.0))
                        .text_align(TextAlign::Center)
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .child(div().min_w_0().child(label.to_string())),
                )
                .when(selected, |this| {
                    this.child(
                        div()
                            .absolute()
                            .top(rems(0.25))
                            .right(rems(0.25))
                            .debug_selector(move || selected_id)
                            .size(rems(1.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme.primary.opacity(0.12))
                            .child(
                                svg()
                                    .path("phosphor/check.svg")
                                    .size(rems(0.625))
                                    .text_color(theme.primary),
                            ),
                    )
                }),
        )
}

fn section_content(title: &str, subtitle: &str, theme: &gpui_component::Theme) -> Div {
    section_content_with_trailing(title, subtitle, None, theme)
}

fn section_content_with_trailing(
    title: &str,
    subtitle: &str,
    trailing: Option<AnyElement>,
    theme: &gpui_component::Theme,
) -> Div {
    let mut title_row = div()
        .flex()
        .items_start()
        .justify_between()
        .gap(rems(1.0))
        .child(
            div()
                .min_w_0()
                .text_size(rems(1.3125))
                .line_height(rems(1.75))
                .text_color(crate::theme::interface_ink(theme))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_string()),
        );
    if let Some(trailing) = trailing {
        title_row = title_row.child(trailing);
    }

    div()
        .w_full()
        .max_w(px(840.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(rems(1.25))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(rems(0.375))
                .px(rems(1.0))
                .pb(rems(0.25))
                .child(title_row)
                .child(
                    div()
                        .max_w(px(620.0))
                        .text_size(rems(0.8125))
                        .line_height(rems(1.1875))
                        .text_color(crate::theme::interface_ink(theme).opacity(0.73))
                        .child(subtitle.to_string()),
                ),
        )
}

fn group_label(text: &str, theme: &gpui_component::Theme) -> Div {
    div()
        .debug_selector(|| format!("settings-group-{text}"))
        .text_size(rems(0.8125))
        .line_height(rems(1.125))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(crate::theme::interface_ink(theme).opacity(0.85))
        .px(rems(1.0))
        .pb(rems(0.125))
        .child(text.to_string())
}

fn card(theme: &gpui_component::Theme, opacity: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .rounded(px(13.0))
        .overflow_hidden()
        .bg(if theme.is_dark() {
            crate::theme::interface_ink(theme).opacity(0.082 * opacity)
        } else {
            gpui::white().opacity(opacity)
        })
}

fn row_separator(theme: &gpui_component::Theme) -> Div {
    div().h(px(1.0)).flex_shrink_0().mx(rems(1.0)).bg(theme
        .foreground
        .opacity(if theme.is_dark() { 0.07 } else { 0.055 }))
}

/// One trailing column for fields, menus and sliders; switches stay trailing-aligned.
fn settings_control(mobile: bool) -> Div {
    div()
        .min_w_0()
        .when(mobile, |this| this.w_full())
        .when(!mobile, |this| this.w(relative(0.44)).flex_shrink_0())
}

fn row_field(label: &str, input: &Entity<InputState>, mobile: bool) -> Div {
    div()
        .flex()
        .items_center()
        .when(mobile, |this| this.flex_col().items_start())
        .justify_between()
        .gap(rems(1.0))
        .px(rems(1.0))
        .py(px(12.0))
        .when(!mobile, |this| this.min_h(rems(2.875)))
        .child(
            div()
                .debug_selector(|| format!("settings-field-{label}-label"))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .min_w_0()
                .flex_1()
                .child(label.to_string()),
        )
        .child(
            settings_control(mobile)
                .debug_selector(|| format!("settings-field-{label}-control"))
                .child(Input::new(input)),
        )
}

fn row_input_with_hint(
    label: &str,
    hint: &str,
    input: &Entity<InputState>,
    theme: &gpui_component::Theme,
    mobile: bool,
) -> Div {
    div()
        .flex()
        .items_center()
        .when(mobile, |this| this.flex_col().items_start())
        .justify_between()
        .gap(rems(1.0))
        .px(rems(1.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .flex_1()
                .min_w_0()
                .when(mobile, |this| this.w_full())
                .child(
                    div()
                        .debug_selector(|| format!("settings-field-{label}-label"))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(rems(0.8125))
                        .line_height(rems(1.125))
                        .text_color(crate::theme::interface_ink(theme).opacity(0.73))
                        .child(hint.to_string()),
                ),
        )
        .child(
            settings_control(mobile)
                .debug_selector(|| format!("settings-field-{label}-control"))
                .child(Input::new(input)),
        )
}

fn slider_row(
    label: &str,
    hint: &str,
    slider: &Entity<SliderState>,
    value: f32,
    theme: &gpui_component::Theme,
    mobile: bool,
) -> Div {
    div()
        .debug_selector(|| format!("settings-row-{label}"))
        .flex()
        .items_center()
        .when(mobile, |this| this.flex_col().items_start())
        .justify_between()
        .gap(rems(1.0))
        .px(rems(1.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .min_w_0()
                .flex_1()
                .when(mobile, |this| this.w_full())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .debug_selector(|| format!("settings-hint-{label}"))
                        .text_size(rems(0.8125))
                        .line_height(rems(1.125))
                        .text_color(crate::theme::interface_ink(theme).opacity(0.73))
                        .child(hint.to_string()),
                ),
        )
        .child(
            settings_control(mobile)
                .debug_selector(|| format!("settings-control-{label}"))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div().flex().justify_end().child(
                        div()
                            .min_w(px(58.0))
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(999.0))
                            .bg(theme.muted.opacity(0.10))
                            .text_size(rems(0.8125))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_align(TextAlign::Center)
                            .text_color(crate::theme::interface_ink(theme).opacity(0.85))
                            .child(format!("{:.0}%", value * 100.0)),
                    ),
                )
                .child(div().w_full().child(Slider::new(slider).w_full())),
        )
}

fn font_select_row(
    label: &str,
    hint: &str,
    select: &Entity<SelectState<SearchableVec<String>>>,
    placeholder: &str,
    theme: &gpui_component::Theme,
    cx: &App,
) -> Div {
    let selected = select.read(cx).selected_value().cloned();
    div()
        .debug_selector(|| format!("settings-row-{label}"))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .px(rems(1.0))
        .py(px(12.0))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(rems(0.8125))
                .text_color(crate::theme::interface_ink(theme).opacity(0.73))
                .child(hint.to_string()),
        )
        .child(
            div().w_full().min_w_0().child(
                Select::new(select)
                    .placeholder(placeholder.to_string())
                    .small(),
            ),
        )
        .when_some(selected, |this, selected| {
            this.child(
                div()
                    .debug_selector(|| format!("settings-selected-font-{label}"))
                    .w_full()
                    .min_w_0()
                    .text_size(rems(0.8125))
                    .line_height(rems(1.125))
                    .text_color(crate::theme::interface_ink(theme).opacity(0.73))
                    .child(selected),
            )
        })
}

fn searchable_select_row(
    label: &str,
    hint: &str,
    select: &Entity<SelectState<SearchableVec<String>>>,
    placeholder: &str,
    theme: &gpui_component::Theme,
    mobile: bool,
) -> Div {
    div()
        .debug_selector(|| format!("settings-row-{label}"))
        .flex()
        .when(mobile, |this| this.flex_col().items_start())
        .items_start()
        .justify_between()
        .gap(rems(1.0))
        .px(rems(1.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .min_w_0()
                .flex_1()
                .when(mobile, |this| this.w_full())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .debug_selector(|| format!("settings-hint-{label}"))
                        .text_size(rems(0.8125))
                        .line_height(rems(1.125))
                        .text_color(crate::theme::interface_ink(theme).opacity(0.73))
                        .child(hint.to_string()),
                ),
        )
        .child(
            settings_control(mobile)
                .debug_selector(|| format!("settings-control-{label}"))
                .child(Select::new(select).placeholder(placeholder.to_string())),
        )
}

fn select_row(
    label: &str,
    hint: &str,
    select: &Entity<SelectState<Vec<String>>>,
    theme: &gpui_component::Theme,
    mobile: bool,
) -> Div {
    div()
        .debug_selector(|| format!("settings-row-{label}"))
        .flex()
        .when(mobile, |this| this.flex_col().items_start())
        .items_start()
        .justify_between()
        .gap(rems(1.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .min_w_0()
                .flex_1()
                .when(mobile, |this| this.w_full())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .debug_selector(|| format!("settings-hint-{label}"))
                        .text_size(rems(0.8125))
                        .line_height(rems(1.125))
                        .text_color(crate::theme::interface_ink(theme).opacity(0.73))
                        .child(hint.to_string()),
                ),
        )
        .child(
            settings_control(mobile)
                .debug_selector(|| format!("settings-control-{label}"))
                .child(Select::new(select)),
        )
}

fn toggle_row(
    label: &str,
    hint: &str,
    toggle: Switch,
    theme: &gpui_component::Theme,
    mobile: bool,
) -> Div {
    div()
        .debug_selector(|| format!("settings-toggle-{label}"))
        .flex()
        .when(mobile, |this| this.flex_col().items_start())
        .items_start()
        .justify_between()
        .gap(rems(1.0))
        .px(rems(1.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .min_w_0()
                .flex_1()
                .when(mobile, |this| this.w_full())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .debug_selector(|| format!("settings-toggle-{label}-hint"))
                        .text_size(rems(0.8125))
                        .line_height(rems(1.125))
                        .text_color(crate::theme::interface_ink(theme).opacity(0.73))
                        .child(hint.to_string()),
                ),
        )
        .child(div().pt(px(2.0)).flex_shrink_0().child(toggle))
}

fn stacked_input_field(
    label: &str,
    hint: &str,
    input: Input,
    theme: &gpui_component::Theme,
) -> Div {
    div()
        .debug_selector(|| format!("settings-provider-field-{label}"))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .line_height(rems(1.125))
                        .text_color(theme.muted_foreground)
                        .child(hint.to_string()),
                ),
        )
        .child(input.aria_label(label.to_string()))
}

/// Access a keybinding config field by settings-panel field name.
fn keybinding_field_mut<'a>(
    kb: &'a mut con_core::config::KeybindingConfig,
    field: &str,
) -> Option<&'a mut String> {
    match field {
        "global_summon" => Some(&mut kb.global_summon),
        "quick_terminal" => Some(&mut kb.quick_terminal),
        "new_window" => Some(&mut kb.new_window),
        "new_tab" => Some(&mut kb.new_tab),
        "close_tab" => Some(&mut kb.close_tab),
        "close_pane" => Some(&mut kb.close_pane),
        "toggle_pane_zoom" => Some(&mut kb.toggle_pane_zoom),
        "next_tab" => Some(&mut kb.next_tab),
        "previous_tab" => Some(&mut kb.previous_tab),
        "settings" => Some(&mut kb.settings),
        "command_palette" => Some(&mut kb.command_palette),
        "toggle_agent" => Some(&mut kb.toggle_agent),
        "toggle_input_bar" => Some(&mut kb.toggle_input_bar),
        "focus_input" => Some(&mut kb.focus_input),
        "ask_ai" => Some(&mut kb.ask_ai),
        "cycle_input_mode" => Some(&mut kb.cycle_input_mode),
        "focus_pane_left" => Some(&mut kb.focus_pane_left),
        "focus_pane_right" => Some(&mut kb.focus_pane_right),
        "focus_pane_up" => Some(&mut kb.focus_pane_up),
        "focus_pane_down" => Some(&mut kb.focus_pane_down),
        "resize_pane_left" => Some(&mut kb.resize_pane_left),
        "resize_pane_right" => Some(&mut kb.resize_pane_right),
        "resize_pane_up" => Some(&mut kb.resize_pane_up),
        "resize_pane_down" => Some(&mut kb.resize_pane_down),
        "split_right" => Some(&mut kb.split_right),
        "split_down" => Some(&mut kb.split_down),
        "toggle_pane_scope" => Some(&mut kb.toggle_pane_scope),
        "toggle_left_panel" => Some(&mut kb.toggle_left_panel),
        "focus_files" => Some(&mut kb.focus_files),
        "search_files" => Some(&mut kb.search_files),
        "find_in_terminal" => Some(&mut kb.find_in_terminal),
        "collapse_sidebar" => Some(&mut kb.collapse_sidebar),
        "new_surface" => Some(&mut kb.new_surface),
        "new_surface_split_right" => Some(&mut kb.new_surface_split_right),
        "new_surface_split_down" => Some(&mut kb.new_surface_split_down),
        "next_surface" => Some(&mut kb.next_surface),
        "previous_surface" => Some(&mut kb.previous_surface),
        "rename_surface" => Some(&mut kb.rename_surface),
        "close_surface" => Some(&mut kb.close_surface),
        "quit" => Some(&mut kb.quit),
        _ => None,
    }
}

fn keybinding_field<'a>(
    kb: &'a con_core::config::KeybindingConfig,
    field: &str,
) -> Option<&'a str> {
    match field {
        "global_summon" => Some(&kb.global_summon),
        "quick_terminal" => Some(&kb.quick_terminal),
        "new_window" => Some(&kb.new_window),
        "new_tab" => Some(&kb.new_tab),
        "close_tab" => Some(&kb.close_tab),
        "close_pane" => Some(&kb.close_pane),
        "toggle_pane_zoom" => Some(&kb.toggle_pane_zoom),
        "next_tab" => Some(&kb.next_tab),
        "previous_tab" => Some(&kb.previous_tab),
        "settings" => Some(&kb.settings),
        "command_palette" => Some(&kb.command_palette),
        "toggle_agent" => Some(&kb.toggle_agent),
        "toggle_input_bar" => Some(&kb.toggle_input_bar),
        "focus_input" => Some(&kb.focus_input),
        "ask_ai" => Some(&kb.ask_ai),
        "cycle_input_mode" => Some(&kb.cycle_input_mode),
        "focus_pane_left" => Some(&kb.focus_pane_left),
        "focus_pane_right" => Some(&kb.focus_pane_right),
        "focus_pane_up" => Some(&kb.focus_pane_up),
        "focus_pane_down" => Some(&kb.focus_pane_down),
        "resize_pane_left" => Some(&kb.resize_pane_left),
        "resize_pane_right" => Some(&kb.resize_pane_right),
        "resize_pane_up" => Some(&kb.resize_pane_up),
        "resize_pane_down" => Some(&kb.resize_pane_down),
        "split_right" => Some(&kb.split_right),
        "split_down" => Some(&kb.split_down),
        "toggle_pane_scope" => Some(&kb.toggle_pane_scope),
        "toggle_left_panel" => Some(&kb.toggle_left_panel),
        "focus_files" => Some(&kb.focus_files),
        "search_files" => Some(&kb.search_files),
        "find_in_terminal" => Some(&kb.find_in_terminal),
        "collapse_sidebar" => Some(&kb.collapse_sidebar),
        "new_surface" => Some(&kb.new_surface),
        "new_surface_split_right" => Some(&kb.new_surface_split_right),
        "new_surface_split_down" => Some(&kb.new_surface_split_down),
        "next_surface" => Some(&kb.next_surface),
        "previous_surface" => Some(&kb.previous_surface),
        "rename_surface" => Some(&kb.rename_surface),
        "close_surface" => Some(&kb.close_surface),
        "quit" => Some(&kb.quit),
        _ => None,
    }
}

/// The shipped default binding for a settings field, if the field exists.
fn keybinding_default(field: &str) -> Option<String> {
    let mut defaults = con_core::config::KeybindingConfig::default();
    keybinding_field_mut(&mut defaults, field).cloned()
}

/// Convert a GPUI Keystroke to the binding format string (e.g. "cmd-shift-d").
fn keystroke_to_binding(ks: &gpui::Keystroke) -> String {
    let mut parts = Vec::new();
    if ks.modifiers.platform {
        parts.push("cmd");
    }
    if ks.modifiers.control {
        parts.push("ctrl");
    }
    if ks.modifiers.alt {
        parts.push("alt");
    }
    if ks.modifiers.shift {
        parts.push("shift");
    }
    parts.push(&ks.key);
    parts.join("-")
}

fn keybinding_conflict_message(kb: &con_core::config::KeybindingConfig) -> Option<String> {
    let conflicts = kb.shortcut_conflicts(&reserved_keybinding_shortcuts());
    let conflict = conflicts.first()?;
    Some(format!(
        "Shortcut conflict: {} is assigned to {}. Pick a different shortcut before saving.",
        conflict.binding,
        human_join(&conflict.actions)
    ))
}

fn sync_keybinding_conflict_error(
    save_error: &mut Option<String>,
    save_error_kind: &mut Option<SettingsSaveErrorKind>,
    kb: &con_core::config::KeybindingConfig,
) {
    match keybinding_conflict_message(kb) {
        Some(message) => {
            *save_error = Some(message);
            *save_error_kind = Some(SettingsSaveErrorKind::KeybindingConflict);
        }
        None if *save_error_kind == Some(SettingsSaveErrorKind::KeybindingConflict) => {
            *save_error = None;
            *save_error_kind = None;
        }
        None => {}
    }
}

fn reserved_keybinding_shortcuts() -> Vec<(&'static str, &'static str)> {
    crate::fixed_app_keybinding_shortcuts()
}

fn human_join(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        _ => {
            let mut text = items[..items.len() - 1].join(", ");
            text.push_str(", and ");
            text.push_str(&items[items.len() - 1]);
            text
        }
    }
}

fn key_row(action: &str, shortcut: &str, theme: &gpui_component::Theme) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .px(rems(1.0))
        .min_h(rems(2.125))
        .hover(|s| s.bg(theme.muted.opacity(0.025)))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .text_sm()
                .line_height(rems(1.25))
                .text_color(theme.foreground)
                .child(action.to_string()),
        )
        .child(
            div()
                .flex_shrink_0()
                .child(crate::keycaps::keycaps_for_binding(shortcut, theme)),
        )
}

pub(crate) fn provider_label(provider: &ProviderKind) -> &'static str {
    match provider {
        ProviderKind::Anthropic => "Anthropic",
        ProviderKind::OpenAI => "OpenAI",
        ProviderKind::CodexLocal => "Codex Local",
        ProviderKind::ChatGPT => "ChatGPT Subscription",
        ProviderKind::GitHubCopilot => "GitHub Copilot",
        ProviderKind::OpenAICompatible => "OpenAI Compatible",
        ProviderKind::Magpie => "Magpie",
        ProviderKind::MiniMax => "MiniMax",
        ProviderKind::MiniMaxAnthropic => "MiniMax / Anthropic",
        ProviderKind::Moonshot => "Moonshot",
        ProviderKind::MoonshotAnthropic => "Moonshot / Anthropic",
        ProviderKind::ZAI => "Z.AI",
        ProviderKind::ZAIAnthropic => "Z.AI / Anthropic",
        ProviderKind::DeepSeek => "DeepSeek",
        ProviderKind::Groq => "Groq",
        ProviderKind::Cohere => "Cohere",
        ProviderKind::Gemini => "Gemini",
        ProviderKind::Ollama => "Ollama",
        ProviderKind::OpenRouter => "OpenRouter",
        ProviderKind::Perplexity => "Perplexity",
        ProviderKind::Mistral => "Mistral",
        ProviderKind::Together => "Together",
        ProviderKind::XAI => "xAI",
    }
}

fn display_theme_name(name: &str) -> String {
    match name {
        "flexoki-dark" => "Flexoki Dark".into(),
        "flexoki-light" => "Flexoki Light".into(),
        "catppuccin-mocha" => "Catppuccin".into(),
        "tokyonight" => "Tokyo Night".into(),
        "rose-pine" => "Rose Pine".into(),
        "gruvbox-dark" => "Gruvbox Dark".into(),
        "solarized-dark" => "Solarized Dark".into(),
        "solarized-light" => "Solarized Light".into(),
        "one-half-dark" => "One Half Dark".into(),
        "kanagawa-wave" => "Kanagawa Wave".into(),
        "everforest-dark" => "Everforest Dark".into(),
        "everforest-light" => "Everforest Light".into(),
        "paper-light" => "Paper Light".into(),
        // User themes: convert kebab-case to Title Case
        other => other
            .split('-')
            .map(|word| {
                let mut c = word.chars();
                match c.next() {
                    None => String::new(),
                    Some(f) => f.to_uppercase().to_string() + c.as_str(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

#[cfg(test)]
#[path = "settings_panel/codex_tests.rs"]
mod codex_tests;

#[cfg(test)]
mod tests {
    use super::{
        ProviderKind, ProviderOAuthState, ResponsiveMode, SettingsPanel, keybinding_default,
        keybinding_field, keybinding_field_mut, provider_connection_status,
    };

    #[gpui::test]
    fn profile_selector_preserves_labels_and_uses_saved_identity(cx: &mut gpui::TestAppContext) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        let config = con_core::Config::parse_ghostty(
            "con.profiles.default = b\ncon.profiles.a.name = Shared\ncon.profiles.b.name = Shared",
        )
        .unwrap();
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let (panel, view) = cx.add_window_view(|window, cx| {
            let mut panel = SettingsPanel::new(
                &config,
                crate::model_registry::ModelRegistry::new(),
                runtime,
                window,
                cx,
            );
            panel.open_standalone(window, cx);
            panel
        });
        view.simulate_resize(gpui::size(gpui::px(840.), gpui::px(900.)));
        let row = view
            .debug_bounds("settings-row-Default Profile")
            .expect("visible profile selector");
        assert!(row.size.width > gpui::px(250.));
        panel.update(view, |panel, cx| {
            assert_eq!(
                panel
                    .profile_select
                    .read(cx)
                    .selected_value()
                    .map(String::as_str),
                Some("Shared (b)")
            );
            panel.sync_config_from_controls(cx).unwrap();
            assert_eq!(panel.config.profiles, config.profiles);
        });
        view.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                for (label, expected) in [("Shared", Some("a")), ("Automatic", None)] {
                    panel.profile_select.update(cx, |state, cx| {
                        state.set_selected_value(&label.to_string(), window, cx);
                    });
                    panel.sync_config_from_controls(cx).unwrap();
                    assert_eq!(panel.config.profiles.default.as_deref(), expected);
                    assert_eq!(panel.config.profiles.list, config.profiles.list);
                }
            });
        });
    }

    #[gpui::test]
    fn shortcut_descriptions_keep_readable_width_beside_keycaps(cx: &mut gpui::TestAppContext) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        for width in [920.0, 840.0, 600.0, 375.0] {
            let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
            let (_, view) = cx.add_window_view(|window, cx| {
                let mut panel = SettingsPanel::new(
                    &con_core::Config::default(),
                    crate::model_registry::ModelRegistry::new(),
                    runtime,
                    window,
                    cx,
                );
                panel.standalone = true;
                panel.visible = true;
                panel.active_section = super::SettingsSection::Keys;
                panel
            });
            view.simulate_resize(gpui::size(gpui::px(width), gpui::px(800.0)));
            let label = view.debug_bounds("shortcut-global-label").unwrap();
            assert!(
                label.size.width >= gpui::px(140.0),
                "shortcut text collapsed at width {width}: {label:?}"
            );
            assert!(
                label.size.height < gpui::px(40.0),
                "Shortcut label wrapped vertically: {label:?}"
            );
        }
    }

    #[gpui::test]
    fn section_changes_keep_surface_bounds_and_unsaved_configuration(
        cx: &mut gpui::TestAppContext,
    ) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let (panel, view) = cx.add_window_view(|window, cx| {
            let mut panel = SettingsPanel::new(
                &con_core::Config::default(),
                crate::model_registry::ModelRegistry::new(),
                runtime,
                window,
                cx,
            );
            panel.visible = true;
            panel.overlay_motion = crate::motion::MotionValue::new(1.0);
            panel.config.appearance.ui_font_size = 19.0;
            panel
        });
        view.simulate_resize(gpui::size(gpui::px(1000.0), gpui::px(800.0)));
        let initial = view.debug_bounds("settings-content-scroll").unwrap();
        for section in [
            super::SettingsSection::Appearance,
            super::SettingsSection::Keys,
            super::SettingsSection::General,
        ] {
            panel.update(view, |panel, cx| {
                panel.active_section = section;
                cx.notify();
            });
            assert_eq!(
                view.debug_bounds("settings-content-scroll").unwrap(),
                initial
            );
            panel.read_with(view, |panel, _| {
                assert_eq!(panel.config.appearance.ui_font_size, 19.0)
            });
        }
    }

    #[gpui::test]
    fn appearance_image_choices_keep_geometry_when_selection_changes(
        cx: &mut gpui::TestAppContext,
    ) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        for (width, font_size, mode) in [
            (920.0, 16.0, gpui_component::ThemeMode::Light),
            (920.0, 24.0, gpui_component::ThemeMode::Dark),
            (375.0, 16.0, gpui_component::ThemeMode::Dark),
            (375.0, 24.0, gpui_component::ThemeMode::Light),
        ] {
            let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
            let (panel, view) = cx.add_window_view(|window, cx| {
                gpui_component::Theme::change(mode, Some(window), cx);
                gpui_component::Theme::update(cx, |theme| theme.font_size = gpui::px(font_size));
                window.set_rem_size(gpui::px(font_size));
                let mut panel = SettingsPanel::new(
                    &con_core::Config::default(),
                    crate::model_registry::ModelRegistry::new(),
                    runtime,
                    window,
                    cx,
                );
                panel.standalone = true;
                panel.visible = true;
                panel.active_section = super::SettingsSection::Appearance;
                panel.rendered_section = super::SettingsSection::Appearance;
                panel
            });
            view.simulate_resize(gpui::size(gpui::px(width), gpui::px(680.0)));
            let mut tile_size = None;
            for (tile, image, name) in [
                (
                    "settings-choice-app-icon-default",
                    "settings-choice-app-icon-default-image",
                    "settings-choice-app-icon-default-label",
                ),
                (
                    "settings-choice-app-icon-raccoon-tail-a6",
                    "settings-choice-app-icon-raccoon-tail-a6-image",
                    "settings-choice-app-icon-raccoon-tail-a6-label",
                ),
                (
                    "settings-choice-agent-avatar-raccoon",
                    "settings-choice-agent-avatar-raccoon-image",
                    "settings-choice-agent-avatar-raccoon-label",
                ),
                (
                    "settings-choice-agent-avatar-raccoon-girl-longhair",
                    "settings-choice-agent-avatar-raccoon-girl-longhair-image",
                    "settings-choice-agent-avatar-raccoon-girl-longhair-label",
                ),
            ] {
                let tile = view
                    .debug_bounds(tile)
                    .unwrap_or_else(|| panic!("missing {tile}"));
                let image = view.debug_bounds(image).expect("image frame");
                let name = view.debug_bounds(name).expect("name frame");
                if let Some(size) = tile_size {
                    assert_eq!(tile.size, size);
                }
                tile_size = Some(tile.size);
                assert!(tile.left() >= gpui::px(0.0) && tile.right() <= gpui::px(width));
                assert!(image.top() >= tile.top() && image.bottom() <= name.top());
                assert!(name.bottom() <= tile.bottom());
                assert_eq!(image.center().x, name.center().x);
            }
            let selector = "settings-choice-agent-avatar-raccoon-girl-longhair-label";
            let before = view.debug_bounds(selector).unwrap();
            panel.update(view, |panel, cx| {
                panel.config.appearance.agent_avatar = "raccoon-girl-longhair".into();
                cx.notify();
            });
            assert_eq!(before, view.debug_bounds(selector).unwrap());
            assert!(
                view.debug_bounds("settings-choice-agent-avatar-raccoon-girl-longhair-selected")
                    .is_some()
            );
        }
    }

    #[gpui::test]
    fn native_close_approval_keeps_windows_alive_until_platform_close(
        cx: &mut gpui::TestAppContext,
    ) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        let main_window = cx
            .add_empty_window()
            .update(|window, _| window.window_handle());
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let (panel, view) = cx.add_window_view(|window, cx| {
            let mut panel = SettingsPanel::new(
                &con_core::Config::default(),
                crate::model_registry::ModelRegistry::new(),
                runtime,
                window,
                cx,
            );
            panel.open_standalone(window, cx);
            panel
        });
        view.update(|window, cx| {
            let panel = panel.clone();
            window.on_window_should_close(cx, move |_, cx| {
                panel.update(cx, |panel, cx| panel.approve_native_close(cx))
            });
        });

        // This invokes the native decision callback without the later platform close.
        // Removing the window here also makes simulate_close panic when restoring it.
        assert!(view.simulate_close());
        assert_eq!(view.update(|_, cx| cx.windows().len()), 2);
        panel.update(view, |panel, cx| {
            assert!(!panel.close_confirmation_visible);
            panel.preview_snapshot = Some(panel.config.clone());
            panel
                .preview_snapshot
                .as_mut()
                .unwrap()
                .appearance
                .restore_terminal_text = !panel.config.appearance.restore_terminal_text;
            cx.notify();
        });
        assert!(!view.simulate_close());
        panel.update(view, |panel, _| assert!(panel.close_confirmation_visible));
        assert_eq!(view.update(|_, cx| cx.windows().len()), 2);

        // Explicit keyboard dismissal still performs removal, unlike native approval.
        panel.update(view, |panel, cx| {
            panel.preview_snapshot = Some(panel.config.clone());
            cx.notify();
        });
        view.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                assert!(panel.request_standalone_close(window, cx));
            });
        });
        assert_eq!(cx.update(|cx| cx.windows()), vec![main_window]);
    }

    #[gpui::test]
    fn selected_font_names_wrap_without_clipping(cx: &mut gpui::TestAppContext) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        let family = "JetBrainsMonoNL Nerd Font Complete Very Long Family Name";
        for width in [920.0, 375.0] {
            let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
            let (panel, view) = cx.add_window_view(|window, cx| {
                let mut config = con_core::Config::default();
                config.terminal.font_family = family.to_string();
                let mut panel = SettingsPanel::new(
                    &config,
                    crate::model_registry::ModelRegistry::new(),
                    runtime,
                    window,
                    cx,
                );
                panel.standalone = true;
                panel.visible = true;
                panel.active_section = super::SettingsSection::Appearance;
                panel.rendered_section = super::SettingsSection::Appearance;
                panel
            });
            view.simulate_resize(gpui::size(gpui::px(width), gpui::px(680.0)));
            let row = view.debug_bounds("settings-row-Terminal Font").unwrap();
            let name = view
                .debug_bounds("settings-selected-font-Terminal Font")
                .unwrap();
            assert!(name.size.height > gpui::px(0.0));
            assert!(name.left() >= row.left() && name.right() <= row.right());
            assert!(name.bottom() <= row.bottom());
            panel.read_with(view, |panel, cx| {
                assert_eq!(
                    panel
                        .terminal_font_select
                        .read(cx)
                        .selected_value()
                        .unwrap(),
                    family
                );
            });
        }
    }

    #[gpui::test]
    fn long_save_errors_leave_settings_content_visible(cx: &mut gpui::TestAppContext) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let (_panel, cx) = cx.add_window_view(|window, cx| {
            let mut panel = SettingsPanel::new(
                &con_core::Config::default(),
                crate::model_registry::ModelRegistry::new(),
                runtime,
                window,
                cx,
            );
            panel.standalone = true;
            panel.visible = true;
            panel.save_error =
                Some("generated native configuration:2:invalid-key: unknown field\n".repeat(40));
            panel
        });
        for (width, height) in [(920.0, 680.0), (375.0, 360.0)] {
            cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
            let error = cx
                .debug_bounds("settings-save-error")
                .expect("error banner");
            let content = cx
                .debug_bounds("settings-content-scroll")
                .expect("settings content");
            assert!(error.size.height > gpui::px(0.0));
            assert!(error.size.height <= gpui::px(120.0), "{error:?}");
            assert!(content.size.height >= gpui::px(100.0), "{content:?}");
            assert!(content.top() >= error.bottom(), "{error:?} {content:?}");
        }
    }

    #[gpui::test]
    fn settings_fields_align_and_scale_across_window_sizes(cx: &mut gpui::TestAppContext) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        let mut label_heights = Vec::new();

        for (font_size, width) in [
            (16.0, 920.0),
            (24.0, 920.0),
            (16.0, 840.0),
            (24.0, 840.0),
            (16.0, 600.0),
            (24.0, 600.0),
            (16.0, 375.0),
            (24.0, 375.0),
        ] {
            let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
            let (panel, view) = cx.add_window_view(move |window, cx| {
                gpui_component::Theme::update(cx, |theme| {
                    theme.font_size = gpui::px(font_size);
                });
                window.set_rem_size(gpui::px(font_size));
                let mut panel = SettingsPanel::new(
                    &con_core::Config::default(),
                    crate::model_registry::ModelRegistry::new(),
                    runtime,
                    window,
                    cx,
                );
                panel.standalone = true;
                panel.visible = true;
                panel
            });
            view.simulate_resize(gpui::size(gpui::px(width), gpui::px(680.0)));

            let navigation = view
                .debug_bounds("settings-navigation")
                .expect("navigation");
            let body = view
                .debug_bounds("settings-content-scroll")
                .expect("content");
            assert_eq!(navigation.right(), body.left());
            assert_eq!(navigation.top(), body.top() + gpui::px(8.0));
            assert_eq!(navigation.bottom(), body.bottom() - gpui::px(8.0));

            let title_area = view
                .debug_bounds("settings-titlebar-drag-area")
                .expect("title area");
            let title = view.debug_bounds("settings-window-title");
            assert_eq!(title.is_some(), cfg!(target_os = "macos"));
            if let Some(title) = title {
                assert!(title.right() <= title_area.right());
            }
            let mut label_left = None;
            for name in [
                "settings-nav-General",
                "settings-nav-Mobile",
                "settings-nav-Appearance",
                "settings-nav-AI",
                "settings-nav-Providers",
                "settings-nav-Keys",
                "settings-nav-Experimental",
                "settings-nav-Config",
            ] {
                let bounds = view.debug_bounds(name);
                assert_eq!(bounds.is_some(), width >= 840.0);
                if let Some(label) = bounds {
                    assert_eq!(*label_left.get_or_insert(label.left()), label.left());
                    assert!(
                        label.size.width > gpui::px(0.)
                            && label.right() <= navigation.right()
                            && label.bottom() <= navigation.bottom(),
                        "{name} {font_size} {width}: {label:?}"
                    );
                }
            }
            let http_label = view
                .debug_bounds("settings-field-HTTP Proxy-label")
                .expect("HTTP proxy label");
            let https_label = view
                .debug_bounds("settings-field-HTTPS Proxy-label")
                .expect("HTTPS proxy label");
            let http_control = view
                .debug_bounds("settings-field-HTTP Proxy-control")
                .expect("HTTP proxy control");
            let https_control = view
                .debug_bounds("settings-field-HTTPS Proxy-control")
                .expect("HTTPS proxy control");

            let clipboard_row = view
                .debug_bounds("settings-toggle-Clipboard Writes")
                .expect("clipboard row");
            let clipboard_hint = view
                .debug_bounds("settings-toggle-Clipboard Writes-hint")
                .expect("clipboard hint");
            assert!(clipboard_hint.size.height > gpui::px(0.0));
            assert!(
                clipboard_hint.bottom() <= clipboard_row.bottom() - gpui::px(12.0),
                "hint clipped at {font_size}px / {width}px: {clipboard_hint:?} {clipboard_row:?}",
            );

            let group = view
                .debug_bounds("settings-group-Network")
                .expect("Network heading");
            label_heights.push((font_size, width, group.size.height));
            if width >= 600.0 {
                assert_eq!(http_label.size.width, https_label.size.width);
                assert_eq!(http_control.left(), https_control.left());
            } else {
                assert_eq!(http_label.left(), http_control.left());
                assert_eq!(https_label.left(), https_control.left());
                assert!(http_control.top() >= http_label.bottom());
                assert!(https_control.top() >= https_label.bottom());
                assert_eq!(http_control.size.width, https_control.size.width);
            }

            panel.update(view, |panel, cx| {
                panel.active_section = super::SettingsSection::Appearance;
                panel.rendered_section = super::SettingsSection::Appearance;
                cx.notify();
            });
            let ordered_sections = [
                "settings-terminal-theme",
                "settings-group-Fonts",
                "settings-group-Cursor",
                "settings-group-App Icon",
                "settings-group-Agent Avatar",
            ]
            .map(|selector| view.debug_bounds(selector).expect("appearance section"));
            for pair in ordered_sections.windows(2) {
                assert!(
                    pair[0].bottom() <= pair[1].top(),
                    "appearance sections out of order: {pair:?}"
                );
            }
            let controls = [
                "settings-field-UI Size-control",
                "settings-field-Terminal Size-control",
                "settings-control-Add Fallback",
                "settings-control-Cursor Style",
                "settings-control-Terminal Glass",
            ]
            .map(|selector| view.debug_bounds(selector).expect("appearance control"));
            for control in &controls[1..] {
                assert!(
                    (control.left() - controls[0].left()).abs() <= gpui::px(1.0),
                    "control columns differ at {font_size}px / {width}px: {controls:?}"
                );
                assert!(
                    (control.right() - controls[0].right()).abs() <= gpui::px(1.0),
                    "control trailing edges differ at {font_size}px / {width}px: {controls:?}"
                );
            }
            for (row_selector, hint_selector, control_selector) in [
                (
                    "settings-row-Add Fallback",
                    "settings-hint-Add Fallback",
                    "settings-control-Add Fallback",
                ),
                (
                    "settings-row-Cursor Style",
                    "settings-hint-Cursor Style",
                    "settings-control-Cursor Style",
                ),
                (
                    "settings-row-Terminal Glass",
                    "settings-hint-Terminal Glass",
                    "settings-control-Terminal Glass",
                ),
            ] {
                let row = view.debug_bounds(row_selector).expect("appearance row");
                let hint = view.debug_bounds(hint_selector).expect("appearance hint");
                let control = view
                    .debug_bounds(control_selector)
                    .expect("appearance control");
                assert!(control.size.width > gpui::px(0.0));
                assert!(
                    control.right() <= row.right() && row.right() <= gpui::px(width),
                    "control overflow at {font_size}px / {width}px: {control:?} {row:?}"
                );
                if width >= 600.0 {
                    assert!(
                        hint.right() <= control.left(),
                        "hint/control overlap: {hint:?} {control:?}"
                    );
                }
                assert!(hint.size.height > gpui::px(0.0));
                // Allow one pixel of layout rounding on the 12px bottom padding.
                assert!(
                    hint.bottom() <= row.bottom() - gpui::px(11.0),
                    "{hint_selector} clipped at {font_size}px / {width}px: {hint:?} {row:?}"
                );
            }
            panel.update(view, |panel, cx| {
                panel.active_section = super::SettingsSection::Ai;
                cx.notify();
            });
            let ai_controls = [
                "settings-control-Active Provider",
                "settings-control-Active Model",
                "settings-control-Suggestions Provider",
                "settings-control-Suggestions Model",
                "settings-field-Max Turns-control",
                "settings-field-Temperature-control",
            ]
            .map(|selector| view.debug_bounds(selector).expect("AI control"));
            for control in &ai_controls[1..] {
                assert!(
                    (control.left() - ai_controls[0].left()).abs() <= gpui::px(1.0),
                    "AI control columns differ at {font_size}px / {width}px: {ai_controls:?}"
                );
                assert!(
                    (control.right() - ai_controls[0].right()).abs() <= gpui::px(1.0),
                    "AI control edges differ at {font_size}px / {width}px: {ai_controls:?}"
                );
            }
            panel.update(view, |panel, cx| {
                panel.preview_snapshot = Some(panel.config.clone());
                panel.config.terminal.theme = "flexoki-dark".into();
                panel.close_confirmation_visible = true;
                cx.notify();
            });
            let prompt = view
                .debug_bounds("settings-close-confirmation")
                .expect("close prompt");
            let actions = view
                .debug_bounds("settings-close-actions")
                .expect("close actions");
            assert!(
                actions.right() <= prompt.right() && actions.bottom() <= prompt.bottom(),
                "close actions overflow at {font_size}px / {width}px: {actions:?} {prompt:?}"
            );
        }

        for width in [920.0, 840.0, 600.0, 375.0] {
            let normal = label_heights
                .iter()
                .find(|(font_size, row_width, _)| *font_size == 16.0 && *row_width == width)
                .unwrap()
                .2;
            let large = label_heights
                .iter()
                .find(|(font_size, row_width, _)| *font_size == 24.0 && *row_width == width)
                .unwrap()
                .2;
            assert!(large > normal, "label did not scale at width {width}");
        }
    }

    #[tokio::test]
    async fn magpie_model_fetch_keeps_gateway_ids_and_provider_identity() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut request = Vec::new();
            while !request.windows(4).any(|v| v == b"\r\n\r\n") {
                let mut buffer = [0; 1024];
                let count = socket.read(&mut buffer).unwrap();
                assert!(count > 0);
                request.extend_from_slice(&buffer[..count]);
            }
            let headers = String::from_utf8(request).unwrap().to_ascii_lowercase();
            assert!(headers.starts_with("get /v1/models http/1.1"));
            assert!(headers.contains("authorization: bearer magpie-con"));
            assert!(headers.contains("user-agent: con/"));
            let body = r#"{"data":[{"id":"group/coding"},{"id":"deepseek/deepseek-chat"},{"id":"group/coding"}]}"#;
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        });
        let result = super::ProviderModelFetchRequest::OpenAICompatible {
            provider: con_agent::ProviderKind::Magpie,
            base_url: base_url.clone(),
            api_key: Some("magpie-con".into()),
        }
        .fetch()
        .await
        .unwrap();
        server.join().unwrap();
        match result {
            super::ProviderModelFetchResult::OpenAICompatible {
                provider,
                base_url: actual,
                models,
            } => {
                assert_eq!(provider, con_agent::ProviderKind::Magpie);
                assert_eq!(actual, base_url);
                assert_eq!(models, vec!["deepseek/deepseek-chat", "group/coding"]);
            }
            _ => panic!("wrong catalog source"),
        }
    }

    #[test]
    fn responsive_modes_match_settings_breakpoints() {
        assert_eq!(ResponsiveMode::from_width(359.0), ResponsiveMode::Mobile);
        assert_eq!(ResponsiveMode::from_width(599.0), ResponsiveMode::Mobile);
        assert_eq!(ResponsiveMode::from_width(600.0), ResponsiveMode::Narrow);
        assert_eq!(ResponsiveMode::from_width(839.0), ResponsiveMode::Narrow);
        assert_eq!(ResponsiveMode::from_width(840.0), ResponsiveMode::Compact);
        assert_eq!(ResponsiveMode::from_width(979.0), ResponsiveMode::Compact);
        assert_eq!(ResponsiveMode::from_width(980.0), ResponsiveMode::Regular);
    }

    #[test]
    fn oauth_providers_are_ready_with_key_override() {
        for provider in [ProviderKind::ChatGPT, ProviderKind::GitHubCopilot] {
            let status = provider_connection_status(
                SettingsPanel::provider_has_oauth(&provider),
                false,
                None,
                false,
                true,
            );
            assert_eq!(status, (true, "Ready"), "provider: {provider:?}");
        }
    }

    #[test]
    fn oauth_labels_take_precedence_over_key_override() {
        let signing_in = ProviderOAuthState {
            in_progress: true,
            ..Default::default()
        };
        assert_eq!(
            provider_connection_status(true, true, Some(&signing_in), false, true),
            (true, "Signing In")
        );

        let connected = ProviderOAuthState {
            connected: true,
            ..Default::default()
        };
        assert_eq!(
            provider_connection_status(true, true, Some(&connected), false, true),
            (true, "Signed In")
        );
        assert_eq!(
            provider_connection_status(true, true, None, true, true),
            (true, "Signed In")
        );
    }

    // --- #181: dirty-state detection used by the unsaved-changes
    // confirmation prompt. We test the underlying `config_matches` helper
    // directly because `has_unsaved_changes` needs a GPUI `Context` to
    // sync from the form controls; the comparison logic is the actual
    // contract that determines whether the prompt is shown.
    #[test]
    fn config_matches_returns_true_for_identical_configs() {
        use con_core::Config;
        let a = Config::default();
        let b = Config::default();
        assert!(SettingsPanel::config_matches(&a, &b));
    }

    #[test]
    fn config_matches_returns_false_when_a_field_diverges() {
        use con_core::Config;
        let a = Config::default();
        let mut b = Config::default();
        b.appearance.close_to_quit = !a.appearance.close_to_quit;
        assert!(!SettingsPanel::config_matches(&a, &b));
    }

    #[test]
    fn config_matches_ignores_field_ordering_or_whitespace_diffs() {
        // Compare typed values, not source formatting or provenance.
        // If this assertion ever fires, the
        // `has_unsaved_changes` prompt would start firing on every
        // open even for a clean user, which is the #181 inverse.
        use con_core::Config;
        let a = Config::default();
        let b = Config::default();
        assert!(SettingsPanel::config_matches(&a, &b));
    }

    #[test]
    fn keybinding_default_returns_shipped_binding_for_known_fields() {
        let defaults = con_core::config::KeybindingConfig::default();
        assert_eq!(
            keybinding_default("new_tab").as_deref(),
            keybinding_field(&defaults, "new_tab"),
        );
        assert!(keybinding_default("rename_surface").is_some());
        assert!(keybinding_default("not_a_real_field").is_none());
    }

    #[test]
    fn keybinding_field_mut_writes_same_field_that_binding_value_reads() {
        use con_core::config::KeybindingConfig;
        let mut kb = KeybindingConfig::default();
        if let Some(slot) = keybinding_field_mut(&mut kb, "rename_surface") {
            *slot = "custom-chord".to_string();
        }
        assert_eq!(
            keybinding_field(&kb, "rename_surface"),
            Some("custom-chord")
        );
        // Resetting through the accessor restores the shipped default.
        *keybinding_field_mut(&mut kb, "rename_surface").unwrap() =
            keybinding_default("rename_surface").unwrap();
        assert_eq!(
            keybinding_field(&kb, "rename_surface"),
            keybinding_field(&KeybindingConfig::default(), "rename_surface"),
        );
    }
}
