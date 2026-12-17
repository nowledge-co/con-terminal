//! Editor view — lightweight multi-file editor pane.
//!
//! Uses GPUI's `uniform_list` for virtualized rendering — only visible rows
//! are laid out each frame, so large files are fast.

use crate::{
    chat_markdown::ParsedChatMarkdown,
    editor_buffer::{CursorPosition, EditorBuffer},
    editor_lsp::{self, EditorDiagnostic, LspClient, LspClientEvent},
    editor_preview, editor_syntax,
};
use crossbeam_channel::{Receiver, Sender};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, Bounds, Context, CursorStyle, EventEmitter, ExternalPaths, FocusHandle, Focusable,
    FontWeight, Hsla, InteractiveElement, IntoElement, ListHorizontalSizingBehavior, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, ParentElement, Pixels, Point,
    PromptLevel, Render, ScrollHandle, ScrollStrategy, SharedString, StatefulInteractiveElement,
    Styled, StyledImage, StyledText, Task, UniformListScrollHandle, Window, div, img, px,
    uniform_list,
};
use gpui_component::{
    ActiveTheme, Theme,
    scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode},
    tooltip::Tooltip,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

mod input;

/// Unique-per-process id for `EditorView` instances, used to namespace GPUI
/// element ids (multiple editor panes may show previews simultaneously).
static NEXT_EDITOR_VIEW_ID: AtomicU64 = AtomicU64::new(1);

const EDITOR_FONT_SIZE: f32 = 14.0;
#[cfg_attr(not(test), allow(dead_code))]
const LINE_HEIGHT: f32 = EDITOR_FONT_SIZE * 1.5;
const GUTTER_WIDTH: f32 = 44.0;
const TEXT_IN_CONTENT_LEFT: f32 = 12.0;
const ROW_TEXT_LEFT: f32 = GUTTER_WIDTH + TEXT_IN_CONTENT_LEFT;
#[cfg_attr(not(test), allow(dead_code))]
const CHAR_WIDTH: f32 = editor_char_width(EDITOR_FONT_SIZE);
const SCROLLBAR_HITBOX_SIZE: f32 = 16.0;
const CURSOR_SCROLL_PADDING: f32 = 32.0;
const LSP_DID_CHANGE_DEBOUNCE_MS: u64 = 150;
const PREVIEW_PARSE_DEBOUNCE_MS: u64 = 300;

const fn editor_char_width(font_size: f32) -> f32 {
    // GPUI's text rendering does the actual shaping, but this lightweight editor
    // uses a virtualized row list and draws cursor/selection overlays with fixed
    // pixel offsets. Berkeley/Ioskeley-style mono fonts render close to a 3/5-em
    // cell, so keep hit-testing and overlays on that same grid.
    font_size * 0.6
}

