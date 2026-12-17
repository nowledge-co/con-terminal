//! Share the live VT state without retaining its parser after the PTY closes.
use std::{
    ffi::{c_int, c_void},
    ptr,
    sync::{Arc, Weak},
};

use con_terminal::remote_stream::{
    Journal, MAX_CHECKPOINT_BYTES, Record, SurfaceOutput, SurfaceReadError, TerminalSize,
};
use tokio::sync::watch;

use super::{
    GHOSTTY_IO_ERROR, GHOSTTY_SUCCESS, GhosttyResult, GhosttyTerminal, GhosttyWriter,
    PtyWriteClass, VtKeyAction, VtKeyEvent, VtPasteResult, VtPasteSource, VtScreen,
    ghostty_snapshot_encode, ghostty_terminal_free, set_snapshot_continuation_limit,
};

const CONTINUATION_LIMIT: usize = 4096;
const MAX_CONTINUATION_BYTES_OPTION: c_int = 1;
const SOURCE_OFFSET_DATA: c_int = 2;

type SnapshotDecoder = *mut c_void;

unsafe extern "C" {
    fn ghostty_snapshot_decoder_new_buf(
        allocator: *const c_void,
        decoder: *mut SnapshotDecoder,
        source: *const u8,
        length: usize,
    ) -> GhosttyResult;
    fn ghostty_snapshot_decoder_free(decoder: SnapshotDecoder);
    fn ghostty_snapshot_decoder_set(
        decoder: SnapshotDecoder,
        option: c_int,
        data: *const c_void,
    ) -> GhosttyResult;
    fn ghostty_snapshot_decoder_ready(
        decoder: SnapshotDecoder,
        terminal: *mut GhosttyTerminal,
    ) -> GhosttyResult;
    fn ghostty_snapshot_decoder_get(
        decoder: SnapshotDecoder,
        key: c_int,
        out: *mut c_void,
    ) -> GhosttyResult;
}

#[derive(Default)]
struct SnapshotCapture {
    bytes: Vec<u8>,
    exceeded_budget: bool,
}

unsafe extern "C" fn capture_snapshot(
    userdata: *mut c_void,
    data: *const u8,
    length: usize,
) -> bool {
    // Ghostty only calls this synchronously with its immutable source bytes.
    let capture = unsafe { &mut *userdata.cast::<SnapshotCapture>() };
    let kept = length.min(MAX_CHECKPOINT_BYTES - capture.bytes.len());
    let required = capture.bytes.len() + kept;
    if required > capture.bytes.capacity()
        && capture
            .bytes
            .try_reserve_exact(required.next_power_of_two() - capture.bytes.len())
            .is_err()
    {
        return false;
    }
    if kept != 0 {
        capture
            .bytes
            .extend_from_slice(unsafe { std::slice::from_raw_parts(data, kept) });
    }
    capture.exceeded_budget = kept != length;
    !capture.exceeded_budget
}

fn viewport_prefix(source: &[u8]) -> Option<usize> {
    let mut decoder = ptr::null_mut();
    let mut terminal = ptr::null_mut();
    let mut consumed = 0_usize;
    // Borrow the source until the decoder is freed, and drop the decoder
    // before freeing the terminal it borrowed at READY.
    unsafe {
        if ghostty_snapshot_decoder_new_buf(
            ptr::null(),
            &mut decoder,
            source.as_ptr(),
            source.len(),
        ) != GHOSTTY_SUCCESS
        {
            return None;
        }
        let configured = ghostty_snapshot_decoder_set(
            decoder,
            MAX_CONTINUATION_BYTES_OPTION,
            ptr::from_ref(&CONTINUATION_LIMIT).cast(),
        ) == GHOSTTY_SUCCESS;
        let ready =
            configured && ghostty_snapshot_decoder_ready(decoder, &mut terminal) == GHOSTTY_SUCCESS;
        let valid = ready
            && ghostty_snapshot_decoder_get(
                decoder,
                SOURCE_OFFSET_DATA,
                (&raw mut consumed).cast(),
            ) == GHOSTTY_SUCCESS;
        ghostty_snapshot_decoder_free(decoder);
        if !terminal.is_null() {
            ghostty_terminal_free(terminal);
        }
        (valid && (1..=source.len()).contains(&consumed)).then_some(consumed)
    }
}

