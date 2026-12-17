//! Ownership and replay for the embedded Ghostty capture ABI.

use std::{
    ffi::c_void,
    ptr::{self, NonNull},
    sync::Arc,
};

use con_terminal::remote_stream::{
    Journal, Kind, MAX_CHECKPOINT_BYTES, Record, SurfaceOutput, SurfaceReadError, TerminalSize,
};
use parking_lot::Mutex;
use tokio::sync::watch;

const JOURNAL_BYTES: usize = 512 * 1024;
const STOPPED_WRITER: i32 = -5;

#[repr(C)]
pub struct CaptureCallbacks {
    pub userdata: *const c_void,
    pub output: unsafe extern "C" fn(*const c_void, u64, *const u8, usize),
    pub resize: unsafe extern "C" fn(*const c_void, u64, u16, u16, u32, u32),
    pub invalidate: unsafe extern "C" fn(*const c_void, u64),
}

#[repr(C)]
pub struct SnapshotWriter {
    pub write: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> bool,
    pub userdata: *mut c_void,
}

#[derive(Clone, Copy)]
pub struct CaptureApi {
    pub set: unsafe extern "C" fn(*mut c_void, *const CaptureCallbacks),
    pub snapshot: unsafe extern "C" fn(*mut c_void, SnapshotWriter, *mut u64) -> i32,
    pub viewport_prefix: fn(&[u8]) -> Option<usize>,
}

struct Observer {
    journal: Mutex<Journal>,
    change: watch::Sender<()>,
}

struct Surface {
    handle: Option<NonNull<c_void>>,
    observer: Option<Arc<Observer>>,
    attached: bool,
}

// SAFETY: Only the parser-only capture API receives this pointer. The state
// lock serializes capture calls with detach and the owning surface's free.
unsafe impl Send for Surface {}

struct Capture {
    api: CaptureApi,
    surface: Mutex<Surface>,
}

impl Capture {
    fn detach(&self, surface: &mut Surface) {
        if let Some(observer) = surface.observer.take() {
            if let Some(handle) = surface.handle.filter(|_| surface.attached) {
                // SAFETY: the handle is alive under the state lock, and stopping
                // capture waits until Ghostty's last callback has returned.
                unsafe { (self.api.set)(handle.as_ptr(), ptr::null()) };
            }
            surface.attached = false;
            observer.change.send_replace(());
        }
    }
}

/// Held by the desktop surface. Drop before freeing the native surface.
pub struct CaptureOwner(Arc<Capture>);

#[cfg(con_ghostty_surface_capture)]
unsafe extern "C" {
    fn ghostty_surface_set_capture(handle: *mut c_void, callbacks: *const CaptureCallbacks);
    fn ghostty_surface_capture_snapshot(
        handle: *mut c_void,
        writer: SnapshotWriter,
        cursor: *mut u64,
    ) -> i32;
    fn ghostty_surface_capture_snapshot_prefix(bytes: *const u8, length: usize) -> usize;
}

impl CaptureOwner {
    #[cfg(con_ghostty_surface_capture)]
    pub unsafe fn embedded(handle: NonNull<c_void>) -> Self {
        let api = CaptureApi {
            set: ghostty_surface_set_capture,
            snapshot: ghostty_surface_capture_snapshot,
            viewport_prefix: |bytes| {
                // SAFETY: Ghostty validates the borrowed prefix synchronously.
                let length =
                    unsafe { ghostty_surface_capture_snapshot_prefix(bytes.as_ptr(), bytes.len()) };
                (length > 0).then_some(length)
            },
        };
        unsafe { Self::new(handle, api) }
    }

    /// # Safety
    /// The handle must stay valid until this owner has been dropped. The owner
    /// exclusively controls its capture registration. The API must serialize
    /// detach with callbacks and borrow the writer synchronously.
    pub unsafe fn new(handle: NonNull<c_void>, api: CaptureApi) -> Self {
        Self(Arc::new(Capture {
            api,
            surface: Mutex::new(Surface {
                handle: Some(handle),
                observer: None,
                attached: false,
            }),
        }))
    }