/// Files larger than this are not decoded by the image viewer. GPUI's `img`
/// element decodes at full resolution and keeps the RGBA buffer in memory
/// regardless of the on-screen size (a 4000×3000 PNG alone is ~48 MB), so
/// oversized files are shown as a "too large" placeholder instead.
const IMAGE_SIZE_LIMIT: u64 = 20 * 1024 * 1024;
/// Decoded RGBA memory budget for the image viewer. Header-only dimension
/// probing keeps tiny compressed images with absurd dimensions from being
/// handed to GPUI's decoder.
const IMAGE_MAX_DECODED_PIXELS: usize = 64 * 1024 * 1024;
const IMAGE_MAX_DIMENSION: usize = 16_384;
/// SVG dimensions are declared on the root `<svg>` tag. Reading a bounded
/// prefix avoids pulling a large SVG file into memory on the UI thread.
const SVG_HEADER_PROBE_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ImageDimensions {
    width: usize,
    height: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ImageMetadata {
    file_size: Option<u64>,
    dimensions: Option<ImageDimensions>,
    too_large: bool,
}

impl ImageMetadata {
    fn inspect(path: &Path) -> Self {
        let file_size = image_file_size(path);
        let dimension_probe = image_dimension_probe(path, file_size);
        let dimensions = dimension_probe.dimensions;
        Self {
            file_size,
            dimensions,
            too_large: image_exceeds_size_limit(file_size)
                || dimension_probe.unsafe_to_decode
                || dimensions.is_some_and(image_dimensions_exceed_limit),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ImageDimensionProbe {
    dimensions: Option<ImageDimensions>,
    unsafe_to_decode: bool,
}

/// Cached file size for image tabs. Missing or unreadable files return `None`;
/// the image element's own fallback already covers those at render time.
fn image_file_size(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|metadata| metadata.len())
}

/// Returns true when an image at `path` should be refused by the viewer.
fn image_exceeds_size_limit(size: Option<u64>) -> bool {
    size.is_some_and(|size| size > IMAGE_SIZE_LIMIT)
}

fn image_dimension_probe(path: &Path, file_size: Option<u64>) -> ImageDimensionProbe {
    if path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
    {
        return svg_declared_dimensions(path, file_size);
    }

    ImageDimensionProbe {
        dimensions: imagesize::size(path).ok().map(|size| ImageDimensions {
            width: size.width,
            height: size.height,
        }),
        unsafe_to_decode: false,
    }
}

fn image_dimensions_exceed_limit(dimensions: ImageDimensions) -> bool {
    dimensions.width > IMAGE_MAX_DIMENSION
        || dimensions.height > IMAGE_MAX_DIMENSION
        || dimensions
            .width
            .checked_mul(dimensions.height)
            .is_none_or(|pixels| pixels > IMAGE_MAX_DECODED_PIXELS)
}

fn svg_declared_dimensions(path: &Path, file_size: Option<u64>) -> ImageDimensionProbe {
    if image_exceeds_size_limit(file_size) {
        return ImageDimensionProbe {
            dimensions: None,
            unsafe_to_decode: false,
        };
    }
    use std::io::Read as _;
    let mut buffer =
        Vec::with_capacity(SVG_HEADER_PROBE_BYTES.min(file_size.unwrap_or(0) as usize));
    let Some(mut file) = std::fs::File::open(path).ok() else {
        return ImageDimensionProbe {
            dimensions: None,
            unsafe_to_decode: false,
        };
    };
    if file
        .by_ref()
        .take(SVG_HEADER_PROBE_BYTES as u64)
        .read_to_end(&mut buffer)
        .is_err()
    {
        return ImageDimensionProbe {
            dimensions: None,
            unsafe_to_decode: false,
        };
    }
    let svg = String::from_utf8_lossy(&buffer);
    ImageDimensionProbe {
        dimensions: parse_svg_declared_dimensions(&svg),
        unsafe_to_decode: svg.find("<svg").is_none(),
    }
}

fn parse_svg_declared_dimensions(svg: &str) -> Option<ImageDimensions> {
    let start = svg.find("<svg")?;
    let tag = &svg[start..start + svg[start..].find('>')?];
    if let Some(view_box) = svg_attribute(tag, "viewBox").or_else(|| svg_attribute(tag, "viewbox"))
        && let Some(dimensions) = parse_svg_view_box_dimensions(view_box)
    {
        return Some(dimensions);
    }

    let width = svg_attribute(tag, "width").and_then(parse_svg_length)?;
    let height = svg_attribute(tag, "height").and_then(parse_svg_length)?;
    Some(ImageDimensions { width, height })
}

fn svg_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(index) = rest.find(name) {
        let before = rest[..index].chars().next_back();
        let after = rest[index + name.len()..].chars().next();
        if before.is_none_or(|ch| ch.is_whitespace() || ch == '<')
            && after.is_some_and(|ch| ch.is_whitespace() || ch == '=')
        {
            let mut value = rest[index + name.len()..].trim_start();
            value = value.strip_prefix('=')?.trim_start();
            let quote = value.chars().next()?;
            if quote == '"' || quote == '\'' {
                let value = &value[quote.len_utf8()..];
                let end = value.find(quote)?;
                return Some(&value[..end]);
            }
            let end = value.find(char::is_whitespace).unwrap_or(value.len());
            return Some(&value[..end]);
        }
        rest = &rest[index + name.len()..];
    }
    None
}

fn parse_svg_view_box_dimensions(value: &str) -> Option<ImageDimensions> {
    let numbers = value
        .split(|ch: char| ch.is_ascii_whitespace() || ch == ',')
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<f64>().ok())
        .collect::<Vec<_>>();
    if numbers.len() != 4 {
        return None;
    }
    positive_dimension(numbers[2])
        .zip(positive_dimension(numbers[3]))
        .map(|(width, height)| ImageDimensions { width, height })
}

fn parse_svg_length(value: &str) -> Option<usize> {
    let value = value.trim();
    if value.ends_with('%') {
        return None;
    }
    static SVG_LENGTH_NUMBER: OnceLock<regex::Regex> = OnceLock::new();
    let regex = SVG_LENGTH_NUMBER.get_or_init(|| {
        regex::Regex::new(r"^([+-]?(?:(?:\d+(?:\.\d*)?)|(?:\.\d+))(?:[eE][+-]?\d+)?)")
            .expect("valid SVG length regex")
    });
    positive_dimension(
        regex
            .captures(value)?
            .get(1)?
            .as_str()
            .parse::<f64>()
            .ok()?,
    )
}

fn positive_dimension(value: f64) -> Option<usize> {
    value
        .is_finite()
        .then_some(value)
        .filter(|value| *value > 0.0)
        .map(|value| value.ceil() as usize)
}

/// Human-readable byte size for the image viewer status bar.
fn format_file_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

fn format_image_dimensions(dimensions: ImageDimensions) -> String {
    format!("{}×{}", dimensions.width, dimensions.height)
}

fn image_labels(file_size: Option<u64>, dimensions: Option<ImageDimensions>) -> (String, String) {
    (
        file_size
            .map(format_file_size)
            .unwrap_or_else(|| "unknown size".to_string()),
        dimensions
            .map(format_image_dimensions)
            .unwrap_or_else(|| "unknown dimensions".to_string()),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct EditorMetrics {
    font_size: f32,
    line_height: f32,
    char_width: f32,
}

impl EditorMetrics {
    fn from_terminal_font_size(font_size: f32) -> Self {
        let font_size = if font_size.is_finite() && font_size > 0.0 {
            font_size
        } else {
            EDITOR_FONT_SIZE
        };
        Self {
            font_size,
            line_height: font_size * 1.5,
            char_width: editor_char_width(font_size),
        }
    }
}

/// Emitted when the active file tab changes so the workspace can sync
/// file-tree root/highlight to the editor file's parent directory.
pub struct ActiveFileChanged;

pub struct EditorEmptied;

impl EventEmitter<ActiveFileChanged> for EditorView {}
impl EventEmitter<EditorEmptied> for EditorView {}

/// How a tab's content is presented. Image tabs open in a read-only viewer
/// instead of the text buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorTabKind {
    Text,
    Image,
}

#[derive(Clone)]
pub struct EditorTab {
    pub path: PathBuf,
    kind: EditorTabKind,
    /// Set when the image file exceeds [`IMAGE_SIZE_LIMIT`]: the viewer shows a
    /// "too large" placeholder instead of asking GPUI to decode the file.
    image_too_large: bool,
    /// Cached at open time to keep image-tab rendering side-effect-free.
    image_file_size: Option<u64>,
    /// Header-declared dimensions cached at open time, before full decode.
    image_dimensions: Option<ImageDimensions>,
    buffer: EditorBuffer,
    render_cache: EditorRenderCache,
    save_enabled: bool,
    /// A file-browser tab that can be replaced until kept or edited.
    temporary: bool,
    preview: bool,
    preview_cache: Option<(u64, Arc<ParsedChatMarkdown>)>,
}

#[derive(Clone, Default)]
struct EditorRenderCache {
    key: Option<EditorRenderCacheKey>,
    lines: Arc<Vec<String>>,
    syntax_runs: Arc<Vec<Vec<gpui::TextRun>>>,
    widest_line_index: usize,
}

#[derive(Clone, PartialEq, Eq)]
struct EditorRenderCacheKey {
    revision: u64,
    language: Option<&'static str>,
    theme_name: String,
    is_dark: bool,
    highlight_theme_ptr: usize,
    mono_font_family: String,
    font_size_bits: u32,
}

#[derive(Clone)]
struct EditorRenderSnapshot {
    path: PathBuf,
    image_file_size: Option<u64>,
    image_dimensions: Option<ImageDimensions>,
    lines: Arc<Vec<String>>,
    syntax_runs: Arc<Vec<Vec<gpui::TextRun>>>,
    widest_line_index: usize,
    line_count: usize,
    cursor: CursorPosition,
    selection: Option<(CursorPosition, CursorPosition)>,
}

#[derive(Debug, PartialEq, Eq)]
struct PreviewParseRequest {
    path: PathBuf,
    revision: u64,
    generation: u64,
    text: String,
}

impl EditorTab {
    fn new(path: PathBuf, buffer: EditorBuffer) -> Self {
        Self {
            path,
            kind: EditorTabKind::Text,
            image_too_large: false,
            image_file_size: None,
            image_dimensions: None,
            buffer,
            render_cache: EditorRenderCache::default(),
            temporary: false,
            save_enabled: true,
            preview: false,
            preview_cache: None,
        }
    }

    /// Create a read-only image tab. The file is never read into the text
    /// buffer — GPUI's `img` element streams it from disk through the shared
    /// asset cache (async decode + global cache handled by the framework).
    /// `metadata` is cached so status and placeholders do not stat or probe
    /// headers on every repaint. Oversized or over-dimensioned files are
    /// refused before GPUI decodes them.
    fn image(path: PathBuf, metadata: ImageMetadata) -> Self {
        Self {
            path,
            kind: EditorTabKind::Image,
            image_too_large: metadata.too_large,
            image_file_size: metadata.file_size,
            image_dimensions: metadata.dimensions,
            buffer: EditorBuffer::from_text(String::new()),
            render_cache: EditorRenderCache::default(),
            temporary: false,
            save_enabled: false,
            preview: false,
            preview_cache: None,
        }
    }

    fn read_error(path: PathBuf, error: std::io::Error) -> Self {
        Self {
            path,
            kind: EditorTabKind::Text,
            image_too_large: false,
            image_file_size: None,
            image_dimensions: None,
            buffer: EditorBuffer::from_text(format!("Error reading file: {error}")),
            render_cache: EditorRenderCache::default(),
            temporary: false,
            save_enabled: false,
            preview: false,
            preview_cache: None,
        }
    }

    fn render_snapshot(
        &mut self,
        theme: &Theme,
        mono_font: impl Into<SharedString>,
        metrics: EditorMetrics,
    ) -> EditorRenderSnapshot {
        let mono_font = mono_font.into();
        let language = editor_syntax::language_for_path(&self.path);
        let key = EditorRenderCacheKey {
            revision: self.buffer.revision(),
            language,
            theme_name: theme.theme_name().to_string(),
            is_dark: theme.is_dark(),
            highlight_theme_ptr: Arc::as_ptr(&theme.highlight_theme) as usize,
            mono_font_family: mono_font.to_string(),
            font_size_bits: metrics.font_size.to_bits(),
        };

        if self.render_cache.key.as_ref() != Some(&key) {
            let lines = Arc::new(self.buffer.lines().to_vec());
            let text = self.buffer.text();
            let syntax_runs = Arc::new(editor_syntax::highlighted_line_runs(
                &text,
                &lines,
                language,
                theme,
                mono_font.clone(),
                px(metrics.font_size),
                px(metrics.line_height),
            ));
            let widest_line_index = lines
                .iter()
                .enumerate()
                .max_by_key(|(_, line)| unicode_width::UnicodeWidthStr::width(line.as_str()))
                .map(|(index, _)| index)
                .unwrap_or(0);

            self.render_cache = EditorRenderCache {
                key: Some(key),
                lines,
                syntax_runs,
                widest_line_index,
            };
        }

        let lines = self.render_cache.lines.clone();
        EditorRenderSnapshot {
            path: self.path.clone(),
            image_file_size: self.image_file_size,
            image_dimensions: self.image_dimensions,
            line_count: lines.len().max(1),
            lines,
            syntax_runs: self.render_cache.syntax_runs.clone(),
            widest_line_index: self.render_cache.widest_line_index,
            cursor: self.buffer.cursor(),
            selection: self.buffer.normalized_selection(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct LoadedFileApply {
    activated: bool,
    active_file_changed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileOpenMode {
    Kept,
    Temporary,
}

pub struct EditorView {
    pub(crate) workspace_subscriptions: Vec<gpui::Subscription>,
    tabs: Vec<EditorTab>,
    active_tab: usize,
    open_generation: u64,
    scroll_handle: UniformListScrollHandle,
    cursor_visible: bool,
    _cursor_blink: Task<()>,
    selection_anchor: Option<CursorPosition>,
    content_bounds: Option<Bounds<Pixels>>,
    pending_source_scroll: Option<u64>,
    focus_handle: FocusHandle,
    input_blur_subscription: Option<(gpui::WindowId, gpui::Subscription)>,
    metrics: EditorMetrics,
    lsp_clients: HashMap<PathBuf, LspClient>,
    lsp_diagnostics: HashMap<PathBuf, Vec<EditorDiagnostic>>,
    lsp_event_tx: Sender<LspClientEvent>,
    lsp_event_rx: Receiver<LspClientEvent>,
    _lsp_event_pump: Task<()>,
    lsp_change_generations: HashMap<PathBuf, u64>,
    lsp_change_debounce_tasks: HashMap<PathBuf, Task<()>>,
    close_prompt_pending: bool,
    view_id: u64,
    preview_scroll_handle: ScrollHandle,
    file_tab_scroll_handle: ScrollHandle,
    pub(crate) file_tab_close_run: crate::pane_tree::PaneTabCloseRun,
    file_tab_reveal_pending: bool,
    preview_parse_generation: u64,
    preview_parse_task: Option<Task<()>>,
    preview_parse_pending: Option<(PathBuf, u64)>,
}

impl EditorView {
    pub fn new_with_font_size(font_size: f32, cx: &mut Context<Self>) -> Self {
        let (lsp_event_tx, lsp_event_rx) = crossbeam_channel::unbounded();
        // Own background work for the entity's lifetime, not its render passes.
        let cursor_blink = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(550))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        if this.tabs.is_empty() || this.active_tab_is_image() {
                            return;
                        }
                        this.cursor_visible = !this.cursor_visible;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let lsp_event_pump = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        if this.drain_lsp_events() {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            workspace_subscriptions: Vec::new(),
            tabs: Vec::new(),
            active_tab: 0,
            open_generation: 0,
            scroll_handle: UniformListScrollHandle::new(),
            cursor_visible: true,
            _cursor_blink: cursor_blink,
            selection_anchor: None,
            content_bounds: None,
            pending_source_scroll: None,
            focus_handle: cx.focus_handle(),
            input_blur_subscription: None,
            metrics: EditorMetrics::from_terminal_font_size(font_size),
            lsp_clients: HashMap::new(),
            lsp_diagnostics: HashMap::new(),
            lsp_event_tx,
            lsp_event_rx,
            _lsp_event_pump: lsp_event_pump,
            lsp_change_generations: HashMap::new(),
            lsp_change_debounce_tasks: HashMap::new(),
            close_prompt_pending: false,
            view_id: NEXT_EDITOR_VIEW_ID.fetch_add(1, Ordering::Relaxed),
            preview_scroll_handle: ScrollHandle::new(),
            file_tab_scroll_handle: ScrollHandle::new(),
            file_tab_close_run: Default::default(),
            file_tab_reveal_pending: false,
            preview_parse_generation: 0,
            preview_parse_task: None,
            preview_parse_pending: None,
        }
    }

    pub fn set_font_size(&mut self, font_size: f32, cx: &mut Context<Self>) {
        let metrics = EditorMetrics::from_terminal_font_size(font_size);
        if self.metrics == metrics {
            return;
        }
        self.metrics = metrics;
        cx.notify();
    }

    /// Load a file from disk into the editor pane. If the file is already open,
    /// it becomes the active editor tab; otherwise a new editor tab is appended.
    pub fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_file_at(path, None, cx);
    }

    pub fn open_file_at(
        &mut self,
        path: PathBuf,
        position: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) {
        self.open_file_at_with_mode(path, position, FileOpenMode::Kept, cx);
    }

    /// File-browser navigation reuses the unkept tab; explicit opens stay permanent.
    pub fn open_temporary_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_file_at_with_mode(path, None, FileOpenMode::Temporary, cx);
    }

    fn open_file_at_with_mode(
        &mut self,
        path: PathBuf,
        position: Option<(usize, usize)>,
        mode: FileOpenMode,
        cx: &mut Context<Self>,
    ) {
        let temporary = mode == FileOpenMode::Temporary;
        self.open_generation = self.open_generation.wrapping_add(1);
        let generation = self.open_generation;
        if let Some(index) = self.tabs.iter().position(|tab| {
            tab.path == path || tab.path.canonicalize().ok().as_ref() == Some(&path)
        }) {
            if !temporary {
                self.tabs[index].temporary = false;
            }
            if let Some(tab) = self.active_tab_mut() {
                tab.buffer.unmark_input();
            }
            self.active_tab = index;
            self.file_tab_reveal_pending = true;
            self.scroll_handle = UniformListScrollHandle::new();
            self.reveal_source_position(position);
            cx.emit(ActiveFileChanged);
            cx.notify();
            return;
        }

        // Images open in a read-only viewer: no text read, no LSP, no save.
        // GPUI's `img` element loads the file lazily through the asset cache,
        // so the tab can be created synchronously. Files over
        // `IMAGE_SIZE_LIMIT`, or images whose headers declare too many pixels,
        // are refused up front so GPUI never decodes a huge RGBA buffer.
        if editor_syntax::is_image_path(&path) {
            let apply = if temporary {
                let metadata = ImageMetadata::inspect(&path);
                self.open_temporary_tab(EditorTab::image(path, metadata))
            } else {
                self.open_file_from_image_with_activation(path, true)
            };
            if apply.active_file_changed {
                cx.emit(ActiveFileChanged);
            }
            cx.notify();
            return;
        }

        cx.spawn(async move |this, cx| {
            let path_for_read = path.clone();
            let content = cx
                .background_executor()
                .spawn(async move { std::fs::read_to_string(&path_for_read) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let activate = this.open_generation == generation;
                // Superseded browser clicks must not leave background tabs behind.
                if temporary && !activate {
                    return;
                }
                match content {
                    Ok(content) => {
                        let apply = if temporary {
                            this.open_temporary_tab(EditorTab::new(
                                path.clone(),
                                EditorBuffer::from_text(content),
                            ))
                        } else {
                            this.open_file_from_content_with_activation(
                                path.clone(),
                                content,
                                activate,
                            )
                        };
                        this.ensure_lsp_for_path(&path);
                        if activate {
                            this.reveal_source_position(position);
                        }
                        if apply.active_file_changed {
                            cx.emit(ActiveFileChanged);
                        }
                    }
                    Err(error) => {
                        let apply = if temporary {
                            this.open_temporary_tab(EditorTab::read_error(path.clone(), error))
                        } else {
                            this.open_file_read_error_with_activation(path.clone(), error, activate)
                        };
                        if apply.active_file_changed {
                            cx.emit(ActiveFileChanged);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn reveal_source_position(&mut self, position: Option<(usize, usize)>) {
        let Some((line, column)) = position else {
            return;
        };
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if tab.kind == EditorTabKind::Image {
            return;
        }
        tab.preview = false;
        let row = line
            .saturating_sub(1)
            .min(tab.buffer.lines().len().saturating_sub(1));
        let text = &tab.buffer.lines()[row];
        let byte = Self::byte_offset_for_visual_column(text, column.saturating_sub(1));
        self.set_cursor(row, byte);
        // The first content layout may not exist yet. Retry once after the
        // actual viewport has been measured, including horizontal scrolling.
        self.pending_source_scroll = Some(self.open_generation);
    }

    fn open_file_from_content_with_activation(
        &mut self,
        path: PathBuf,
        content: String,
        activate: bool,
    ) -> LoadedFileApply {
        let apply = Self::apply_loaded_file_tab(
            &mut self.tabs,
            &mut self.active_tab,
            path,
            activate,
            false,
            FileOpenMode::Kept,
            |path| EditorTab::new(path, EditorBuffer::from_text(content)),
        );
        if apply.activated {
            self.file_tab_reveal_pending = true;
            self.scroll_handle = UniformListScrollHandle::new();
        }
        apply
    }

    fn open_file_from_image_with_activation(
        &mut self,
        path: PathBuf,
        activate: bool,
    ) -> LoadedFileApply {
        let metadata = ImageMetadata::inspect(&path);
        let apply = Self::apply_loaded_file_tab(
            &mut self.tabs,
            &mut self.active_tab,
            path,
            activate,
            false,
            FileOpenMode::Kept,
            |path| EditorTab::image(path, metadata),
        );
        if apply.activated {
            self.file_tab_reveal_pending = true;
            self.scroll_handle = UniformListScrollHandle::new();
        }
        apply
    }

    fn open_file_read_error_with_activation(
        &mut self,
        path: PathBuf,
        error: std::io::Error,
        activate: bool,
    ) -> LoadedFileApply {
        let apply = Self::apply_loaded_file_tab(
            &mut self.tabs,
            &mut self.active_tab,
            path,
            activate,
            activate,
            FileOpenMode::Kept,
            |path| EditorTab::read_error(path, error),
        );
        if apply.activated {
            self.file_tab_reveal_pending = true;
            self.scroll_handle = UniformListScrollHandle::new();
        }
        apply
    }

    fn open_temporary_tab(&mut self, tab: EditorTab) -> LoadedFileApply {
        let replaced_path = self
            .tabs
            .iter()
            .find(|tab| tab.temporary && !tab.buffer.is_dirty())
            .map(|tab| tab.path.clone());
        let apply = Self::apply_loaded_file_tab(
            &mut self.tabs,
            &mut self.active_tab,
            tab.path.clone(),
            true,
            false,
            FileOpenMode::Temporary,
            |_| tab,
        );
        if let Some(path) = replaced_path
            && !self.tabs.iter().any(|tab| tab.path == path)
        {
            self.forget_file(&path);
        }
        if apply.activated {
            self.file_tab_reveal_pending = true;
            self.scroll_handle = UniformListScrollHandle::new();
            self.preview_scroll_handle = ScrollHandle::new();
            self.selection_anchor = None;
            self.pending_source_scroll = None;
            // A later reopen of the same path must not accept an old Markdown parse.
            self.preview_parse_generation = self.preview_parse_generation.wrapping_add(1);
            self.preview_parse_task = None;
            self.preview_parse_pending = None;
        }
        apply
    }

    fn forget_file(&mut self, path: &Path) {
        self.lsp_clients.remove(path);
        self.lsp_diagnostics.remove(path);
        self.lsp_change_generations.remove(path);
        self.lsp_change_debounce_tasks.remove(path);
    }

    pub fn is_temporary_tab(&self, index: usize) -> bool {
        self.tabs
            .get(index)
            .is_some_and(|tab| tab.temporary && !tab.buffer.is_dirty())
    }

    pub fn keep_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.temporary = false;
            cx.notify();
        }
    }

    fn apply_loaded_file_tab(
        tabs: &mut Vec<EditorTab>,
        active_tab: &mut usize,
        path: PathBuf,
        activate: bool,
        replace_existing: bool,
        mode: FileOpenMode,
        make_tab: impl FnOnce(PathBuf) -> EditorTab,
    ) -> LoadedFileApply {
        if activate && let Some(tab) = tabs.get_mut(*active_tab) {
            tab.buffer.unmark_input();
        }
        let old_active_path = tabs.get(*active_tab).map(|tab| tab.path.clone());
        let mut activated = false;

        if let Some(index) = tabs.iter().position(|tab| tab.path == path) {
            if replace_existing {
                tabs[index] = make_tab(path);
                tabs[index].temporary = mode == FileOpenMode::Temporary;
            } else if mode == FileOpenMode::Kept {
                // A permanent read may finish after a newer temporary read of
                // this path. Keep the retained buffer rather than replacing it.
                tabs[index].temporary = false;
            }
            if activate {
                *active_tab = index;
                activated = true;
            }
        } else {
            let mut tab = make_tab(path);
            tab.temporary = mode == FileOpenMode::Temporary;
            let index = if tab.temporary {
                tabs.iter()
                    .position(|tab| tab.temporary && !tab.buffer.is_dirty())
            } else {
                None
            };
            let index = if let Some(index) = index {
                tabs[index] = tab;
                index
            } else {
                let index = tabs.len();
                tabs.push(tab);
                index
            };
            if activate || old_active_path.is_none() {
                *active_tab = index;
                activated = true;
            }
        }

        LoadedFileApply {
            activated,
            active_file_changed: old_active_path
                != tabs.get(*active_tab).map(|tab| tab.path.clone()),
        }
    }

    /// Open dropped external paths. Only image files open in the editor —
    /// non-image drops keep their existing behavior (the editor ignores them;
    /// only the terminal pane consumes them, as shell-escaped paths). Returns
    /// true when at least one image was opened so the caller can focus.
    fn open_dropped_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) -> bool {
        let mut opened_any = false;
        for path in paths {
            if editor_syntax::is_image_path(path) {
                self.open_file(path.clone(), cx);
                opened_any = true;
            }
        }
        opened_any
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub fn tab_summaries(&self) -> Vec<(String, bool)> {
        self.tabs
            .iter()
            .map(|tab| {
                let name = tab
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| tab.path.display().to_string());
                (name, tab.buffer.is_dirty())
            })
            .collect()
    }

    pub fn active_tab_index(&self) -> usize {
        self.active_tab
    }

    pub fn preview_available(&self) -> bool {
        self.active_tab_ref().is_some_and(|tab| {
            tab.kind != EditorTabKind::Image
                && editor_syntax::language_for_path(&tab.path) == Some("markdown")
        })
    }

    pub fn active_path(&self) -> Option<&Path> {
        self.active_tab_ref().map(|tab| tab.path.as_path())
    }

    pub fn file_tab_scroll_handle(&self) -> &ScrollHandle {
        &self.file_tab_scroll_handle
    }

    pub(crate) fn skip_file_tab_reveal(&mut self) {
        self.file_tab_reveal_pending = false;
    }

    pub fn reveal_active_file_tab_after_layout(&mut self, cx: &mut Context<Self>) {
        if self.file_tab_reveal_pending {
            self.file_tab_reveal_pending = false;
            // The first prepaint initializes the handle's viewport and overflow.
            // Reveal on the next frame, without resetting manually scrolled tabs.
            self.file_tab_scroll_handle.scroll_to_item(self.active_tab);
            cx.notify();
        }
    }

    pub fn activate_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        // Reselecting the current tab is also an explicit navigation choice.
        self.open_generation = self.open_generation.wrapping_add(1);
        if self.active_tab != index {
            if let Some(tab) = self.active_tab_mut() {
                tab.buffer.unmark_input();
            }
            self.active_tab = index;
            self.file_tab_reveal_pending = true;
            self.scroll_handle = UniformListScrollHandle::new();
            self.preview_scroll_handle = ScrollHandle::new();
            if let Some(path) = self.active_path().map(Path::to_path_buf) {
                self.ensure_lsp_for_path(&path);
            }
        }
    }

    pub fn preview_active(&self) -> bool {
        self.tabs
            .get(self.active_tab)
            .is_some_and(|tab| tab.preview)
    }

    fn preview_toggle_target(path: &Path, preview: bool) -> Option<bool> {
        (editor_syntax::language_for_path(path) == Some("markdown")).then_some(!preview)
    }

    fn preview_parse_plan(
        tab: &EditorTab,
        pending: Option<(&Path, u64)>,
    ) -> Option<(PathBuf, u64, String)> {
        let revision = tab.buffer.revision();
        let cache_current = tab
            .preview_cache
            .as_ref()
            .is_some_and(|(cached, _)| *cached == revision);
        if cache_current {
            return None;
        }
        if pending.is_some_and(|(pending_path, pending_revision)| {
            pending_path == tab.path && pending_revision == revision
        }) {
            return None;
        }
        Some((tab.path.clone(), revision, tab.buffer.text()))
    }

    fn begin_preview_parse_for_tabs(
        tabs: &[EditorTab],
        tab_index: usize,
        pending: &mut Option<(PathBuf, u64)>,
        generation: &mut u64,
    ) -> Option<PreviewParseRequest> {
        let tab = tabs.get(tab_index)?;
        let pending_ref = pending
            .as_ref()
            .map(|(path, revision)| (path.as_path(), *revision));
        let (path, revision, text) = Self::preview_parse_plan(tab, pending_ref)?;
        *generation = generation.wrapping_add(1);
        let request_generation = *generation;
        *pending = Some((path.clone(), revision));
        Some(PreviewParseRequest {
            path,
            revision,
            generation: request_generation,
            text,
        })
    }

    fn begin_preview_parse(&mut self, tab_index: usize) -> Option<PreviewParseRequest> {
        Self::begin_preview_parse_for_tabs(
            &self.tabs,
            tab_index,
            &mut self.preview_parse_pending,
            &mut self.preview_parse_generation,
        )
    }

    fn apply_preview_parse_result_to_tabs(
        tabs: &mut [EditorTab],
        pending: &mut Option<(PathBuf, u64)>,
        current_generation: u64,
        path: &Path,
        revision: u64,
        result_generation: u64,
        parsed: ParsedChatMarkdown,
    ) -> bool {
        if current_generation != result_generation {
            return false;
        }
        *pending = None;
        let Some(tab) = tabs.iter_mut().find(|tab| tab.path == path) else {
            return false;
        };
        if tab.buffer.revision() != revision {
            return false;
        }
        // Parsed markdown carries gpui text-geometry handles: main-thread
        // only, and this cache never leaves the UI thread.
        #[allow(clippy::arc_with_non_send_sync)]
        let cached = Arc::new(parsed);
        tab.preview_cache = Some((revision, cached));
        true
    }

    fn apply_preview_parse_result(
        &mut self,
        path: &Path,
        revision: u64,
        generation: u64,
        parsed: ParsedChatMarkdown,
    ) -> bool {
        Self::apply_preview_parse_result_to_tabs(
            &mut self.tabs,
            &mut self.preview_parse_pending,
            self.preview_parse_generation,
            path,
            revision,
            generation,
            parsed,
        )
    }

    /// Toggle the rendered markdown preview for the active tab. Only markdown
    /// files can be previewed; other languages ignore the toggle.
    pub fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(preview) = Self::preview_toggle_target(&tab.path, tab.preview) else {
            return;
        };
        let tab = &mut self.tabs[self.active_tab];
        tab.buffer.unmark_input();
        tab.preview = preview;
        self.preview_scroll_handle = ScrollHandle::new();
        if preview {
            self.schedule_preview_parse(self.active_tab, cx);
        }
        cx.notify();
    }

    /// Reparse the tab's markdown after a debounce, unless the cached parse
    /// already matches the buffer revision. Results are keyed by tab path (not
    /// index, which shifts on close), and an in-flight parse for the same
    /// tab+revision is not restarted by unrelated renders.
    fn schedule_preview_parse(&mut self, tab_index: usize, cx: &mut Context<Self>) {
        let Some(request) = self.begin_preview_parse(tab_index) else {
            return;
        };
        let path = request.path;
        let revision = request.revision;
        let generation = request.generation;
        let text = request.text;
        self.preview_parse_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(PREVIEW_PARSE_DEBOUNCE_MS))
                .await;
            // ParsedChatMarkdown is Send but not Sync (RefCell render caches),
            // so parse on the background executor and wrap in Arc back on the
            // main thread.
            let parsed = cx
                .background_executor()
                .spawn(async move { ParsedChatMarkdown::parse(&text) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.apply_preview_parse_result(&path, revision, generation, parsed) {
                    cx.notify();
                }
            });
        }));
    }

    pub fn activate_tab_and_emit(&mut self, index: usize, cx: &mut Context<Self>) {
        self.activate_tab(index);
        if self.active_path().is_some() {
            cx.emit(ActiveFileChanged);
        }
        cx.notify();
    }

    pub(crate) fn close_prompt_pending(&self) -> bool {
        self.close_prompt_pending
    }

    /// The workspace handles a synchronously emptied pane itself. A deferred
    /// close uses EditorEmptied, just like the file tab's close button.
    pub fn close_active_tab(
        &mut self,
        restore_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let empty = self.tabs.is_empty() || self.request_close_tab(self.active_tab, window, cx);
        // The prompt owns keyboard focus until it restores the prior target.
        if restore_focus && !empty && !self.close_prompt_pending && !window.has_active_prompt() {
            self.focus_handle.focus(window, cx);
        }
        empty
    }

    pub fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.request_close_tab(index, window, cx) {
            cx.emit(EditorEmptied);
        }
    }

    fn request_close_tab(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tab) = self.tabs.get(index) else {
            return false;
        };
        if self.close_prompt_pending || window.has_active_prompt() {
            return false;
        }
        if !tab.buffer.is_dirty() {
            return self.remove_tab(index, cx);
        }

        let path = tab.path.clone();
        let revision = tab.buffer.revision();
        let generation = self.open_generation;
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to “{name}” before closing?"),
            Some(&path.to_string_lossy()),
            &["Save", "Don't Save", "Cancel"],
            cx,
        );
        self.close_prompt_pending = true;
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await.ok();
            let result = this.update(cx, |editor, cx| -> std::io::Result<()> {
                editor.close_prompt_pending = false;
                // A late answer must never affect another tab or a newer edit.
                if editor.open_generation != generation
                    || !editor.tabs.get(index).is_some_and(|tab| {
                        tab.path == path
                            && tab.buffer.revision() == revision
                            && tab.buffer.is_dirty()
                    })
                {
                    return Ok(());
                }
                match answer {
                    Some(0) => {
                        if editor.save_tab(index)?.is_none() {
                            return Ok(());
                        }
                    }
                    Some(1) => {}
                    _ => return Ok(()),
                }
                if editor.remove_tab(index, cx) {
                    cx.emit(EditorEmptied);
                }
                Ok(())
            });
            if let Ok(Err(error)) = result {
                let _ = cx.update(|window, cx| {
                    drop(window.prompt(
                        PromptLevel::Critical,
                        "Could not save file",
                        Some(&format!("{}\n{error}", path.display())),
                        &["OK"],
                        cx,
                    ));
                });
            }
        })
        .detach();
        false
    }

    fn remove_tab(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.open_generation = self.open_generation.wrapping_add(1);
        let closed_path = self.tabs.remove(index).path;
        self.forget_file(&closed_path);
        // Removing a background tab only shifts the active file's index.
        if index != self.active_tab {
            if index < self.active_tab {
                self.active_tab -= 1;
            }
            return false;
        }
        self.scroll_handle = UniformListScrollHandle::new();
        self.preview_scroll_handle = ScrollHandle::new();
        if self.tabs.is_empty() {
            self.active_tab = 0;
            return true;
        }
        self.active_tab = self.active_tab.min(self.tabs.len() - 1);
        self.file_tab_reveal_pending = true;
        cx.emit(ActiveFileChanged);
        false
    }

    #[cfg(test)]
    fn position_for_content_point_for_test(point: gpui::Point<gpui::Pixels>) -> CursorPosition {
        Self::position_for_content_point_with_metrics(
            point,
            gpui::point(px(0.0), px(0.0)),
            usize::MAX,
            EditorMetrics::from_terminal_font_size(EDITOR_FONT_SIZE),
        )
    }

    #[cfg(test)]
    fn position_for_content_point_in_line_for_test(
        point: gpui::Point<gpui::Pixels>,
        line: &str,
    ) -> CursorPosition {
        let metrics = EditorMetrics::from_terminal_font_size(EDITOR_FONT_SIZE);
        let scroll_offset = gpui::point(px(0.0), px(0.0));
        let row = Self::row_for_content_point_with_metrics(point, scroll_offset, metrics);
        let visual_col = Self::visual_column_for_content_point_with_metrics(
            point,
            scroll_offset,
            line.chars().count(),
            metrics,
        );
        CursorPosition::new(row, Self::byte_offset_for_visual_column(line, visual_col))
    }

    fn position_for_window_point(
        &self,
        point: Point<Pixels>,
        window: &Window,
        cx: &App,
    ) -> CursorPosition {
        let local = if let Some(bounds) = self.content_bounds {
            point - bounds.origin
        } else {
            point
        };
        let fallback = self.position_for_content_point(local);
        let Some(line) = self.shape_input_line(fallback.row, window, cx) else {
            return fallback;
        };
        let x = local.x - self.scroll_handle.offset().x - px(ROW_TEXT_LEFT);
        CursorPosition::new(fallback.row, line.closest_index_for_x(x))
    }

    fn position_for_content_point(&self, point: Point<Pixels>) -> CursorPosition {
        let scroll_offset = self.scroll_handle.offset();
        let row = Self::row_for_content_point_with_metrics(point, scroll_offset, self.metrics);
        let line_text = self
            .active_tab_ref()
            .and_then(|tab| tab.buffer.lines().get(row).map(String::as_str))
            .unwrap_or("");
        let max_visual_col = line_text.chars().count();
        let visual_col = Self::visual_column_for_content_point_with_metrics(
            point,
            scroll_offset,
            max_visual_col,
            self.metrics,
        );
        CursorPosition::new(
            row,
            Self::byte_offset_for_visual_column(line_text, visual_col),
        )
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn position_for_content_point_with_scroll(
        point: Point<Pixels>,
        scroll_offset: Point<Pixels>,
        max_col: usize,
    ) -> CursorPosition {
        Self::position_for_content_point_with_metrics(
            point,
            scroll_offset,
            max_col,
            EditorMetrics::from_terminal_font_size(EDITOR_FONT_SIZE),
        )
    }

    fn position_for_content_point_with_metrics(
        point: Point<Pixels>,
        scroll_offset: Point<Pixels>,
        max_col: usize,
        metrics: EditorMetrics,
    ) -> CursorPosition {
        let row = Self::row_for_content_point_with_metrics(point, scroll_offset, metrics);
        let column = Self::visual_column_for_content_point_with_metrics(
            point,
            scroll_offset,
            max_col,
            metrics,
        );
        CursorPosition::new(row, column)
    }

    fn visual_column_for_content_point_with_metrics(
        point: Point<Pixels>,
        scroll_offset: Point<Pixels>,
        max_col: usize,
        metrics: EditorMetrics,
    ) -> usize {
        let clicked_x = f32::from(point.x).max(0.0);
        let scroll_x = f32::from(scroll_offset.x);
        let text_x = (clicked_x - scroll_x - ROW_TEXT_LEFT).max(0.0);
        let column = ((text_x / metrics.char_width) + 0.0001).floor() as usize;
        column.min(max_col)
    }

    fn row_for_content_point_with_metrics(
        point: Point<Pixels>,
        scroll_offset: Point<Pixels>,
        metrics: EditorMetrics,
    ) -> usize {
        ((f32::from(point.y) - f32::from(scroll_offset.y)).max(0.0) / metrics.line_height).floor()
            as usize
    }

    #[cfg(test)]
    fn selection_rect_for_line(
        line_index: usize,
        line_len: usize,
        selection: Option<(CursorPosition, CursorPosition)>,
    ) -> Option<(f32, f32)> {
        let (start, end) = selection?;
        if line_index < start.row || line_index > end.row {
            return None;
        }
        let start_col = if line_index == start.row {
            start.column.min(line_len)
        } else {
            0
        };
        let end_col = if line_index == end.row {
            end.column.min(line_len)
        } else {
            line_len
        };
        (end_col > start_col).then_some((
            ROW_TEXT_LEFT + start_col as f32 * CHAR_WIDTH,
            (end_col - start_col) as f32 * CHAR_WIDTH,
        ))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn row_min_width_for_visual_columns(columns: usize) -> f32 {
        ROW_TEXT_LEFT + columns as f32 * CHAR_WIDTH + CHAR_WIDTH
    }

    fn row_min_width_for_visual_columns_with_metrics(
        columns: usize,
        metrics: EditorMetrics,
    ) -> f32 {
        ROW_TEXT_LEFT + columns as f32 * metrics.char_width + metrics.char_width
    }

    fn visual_columns_for_line(line: &str) -> usize {
        line.chars().count()
    }

    fn utf16_column_to_visual_column(line: &str, utf16_column: usize) -> usize {
        let mut consumed_utf16 = 0;
        for (visual_column, ch) in line.chars().enumerate() {
            let next_utf16 = consumed_utf16 + ch.len_utf16();
            if utf16_column < next_utf16 {
                return visual_column;
            }
            consumed_utf16 = next_utf16;
        }
        line.chars().count()
    }

    fn byte_offset_for_visual_column(line: &str, visual_column: usize) -> usize {
        line.char_indices()
            .nth(visual_column)
            .map(|(offset, _)| offset)
            .unwrap_or(line.len())
    }

    fn visual_column_for_byte_offset(line: &str, byte_offset: usize) -> usize {
        let mut byte_offset = byte_offset.min(line.len());
        while byte_offset > 0 && !line.is_char_boundary(byte_offset) {
            byte_offset -= 1;
        }
        line[..byte_offset].chars().count()
    }

    pub fn mouse_down(&mut self, event: &MouseDownEvent, window: &Window, cx: &App) {
        if event.button != MouseButton::Left {
            return;
        }
        let position = self.position_for_window_point(event.position, window, cx);
        if Self::should_select_word_on_mouse_down(event) {
            self.select_word_at(position.row, position.column);
            self.selection_anchor = None;
            return;
        }
        if event.modifiers.shift {
            let anchor = self.selection_anchor.unwrap_or_else(|| {
                self.active_tab_ref()
                    .map(|tab| tab.buffer.cursor())
                    .unwrap_or(position)
            });
            self.set_selection(anchor, position);
            self.selection_anchor = Some(anchor);
        } else {
            self.set_cursor(position.row, position.column);
            self.selection_anchor = Some(position);
        }
    }

    pub fn mouse_drag(&mut self, event: &MouseMoveEvent, window: &Window, cx: &App) {
        if !Self::should_extend_mouse_selection(event) {
            self.selection_anchor = None;
            return;
        }
        let Some(anchor) = self.selection_anchor else {
            return;
        };
        let position = self.position_for_window_point(event.position, window, cx);
        self.set_selection(anchor, position);
    }

    pub fn mouse_up(&mut self, _event: &MouseUpEvent) {
        self.selection_anchor = None;
    }

    fn should_extend_mouse_selection(event: &MouseMoveEvent) -> bool {
        event.dragging()
    }

    fn should_select_word_on_mouse_down(event: &MouseDownEvent) -> bool {
        event.button == MouseButton::Left && event.click_count == 2 && !event.modifiers.shift
    }

    fn update_content_bounds(&mut self, bounds: Bounds<Pixels>) -> bool {
        self.content_bounds = Some(bounds);
        if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
            return false;
        }
        if self.pending_source_scroll.take() == Some(self.open_generation) {
            self.scroll_cursor_into_view();
            return true;
        }
        false
    }

    fn point_hits_scrollbar(&self, point: Point<Pixels>) -> bool {
        let Some(bounds) = self.content_bounds else {
            return false;
        };
        Self::point_hits_scrollbar_in_bounds(bounds, point)
    }

    fn point_in_content_bounds(&self, point: Point<Pixels>) -> bool {
        Self::point_in_optional_bounds(self.content_bounds, point)
    }

    fn point_in_optional_bounds(bounds: Option<Bounds<Pixels>>, point: Point<Pixels>) -> bool {
        bounds.is_some_and(|bounds| bounds.contains(&point))
    }

    fn point_hits_scrollbar_in_bounds(bounds: Bounds<Pixels>, point: Point<Pixels>) -> bool {
        if !bounds.contains(&point) {
            return false;
        }
        let local_x = f32::from(point.x - bounds.origin.x);
        let local_y = f32::from(point.y - bounds.origin.y);
        local_x >= f32::from(bounds.size.width) - SCROLLBAR_HITBOX_SIZE
            || local_y >= f32::from(bounds.size.height) - SCROLLBAR_HITBOX_SIZE
    }

    fn scroll_x_for_cursor(
        cursor_x: f32,
        viewport_width: f32,
        content_width: f32,
        current_offset_x: f32,
    ) -> f32 {
        let max_scroll_left = (content_width - viewport_width).max(0.0);
        let current_left = (-current_offset_x).clamp(0.0, max_scroll_left);
        let current_right = current_left + viewport_width;
        let target_left = if cursor_x < current_left + CURSOR_SCROLL_PADDING {
            (cursor_x - CURSOR_SCROLL_PADDING).max(0.0)
        } else if cursor_x > current_right - CURSOR_SCROLL_PADDING {
            (cursor_x - viewport_width + CURSOR_SCROLL_PADDING).max(0.0)
        } else {
            current_left
        }
        .clamp(0.0, max_scroll_left);

        -target_left
    }

    fn widest_row_min_width(&self) -> f32 {
        let widest_columns = self
            .active_tab_ref()
            .and_then(|tab| {
                tab.buffer
                    .lines()
                    .iter()
                    .map(|line| unicode_width::UnicodeWidthStr::width(line.as_str()))
                    .max()
            })
            .unwrap_or(0);
        Self::row_min_width_for_visual_columns_with_metrics(widest_columns, self.metrics)
    }

    fn cursor_visual_x(&self) -> Option<f32> {
        let tab = self.active_tab_ref()?;
        let cursor = tab.buffer.cursor();
        let line = tab.buffer.lines().get(cursor.row)?;
        let columns = unicode_width::UnicodeWidthStr::width(&line[..cursor.column]);
        Some(ROW_TEXT_LEFT + columns as f32 * self.metrics.char_width)
    }

    fn scroll_cursor_into_view(&mut self) {
        let Some(bounds) = self.content_bounds else {
            return;
        };
        let Some(cursor_x) = self.cursor_visual_x() else {
            return;
        };
        let cursor_row = self
            .active_tab_ref()
            .map(|tab| tab.buffer.cursor().row)
            .unwrap_or(0);
        self.scroll_handle
            .scroll_to_item(cursor_row, ScrollStrategy::Nearest);

        let viewport_width = f32::from(bounds.size.width).max(1.0);
        let content_width = self.widest_row_min_width().max(viewport_width);
        let current = self.scroll_handle.offset();
        let next_x = Self::scroll_x_for_cursor(
            cursor_x,
            viewport_width,
            content_width,
            f32::from(current.x),
        );
        self.scroll_handle
            .set_offset(gpui::point(px(next_x), current.y));
    }

    fn active_tab_mut(&mut self) -> Option<&mut EditorTab> {
        self.tabs.get_mut(self.active_tab)
    }

    fn ensure_lsp_for_path(&mut self, path: &Path) {
        if editor_syntax::is_image_path(path) {
            return;
        }
        let path = path.to_path_buf();
        if self.lsp_clients.contains_key(&path) {
            return;
        }
        let Some(text) = self
            .tabs
            .iter()
            .find(|tab| tab.path == path)
            .map(|tab| tab.buffer.text())
        else {
            return;
        };

        match LspClient::start(path.clone(), text, self.lsp_event_tx.clone()) {
            Ok(Some(client)) => {
                log::info!("[editor-lsp] started for {}", path.display());
                self.lsp_clients.insert(path, client);
            }
            Ok(None) => {}
            Err(error) => {
                log::warn!("[editor-lsp] unavailable for {}: {error}", path.display());
            }
        }
    }

    fn notify_lsp_active_did_change(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut()
            && tab.buffer.is_dirty()
        {
            tab.temporary = false;
        }
        let Some(path) = self.active_tab_ref().map(|tab| tab.path.clone()) else {
            return;
        };
        if !self.lsp_clients.contains_key(&path) {
            return;
        }

        let generation = self
            .lsp_change_generations
            .entry(path.clone())
            .and_modify(|generation| *generation = generation.wrapping_add(1))
            .or_insert(1);
        let generation = *generation;

        self.lsp_change_debounce_tasks.insert(
            path.clone(),
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(LSP_DID_CHANGE_DEBOUNCE_MS))
                    .await;
                let _ = this.update(cx, |this, _cx| {
                    if this.lsp_change_generations.get(&path).copied() != Some(generation) {
                        return;
                    }
                    if let Some(text) = this
                        .tabs
                        .iter()
                        .find(|tab| tab.path == path)
                        .map(|tab| tab.buffer.text())
                        && let Some(client) = this.lsp_clients.get(&path)
                    {
                        client.did_change(text);
                    }
                });
            }),
        );
    }

    fn drain_lsp_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.lsp_event_rx.try_recv() {
            match event {
                LspClientEvent::Diagnostics { path, diagnostics } => {
                    self.lsp_diagnostics.insert(path, diagnostics);
                    changed = true;
                }
                LspClientEvent::Log(message) => {
                    log::warn!("[editor-lsp] {message}");
                }
            }
        }
        changed
    }

    pub fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.preview_active() || self.active_tab_is_image() {
            return;
        }
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.insert_text(text);
        }
        self.notify_lsp_active_did_change(cx);
        self.scroll_cursor_into_view();
    }

    pub fn insert_newline(&mut self, cx: &mut Context<Self>) {
        if self.preview_active() || self.active_tab_is_image() {
            return;
        }
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.insert_newline();
        }
        self.notify_lsp_active_did_change(cx);
        self.scroll_cursor_into_view();
    }

    pub fn delete_backward(&mut self, cx: &mut Context<Self>) {
        if self.preview_active() || self.active_tab_is_image() {
            return;
        }
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.delete_backward();
        }
        self.notify_lsp_active_did_change(cx);
        self.scroll_cursor_into_view();
    }

    pub fn delete_forward(&mut self, cx: &mut Context<Self>) {
        if self.preview_active() || self.active_tab_is_image() {
            return;
        }
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.delete_forward();
        }
        self.notify_lsp_active_did_change(cx);
        self.scroll_cursor_into_view();
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        if self.preview_active() || self.active_tab_is_image() {
            return false;
        }
        let undid = self.active_tab_mut().is_some_and(|tab| tab.buffer.undo());
        if undid {
            self.notify_lsp_active_did_change(cx);
            self.scroll_cursor_into_view();
        }
        undid
    }

    pub fn move_left(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_left();
        }
        self.scroll_cursor_into_view();
    }

    pub fn move_right(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_right();
        }
        self.scroll_cursor_into_view();
    }

    pub fn move_up(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_up();
        }
        self.scroll_cursor_into_view();
    }

    pub fn move_down(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_down();
        }
        self.scroll_cursor_into_view();
    }

    pub fn move_home(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_home();
        }
        self.scroll_cursor_into_view();
    }

    pub fn move_end(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_end();
        }
        self.scroll_cursor_into_view();
    }

    pub fn move_line_start(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_home();
        }
        self.scroll_cursor_into_view();
    }

    pub fn move_line_end(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_end();
        }
        self.scroll_cursor_into_view();
    }

    pub fn select_left(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_left_selecting();
        }
        self.scroll_cursor_into_view();
    }

    pub fn select_right(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_right_selecting();
        }
        self.scroll_cursor_into_view();
    }

    pub fn select_up(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_up_selecting();
        }
        self.scroll_cursor_into_view();
    }

    pub fn select_down(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_down_selecting();
        }
        self.scroll_cursor_into_view();
    }

    pub fn select_home(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_home_selecting();
        }
        self.scroll_cursor_into_view();
    }

    pub fn select_end(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.move_end_selecting();
        }
        self.scroll_cursor_into_view();
    }

    pub fn select_all(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.select_all();
        }
        self.scroll_cursor_into_view();
    }

    pub fn save_active(&mut self) -> std::io::Result<Option<PathBuf>> {
        self.save_tab(self.active_tab)
    }

    fn save_tab(&mut self, index: usize) -> std::io::Result<Option<PathBuf>> {
        let Some(tab) = self.tabs.get_mut(index) else {
            return Ok(None);
        };
        if tab.kind == EditorTabKind::Image {
            // Image tabs are read-only and persist nothing.
            return Ok(None);
        }
        if !tab.save_enabled {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("cannot save {}; file failed to load", tab.path.display()),
            ));
        }
        tab.buffer.save_to(&tab.path)?;
        tab.temporary = false;
        Ok(Some(tab.path.clone()))
    }

    pub fn cut_selection(&mut self, cx: &mut Context<Self>) -> Option<String> {
        if self.preview_active() || self.active_tab_is_image() {
            return None;
        }
        let text = self
            .active_tab_mut()
            .and_then(|tab| tab.buffer.cut_selection());
        if text.is_some() {
            self.notify_lsp_active_did_change(cx);
            self.scroll_cursor_into_view();
        }
        text
    }

    pub fn active_tab_ref(&self) -> Option<&EditorTab> {
        self.tabs.get(self.active_tab)
    }

    /// Returns true when the active tab is the read-only image viewer. Image
    /// tabs have no editable text: editing, saving, LSP, and the markdown
    /// preview toggle are all no-ops for them.
    fn active_tab_is_image(&self) -> bool {
        self.tabs
            .get(self.active_tab)
            .is_some_and(|tab| tab.kind == EditorTabKind::Image)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.active_tab_ref()
            .and_then(|tab| tab.buffer.selected_text())
    }

    fn set_cursor(&mut self, row: usize, column: usize) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.set_cursor(row, column);
        }
        self.scroll_cursor_into_view();
    }

    fn set_selection(&mut self, anchor: CursorPosition, cursor: CursorPosition) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.set_selection(anchor, cursor);
        }
        self.scroll_cursor_into_view();
    }

    fn select_word_at(&mut self, row: usize, column: usize) {
        if let Some(tab) = self.active_tab_mut() {
            tab.buffer.select_word_at(row, column);
        }
        self.scroll_cursor_into_view();
    }

    fn diagnostic_color(
        theme: &gpui_component::Theme,
        severity: editor_lsp::DiagnosticSeverity,
    ) -> Hsla {
        match severity {
            editor_lsp::DiagnosticSeverity::Error => theme.danger_foreground,
            editor_lsp::DiagnosticSeverity::Warning => theme.warning_foreground,
            editor_lsp::DiagnosticSeverity::Info => theme.info_foreground,
            editor_lsp::DiagnosticSeverity::Hint => theme.muted_foreground,
        }
    }

    fn row_background_color(background: Hsla, foreground: Hsla, is_current_line: bool) -> Hsla {
        if is_current_line {
            foreground.opacity(0.055)
        } else {
            background
        }
    }
}