pub(super) struct RemoteJournal {
    journal: Option<Journal>,
    changes: watch::Sender<()>,
}

impl RemoteJournal {
    pub(super) fn output(&mut self, bytes: &[u8]) {
        if let Some(journal) = self.journal.as_mut()
            && !bytes.is_empty()
        {
            journal.output(bytes);
            self.changes.send_replace(());
        }
    }

    pub(super) fn invalidate(&mut self) {
        if let Some(journal) = self.journal.as_mut() {
            journal.invalidate();
            self.changes.send_replace(());
        }
    }

    pub(super) fn resize(&mut self, size: TerminalSize) {
        if let Some(journal) = self.journal.as_mut() {
            journal.resize(size);
            self.changes.send_replace(());
        }
    }
}

pub struct RemoteVtTerminal {
    pub source_id: uuid::Uuid,
    pub output: RemoteVtOutput,
    pub input: RemoteVtInput,
}

pub struct RemoteVtOutput {
    parser: Weak<VtScreen>,
    changes: watch::Receiver<()>,
}

/// A writer permanently tied to one live PTY incarnation.
pub struct RemoteVtInput {
    parser: Weak<VtScreen>,
    claimed_at: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteVtInputError {
    LeaseLost,
    RejectedPaste,
    WriteFailed,
}

impl RemoteVtInput {
    pub fn claim(&mut self) -> Result<(), RemoteVtInputError> {
        let parser = self.parser.upgrade().ok_or(RemoteVtInputError::LeaseLost)?;
        self.claimed_at = Some(*parser.local_input_generation.lock());
        Ok(())
    }

    fn write(
        &self,
        apply: impl FnOnce(&VtScreen) -> Result<(), RemoteVtInputError>,
    ) -> Result<(), RemoteVtInputError> {
        let parser = self.parser.upgrade().ok_or(RemoteVtInputError::LeaseLost)?;
        let generation = parser.local_input_generation.lock();
        if self.claimed_at != Some(*generation) {
            return Err(RemoteVtInputError::LeaseLost);
        }
        apply(&parser)
    }

    pub fn text(&self, text: &str) -> Result<(), RemoteVtInputError> {
        self.write(|parser| {
            parser
                .write_bytes(text.as_bytes(), PtyWriteClass::Regular, true)
                .map_err(|_| RemoteVtInputError::WriteFailed)
        })
    }

    pub fn key(&self, event: VtKeyEvent<'_>) -> Result<(), RemoteVtInputError> {
        self.write(|parser| {
            let outcome = parser
                .encode_and_write_key(&event)
                .map_err(|_| RemoteVtInputError::WriteFailed)?;
            if event.action == VtKeyAction::Press
                && outcome.output_accepted
                && outcome.report_releases
            {
                parser
                    .encode_and_write_key(&VtKeyEvent {
                        action: VtKeyAction::Release,
                        ..event
                    })
                    .map_err(|_| RemoteVtInputError::WriteFailed)?;
            }
            Ok(())
        })
    }

    pub fn tap(
        &self,
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
    ) -> Result<(), RemoteVtInputError> {
        self.mouse_at(column, row, columns, rows, None)
    }

    pub fn scroll(
        &self,
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
        lines: i8,
    ) -> Result<(), RemoteVtInputError> {
        self.mouse_at(column, row, columns, rows, Some(lines))
    }