    pub fn open(&self) -> Option<NativeCaptureOutput> {
        let mut surface = self.0.surface.lock();
        surface.handle?;
        if surface.observer.is_some() {
            return None;
        }
        let mut journal = Journal::new(JOURNAL_BYTES);
        journal.invalidate_at(1);
        let observer = Arc::new(Observer {
            journal: Mutex::new(journal),
            change: watch::Sender::new(()),
        });
        surface.observer = Some(observer.clone());
        Some(NativeCaptureOutput {
            capture: self.0.clone(),
            observer,
        })
    }
}

impl Drop for CaptureOwner {
    fn drop(&mut self) {
        let mut surface = self.0.surface.lock();
        self.0.detach(&mut surface);
        surface.handle = None;
    }
}

pub struct NativeCaptureOutput {
    capture: Arc<Capture>,
    observer: Arc<Observer>,
}

impl NativeCaptureOutput {
    fn is_current(&self, surface: &Surface) -> bool {
        surface
            .observer
            .as_ref()
            .is_some_and(|observer| Arc::ptr_eq(observer, &self.observer))
    }
}

impl SurfaceOutput for NativeCaptureOutput {
    fn changes(&self) -> watch::Receiver<()> {
        self.observer.change.subscribe()
    }

    fn checkpoint(&self) -> Result<Record, SurfaceReadError> {
        let mut snapshot = SnapshotBuffer::default();
        let mut cursor = 0;
        let result = {
            let mut surface = self.capture.surface.lock();
            let handle = surface.handle.ok_or(SurfaceReadError)?;
            if !self.is_current(&surface) {
                return Err(SurfaceReadError);
            }
            if !surface.attached {
                let callbacks = CaptureCallbacks {
                    userdata: Arc::as_ptr(&self.observer).cast(),
                    output,
                    resize,
                    invalidate,
                };
                // SAFETY: the native surface copies callbacks. The registered
                // observer remains alive until the synchronized detach returns.
                unsafe { (self.capture.api.set)(handle.as_ptr(), &callbacks) };
                surface.attached = true;
            }
            // Do not hold the journal lock through native parser calls. Its
            // output callback acquires that lock while holding the parser lock.
            let writer = SnapshotWriter {
                write: append_snapshot,
                userdata: (&raw mut snapshot).cast(),
            };
            // SAFETY: the writer and its storage are borrowed synchronously.
            unsafe { (self.capture.api.snapshot)(handle.as_ptr(), writer, &mut cursor) }
        };
        let kind = if result == 0 {
            Kind::Checkpoint
        } else if result == STOPPED_WRITER && snapshot.exceeded_budget {
            let length =
                (self.capture.api.viewport_prefix)(&snapshot.bytes).ok_or(SurfaceReadError)?;
            if !(1..=snapshot.bytes.len()).contains(&length) {
                return Err(SurfaceReadError);
            }
            snapshot
                .bytes
                .truncate(crate::viewport_images::viewport_end(
                    &snapshot.bytes,
                    length,
                ));
            Kind::ViewportCheckpoint
        } else {
            return Err(SurfaceReadError);
        };

        let surface = self.capture.surface.lock();
        if !self.is_current(&surface) {
            return Err(SurfaceReadError);
        }
        self.observer
            .journal
            .lock()
            .checkpoint_at(cursor, kind, snapshot.bytes)
            .ok_or(SurfaceReadError)
    }

    fn replay_after(&self, sequence: u64, limit: usize) -> Option<Vec<Record>> {
        let surface = self.capture.surface.lock();
        if !self.is_current(&surface) || !surface.attached {
            return None;
        }
        self.observer.journal.lock().replay_after(sequence, limit)
    }
}

impl Drop for NativeCaptureOutput {
    fn drop(&mut self) {
        let mut surface = self.capture.surface.lock();
        if self.is_current(&surface) {
            self.capture.detach(&mut surface);
        }
    }
}