impl Focusable for EditorView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let window_id = window.window_handle().window_id();
        if self.input_blur_subscription.as_ref().map(|(id, _)| *id) != Some(window_id) {
            self.input_blur_subscription = Some((
                window_id,
                cx.on_blur(&self.focus_handle, window, |this, _, cx| {
                    for tab in &mut this.tabs {
                        tab.buffer.unmark_input();
                    }
                    cx.notify();
                }),
            ));
        }
        let theme = cx.theme().clone();
        let fg = theme.foreground;
        let bg = theme.background;
        let mono_font = cx.theme().mono_font_family.clone();
        let ui_font = cx.theme().font_family.clone();

        if self.tabs.is_empty() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .map(|view| {
                    #[cfg(target_os = "macos")]
                    {
                        view
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        view.bg(theme.background)
                    }
                })
                .text_color(theme.muted_foreground)
                .font_family(ui_font)
                .child("No file open")
                .into_any_element();
        }

        let active_index = self.active_tab;
        let metrics = self.metrics;
        let active = self.tabs[active_index].render_snapshot(&theme, mono_font.clone(), metrics);
        let diagnostics = self
            .lsp_diagnostics
            .get(&active.path)
            .cloned()
            .unwrap_or_default();
        let lines = active.lines.clone();
        let syntax_runs = active.syntax_runs.clone();
        let line_count = active.line_count;
        let cursor = active.cursor;
        let selection = active.selection;
        let marked = self.tabs[active_index]
            .buffer
            .input_marked_range()
            .map(|range| {
                (
                    self.tabs[active_index].buffer.input_position(range.start),
                    self.tabs[active_index].buffer.input_position(range.end),
                )
            });
        let cursor_visual_column = active
            .lines
            .get(cursor.row)
            .map(|line| Self::visual_column_for_byte_offset(line, cursor.column))
            .unwrap_or(0);
        let cursor_visible = self.cursor_visible;
        let widest_line_index = active.widest_line_index;
        let line_height = px(metrics.line_height);
        let gutter_bg = theme.muted.opacity(0.04);
        let gutter_color = theme.muted_foreground;
        let preview_active = self.preview_active();
        let image_tab = self.tabs[active_index].kind == EditorTabKind::Image;
        if preview_active {
            let cache_stale = match &self.tabs[active_index].preview_cache {
                Some((revision, _)) => *revision != self.tabs[active_index].buffer.revision(),
                None => true,
            };
            if cache_stale {
                self.schedule_preview_parse(active_index, cx);
            }
        }
        let preview_document = if preview_active {
            self.tabs[active_index]
                .preview_cache
                .as_ref()
                .map(|(_, document)| document.clone())
        } else {
            None
        };
        let diagnostic_count = diagnostics.len();
        let diagnostics_label = if diagnostic_count == 0 {
            String::new()
        } else if diagnostic_count == 1 {
            " — 1 issue".to_string()
        } else {
            format!(" — {diagnostic_count} issues")
        };
        let status_detail: SharedString = if image_tab {
            let (size_label, dimensions_label) =
                image_labels(active.image_file_size, active.image_dimensions);
            format!("{size_label} / {dimensions_label}").into()
        } else {
            format!(
                "Ln {}, Col {}{}",
                cursor.row + 1,
                cursor_visual_column + 1,
                diagnostics_label,
            )
            .into()
        };
        let status_path: SharedString = active.path.display().to_string().into();
        let path_tooltip = status_path.clone();
        let status_bar = div()
            .h((crate::ui_scale::ui_px(&theme, 14.0) + px(8.0)).max(px(22.0)))
            .not_italic()
            .font_weight(FontWeight::NORMAL)
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .px(px(12.0))
            .map(|bar| {
                #[cfg(target_os = "macos")]
                {
                    bar
                }
                #[cfg(not(target_os = "macos"))]
                {
                    bar.bg(theme.muted.opacity(0.05))
                }
            })
            .child(
                div()
                    .id(("editor-file-location", self.view_id))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(crate::ui_scale::ui_px(&theme, 10.5))
                    .text_color(theme.muted_foreground)
                    .font_family(ui_font.clone())
                    .tooltip(move |window, cx| Tooltip::new(path_tooltip.clone()).build(window, cx))
                    .child(status_path),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(crate::ui_scale::ui_px(&theme, 10.5))
                    .text_color(theme.muted_foreground)
                    .font_family(ui_font.clone())
                    .child(status_detail),
            );

        let mono_font_list = mono_font.clone();
        let list_theme = theme.clone();
        let list = uniform_list("editor-lines", line_count, move |range, window, _cx| {
            range
                .map(|i| {
                    let line_num: SharedString = format!("{}", i + 1).into();
                    let line_text = lines[i].to_string();
                    let diagnostic =
                        editor_lsp::strongest_diagnostic_for_line(&diagnostics, i).cloned();
                    let diagnostic_color = diagnostic
                        .as_ref()
                        .map(|diagnostic| Self::diagnostic_color(&list_theme, diagnostic.severity));
                    let line_runs = syntax_runs.get(i).cloned().unwrap_or_default();
                    let line_visual_columns = Self::visual_columns_for_line(&line_text);
                    let shaped = Self::shape_line(
                        &line_text,
                        metrics,
                        mono_font_list.clone(),
                        fg.opacity(0.90),
                        window,
                    );
                    let row_min_width = px(ROW_TEXT_LEFT + metrics.char_width) + shaped.width();
                    let selection_for_line = selection.and_then(|(start, end)| {
                        if i < start.row || i > end.row {
                            return None;
                        }
                        let start_col = if i == start.row { start.column } else { 0 };
                        let end_col = if i == end.row {
                            end.column
                        } else {
                            line_text.len()
                        };
                        (end_col > start_col).then_some((start_col, end_col))
                    });
                    let cursor_left = TEXT_IN_CONTENT_LEFT
                        + f32::from(shaped.x_for_index(cursor.column.min(line_text.len())));
                    let text = SharedString::from(line_text.clone());
                    let highlighted_text = StyledText::new(text.clone()).with_runs(line_runs);
                    let mut content = div()
                        .flex_1()
                        .min_w_0()
                        .h(px(metrics.line_height))
                        .relative()
                        .child(
                            div()
                                .absolute()
                                .left(px(TEXT_IN_CONTENT_LEFT))
                                .top(px(0.0))
                                .h(px(metrics.line_height))
                                .flex()
                                .items_center()
                                .text_size(px(metrics.font_size))
                                .text_color(fg.opacity(0.90))
                                .font_family(mono_font_list.clone())
                                .whitespace_nowrap()
                                .child(highlighted_text),
                        );
                    if let Some((start_col, end_col)) = selection_for_line {
                        content =
                            content.child(
                                div()
                                    .absolute()
                                    .left(px(TEXT_IN_CONTENT_LEFT
                                        + f32::from(shaped.x_for_index(start_col))))
                                    .top(px(2.0))
                                    .h(px((metrics.line_height - 4.0).max(1.0)))
                                    .w((shaped.x_for_index(end_col)
                                        - shaped.x_for_index(start_col))
                                    .max(px(1.0)))
                                    .bg(fg.opacity(0.16)),
                            );
                    }
                    if let Some((start, end)) =
                        marked.filter(|(start, end)| i >= start.row && i <= end.row)
                    {
                        let start = if i == start.row { start.column } else { 0 };
                        let end = if i == end.row {
                            end.column
                        } else {
                            line_text.len()
                        };
                        content = content.child(
                            div()
                                .absolute()
                                .left(px(TEXT_IN_CONTENT_LEFT) + shaped.x_for_index(start))
                                .bottom(px(2.0))
                                .h(px(1.0))
                                .w((shaped.x_for_index(end) - shaped.x_for_index(start))
                                    .max(px(1.0)))
                                .bg(fg.opacity(0.65)),
                        );
                    }
                    if i == cursor.row {
                        content = content.child(
                            div()
                                .absolute()
                                .left(px(cursor_left))
                                .top(px(3.0))
                                .w(px(1.5))
                                .h(px((metrics.line_height - 6.0).max(1.0)))
                                .bg(if cursor_visible {
                                    fg.opacity(0.90)
                                } else {
                                    fg.opacity(0.0)
                                }),
                        );
                    }
                    if let (Some(diagnostic), Some(color)) = (diagnostic.as_ref(), diagnostic_color)
                    {
                        let diagnostic_start_col = Self::utf16_column_to_visual_column(
                            &line_text,
                            diagnostic.start_character,
                        );
                        let diagnostic_end_col = Self::utf16_column_to_visual_column(
                            &line_text,
                            diagnostic.end_character,
                        );
                        let start_col = diagnostic_start_col.min(line_visual_columns);
                        let end_col = diagnostic_end_col
                            .max(diagnostic_start_col.saturating_add(1))
                            .min(line_visual_columns.max(start_col + 1));
                        content = content.child(
                            div()
                                .absolute()
                                .left(px(
                                    TEXT_IN_CONTENT_LEFT + start_col as f32 * metrics.char_width
                                ))
                                .bottom(px(2.0))
                                .h(px(1.5))
                                .w(px((end_col - start_col).max(1) as f32 * metrics.char_width))
                                .bg(color.opacity(0.85)),
                        );
                    }
                    let mut gutter = div()
                        .w(px(GUTTER_WIDTH))
                        .flex_shrink_0()
                        .h(px(metrics.line_height))
                        .flex()
                        .items_center()
                        .justify_end()
                        .pr(px(10.0))
                        .relative()
                        .bg(gutter_bg)
                        .child(
                            div()
                                .text_size(px((metrics.font_size - 1.0).max(1.0)))
                                .text_color(diagnostic_color.unwrap_or(gutter_color))
                                .font_family(mono_font_list.clone())
                                .child(line_num),
                        );
                    if let Some(color) = diagnostic_color {
                        gutter = gutter.child(
                            div()
                                .absolute()
                                .left(px(6.0))
                                .top(px(7.0))
                                .size(px(6.0))
                                .rounded_full()
                                .bg(color.opacity(0.78)),
                        );
                    }
                    div()
                        .h(line_height)
                        .w_full()
                        .min_w(row_min_width)
                        .flex()
                        .flex_row()
                        .items_start()
                        .relative()
                        .bg(Self::row_background_color(bg, fg, i == cursor.row))
                        .child(gutter)
                        .child(content)
                })
                .collect()
        })
        .flex_1()
        .min_h_0()
        .with_width_from_item(Some(widest_line_index))
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(&self.scroll_handle);

        let input_view = cx.entity();
        let input_focus = self.focus_handle.clone();
        let input_enabled = !preview_active && !image_tab;
        let list_frame = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(list)
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        if input_enabled {
                            window.handle_input(
                                &input_focus,
                                gpui::ElementInputHandler::new(bounds, input_view.clone()),
                                cx,
                            );
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(Scrollbar::new(&self.scroll_handle).mode(ScrollbarMode::Always));

        let body = if image_tab {
            let path = active.path.clone();
            let bg = theme.background;
            let placeholder_fg = theme.muted_foreground.opacity(0.6);
            let placeholder_font = ui_font.clone();
            let make_placeholder = move |label: SharedString| {
                let label = label.clone();
                let font = placeholder_font.clone();
                move || {
                    div()
                        .font_family(font.clone())
                        .text_size(px(12.0))
                        .text_color(placeholder_fg)
                        .child(label.clone())
                        .into_any_element()
                }
            };
            if self.tabs[active_index].image_too_large {
                // Refuse to decode oversized files: GPUI's `img` element keeps a
                // full-resolution RGBA buffer in memory regardless of display
                // size, so a large file is shown as a hint instead.
                let (size_label, dimensions_label) = image_labels(
                    self.tabs[active_index].image_file_size,
                    self.tabs[active_index].image_dimensions,
                );
                let limit_mb = IMAGE_SIZE_LIMIT / (1024 * 1024);
                let decoded_mb = IMAGE_MAX_DECODED_PIXELS * 4 / (1024 * 1024);
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .bg(bg)
                    .child(
                        div()
                            .font_family(ui_font.clone())
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(fg.opacity(0.85))
                            .child("Image too large"),
                    )
                    .child(
                        div()
                            .font_family(ui_font.clone())
                            .text_size(px(11.0))
                            .text_color(theme.muted_foreground.opacity(0.6))
                            .child(format!(
                                "{size_label} / {dimensions_label}. Limits: {limit_mb} MB on disk or ~{decoded_mb} MB decoded"
                            )),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(bg)
                    .child(
                        img(path)
                            .object_fit(ObjectFit::Contain)
                            .max_w_full()
                            .max_h_full()
                            .with_loading(make_placeholder("Loading image…".into()))
                            .with_fallback(make_placeholder("Failed to load image".into())),
                    )
                    .into_any_element()
            }
        } else if preview_active {
            match preview_document {
                Some(document) => {
                    let base_dir = active
                        .path
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let namespace = format!("editor-preview-{}-{active_index}", self.view_id);
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(editor_preview::render_markdown_preview(
                            &document,
                            &base_dir,
                            &theme,
                            &self.preview_scroll_handle,
                            &namespace,
                        ))
                        .into_any_element()
                }
                None => div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.muted_foreground.opacity(0.6))
                    .child("Rendering preview…")
                    .into_any_element(),
            }
        } else {
            list_frame.into_any_element()
        };

        let view_handle = cx.weak_entity();

        div()
            .size_full()
            .flex()
            .flex_col()
            // The macOS pane owns the rounded fill. Square backgrounds here
            // would cover its lower corners, even with overflow_hidden().
            .map(|view| {
                #[cfg(target_os = "macos")]
                {
                    view
                }
                #[cfg(not(target_os = "macos"))]
                {
                    view.bg(theme.background)
                }
            })
            .cursor(if image_tab {
                CursorStyle::Arrow
            } else {
                CursorStyle::IBeam
            })
            .track_focus(&self.focus_handle)
            .drag_over::<ExternalPaths>(|style, _, _, _| style)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                // Images dropped onto the editor pane open in the viewer;
                // non-image drops are ignored (the terminal pane consumes
                // those, pasting shell-escaped paths). Same pattern as the
                // terminal's drop handler in ghostty_view.rs.
                if this.open_dropped_paths(paths.paths(), cx) {
                    window.focus(&this.focus_handle, cx);
                }
            }))
            .key_context("EditorView")
            .on_children_prepainted(move |bounds_list, window, cx| {
                // Children are [body, status_bar] since the header moved to
                // PaneTree's merged editor bar — body is index 0.
                let Some(bounds) = bounds_list.first().copied() else {
                    return;
                };
                if let Some(view) = view_handle.upgrade()
                    && view.update(cx, |this, _cx| this.update_content_bounds(bounds))
                {
                    window.on_next_frame(move |_window, cx| {
                        view.update(cx, |_this, cx| cx.notify());
                    });
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if this.point_hits_scrollbar(event.position) {
                        return;
                    }
                    if !this.point_in_content_bounds(event.position) {
                        return;
                    }
                    this.focus_handle.focus(window, cx);
                    if this.preview_active() || this.active_tab_is_image() {
                        window.prevent_default();
                        cx.notify();
                        return;
                    }
                    this.mouse_down(event, window, cx);
                    window.prevent_default();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.preview_active()
                    || this.active_tab_is_image()
                    || this.point_hits_scrollbar(event.position)
                    || !this.point_in_content_bounds(event.position)
                {
                    return;
                }
                this.mouse_drag(event, window, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    if this.preview_active() || this.active_tab_is_image() {
                        return;
                    }
                    if this.point_hits_scrollbar(event.position) {
                        this.mouse_up(event);
                        return;
                    }
                    let in_content = this.point_in_content_bounds(event.position);
                    this.mouse_up(event);
                    if !in_content {
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(body)
            .child(status_bar)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AppContext as _;
    use std::path::Path;

    #[gpui::test]
    fn temporary_tabs_replace_in_place_and_kept_tabs_survive(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (view, cx) =
            cx.add_window_view(|_, cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update_in(cx, |view, window, cx| {
            view.open_temporary_tab(EditorTab::new(
                "first.txt".into(),
                EditorBuffer::from_text("first"),
            ));
            view.open_file_from_content_with_activation("kept.txt".into(), "kept".into(), true);
            view.lsp_diagnostics.insert("first.txt".into(), Vec::new());
            let parse_generation = view.preview_parse_generation;
            view.preview_parse_pending = Some(("first.txt".into(), 0));
            view.open_temporary_tab(EditorTab::new(
                "second.txt".into(),
                EditorBuffer::from_text("second"),
            ));
            assert_eq!(view.tab_count(), 2);
            assert_eq!(view.active_tab_index(), 0);
            assert_eq!(view.tabs[0].buffer.text(), "second");
            assert!(!view.lsp_diagnostics.contains_key(Path::new("first.txt")));
            assert!(view.preview_parse_pending.is_none());
            assert_ne!(view.preview_parse_generation, parse_generation);
            assert!(view.is_temporary_tab(0));
            view.keep_tab(0, cx);
            view.open_temporary_tab(EditorTab::new(
                "third.txt".into(),
                EditorBuffer::from_text("third"),
            ));
            assert_eq!(view.tab_count(), 3);
            assert_eq!(view.tabs[0].path, PathBuf::from("second.txt"));
            assert!(!view.is_temporary_tab(0));
            assert!(view.is_temporary_tab(2));
            view.close_tab(2, window, cx);
            view.open_temporary_tab(EditorTab::new(
                "fourth.txt".into(),
                EditorBuffer::from_text("fourth"),
            ));
            assert_eq!(view.tab_count(), 3);
            assert_eq!(view.active_tab_index(), 2);
        });
    }

    #[gpui::test]
    fn editing_temporary_tab_keeps_it_even_after_undo(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            view.open_temporary_tab(EditorTab::new(
                "first.txt".into(),
                EditorBuffer::from_text("first"),
            ));
            view.insert_text("edited", cx);
            assert!(!view.is_temporary_tab(0));
            assert!(view.undo(cx));
            assert!(!view.tabs[0].buffer.is_dirty());
            view.open_temporary_tab(EditorTab::new(
                "second.txt".into(),
                EditorBuffer::from_text("second"),
            ));
            assert_eq!(view.tab_count(), 2);
            assert_eq!(view.tabs[0].buffer.text(), "first");
        });
    }

    #[gpui::test]
    fn temporary_open_reuses_kept_file_without_replacing_another_preview(
        cx: &mut gpui::TestAppContext,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.txt");
        let second = dir.path().join("second.txt");
        std::fs::write(&first, "first").unwrap();
        std::fs::write(&second, "second").unwrap();
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| view.open_file(first.clone(), cx));
        cx.run_until_parked();
        view.update(cx, |view, cx| view.open_temporary_file(second.clone(), cx));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.open_temporary_file(first.clone(), cx);
            assert_eq!(view.tab_count(), 2);
            assert_eq!(view.active_tab_index(), 0);
            assert!(!view.is_temporary_tab(0));
            assert!(view.is_temporary_tab(1));
            // Explicit open promotes the existing temporary tab.
            view.open_file(second, cx);
            assert!(!view.is_temporary_tab(1));
        });
    }

    #[gpui::test]
    fn rapid_temporary_opens_discard_stale_reads(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.txt");
        let second = dir.path().join("second.txt");
        std::fs::write(&first, "first").unwrap();
        std::fs::write(&second, "second").unwrap();
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            view.open_temporary_file(first, cx);
            view.open_temporary_file(second.clone(), cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert_eq!(view.tab_count(), 1);
            assert_eq!(view.active_path(), Some(second.as_path()));
            assert!(view.is_temporary_tab(0));
        });
    }

    #[gpui::test]
    fn permanent_read_completion_keeps_an_existing_temporary_tab(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, _cx| {
            // A newer browser selection can finish reading the same path before
            // an earlier permanent open. Keep its existing buffer, but pin it.
            view.open_temporary_tab(EditorTab::new(
                "first.txt".into(),
                EditorBuffer::from_text("newer content"),
            ));
            view.open_file_from_content_with_activation(
                "first.txt".into(),
                "older content".into(),
                false,
            );
            assert!(!view.is_temporary_tab(0));
            assert_eq!(view.tabs[0].buffer.text(), "newer content");
            view.open_temporary_tab(EditorTab::new(
                "second.txt".into(),
                EditorBuffer::from_text("second"),
            ));
            assert_eq!(view.tab_count(), 2);
        });
    }

    #[gpui::test]
    fn reselecting_current_tab_cancels_a_pending_temporary_open(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let second = dir.path().join("second.txt");
        std::fs::write(&second, "second").unwrap();
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            view.open_temporary_tab(EditorTab::new(
                "first.txt".into(),
                EditorBuffer::from_text("first"),
            ));
            view.open_temporary_file(second, cx);
            view.activate_tab_and_emit(0, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert_eq!(view.tab_count(), 1);
            assert_eq!(view.active_path(), Some(Path::new("first.txt")));
            assert_eq!(view.tabs[0].buffer.text(), "first");
        });
    }

    #[gpui::test]
    fn saving_an_unedited_temporary_file_keeps_it(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.txt");
        std::fs::write(&first, "saved content").unwrap();
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, _cx| {
            view.open_temporary_tab(EditorTab::new(
                first.clone(),
                EditorBuffer::from_text("saved content"),
            ));
            assert_eq!(view.save_active().unwrap(), Some(first.clone()));
            view.open_temporary_tab(EditorTab::new(
                dir.path().join("second.txt"),
                EditorBuffer::from_text("second"),
            ));
            assert_eq!(view.tab_count(), 2);
            assert!(!view.is_temporary_tab(0));
            assert!(view.is_temporary_tab(1));
            assert_eq!(std::fs::read_to_string(&first).unwrap(), "saved content");
        });
    }

    #[gpui::test]
    fn temporary_images_and_read_errors_share_the_preview_slot(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            view.open_temporary_file("/tmp/con-preview-image.png".into(), cx)
        });
        view.update(cx, |view, cx| {
            assert_eq!(view.tabs[0].kind, EditorTabKind::Image);
            assert!(view.is_temporary_tab(0));
            view.open_temporary_file("/nonexistent/con-preview-missing.txt".into(), cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert_eq!(view.tab_count(), 1);
            assert!(!view.tabs[0].save_enabled);
            assert!(view.is_temporary_tab(0));
            view.open_temporary_file("/tmp/con-preview-image-2.png".into(), cx);
            assert_eq!(view.tab_count(), 1);
            assert_eq!(view.tabs[0].kind, EditorTabKind::Image);
        });
    }

    #[gpui::test]
    fn tab_summaries_follow_buffer_dirty_state_and_tab_lifecycle(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (view, cx) =
            cx.add_window_view(|_, cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update_in(cx, |view, window, cx| {
            view.tabs = vec![
                EditorTab::new(
                    PathBuf::from("src/main.rs"),
                    EditorBuffer::from_text("fn main() {}"),
                ),
                EditorTab::new(
                    PathBuf::from("docs/notes.md"),
                    EditorBuffer::from_text("# Notes"),
                ),
            ];
            assert_eq!(
                view.tab_summaries(),
                vec![("main.rs".into(), false), ("notes.md".into(), false)]
            );
            view.tabs[1].buffer.insert_text("changed");
            view.activate_tab_and_emit(1, cx);
            assert_eq!(view.active_tab_index(), 1);
            assert_eq!(
                view.tab_summaries(),
                vec![("main.rs".into(), false), ("notes.md".into(), true)]
            );

            view.tabs[1].buffer.undo();
            assert!(!view.tab_summaries()[1].1);
            view.close_tab(1, window, cx);
            assert_eq!(view.active_tab_index(), 0);
            assert_eq!(view.tab_summaries(), vec![("main.rs".into(), false)]);
        });
    }

    #[gpui::test]
    fn dirty_close_keeps_keyboard_focus_in_the_fallback_prompt(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        cx.update(|cx| cx.set_prompt_builder(gpui::fallback_prompt_renderer));
        let (editor, cx) = cx.add_window_view(|window, cx| {
            let mut view = EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx);
            view.open_file_from_content_with_activation("focus.txt".into(), String::new(), true);
            view.insert_text("draft", cx);
            view.focus_handle.focus(window, cx);
            view
        });
        editor.update_in(cx, |view, window, cx| {
            assert!(!view.close_active_tab(true, window, cx));
            assert!(window.has_active_prompt());
            assert!(!view.focus_handle.is_focused(window));
        });
        cx.refresh().unwrap();
        cx.simulate_input("x");
        editor.read_with(cx, |view, _| {
            assert_eq!(view.tabs[0].buffer.text(), "draft")
        });
    }

    #[gpui::test]
    fn dirty_background_close_preserves_active_file_and_scroll(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let background = dir.path().join("run.sh");
        let active = dir.path().join("long.txt");
        std::fs::write(&background, "original").unwrap();
        cx.update(gpui_component::init);
        let (editor, cx) = cx.add_window_view(|_, cx| {
            let mut view = EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx);
            view.open_file_from_content_with_activation(
                background.clone(),
                "original".into(),
                true,
            );
            view.insert_text("edited ", cx);
            view.open_file_from_content_with_activation(active.clone(), "line\n".repeat(300), true);
            view.reveal_source_position(Some((200, 1)));
            view
        });
        cx.refresh().unwrap();
        cx.update(|window, cx| window.simulate_next_frame(cx));
        let offset = editor.read_with(cx, |view, _| view.scroll_handle.offset());
        assert!(offset.y < px(0.0));
        for answer in ["Cancel", "Save"] {
            editor.update_in(cx, |view, window, cx| view.close_tab(0, window, cx));
            assert_eq!(cx.pending_prompt().unwrap().1, background.to_string_lossy());
            cx.simulate_prompt_answer(answer);
            cx.run_until_parked();
            editor.read_with(cx, |view, _| {
                assert_eq!(view.active_path(), Some(active.as_path()));
                assert_eq!(view.scroll_handle.offset(), offset);
            });
        }
        editor.read_with(cx, |view, _| assert_eq!(view.tab_count(), 1));
        assert_eq!(
            std::fs::read_to_string(background).unwrap(),
            "edited original"
        );
        assert!(!active.exists());
    }

    #[gpui::test]
    fn dirty_close_saves_before_signalling_an_empty_editor(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run.sh");
        std::fs::write(&path, "original").unwrap();
        cx.update(gpui_component::init);
        let (editor, cx) =
            cx.add_window_view(|_, cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        let emptied = std::rc::Rc::new(std::cell::Cell::new(0));
        cx.update(|_, cx| {
            let count = emptied.clone();
            cx.subscribe(&editor, move |_, _: &EditorEmptied, _| {
                count.set(count.get() + 1)
            })
            .detach();
        });
        editor.update_in(cx, |view, window, cx| {
            view.open_file_from_content_with_activation(path.clone(), "original".into(), true);
            view.insert_text("edited ", cx);
            assert!(!view.close_active_tab(true, window, cx));
            assert!(!view.close_active_tab(true, window, cx));
        });
        assert_eq!(emptied.get(), 0);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "original");
        cx.simulate_prompt_answer("Save");
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "edited original");
        assert_eq!(emptied.get(), 1);
        editor.read_with(cx, |view, _| assert_eq!(view.tab_count(), 0));
    }

    #[gpui::test]
    fn dirty_close_keeps_new_edits_and_failed_saves(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing/run.sh");
        cx.update(gpui_component::init);
        let (editor, cx) =
            cx.add_window_view(|_, cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        editor.update_in(cx, |view, window, cx| {
            view.open_file_from_content_with_activation(path.clone(), String::new(), true);
            view.insert_text("first", cx);
            view.close_tab(0, window, cx);
            view.insert_text(" second", cx);
        });
        cx.simulate_prompt_answer("Don't Save");
        cx.run_until_parked();
        editor.update_in(cx, |view, window, cx| {
            assert_eq!(view.tab_count(), 1);
            view.close_tab(0, window, cx);
        });
        cx.simulate_prompt_answer("Save");
        cx.run_until_parked();
        assert!(cx.pending_prompt().unwrap().1.contains("run.sh"));
        cx.simulate_prompt_answer("OK");
        editor.read_with(cx, |view, _| {
            assert_eq!(view.tabs[0].buffer.text(), "first second");
            assert!(view.tabs[0].buffer.is_dirty());
        });
        editor.update_in(cx, |view, window, cx| view.close_tab(0, window, cx));
        cx.simulate_prompt_answer("Don't Save");
        cx.run_until_parked();
        editor.read_with(cx, |view, _| assert_eq!(view.tab_count(), 0));
        assert!(!path.exists());
    }

    #[gpui::test]
    fn preview_chrome_follows_active_file_and_excludes_image_tabs(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            assert!(!view.preview_available());
            assert!(!view.preview_active());
            view.tabs = vec![
                EditorTab::new(
                    PathBuf::from("notes.md"),
                    EditorBuffer::from_text("# Notes"),
                ),
                EditorTab::new(
                    PathBuf::from("main.rs"),
                    EditorBuffer::from_text("fn main() {}"),
                ),
            ];
            assert!(view.preview_available());
            view.toggle_preview(cx);
            assert!(view.preview_active());
            view.activate_tab_and_emit(1, cx);
            assert!(!view.preview_available());
            assert!(!view.preview_active());
            view.activate_tab_and_emit(0, cx);
            assert!(view.preview_active());
            view.tabs[0].kind = EditorTabKind::Image;
            assert!(!view.preview_available());
        });
    }

    #[gpui::test]
    fn lsp_events_are_processed_without_rendering(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        let path = PathBuf::from("/tmp/con-unrendered-editor.rs");
        view.update(cx, |view, _| {
            view.lsp_event_tx
                .send(LspClientEvent::Diagnostics {
                    path: path.clone(),
                    diagnostics: Vec::new(),
                })
                .unwrap();
            assert!(!view.lsp_diagnostics.contains_key(&path));
        });
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(120));
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(view.lsp_diagnostics.contains_key(&path));
            assert!(view.lsp_event_rx.is_empty());
        });
    }

    #[test]
    fn preview_toggle_only_applies_to_markdown() {
        assert_eq!(
            EditorView::preview_toggle_target(Path::new("notes.md"), false),
            Some(true)
        );
        assert_eq!(
            EditorView::preview_toggle_target(Path::new("README.markdown"), false),
            Some(true)
        );
        assert_eq!(
            EditorView::preview_toggle_target(Path::new("main.rs"), false),
            None
        );
        assert_eq!(
            EditorView::preview_toggle_target(Path::new("notes.md"), true),
            Some(false)
        );
    }

    #[test]
    #[allow(clippy::arc_with_non_send_sync)] // Match the UI-thread-only production API.
    fn preview_parse_plan_skips_current_cache_and_duplicate_pending() {
        let mut tab = EditorTab::new(
            PathBuf::from("notes.md"),
            EditorBuffer::from_text("# Notes\n\nbody"),
        );
        let revision = tab.buffer.revision();
        assert_eq!(
            EditorView::preview_parse_plan(&tab, None)
                .map(|(path, revision, text)| { (path, revision, text.starts_with("# Notes")) }),
            Some((PathBuf::from("notes.md"), revision, true))
        );

        assert!(
            EditorView::preview_parse_plan(&tab, Some((Path::new("notes.md"), revision))).is_none()
        );

        tab.preview_cache = Some((revision, Arc::new(ParsedChatMarkdown::parse("cached"))));
        assert!(EditorView::preview_parse_plan(&tab, None).is_none());

        tab.buffer.insert_text("!");
        assert!(EditorView::preview_parse_plan(&tab, None).is_some());
    }

    #[test]
    fn preview_parse_result_requires_matching_generation_path_and_revision() {
        let mut tabs = vec![EditorTab::new(
            PathBuf::from("notes.md"),
            EditorBuffer::from_text("# Notes"),
        )];
        let mut generation = 0;
        let mut pending = None;

        let request =
            EditorView::begin_preview_parse_for_tabs(&tabs, 0, &mut pending, &mut generation)
                .expect("parse request");
        assert_eq!(request.path, PathBuf::from("notes.md"));
        assert_eq!(pending, Some((PathBuf::from("notes.md"), request.revision)));
        assert!(
            EditorView::begin_preview_parse_for_tabs(&tabs, 0, &mut pending, &mut generation)
                .is_none()
        );

        assert!(!EditorView::apply_preview_parse_result_to_tabs(
            &mut tabs,
            &mut pending,
            generation,
            Path::new("notes.md"),
            request.revision,
            request.generation.wrapping_add(1),
            ParsedChatMarkdown::parse("wrong generation"),
        ));
        assert!(tabs[0].preview_cache.is_none());
        assert_eq!(pending, Some((PathBuf::from("notes.md"), request.revision)));

        assert!(!EditorView::apply_preview_parse_result_to_tabs(
            &mut tabs,
            &mut pending,
            generation,
            Path::new("other.md"),
            request.revision,
            request.generation,
            ParsedChatMarkdown::parse("wrong path"),
        ));
        assert!(tabs[0].preview_cache.is_none());
        assert!(pending.is_none());

        let request =
            EditorView::begin_preview_parse_for_tabs(&tabs, 0, &mut pending, &mut generation)
                .expect("second parse request");
        tabs[0].buffer.insert_text(" updated");
        assert!(!EditorView::apply_preview_parse_result_to_tabs(
            &mut tabs,
            &mut pending,
            generation,
            Path::new("notes.md"),
            request.revision,
            request.generation,
            ParsedChatMarkdown::parse("stale revision"),
        ));
        assert!(tabs[0].preview_cache.is_none());

        let request =
            EditorView::begin_preview_parse_for_tabs(&tabs, 0, &mut pending, &mut generation)
                .expect("fresh parse request");
        assert!(EditorView::apply_preview_parse_result_to_tabs(
            &mut tabs,
            &mut pending,
            generation,
            Path::new("notes.md"),
            request.revision,
            request.generation,
            ParsedChatMarkdown::parse("# Notes"),
        ));
        assert_eq!(
            tabs[0]
                .preview_cache
                .as_ref()
                .map(|(revision, _)| *revision),
            Some(request.revision)
        );
    }

    #[gpui::test]
    fn preview_mode_guards_edit_operations(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            let apply = view.open_file_from_content_with_activation(
                PathBuf::from("notes.md"),
                "hello".to_string(),
                true,
            );
            assert!(apply.activated);
            view.tabs[0].preview = true;
            view.tabs[0].buffer.select_all();

            view.insert_text("changed", cx);
            view.insert_newline(cx);
            view.delete_backward(cx);
            view.delete_forward(cx);
            assert!(!view.undo(cx));
            assert!(view.cut_selection(cx).is_none());

            assert_eq!(view.tabs[0].buffer.text(), "hello");
            assert_eq!(view.tabs[0].buffer.revision(), 0);
        });
    }

    #[test]
    fn content_point_accounts_for_text_gutter() {
        assert_eq!(
            EditorView::position_for_content_point_for_test(gpui::point(
                px(ROW_TEXT_LEFT),
                px(0.0)
            )),
            CursorPosition::new(0, 0)
        );
        assert_eq!(
            EditorView::position_for_content_point_for_test(gpui::point(
                px(ROW_TEXT_LEFT + CHAR_WIDTH * 3.1),
                px(LINE_HEIGHT * 2.2)
            )),
            CursorPosition::new(2, 3)
        );
    }

    #[test]
    fn mouse_position_and_selection_highlight_share_text_origin() {
        let text_x = px(ROW_TEXT_LEFT + CHAR_WIDTH * 2.0);
        let text_y = px(LINE_HEIGHT * 1.25);
        let position = EditorView::position_for_content_point_for_test(gpui::point(text_x, text_y));
        assert_eq!(position, CursorPosition::new(1, 2));

        let rect = EditorView::selection_rect_for_line(
            1,
            10,
            Some((CursorPosition::new(1, 2), CursorPosition::new(1, 5))),
        );
        assert_eq!(
            rect,
            Some((ROW_TEXT_LEFT + CHAR_WIDTH * 2.0, CHAR_WIDTH * 3.0))
        );
    }

    #[test]
    fn hit_testing_uses_inner_content_coordinates_not_row_coordinates() {
        // Mouse events are converted through `content_bounds`, which is the
        // uniform-list bounds. Each row still contains the line-number gutter,
        // so column 0 begins at ROW_TEXT_LEFT in list-local coordinates.
        assert_eq!(
            EditorView::position_for_content_point_for_test(gpui::point(
                px(ROW_TEXT_LEFT + CHAR_WIDTH * 6.0),
                px(0.0),
            )),
            CursorPosition::new(0, 6)
        );
    }

    #[test]
    fn mouse_column_uses_same_origin_as_rendered_text() {
        // The editor list-local x-coordinate includes the line-number gutter
        // because each row is laid out as `gutter + content`. Column 0 starts
        // where the rendered text/cursor starts: gutter + text inset.
        assert_eq!(
            EditorView::position_for_content_point_for_test(gpui::point(
                px(ROW_TEXT_LEFT + CHAR_WIDTH * 5.4),
                px(0.0),
            )),
            CursorPosition::new(0, 5)
        );
        assert_eq!(
            EditorView::position_for_content_point_for_test(gpui::point(
                px(ROW_TEXT_LEFT + CHAR_WIDTH * 5.6),
                px(0.0),
            )),
            CursorPosition::new(0, 5)
        );
    }

    #[test]
    fn mouse_column_for_utf8_line_returns_byte_offset() {
        let position = EditorView::position_for_content_point_in_line_for_test(
            gpui::point(px(ROW_TEXT_LEFT + CHAR_WIDTH * 1.1), px(0.0)),
            "éx",
        );

        assert_eq!(position, CursorPosition::new(0, "é".len()));
    }

    #[test]
    fn visual_column_and_byte_offset_conversion_handle_utf8() {
        assert_eq!(
            EditorView::visual_column_for_byte_offset("éx", "é".len()),
            1
        );
        assert_eq!(
            EditorView::byte_offset_for_visual_column("éx", 1),
            "é".len()
        );
    }

    #[test]
    fn utf16_diagnostic_columns_convert_to_visual_columns() {
        assert_eq!(EditorView::utf16_column_to_visual_column("a😀b", 0), 0);
        assert_eq!(EditorView::utf16_column_to_visual_column("a😀b", 1), 1);
        assert_eq!(EditorView::utf16_column_to_visual_column("a😀b", 3), 2);
        assert_eq!(EditorView::utf16_column_to_visual_column("a😀b", 4), 3);
    }

    #[test]
    fn scrolled_content_point_uses_negative_gpui_scroll_offset() {
        assert_eq!(
            EditorView::position_for_content_point_with_scroll(
                gpui::point(px(ROW_TEXT_LEFT + CHAR_WIDTH * 4.0), px(LINE_HEIGHT * 5.0)),
                gpui::point(px(0.0), px(-(LINE_HEIGHT * 295.0))),
                20,
            ),
            CursorPosition::new(300, 4)
        );
    }

    #[test]
    fn horizontal_scroll_follows_cursor_when_cursor_leaves_viewport() {
        assert_eq!(
            EditorView::scroll_x_for_cursor(600.0, 200.0, 1000.0, 0.0),
            -432.0
        );
        assert_eq!(
            EditorView::scroll_x_for_cursor(50.0, 200.0, 1000.0, -432.0),
            -18.0
        );
        assert_eq!(
            EditorView::scroll_x_for_cursor(100.0, 200.0, 1000.0, 0.0),
            0.0
        );
    }

    #[test]
    fn ctrl_a_and_ctrl_e_use_non_selecting_boundary_moves() {
        let source = include_str!("editor_view.rs");
        let line_start = source
            .split("pub fn move_line_start")
            .nth(1)
            .and_then(|chunk| chunk.split("pub fn move_line_end").next())
            .expect("move_line_start method exists");
        assert!(
            line_start.contains("tab.buffer.move_home()"),
            "ctrl-a must clear any active selection"
        );

        let line_end = source
            .split("pub fn move_line_end")
            .nth(1)
            .and_then(|chunk| chunk.split("pub fn select_left").next())
            .expect("move_line_end method exists");
        assert!(
            line_end.contains("tab.buffer.move_end()"),
            "ctrl-e must clear any active selection"
        );
    }

    #[test]
    fn editor_root_declares_editor_key_context() {
        let source = include_str!("editor_view.rs");

        assert!(source.contains(".key_context(\"EditorView\")"));
    }

    #[test]
    fn mouse_move_without_left_button_does_not_continue_selection() {
        let released_move = MouseMoveEvent {
            pressed_button: None,
            ..Default::default()
        };
        assert!(!EditorView::should_extend_mouse_selection(&released_move));

        let dragging_move = MouseMoveEvent {
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        };
        assert!(EditorView::should_extend_mouse_selection(&dragging_move));
    }

    #[test]
    fn double_left_click_selects_word_without_shift() {
        let double_click = MouseDownEvent {
            button: MouseButton::Left,
            click_count: 2,
            ..Default::default()
        };
        assert!(EditorView::should_select_word_on_mouse_down(&double_click));

        let single_click = MouseDownEvent {
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        };
        assert!(!EditorView::should_select_word_on_mouse_down(&single_click));

        let shifted_double_click = MouseDownEvent {
            button: MouseButton::Left,
            click_count: 2,
            modifiers: gpui::Modifiers {
                shift: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(!EditorView::should_select_word_on_mouse_down(
            &shifted_double_click
        ));
    }

    #[test]
    fn scrollbar_hitbox_covers_bottom_and_right_edges() {
        let bounds = Bounds::new(
            gpui::point(px(10.0), px(20.0)),
            gpui::size(px(200.0), px(100.0)),
        );

        assert!(EditorView::point_hits_scrollbar_in_bounds(
            bounds,
            gpui::point(px(205.0), px(60.0))
        ));
        assert!(EditorView::point_hits_scrollbar_in_bounds(
            bounds,
            gpui::point(px(80.0), px(115.0))
        ));
        assert!(!EditorView::point_hits_scrollbar_in_bounds(
            bounds,
            gpui::point(px(80.0), px(60.0))
        ));
    }

    #[test]
    fn editor_mouse_hit_testing_rejects_non_content_chrome() {
        let bounds = Bounds::new(
            gpui::point(px(10.0), px(20.0)),
            gpui::size(px(200.0), px(100.0)),
        );

        assert!(EditorView::point_in_optional_bounds(
            Some(bounds),
            gpui::point(px(80.0), px(60.0))
        ));
        assert!(!EditorView::point_in_optional_bounds(
            Some(bounds),
            gpui::point(px(80.0), px(19.0))
        ));
        assert!(!EditorView::point_in_optional_bounds(
            Some(bounds),
            gpui::point(px(80.0), px(121.0))
        ));
        assert!(!EditorView::point_in_optional_bounds(
            None,
            gpui::point(px(80.0), px(60.0))
        ));
    }

    #[test]
    fn multiline_selection_rects_continue_after_line_end() {
        let selection = Some((CursorPosition::new(192, 0), CursorPosition::new(194, 4)));

        assert_eq!(
            EditorView::selection_rect_for_line(192, 77, selection),
            Some((ROW_TEXT_LEFT, 77.0 * CHAR_WIDTH))
        );
        assert_eq!(
            EditorView::selection_rect_for_line(193, 78, selection),
            Some((ROW_TEXT_LEFT, 78.0 * CHAR_WIDTH))
        );
        assert_eq!(
            EditorView::selection_rect_for_line(194, 80, selection),
            Some((ROW_TEXT_LEFT, 4.0 * CHAR_WIDTH))
        );
    }

    #[test]
    fn char_width_matches_editor_mono_grid() {
        assert_eq!(editor_char_width(10.0), 6.0);
        assert_eq!(CHAR_WIDTH, EDITOR_FONT_SIZE * 0.6);
    }

    #[test]
    fn editor_metrics_follow_terminal_font_size() {
        let metrics = EditorMetrics::from_terminal_font_size(16.0);

        assert_eq!(metrics.font_size, 16.0);
        assert_eq!(metrics.line_height, 24.0);
        assert_eq!(metrics.char_width, editor_char_width(16.0));
    }

    #[test]
    fn row_min_width_covers_full_line_overlay() {
        let columns = 120;
        let min_width = EditorView::row_min_width_for_visual_columns(columns);

        assert!(min_width >= ROW_TEXT_LEFT + columns as f32 * CHAR_WIDTH);
    }

    #[test]
    fn current_line_background_uses_subtle_foreground_tint() {
        let background = gpui::white();
        let foreground = gpui::black();

        assert_eq!(
            EditorView::row_background_color(background, foreground, false),
            background
        );
        assert_eq!(
            EditorView::row_background_color(background, foreground, true),
            foreground.opacity(0.055)
        );
    }

    #[test]
    fn editor_tab_reuses_render_snapshot_until_buffer_revision_changes() {
        let mut tab = EditorTab::new(
            PathBuf::from("src/main.rs"),
            EditorBuffer::from_text("fn main() {}\n"),
        );
        let theme = gpui_component::Theme::default();
        let mono_font = SharedString::from("Test Mono");
        let metrics = EditorMetrics::from_terminal_font_size(EDITOR_FONT_SIZE);

        let first = tab.render_snapshot(&theme, mono_font.clone(), metrics);
        let second = tab.render_snapshot(&theme, mono_font.clone(), metrics);

        assert!(std::sync::Arc::ptr_eq(&first.lines, &second.lines));
        assert!(std::sync::Arc::ptr_eq(
            &first.syntax_runs,
            &second.syntax_runs
        ));

        tab.buffer.insert_text("// changed");
        let third = tab.render_snapshot(&theme, mono_font, metrics);

        assert!(!std::sync::Arc::ptr_eq(&first.lines, &third.lines));
        assert!(!std::sync::Arc::ptr_eq(
            &first.syntax_runs,
            &third.syntax_runs
        ));
    }

    #[test]
    fn read_error_tabs_are_not_save_enabled() {
        let tab = EditorTab::read_error(
            PathBuf::from("not-utf8.bin"),
            std::io::Error::new(std::io::ErrorKind::InvalidData, "bad data"),
        );

        assert!(!tab.save_enabled);
        assert!(tab.buffer.text().contains("Error reading file:"));
    }

    #[test]
    fn image_tab_has_empty_buffer_and_no_save() {
        let tab = EditorTab::image(
            PathBuf::from("logo.png"),
            ImageMetadata {
                file_size: Some(1024),
                dimensions: Some(ImageDimensions {
                    width: 640,
                    height: 480,
                }),
                too_large: false,
            },
        );

        assert_eq!(tab.kind, EditorTabKind::Image);
        assert!(!tab.save_enabled);
        assert!(!tab.preview);
        assert_eq!(tab.image_file_size, Some(1024));
        assert_eq!(
            tab.image_dimensions,
            Some(ImageDimensions {
                width: 640,
                height: 480
            })
        );
        assert!(!tab.buffer.is_dirty());
        assert_eq!(tab.buffer.text(), "");
    }

    #[test]
    fn oversized_image_tab_refuses_decode() {
        let tab = EditorTab::image(
            PathBuf::from("huge.png"),
            ImageMetadata {
                file_size: Some(IMAGE_SIZE_LIMIT + 1),
                dimensions: None,
                too_large: true,
            },
        );

        assert_eq!(tab.kind, EditorTabKind::Image);
        assert!(tab.image_too_large);
        assert_eq!(tab.image_file_size, Some(IMAGE_SIZE_LIMIT + 1));
        assert!(!tab.save_enabled);
        assert_eq!(tab.buffer.text(), "");
    }

    #[test]
    fn image_size_limit_is_20_mb() {
        assert_eq!(IMAGE_SIZE_LIMIT, 20 * 1024 * 1024);
    }

    #[test]
    fn image_file_size_and_limit_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let small = dir.path().join("small.png");
        let boundary = dir.path().join("boundary.png");
        let large = dir.path().join("large.png");
        std::fs::write(&small, [0u8; 4]).unwrap();
        std::fs::write(&boundary, [0u8; 8]).unwrap();
        // Sparse file: length says 1024 bytes, nothing is written to disk.
        std::fs::File::create(&large)
            .unwrap()
            .set_len(1024)
            .unwrap();

        assert_eq!(image_file_size(&small), Some(4));
        assert_eq!(image_file_size(&boundary), Some(8));
        assert_eq!(image_file_size(&large), Some(1024));
        assert_eq!(image_file_size(&dir.path().join("missing.png")), None);
        assert!(!image_exceeds_size_limit(Some(IMAGE_SIZE_LIMIT)));
        assert!(image_exceeds_size_limit(Some(IMAGE_SIZE_LIMIT + 1)));
        assert!(!image_exceeds_size_limit(None));
    }

    #[test]
    fn huge_png_dimensions_are_refused_before_decode() {
        let dir =
            std::env::temp_dir().join(format!("con-editor-png-dim-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("huge-dimensions.png");
        std::fs::write(
            &path,
            png_with_ihdr_dimensions(IMAGE_MAX_DIMENSION as u32 + 1, 16),
        )
        .unwrap();

        let metadata = ImageMetadata::inspect(&path);

        assert_eq!(metadata.file_size, Some(33));
        assert_eq!(
            metadata.dimensions,
            Some(ImageDimensions {
                width: IMAGE_MAX_DIMENSION + 1,
                height: 16
            })
        );
        assert!(metadata.too_large);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn svg_declared_dimensions_are_guarded() {
        let normal = r#"<svg width="320em" height="200ex"></svg>"#;
        let huge = r#"<svg viewBox="0 0 100000 100000"></svg>"#;

        assert_eq!(
            parse_svg_declared_dimensions(normal),
            Some(ImageDimensions {
                width: 320,
                height: 200
            })
        );
        let huge_dimensions = parse_svg_declared_dimensions(huge).unwrap();
        assert!(image_dimensions_exceed_limit(huge_dimensions));
    }

    #[test]
    fn svg_root_missing_from_probe_is_refused_before_decode() {
        let dir =
            std::env::temp_dir().join(format!("con-editor-svg-probe-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hidden-root.svg");
        let mut svg = " ".repeat(SVG_HEADER_PROBE_BYTES + 1);
        svg.push_str(r#"<svg viewBox="0 0 100000 100000"></svg>"#);
        std::fs::write(&path, svg).unwrap();

        let metadata = ImageMetadata::inspect(&path);

        assert_eq!(metadata.dimensions, None);
        assert!(metadata.too_large);

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn png_with_ihdr_dimensions(width: u32, height: u32) -> Vec<u8> {
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13_u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&width.to_be_bytes());
        png.extend_from_slice(&height.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);

        let crc = crc32(&png[12..29]);
        png.extend_from_slice(&crc.to_be_bytes());
        png
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffff_u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                let mask = 0_u32.wrapping_sub(crc & 1);
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    #[gpui::test]
    fn terminal_file_location_applies_after_load_and_on_reopen(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("location.txt");
        std::fs::write(&path, "first\n中文abc\nlast").unwrap();
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            view.open_file_at(path.clone(), Some((2, 3)), cx)
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert_eq!(view.tabs.len(), 1);
            assert_eq!(view.tabs[0].buffer.cursor(), CursorPosition::new(1, 6));
            view.tabs[0].buffer.insert_text("edited");
            view.open_file_at(path.clone(), Some((99, 99)), cx);
            assert_eq!(view.tabs.len(), 1);
            assert!(view.tabs[0].buffer.is_dirty());
            assert_eq!(view.tabs[0].buffer.cursor(), CursorPosition::new(2, 4));
        });
    }

    #[gpui::test]
    fn terminal_file_location_newest_request_wins(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.txt");
        let second = dir.path().join("second.txt");
        std::fs::write(&first, "first\nsecond").unwrap();
        std::fs::write(&second, "abc\nxyz").unwrap();
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            view.open_file_at(first, Some((2, 1)), cx);
            view.open_file_at(second.clone(), Some((1, 3)), cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, _cx| {
            assert_eq!(view.active_path(), Some(second.as_path()));
            assert_eq!(
                view.active_tab_ref().unwrap().buffer.cursor(),
                CursorPosition::new(0, 2)
            );
        });
    }

    #[cfg(unix)]
    #[gpui::test]
    fn terminal_file_location_reuses_dirty_symlink_buffer(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("real.txt");
        let alias = dir.path().join("alias.txt");
        std::fs::write(&path, "original").unwrap();
        std::os::unix::fs::symlink(&path, &alias).unwrap();
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| view.open_file(alias, cx));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.active_tab_mut().unwrap().buffer.insert_text("unsaved");
            view.open_file_at(path.canonicalize().unwrap(), Some((1, 2)), cx);
            assert_eq!(view.tabs.len(), 1);
            assert_eq!(view.tabs[0].buffer.text(), "unsavedoriginal");
            assert!(view.tabs[0].buffer.is_dirty());
        });
    }

    #[gpui::test]
    fn source_scroll_waits_for_first_layout_and_runs_once(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, _cx| {
            view.open_file_from_content_with_activation(
                PathBuf::from("long.txt"),
                "a".repeat(200)
                    .lines()
                    .cycle()
                    .take(250)
                    .collect::<Vec<_>>()
                    .join("\n"),
                true,
            );
            view.reveal_source_position(Some((200, 180)));
            assert_eq!(view.tabs[0].buffer.cursor(), CursorPosition::new(199, 179));
            assert_eq!(view.content_bounds, None);
            assert_eq!(view.pending_source_scroll, Some(view.open_generation));
            assert!(!view.update_content_bounds(Bounds::new(
                gpui::point(px(0.0), px(0.0)),
                gpui::size(px(0.0), px(0.0))
            )));
            let bounds = Bounds::new(
                gpui::point(px(0.0), px(0.0)),
                gpui::size(px(300.0), px(200.0)),
            );
            assert!(view.update_content_bounds(bounds));
            assert!(view.scroll_handle.offset().x < px(0.0));
            assert_eq!(view.pending_source_scroll, None);
            assert!(!view.update_content_bounds(bounds));
            view.reveal_source_position(Some((10, 1)));
            view.open_generation += 1;
            assert!(!view.update_content_bounds(bounds));
        });
    }

    #[gpui::test]
    fn source_scroll_makes_line_200_visible_in_new_editor(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (view, cx) = cx.add_window_view(|_window, cx| {
            let mut view = EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx);
            view.open_file_from_content_with_activation(
                PathBuf::from("long.txt"),
                (1..=300)
                    .map(|n| format!("line {n}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
                true,
            );
            view.reveal_source_position(Some((200, 1)));
            view
        });
        cx.refresh().unwrap();
        // Test windows have no platform frame loop. Deliver the frame queued
        // after the first content layout so the list consumes its scroll request.
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        view.read_with(cx, |view, _cx| {
            let bounds = view.content_bounds.expect("editor content laid out");
            let offset = f32::from(view.scroll_handle.offset().y);
            let top = 199.0 * view.metrics.line_height + offset;
            assert!(
                top >= -1.0
                    && top + view.metrics.line_height <= f32::from(bounds.size.height) + 1.0,
                "line 200 outside viewport: top={top}, bounds={bounds:?}, offset={offset}"
            );
            assert_eq!(view.pending_source_scroll, None);
        });
    }

    #[gpui::test]
    fn open_file_routes_images_to_read_only_viewer(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            view.open_file(PathBuf::from("/tmp/con-test-photo.png"), cx);

            assert_eq!(view.tabs.len(), 1);
            assert_eq!(view.tabs[0].path, PathBuf::from("/tmp/con-test-photo.png"));
            assert_eq!(view.tabs[0].kind, EditorTabKind::Image);
            assert!(!view.tabs[0].image_too_large);
            assert!(view.active_tab_is_image());
            assert!(view.save_active().unwrap().is_none());
        });
    }

    #[gpui::test]
    fn open_file_refuses_oversized_images(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(format!("con-editor-huge-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let huge = dir.join("huge.png");
        // Sparse file: length is IMAGE_SIZE_LIMIT + 1, nothing on disk.
        std::fs::File::create(&huge)
            .unwrap()
            .set_len(IMAGE_SIZE_LIMIT + 1)
            .unwrap();

        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            view.open_file(huge.clone(), cx);

            assert_eq!(view.tabs.len(), 1);
            assert_eq!(view.tabs[0].kind, EditorTabKind::Image);
            assert!(view.tabs[0].image_too_large);
        });

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui::test]
    fn image_tab_rejects_text_edits_and_preview_toggle(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            let apply = view.open_file_from_image_with_activation(PathBuf::from("photo.png"), true);
            assert!(apply.activated);
            assert!(view.active_tab_is_image());

            view.insert_text("changed", cx);
            view.insert_newline(cx);
            view.delete_backward(cx);
            view.delete_forward(cx);
            assert!(!view.undo(cx));
            assert!(view.cut_selection(cx).is_none());
            assert!(!view.tabs[0].buffer.is_dirty());
            assert_eq!(view.tabs[0].buffer.revision(), 0);

            // The markdown preview toggle is a no-op for image tabs.
            view.toggle_preview(cx);
            assert!(!view.preview_active());
        });
    }

    #[gpui::test]
    fn dropped_image_paths_open_in_editor(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            let opened = view.open_dropped_paths(
                &[
                    PathBuf::from("/tmp/drop-photo.png"),
                    PathBuf::from("/tmp/notes.md"), // non-image → ignored
                    PathBuf::from("/tmp/drop-logo.svg"),
                ],
                cx,
            );

            assert!(opened);
            assert_eq!(view.tabs.len(), 2);
            assert_eq!(view.tabs[0].path, PathBuf::from("/tmp/drop-photo.png"));
            assert_eq!(view.tabs[1].path, PathBuf::from("/tmp/drop-logo.svg"));
            assert_eq!(view.tabs[0].kind, EditorTabKind::Image);
            assert_eq!(view.tabs[1].kind, EditorTabKind::Image);
            // The last dropped image becomes the active tab.
            assert_eq!(view.active_path(), Some(Path::new("/tmp/drop-logo.svg")));
        });
    }

    #[gpui::test]
    fn dropped_text_paths_do_not_open_tabs(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| EditorView::new_with_font_size(EDITOR_FONT_SIZE, cx));
        view.update(cx, |view, cx| {
            let opened = view.open_dropped_paths(
                &[
                    PathBuf::from("/tmp/notes.md"),
                    PathBuf::from("/tmp/main.rs"),
                ],
                cx,
            );

            assert!(!opened);
            assert_eq!(view.tabs.len(), 0);
        });
    }

    #[test]
    fn format_file_size_renders_human_readable() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(1023), "1023 B");
        assert_eq!(format_file_size(1024), "1.0 KB");
        assert_eq!(format_file_size(1536), "1.5 KB");
        assert_eq!(format_file_size(1024 * 1024), "1.0 MB");
        assert_eq!(format_file_size(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn stale_file_load_adds_background_tab_without_stealing_focus() {
        let mut tabs = vec![EditorTab::new(
            PathBuf::from("src/existing.rs"),
            EditorBuffer::from_text("existing"),
        )];
        let mut active_tab = 0;

        let apply = EditorView::apply_loaded_file_tab(
            &mut tabs,
            &mut active_tab,
            PathBuf::from("src/pending.rs"),
            false,
            false,
            FileOpenMode::Kept,
            |path| EditorTab::new(path, EditorBuffer::from_text("pending")),
        );

        assert_eq!(tabs.len(), 2);
        assert_eq!(active_tab, 0);
        assert_eq!(tabs[0].path, PathBuf::from("src/existing.rs"));
        assert_eq!(tabs[1].path, PathBuf::from("src/pending.rs"));
        assert_eq!(
            apply,
            LoadedFileApply {
                activated: false,
                active_file_changed: false,
            }
        );
    }

    #[test]
    fn fresh_file_load_activates_new_tab() {
        let mut tabs = vec![EditorTab::new(
            PathBuf::from("src/existing.rs"),
            EditorBuffer::from_text("existing"),
        )];
        let mut active_tab = 0;

        let apply = EditorView::apply_loaded_file_tab(
            &mut tabs,
            &mut active_tab,
            PathBuf::from("src/new.rs"),
            true,
            false,
            FileOpenMode::Kept,
            |path| EditorTab::new(path, EditorBuffer::from_text("new")),
        );

        assert_eq!(tabs.len(), 2);
        assert_eq!(active_tab, 1);
        assert_eq!(tabs[active_tab].path, PathBuf::from("src/new.rs"));
        assert_eq!(
            apply,
            LoadedFileApply {
                activated: true,
                active_file_changed: true,
            }
        );
    }

    #[test]
    fn buffer_tab_behaviors_are_covered_by_editor_buffer_tests() {
        let _ = Path::new("/tmp/example.txt");
    }
}