    fn mouse_at(
        &self,
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
        lines: Option<i8>,
    ) -> Result<(), RemoteVtInputError> {
        self.write(|parser| {
            use super::{
                GhosttyMouseEncoderSize, GhosttyTerminalData, MouseEncoderState, VtMouseAction,
                VtMouseButton, VtMouseEvent, VtMouseModifiers, ghostty_terminal_get,
            };
            use std::sync::atomic::Ordering;

            let inner = parser.inner.lock();
            if (columns, rows) != (inner.cols, inner.rows) || column >= columns || row >= rows {
                // The geometry changed after the browser received the frame.
                return Ok(());
            }
            let mut tracking = false;
            let rc = unsafe {
                ghostty_terminal_get(
                    inner.terminal,
                    GhosttyTerminalData::MouseTracking,
                    (&raw mut tracking).cast(),
                )
            };
            if rc != GHOSTTY_SUCCESS {
                return Err(RemoteVtInputError::WriteFailed);
            }
            if !tracking {
                return Ok(());
            }
            let state = &inner.callback_state;
            let cell_width = state.cell_width.load(Ordering::Acquire);
            let cell_height = state.cell_height.load(Ordering::Acquire);
            let geometry = GhosttyMouseEncoderSize::new(
                u32::from(columns).saturating_mul(cell_width),
                u32::from(rows).saturating_mul(cell_height),
                cell_width,
                cell_height,
            );
            let event = VtMouseEvent {
                action: VtMouseAction::Press,
                button: Some(match lines {
                    Some(count) if count < 0 => VtMouseButton::Button4,
                    Some(_) => VtMouseButton::Button5,
                    None => VtMouseButton::Left,
                }),
                modifiers: VtMouseModifiers::default(),
                surface_x_px: (f32::from(column) + 0.5) * cell_width as f32,
                surface_y_px: (f32::from(row) + 0.5) * cell_height as f32,
            };
            let mut press = [0; 128];
            let mut release = [0; 128];
            let mut press_overflow = Vec::new();
            let mut release_overflow = Vec::new();
            let encoder = MouseEncoderState::new(inner.terminal, geometry)
                .map_err(|_| RemoteVtInputError::WriteFailed)?;
            let press = encoder
                .encode(event, &mut press, &mut press_overflow)
                .map_err(|_| RemoteVtInputError::WriteFailed)?;
            if press.is_empty() {
                return Ok(());
            }
            let bytes = if let Some(lines) = lines {
                // Wheel buttons report a press for each notch, with no release.
                press.repeat(usize::from(lines.unsigned_abs().min(8)))
            } else {
                let release = encoder
                    .encode(
                        VtMouseEvent {
                            action: VtMouseAction::Release,
                            ..event
                        },
                        &mut release,
                        &mut release_overflow,
                    )
                    .map_err(|_| RemoteVtInputError::WriteFailed)?;
                [press, release].concat()
            };
            if bytes.is_empty() {
                return Ok(());
            }

            let Some(write) = state.write_pty.clone() else {
                return Err(RemoteVtInputError::WriteFailed);
            };
            let order = state.write_order.clone();
            let _position = order.lock();
            // Submit one ordered write for the complete click or wheel batch.
            drop(encoder);
            drop(inner);
            write(&bytes, PtyWriteClass::Regular).map_err(|_| RemoteVtInputError::WriteFailed)
        })
    }

    pub fn paste(&self, text: &str) -> Result<(), RemoteVtInputError> {
        self.write(
            |parser| match parser.encode_and_write_paste(text, VtPasteSource::Text, false) {
                Ok(VtPasteResult::RequiresConfirmation) => Err(RemoteVtInputError::RejectedPaste),
                Ok(VtPasteResult::Accepted | VtPasteResult::Empty) => Ok(()),
                Err(_) => Err(RemoteVtInputError::WriteFailed),
            },
        )
    }
}

impl VtScreen {
    pub(crate) fn open_remote_terminal(self: &Arc<Self>) -> anyhow::Result<RemoteVtTerminal> {
        Ok(RemoteVtTerminal {
            source_id: self.remote_source_id(),
            output: self.open_remote_output()?,
            input: self.remote_input(),
        })
    }

    pub(crate) fn remote_input(self: &Arc<Self>) -> RemoteVtInput {
        RemoteVtInput {
            parser: Arc::downgrade(self),
            claimed_at: None,
        }
    }

    pub(crate) fn remote_source_id(&self) -> uuid::Uuid {
        *self.remote_source_id.get_or_init(uuid::Uuid::new_v4)
    }