unsafe extern "C" fn output(userdata: *const c_void, cursor: u64, data: *const u8, len: usize) {
    // SAFETY: the registration retains this observer through the callback.
    let observer = unsafe { &*userdata.cast::<Observer>() };
    if len > con_terminal::remote_stream::MAX_OUTPUT_BYTES || data.is_null() || len == 0 {
        observer.journal.lock().invalidate_at(cursor);
    } else {
        // SAFETY: Ghostty provides a borrowed buffer for the callback.
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        observer.journal.lock().output_at(cursor, bytes);
    }
    observer.change.send_replace(());
}

unsafe extern "C" fn resize(
    userdata: *const c_void,
    cursor: u64,
    columns: u16,
    rows: u16,
    cell_width: u32,
    cell_height: u32,
) {
    // SAFETY: the registration retains this observer through the callback.
    let observer = unsafe { &*userdata.cast::<Observer>() };
    observer.journal.lock().resize_at(
        cursor,
        TerminalSize {
            columns,
            rows,
            cell_width,
            cell_height,
        },
    );
    observer.change.send_replace(());
}

unsafe extern "C" fn invalidate(userdata: *const c_void, cursor: u64) {
    // SAFETY: the registration retains this observer through the callback.
    let observer = unsafe { &*userdata.cast::<Observer>() };
    observer.journal.lock().invalidate_at(cursor);
    observer.change.send_replace(());
}

#[derive(Default)]
struct SnapshotBuffer {
    bytes: Vec<u8>,
    exceeded_budget: bool,
}

