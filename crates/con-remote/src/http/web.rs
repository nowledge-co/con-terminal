use std::sync::OnceLock;

use axum::{
    body::{Body, Bytes},
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};

use sha2::{Digest, Sha256};

use super::RemoteOrigin;

const MAX_ENGINE_BYTES: usize = 4 * 1024 * 1024;
const ENGINE_HEADER: &[u8] = b"\0asm\x01\0\0\0";

#[derive(Default)]
pub(super) struct WebAssets {
    engine: OnceLock<MobileEngine>,
}

struct MobileEngine {
    bytes: Bytes,
    etag: HeaderValue,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MobileEngineError {
    InvalidWasm,
    AlreadyInstalled,
}

impl RemoteOrigin {
    /// Install the bundled Ghostty engine from a trusted application asset.
    /// The launcher must pair it with the desktop checkpoint ABI.
    pub fn install_mobile_engine(&self, wasm: impl Into<Bytes>) -> Result<(), MobileEngineError> {
        let wasm = wasm.into();
        if wasm.len() > MAX_ENGINE_BYTES || !wasm.starts_with(ENGINE_HEADER) {
            return Err(MobileEngineError::InvalidWasm);
        }
        let etag = content_etag(&wasm);
        self.0
            .web
            .engine
            .set(MobileEngine { bytes: wasm, etag })
            .map_err(|_| MobileEngineError::AlreadyInstalled)
    }
}

pub(super) async fn index(State(origin): State<RemoteOrigin>, headers: HeaderMap) -> Response {
    if origin.0.web.engine.get().is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let index = include_str!("../../web/index.html");
    let marker = [("x-con-mobile", "1")];
    if uses_ios_assets(&headers) {
        let html = index
            .replace("<html lang=\"en\">", "<html lang=\"en\" data-local-assets>")
            .replace(
                "/assets/icon-192.png",
                "con-assets://bundle/assets/icon-192.png",
            );
        let html = html
            .lines()
            .filter(|line| !line.contains("/assets/openmono-nerd.woff2"))
            .collect::<Vec<_>>()
            .join("\n");
        return (
            marker,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            html,
        )
            .into_response();
    }
    (
        marker,
        static_asset("text/html; charset=utf-8", index.as_bytes()),
    )
        .into_response()
}

fn ios_stylesheet() -> String {
    let css = include_str!("../../web/mobile.css");
    let (_, css) = css.split_once('}').expect("OpenMono font rule");
    let mut parts = css.split("url(\"/assets/");
    let mut result = String::from(parts.next().unwrap_or_default());
    for part in parts {
        let (asset, tail) = part.split_once("\")").expect("quoted visual asset URL");
        if let Some(icon) = asset.strip_suffix(".svg") {
            result.push_str(&format!("var(--con-asset-{icon})"));
        } else {
            result.push_str(&format!("url(\"con-assets://bundle/assets/{asset}\")"));
        }
        result.push_str(tail);
    }
    result
}

fn uses_ios_assets(headers: &HeaderMap) -> bool {
    headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|agent| {
            agent
                .split_ascii_whitespace()
                .any(|token| token == "conLocalAssets/1")
        })
}

pub(super) async fn notification_worker(State(origin): State<RemoteOrigin>) -> Response {
    if origin.0.web.engine.get().is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    static_asset(
        "text/javascript; charset=utf-8",
        include_bytes!("../../web/mobile-worker.mjs"),
    )
}