    /// Register an explicitly approved view of the current parser incarnation.
    /// Recording starts when a reader requests its first checkpoint.
    /// Dropping its output handle ends capture and releases the replay buffer.
    pub fn open_remote_output(self: &Arc<Self>) -> anyhow::Result<RemoteVtOutput> {
        let mut inner = self.inner.lock();
        anyhow::ensure!(inner.remote.is_none(), "terminal is already shared");
        let (changes, receiver) = watch::channel(());
        inner.remote = Some(RemoteJournal {
            journal: None,
            changes,
        });
        Ok(RemoteVtOutput {
            parser: Arc::downgrade(self),
            changes: receiver,
        })
    }
}

impl SurfaceOutput for RemoteVtOutput {
    fn changes(&self) -> watch::Receiver<()> {
        self.changes.clone()
    }

    fn checkpoint(&self) -> Result<Record, SurfaceReadError> {
        let parser = self.parser.upgrade().ok_or(SurfaceReadError)?;
        let mut inner = parser.inner.lock();
        // The checkpoint and replay cursor must observe the same parser lock.
        let needs_journal = inner
            .remote
            .as_ref()
            .ok_or(SurfaceReadError)?
            .journal
            .is_none();
        if needs_journal {
            set_snapshot_continuation_limit(inner.terminal, CONTINUATION_LIMIT)
                .map_err(|_| SurfaceReadError)?;
        }
        let mut capture = SnapshotCapture::default();
        let writer = GhosttyWriter {
            write: Some(capture_snapshot),
            userdata: (&raw mut capture).cast(),
        };
        // SAFETY: the terminal is alive under the lock. The journal cursor
        // has to be assigned before any next write or resize takes this lock.
        let rc = unsafe { ghostty_snapshot_encode(inner.terminal, writer) };
        let prefix = (rc == GHOSTTY_IO_ERROR && capture.exceeded_budget)
            .then(|| viewport_prefix(&capture.bytes))
            .flatten();
        if rc != GHOSTTY_SUCCESS && prefix.is_none() {
            if needs_journal {
                let _ = set_snapshot_continuation_limit(inner.terminal, 0);
            }
            return Err(SurfaceReadError);
        }
        let journal = inner
            .remote
            .as_mut()
            .ok_or(SurfaceReadError)?
            .journal
            .get_or_insert_with(|| Journal::new(512 * 1024));
        let checkpoint = if let Some(prefix) = prefix {
            capture
                .bytes
                .truncate(crate::viewport_images::viewport_end(&capture.bytes, prefix));
            // Keep the allocation bounded by the payload once shared with clients.
            journal.viewport_checkpoint(capture.bytes)
        } else {
            journal.checkpoint(capture.bytes)
        };
        checkpoint.ok_or(SurfaceReadError)
    }