unsafe extern "C" fn append_snapshot(userdata: *mut c_void, data: *const u8, len: usize) -> bool {
    if len == 0 {
        return true;
    }
    if data.is_null() {
        return false;
    }
    // SAFETY: storage and bytes are valid for this synchronous callback.
    let snapshot = unsafe { &mut *userdata.cast::<SnapshotBuffer>() };
    let kept = len.min(MAX_CHECKPOINT_BYTES - snapshot.bytes.len());
    let required = snapshot.bytes.len() + kept;
    if required > snapshot.bytes.capacity()
        && snapshot
            .bytes
            .try_reserve_exact(required.next_power_of_two() - snapshot.bytes.len())
            .is_err()
    {
        return false;
    }
    snapshot
        .bytes
        .extend_from_slice(unsafe { std::slice::from_raw_parts(data, kept) });
    snapshot.exceeded_budget = kept < len;
    !snapshot.exceeded_budget
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    type SnapshotGate = (mpsc::SyncSender<()>, mpsc::Receiver<()>);

    #[derive(Default)]
    struct Fixture {
        callbacks: Mutex<Option<CaptureCallbacks>>,
        gate: Mutex<Option<SnapshotGate>>,
    }

    unsafe extern "C" fn set(handle: *mut c_void, callbacks: *const CaptureCallbacks) {
        let fixture = unsafe { &*handle.cast::<Fixture>() };
        let mut current = fixture.callbacks.lock();
        *current = unsafe { callbacks.as_ref() }.map(|callbacks| CaptureCallbacks {
            userdata: callbacks.userdata,
            output: callbacks.output,
            resize: callbacks.resize,
            invalidate: callbacks.invalidate,
        });
    }

    unsafe extern "C" fn snapshot(
        handle: *mut c_void,
        writer: SnapshotWriter,
        cursor: *mut u64,
    ) -> i32 {
        let fixture = unsafe { &*handle.cast::<Fixture>() };
        let active = fixture.callbacks.lock();
        let callbacks = active.as_ref().unwrap();
        if let Some((entered, release)) = fixture.gate.lock().take() {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        let checkpoint = b"old screen";
        unsafe {
            (writer.write)(writer.userdata, checkpoint.as_ptr(), checkpoint.len());
            *cursor = 1;
            // Reproduce native events being recorded before the consumer can
            // publish the checkpoint returned by the capture call.
            (callbacks.resize)(callbacks.userdata, 2, 80, 24, 8, 16);
            let next = b"next PTY output";
            (callbacks.output)(callbacks.userdata, 3, next.as_ptr(), next.len());
        }
        0
    }

    fn fixture_owner(fixture: &Fixture) -> CaptureOwner {
        let api = CaptureApi {
            set,
            snapshot,
            viewport_prefix: |_| None,
        };
        unsafe { CaptureOwner::new(NonNull::from(fixture).cast(), api) }
    }

    #[test]
    fn embedded_capture_keeps_exact_cursors_and_releases_the_registration() {
        let fixture = Fixture::default();
        let owner = fixture_owner(&fixture);
        let remote = owner.open().unwrap();
        assert!(owner.open().is_none());
        assert!(fixture.callbacks.lock().is_none());
        assert!(remote.replay_after(1, 8).is_none());
        let checkpoint = remote.checkpoint().unwrap();
        assert_eq!(checkpoint.sequence, 1);
        let replay = remote.replay_after(checkpoint.sequence, 8).unwrap();
        assert_eq!(replay[0].kind, Kind::Resize);
        assert_eq!(replay[1].payload(), b"next PTY output");
        {
            let active = fixture.callbacks.lock();
            let callbacks = active.as_ref().unwrap();
            unsafe { (callbacks.invalidate)(callbacks.userdata, 4) };
        }
        assert!(remote.replay_after(3, 8).is_none());
        drop(remote);
        assert!(fixture.callbacks.lock().is_none());

        let reopened = owner.open().unwrap();
        let mut changes = reopened.changes();
        drop(owner);
        assert!(fixture.callbacks.lock().is_none());
        assert!(changes.has_changed().unwrap());
        changes.borrow_and_update();
        assert!(reopened.checkpoint().is_err());
        assert!(reopened.replay_after(1, 8).is_none());
    }

    #[test]
    fn oversized_capture_keeps_only_a_validated_viewport_at_the_native_cursor() {
        unsafe extern "C" fn oversized(
            _: *mut c_void,
            writer: SnapshotWriter,
            cursor: *mut u64,
        ) -> i32 {
            let bytes = vec![0x7f; MAX_CHECKPOINT_BYTES + 1];
            unsafe {
                if (writer.write)(writer.userdata, bytes.as_ptr(), bytes.len()) {
                    return 0;
                }
                *cursor = 1;
            }
            STOPPED_WRITER
        }

        let fixture = Fixture::default();
        let api = CaptureApi {
            set,
            snapshot: oversized,
            viewport_prefix: |bytes| {
                (bytes.len() == MAX_CHECKPOINT_BYTES && bytes[0] == 0x7f).then_some(16)
            },
        };
        let owner = unsafe { CaptureOwner::new(NonNull::from(&fixture).cast(), api) };
        let remote = owner.open().unwrap();
        let checkpoint = remote.checkpoint().unwrap();
        assert_eq!(checkpoint.kind, Kind::ViewportCheckpoint);
        assert_eq!(checkpoint.sequence, 1);
        assert_eq!(checkpoint.payload(), &[0x7f; 16]);
    }

    #[test]
    fn owner_close_waits_for_inflight_capture_and_rejects_later_reads() {
        let fixture = Fixture::default();
        let owner = fixture_owner(&fixture);
        let output = Arc::new(owner.open().unwrap());
        let (entered, waiting) = mpsc::sync_channel(0);
        let (release, proceed) = mpsc::channel();
        *fixture.gate.lock() = Some((entered, proceed));

        let capturing = {
            let output = output.clone();
            std::thread::spawn(move || output.checkpoint())
        };
        waiting.recv_timeout(Duration::from_secs(3)).unwrap();
        let (closed, finished) = mpsc::channel();
        let closing = std::thread::spawn(move || {
            drop(owner);
            closed.send(()).unwrap();
        });
        assert!(matches!(
            finished.recv_timeout(Duration::from_millis(30)),
            Err(mpsc::RecvTimeoutError::Timeout),
        ));
        release.send(()).unwrap();
        let _checkpoint = capturing.join().unwrap();
        closing.join().unwrap();
        assert!(fixture.callbacks.lock().is_none());
        assert!(output.checkpoint().is_err());
        assert!(output.replay_after(1, 8).is_none());
    }
}