pub(super) async fn asset(
    State(origin): State<RemoteOrigin>,
    Path(path): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(engine) = origin.0.web.engine.get() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    macro_rules! script {
        ($file:literal) => {
            static_asset(
                "text/javascript; charset=utf-8",
                include_bytes!(concat!("../../web/", $file)),
            )
        };
    }
    macro_rules! icon_assets {
        ($dir:literal, $($file:literal),+ $(,)?) => {
            match path.as_str() {
                $($file => return static_asset("image/svg+xml", include_bytes!(concat!(
                    "../../../../assets/icons/", $dir, "/", $file
                ))),)+
                _ => {}
            }
        };
    }
    icon_assets!(
        "agents",
        "amp.svg",
        "antigravity.svg",
        "claude.svg",
        "cline.svg",
        "codex.svg",
        "cursor.svg",
        "dim.svg",
        "droid.svg",
        "gemini.svg",
        "goose.svg",
        "grok.svg",
        "herdr.svg",
        "hermes.svg",
        "kilo.svg",
        "kimi.svg",
        "kiro.svg",
        "mimo.svg",
        "opencode.svg",
        "pi.svg",
        "qoder.svg",
        "qwen.svg"
    );
    icon_assets!(
        "phosphor",
        "code.svg",
        "file-code.svg",
        "plus.svg",
        "columns.svg",
        "app-window.svg",
        "globe.svg",
        "pulse.svg",
        "pencil-simple.svg",
        "caret-up.svg",
        "book-open.svg"
    );
    icon_assets!(
        "phosphor",
        "arrow-clockwise-bold.svg",
        "arrow-up-bold.svg",
        "caret-down-bold.svg",
        "caret-left-bold.svg",
        "dots-three-bold.svg",
        "x-bold.svg",
        "gear-duotone.svg",
        "image-duotone.svg",
        "check-circle-fill.svg",
        "terminal-duotone.svg",
        "keyboard-fill.svg"
    );
    match path.as_str() {
        "ghostty-vt.wasm" => revalidated_asset(
            "application/wasm",
            engine.bytes.clone(),
            &engine.etag,
            &headers,
        ),
        "mobile.webmanifest" => static_asset(
            "application/manifest+json",
            include_bytes!("../../web/mobile.webmanifest"),
        ),
        "icon-192.png" => static_asset("image/png", include_bytes!("../../web/icon-192.png")),
        "icon-512.png" => static_asset("image/png", include_bytes!("../../web/icon-512.png")),
        "terminal-themes.json" => {
            static THEMES: OnceLock<Bytes> = OnceLock::new();
            static TAG: OnceLock<HeaderValue> = OnceLock::new();
            let body = THEMES.get_or_init(|| {
                use con_terminal::TerminalTheme;
                let themes = TerminalTheme::available()
                    .iter()
                    .filter_map(|name| {
                        let theme = TerminalTheme::by_name(name)?;
                        Some(serde_json::json!({
                            "name": theme.name,
                            "dark": theme.is_dark(),
                            "foreground": theme.foreground.to_u32(),
                            "background": theme.background.to_u32(),
                            "ansi": theme.ansi.map(|color| color.to_u32())
                        }))
                    })
                    .collect::<Vec<_>>();
                Bytes::from(serde_json::to_vec(&themes).expect("terminal themes serialize"))
            });
            revalidated_asset(
                "application/json",
                body.clone(),
                TAG.get_or_init(|| content_etag(body)),
                &headers,
            )
        }
        "mobile.mjs" => static_asset(
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/mobile.mjs"),
        ),
        "mobile.css" if uses_ios_assets(&headers) => (
            [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
            ios_stylesheet(),
        )
            .into_response(),
        "mobile.css" => static_asset(
            "text/css; charset=utf-8",
            include_bytes!("../../web/mobile.css"),
        ),
        "canvas-terminal.mjs" => script!("canvas-terminal.mjs"),
        "input-queue.mjs" => script!("input-queue.mjs"),
        "notifications.mjs" => script!("notifications.mjs"),
        "records.mjs" => script!("records.mjs"),
        "terminal-control.mjs" => script!("terminal-control.mjs"),
        "terminal-input.mjs" => script!("terminal-input.mjs"),
        "terminal-output.mjs" => script!("terminal-output.mjs"),
        "workspace.mjs" => script!("workspace.mjs"),
        "openmono-nerd.woff2" => {
            static FONT_ETAG: OnceLock<HeaderValue> = OnceLock::new();
            let bytes =
                include_bytes!("../../../../assets/fonts/openmono/OpenMonoNerd-Regular.woff2");
            let etag = FONT_ETAG.get_or_init(|| content_etag(bytes));
            revalidated_asset("font/woff2", Bytes::from_static(bytes), etag, &headers)
        }
        "openmono-license.txt" => static_asset(
            "text/plain; charset=utf-8",
            include_bytes!("../../../../assets/fonts/openmono/OFL.txt"),
        ),
        "list.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/list.svg"),
        ),
        "terminal.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/terminal.svg"),
        ),
        "selection-all.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/selection-all.svg"),
        ),
        "arrows-in-simple.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/arrows-in-simple.svg"),
        ),
        "arrows-out-simple.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/arrows-out-simple.svg"),
        ),
        "gear.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/gear.svg"),
        ),
        "session-terminal.webp" => static_asset(
            "image/webp",
            include_bytes!("../../web/session-terminal.webp"),
        ),
        "session-panes.webp" => {
            static_asset("image/webp", include_bytes!("../../web/session-panes.webp"))
        }
        "dots-three-vertical.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/dots-three-vertical.svg"),
        ),
        "caret-down.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/caret-down.svg"),
        ),
        "sidebar-simple.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/sidebar-simple.svg"),
        ),
        "check.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/check.svg"),
        ),
        "keyboard.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/keyboard.svg"),
        ),
        "image.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/image.svg"),
        ),
        "x.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/x.svg"),
        ),
        "arrow-up.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/arrow-up.svg"),
        ),
        "arrow-clockwise.svg" => static_asset(
            "image/svg+xml",
            include_bytes!("../../../../assets/icons/phosphor/arrow-clockwise.svg"),
        ),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

fn content_etag(bytes: &[u8]) -> HeaderValue {
    HeaderValue::from_str(&format!("\"{:x}\"", Sha256::digest(bytes)))
        .expect("SHA-256 is a valid entity tag")
}

fn revalidated_asset(
    content_type: &'static str,
    bytes: Bytes,
    etag: &HeaderValue,
    headers: &HeaderMap,
) -> Response {
    let tag = etag.to_str().expect("ASCII entity tag");
    let unchanged = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value.split(',').map(str::trim).any(|candidate| {
                candidate == "*" || candidate.strip_prefix("W/").unwrap_or(candidate) == tag
            })
        });
    let mut response = if unchanged {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(header::CONTENT_TYPE, content_type)], Body::from(bytes)).into_response()
    };
    let headers = response.headers_mut();
    headers.insert(header::ETAG, etag.clone());
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    response
}

fn static_asset(content_type: &'static str, body: &'static [u8]) -> Response {
    let mut response = body.into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
}