    fn replay_after(&self, sequence: u64, limit: usize) -> Option<Vec<Record>> {
        self.parser
            .upgrade()?
            .inner
            .lock()
            .remote
            .as_ref()?
            .journal
            .as_ref()?
            .replay_after(sequence, limit)
    }
}

impl Drop for RemoteVtOutput {
    fn drop(&mut self) {
        if let Some(parser) = self.parser.upgrade() {
            let mut inner = parser.inner.lock();
            let recorded = inner
                .remote
                .take()
                .is_some_and(|remote| remote.journal.is_some());
            if recorded && let Err(error) = set_snapshot_continuation_limit(inner.terminal, 0) {
                log::warn!("failed to disable terminal snapshot continuation: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    use con_remote::{
        Capability, Principal, Scope,
        cloudflare::AccessVerifier,
        http::{RemoteOrigin, SurfaceInput, SurfaceWriteError},
        input::Input,
    };
    use reqwest::{Client, Response, header};
    use serde_json::{Value, json};

    use super::{RemoteVtInput, RemoteVtInputError, VtScreen};

    struct TestEndpoint(RemoteVtInput);

    impl SurfaceInput for TestEndpoint {
        fn claim(&mut self) -> Result<(), SurfaceWriteError> {
            self.0.claim().map_err(|_| SurfaceWriteError::LeaseLost)
        }

        fn apply(&mut self, input: Input) -> Result<(), SurfaceWriteError> {
            let result = match input {
                Input::Text(text) => self.0.text(&text),
                Input::Paste(text) => self.0.paste(&text),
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
                _ => return Err(SurfaceWriteError::Rejected),
            };
            result.map_err(|error| match error {
                RemoteVtInputError::LeaseLost => SurfaceWriteError::LeaseLost,
                RemoteVtInputError::RejectedPaste => SurfaceWriteError::Rejected,
                RemoteVtInputError::WriteFailed => SurfaceWriteError::Unavailable,
            })
        }
    }

    #[test]
    fn remote_input_respects_the_native_writer_and_desktop_takeover_boundary() {
        use super::{RemoteVtInputError, VtKeyAction, VtKeyEvent};
        use crate::vt::VtKeyModifiers;
        use parking_lot::Mutex;
        use std::{sync::mpsc, thread};

        let written = Arc::new(Mutex::new(Vec::new()));
        let output = written.clone();
        let (entered, waiting) = mpsc::channel();
        let (proceed, gate) = mpsc::channel();
        let gate = Mutex::new(gate);
        let parser = Arc::new(
            VtScreen::new_with_write_pty(
                80,
                24,
                None,
                Some(Arc::new(move |bytes, _| {
                    if bytes == b"desktop" {
                        entered.send(()).unwrap();
                        gate.lock().recv_timeout(Duration::from_secs(3)).unwrap();
                    }
                    output.lock().extend_from_slice(bytes);
                    Ok(())
                })),
            )
            .unwrap(),
        );
        let mut phone = parser.remote_input();
        assert_eq!(
            phone.text("before claim"),
            Err(RemoteVtInputError::LeaseLost)
        );
        phone.claim().unwrap();
        phone.text("你好").unwrap();
        parser.feed(b"\x1b[?1h");
        phone
            .key(VtKeyEvent {
                key: "up",
                text: "",
                unshifted_codepoint: None,
                action: VtKeyAction::Press,
                modifiers: VtKeyModifiers::default(),
                consumed_modifiers: VtKeyModifiers::default(),
            })
            .unwrap();
        assert_eq!(written.lock().as_slice(), "你好\x1bOA".as_bytes());
        let desktop = parser.clone();
        let local = thread::spawn(move || desktop.write_user_input(b"desktop").unwrap());
        waiting.recv_timeout(Duration::from_secs(3)).unwrap();
        let (done, result) = mpsc::channel();
        let remote = thread::spawn(move || {
            done.send(phone.text("must never reach PTY")).unwrap();
            phone
        });
        assert!(matches!(
            result.recv_timeout(Duration::from_millis(30)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        proceed.send(()).unwrap();
        assert_eq!(
            result.recv_timeout(Duration::from_secs(3)).unwrap(),
            Err(RemoteVtInputError::LeaseLost)
        );
        local.join().unwrap();
        let mut phone = remote.join().unwrap();
        assert_eq!(written.lock().as_slice(), "你好\x1bOAdesktop".as_bytes());
        phone.claim().unwrap();
        assert_eq!(phone.paste("a\nb"), Err(RemoteVtInputError::RejectedPaste));
        assert_eq!(written.lock().as_slice(), "你好\x1bOAdesktop".as_bytes());
        parser.feed(b"\x1b[?2004h");
        phone.paste("a\nb").unwrap();
        assert!(written.lock().ends_with(b"\x1b[200~a\nb\x1b[201~"));
        drop(parser);
        assert_eq!(
            phone.text("old terminal"),
            Err(RemoteVtInputError::LeaseLost)
        );
    }

    #[test]
    #[ignore = "requires Node.js to run the browser Canvas adapter"]
    fn packaged_mobile_engine_restores_native_checkpoints() {
        use con_terminal::remote_stream::{Kind, SurfaceOutput};

        let fixture = tempfile::tempdir().unwrap();
        let wasm = fixture.path().join("ghostty-vt.wasm");
        let checkpoint = fixture.path().join("checkpoint.bin");
        let viewport = fixture.path().join("viewport-prefix.bin");
        std::fs::write(
            &wasm,
            crate::mobile_engine().expect("packaged Ghostty engine"),
        )
        .unwrap();

        let screen = Arc::new(VtScreen::new(100, 36, None).unwrap());
        screen.feed(
            concat!(
                "\x1b[?1049h\x1b[2J\x1b[H",
                "\x1b[31mClaude · 你好 🧑🏽‍💻\x1b[0m\r\nWaiting for input"
            )
            .as_bytes(),
        );
        let output = screen.open_remote_output().unwrap();
        let record = output.checkpoint().unwrap();
        assert_eq!(record.kind, Kind::Checkpoint);
        std::fs::write(&checkpoint, record.payload()).unwrap();

        let live = Arc::new(VtScreen::new(100, 36, None).unwrap());
        let output = live.open_remote_output().unwrap();
        output.checkpoint().unwrap(); // Start tracking parser continuation.
        live.feed(b"Live prefix\r\n\x1b[3");
        let record = output.checkpoint().unwrap();
        let bytes = record.payload();
        let ready = super::viewport_prefix(bytes).expect("valid native viewport prefix");
        assert!(ready < bytes.len());
        std::fs::write(&viewport, &bytes[..ready]).unwrap();

        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../con-remote/web/canvas-terminal.test.mjs");
        let result = std::process::Command::new("node")
            .arg(script)
            .args([&wasm, &checkpoint, &viewport])
            .output()
            .expect("run the browser Canvas adapter");
        assert!(
            result.status.success(),
            "Canvas adapter failed:\n{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr),
        );
    }

    #[tokio::test]
    async fn remote_http_drives_the_live_ghostty_vt_parser_and_writer() {
        const ORIGIN: &str = "https://con.example";
        let fixture: Value =
            serde_json::from_str(include_str!("../../../con-remote/src/fixtures/access.json"))
                .unwrap();
        let verifier = AccessVerifier::new("con-fixture", "con-test").unwrap();
        let host = RemoteOrigin::new(ORIGIN, verifier, Duration::from_mins(10)).unwrap();
        let engine = crate::mobile_engine().expect("packaged Ghostty engine");
        host.install_mobile_engine(engine).unwrap();
        host.replace_access_keys(
            serde_json::to_vec(&fixture["keys"]).unwrap(),
            Instant::now() + Duration::from_mins(1),
        );

        let writes = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let captured = writes.clone();
        let parser = Arc::new(
            VtScreen::new_with_write_pty(
                80,
                24,
                None,
                Some(Arc::new(move |bytes, _| {
                    captured.lock().extend_from_slice(bytes);
                    Ok(())
                })),
            )
            .unwrap(),
        );
        parser.feed(b"\x1b[?1049h\x1b[31mReady");
        let surface = host.register_view();
        let target = parser.open_remote_terminal().unwrap();
        let epoch = host
            .publish_controlled_output(surface, Arc::new(target.output), TestEndpoint(target.input))
            .unwrap();
        let code = host
            .begin_pairing(
                Principal {
                    issuer: "https://con-fixture.cloudflareaccess.com".into(),
                    subject: "fixture-user".into(),
                },
                Scope::Surface(surface),
                Capability::Control,
            )
            .unwrap();
        let listener = RemoteOrigin::bind(0).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(host.clone().serve(listener, async move {
            let _ = shutdown.await;
        }));

        let client = Client::builder().no_proxy().build().unwrap();
        let wasm = client
            .get(format!("http://{address}/assets/ghostty-vt.wasm"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(wasm.headers()[header::CONTENT_TYPE], "application/wasm");
        assert_eq!(wasm.bytes().await.unwrap(), engine);
        let post = |path: &str| {
            client
                .post(format!("http://{address}{path}"))
                .header(header::ORIGIN, ORIGIN)
                .header(
                    "cf-access-jwt-assertion",
                    fixture["valid"].as_str().unwrap(),
                )
        };
        let pair = post("/api/pair")
            .json(&json!({ "code": code.expose() }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let cookie = pair.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        let output_path = format!("/api/surfaces/{surface}/output");
        let mut stream = post(&output_path)
            .header(header::COOKIE, cookie)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(stream.headers()["con-terminal-epoch"], epoch.to_string());

        let mut buffer = Vec::new();
        let (kind, sequence, snapshot) = read_record(&mut stream, &mut buffer).await;
        assert_eq!((kind, sequence), (1, 1));
        assert!(!snapshot.is_empty());

        parser.feed(" 你好 🧑🏽‍💻".as_bytes());
        parser.resize(90, 30, 8, 16).unwrap();
        assert_eq!(
            read_record(&mut stream, &mut buffer).await,
            (2, 2, " 你好 🧑🏽‍💻".as_bytes().to_vec())
        );
        let (kind, sequence, resize) = read_record(&mut stream, &mut buffer).await;
        assert_eq!((kind, sequence), (3, 3));
        assert_eq!(resize, [0, 90, 0, 30, 0, 0, 0, 8, 0, 0, 0, 16]);

        let control_path = format!("/api/surfaces/{surface}/control");
        let input_path = format!("/api/surfaces/{surface}/input");
        let lease: Value = post(&control_path)
            .header(header::COOKIE, cookie)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let input = |sequence: &str, payload: Value| {
            post(&input_path).header(header::COOKIE, cookie).json(
                &json!({ "lease_id": lease["lease_id"], "sequence": sequence, "input": payload }),
            )
        };
        let text = json!({ "kind": "text", "text": "你好" });
        assert_eq!(
            input("1", text.clone())
                .send()
                .await
                .unwrap()
                .json::<String>()
                .await
                .unwrap(),
            "applied"
        );
        assert_eq!(
            input("1", text.clone())
                .send()
                .await
                .unwrap()
                .json::<String>()
                .await
                .unwrap(),
            "duplicate"
        );
        let mouse_mode = b"\x1b[?1000h\x1b[?1006h";
        parser.feed(mouse_mode);
        assert_eq!(
            read_record(&mut stream, &mut buffer).await,
            (2, 4, mouse_mode.to_vec()),
        );
        let tap = json!({ "kind": "tap", "column": 6, "row": 8, "columns": 90, "rows": 30 });
        for expected in ["applied", "duplicate"] {
            assert_eq!(
                input("2", tap.clone())
                    .send()
                    .await
                    .unwrap()
                    .json::<String>()
                    .await
                    .unwrap(),
                expected,
            );
        }
        parser.write_user_input(b"desktop").unwrap();
        let stale = input("3", tap).send().await.unwrap();
        assert_eq!(stale.status(), reqwest::StatusCode::CONFLICT);
        assert_eq!(stale.json::<String>().await.unwrap(), "lease_lost");
        assert_eq!(
            writes.lock().as_slice(),
            "你好\x1b[<0;7;9M\x1b[<0;7;9mdesktop".as_bytes()
        );

        drop(parser);
        assert!(
            tokio::time::timeout(Duration::from_secs(3), stream.chunk())
                .await
                .unwrap()
                .unwrap()
                .is_none()
        );
        host.unregister_surface(surface);
        stop.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    async fn read_record(response: &mut Response, buffer: &mut Vec<u8>) -> (u8, u64, Vec<u8>) {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if buffer.len() >= 16 {
                    let len = u32::from_be_bytes(buffer[4..8].try_into().unwrap()) as usize;
                    if buffer.len() >= 16 + len {
                        let frame = buffer.drain(..16 + len).collect::<Vec<_>>();
                        let sequence = u64::from_be_bytes(frame[8..16].try_into().unwrap());
                        return (frame[0], sequence, frame[16..].to_vec());
                    }
                }
                buffer.extend(response.chunk().await.unwrap().expect("terminal frame"));
            }
        })
        .await
        .expect("record arrived promptly")
    }
}
