//! Share the live VT state without retaining its parser after the PTY closes.
use std::sync::{Arc, Weak};

use con_terminal::remote_stream::{Journal, Record, SurfaceOutput, SurfaceReadError, TerminalSize};
use tokio::sync::watch;

use super::{
    GHOSTTY_SUCCESS, GhosttyWriter, VtScreen, ghostty_snapshot_encode, remote_snapshot_write,
    set_snapshot_continuation_limit,
};

pub(super) struct RemoteJournal {
    journal: Journal,
    changes: watch::Sender<()>,
}

impl RemoteJournal {
    pub(super) fn output(&mut self, bytes: &[u8]) {
        self.journal.output(bytes);
        if !bytes.is_empty() {
            self.changes.send_replace(());
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.journal.invalidate();
        self.changes.send_replace(());
    }

    pub(super) fn resize(&mut self, size: TerminalSize) {
        self.journal.resize(size);
        self.changes.send_replace(());
    }
}

pub struct RemoteVtOutput {
    parser: Weak<VtScreen>,
    changes: watch::Receiver<()>,
}

impl VtScreen {
    /// Enable an explicitly approved share for the current parser incarnation.
    /// Dropping its output handle ends capture and releases the replay buffer.
    pub fn open_remote_output(self: &Arc<Self>) -> anyhow::Result<RemoteVtOutput> {
        let mut inner = self.inner.lock();
        anyhow::ensure!(inner.remote.is_none(), "terminal is already shared");
        set_snapshot_continuation_limit(inner.terminal, 4096)?;
        let (changes, receiver) = watch::channel(());
        inner.remote = Some(RemoteJournal {
            journal: Journal::new(512 * 1024),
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
        let mut bytes = Vec::<u8>::new();
        let writer = GhosttyWriter {
            write: Some(remote_snapshot_write),
            userdata: (&raw mut bytes).cast(),
        };
        // SAFETY: the terminal is alive under the lock; the callback is
        // synchronous and borrows the buffer only for this call.
        let rc = unsafe { ghostty_snapshot_encode(inner.terminal, writer) };
        if rc != GHOSTTY_SUCCESS {
            return Err(SurfaceReadError);
        }
        inner
            .remote
            .as_mut()
            .ok_or(SurfaceReadError)?
            .journal
            .checkpoint(bytes)
            .ok_or(SurfaceReadError)
    }

    fn replay_after(&self, sequence: u64, limit: usize) -> Option<Vec<Record>> {
        self.parser
            .upgrade()?
            .inner
            .lock()
            .remote
            .as_ref()?
            .journal
            .replay_after(sequence, limit)
    }
}

impl Drop for RemoteVtOutput {
    fn drop(&mut self) {
        if let Some(parser) = self.parser.upgrade() {
            let mut inner = parser.inner.lock();
            inner.remote.take();
            if let Err(error) = set_snapshot_continuation_limit(inner.terminal, 0) {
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
        Capability, Principal, Scope, cloudflare::AccessVerifier, http::RemoteOrigin,
    };
    use reqwest::{Client, Response, header};
    use serde_json::{Value, json};

    use super::VtScreen;

    #[tokio::test]
    async fn native_vt_checkpoint_and_live_output_reach_paired_reader() {
        const ORIGIN: &str = "https://con.example";
        let fixture: Value =
            serde_json::from_str(include_str!("../../../con-remote/src/fixtures/access.json"))
                .unwrap();
        let verifier = AccessVerifier::new("con-fixture", "con-test").unwrap();
        let host = RemoteOrigin::new(ORIGIN, verifier, Duration::from_mins(10)).unwrap();
        host.replace_access_keys(
            serde_json::to_vec(&fixture["keys"]).unwrap(),
            Instant::now() + Duration::from_mins(1),
        );

        let parser = Arc::new(VtScreen::new(80, 24, None).unwrap());
        parser.feed(b"\x1b[?1049h\x1b[31mReady");
        let surface = host.register_view();
        let epoch = host
            .publish_output(surface, Arc::new(parser.open_remote_output().unwrap()))
            .unwrap();
        let code = host
            .begin_pairing(
                Principal {
                    issuer: "https://con-fixture.cloudflareaccess.com".into(),
                    subject: "fixture-user".into(),
                },
                Scope::Surface(surface),
                Capability::View,
            )
            .unwrap();
        let listener = RemoteOrigin::bind(0).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(host.clone().serve(listener, async move {
            let _ = shutdown.await;
        }));

        let client = Client::builder().no_proxy().build().unwrap();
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
