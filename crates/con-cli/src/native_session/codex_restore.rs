//! Coordinate the expensive account bootstrap across independent PTYs/windows.
//! Never hold a permit for the interactive lifetime of a conversation.
use super::*;
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    thread,
    time::{Duration, Instant},
};

const STARTUP: Duration = Duration::from_secs(22);
const RETRY: &str = "Workspace connection timed out. Check your network, then choose Resume Agent Session in the terminal menu.";

struct Slot(File);

impl Drop for Slot {
    fn drop(&mut self) {
        // A concurrent fork can temporarily inherit this descriptor until exec.
        // Release the advisory lock even while that copy is still open.
        let _ = self.0.unlock();
    }
}

fn try_slot(dir: &Path) -> std::io::Result<Option<Slot>> {
    std::fs::create_dir_all(dir)?;
    for n in 0..2 {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(dir.join(format!("codex-start-{n}.lock")))?;
        match file.try_lock() {
            Ok(()) => return Ok(Some(Slot(file))),
            Err(std::fs::TryLockError::WouldBlock) => continue,
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    Ok(None)
}

fn acquire() -> Result<Option<Slot>> {
    let dir = con_paths::app_cache_dir().join("native-session");
    let start = Instant::now();
    let mut waiting = false;
    loop {
        match try_slot(&dir) {
            Ok(Some(permit)) => return Ok(Some(permit)),
            // A read-only cache must not prevent native resume.
            Err(_) => return Ok(None),
            Ok(None) => {
                ensure!(
                    start.elapsed() < Duration::from_secs(26),
                    "Other sessions are still starting. Choose Resume Agent Session in the terminal menu to try again."
                );
                if !waiting && start.elapsed() >= Duration::from_secs(1) {
                    eprintln!("con: Waiting for other Codex sessions to start…");
                    waiting = true;
                }
                thread::sleep(Duration::from_millis(125));
            }
        }
    }
}

const TIMEOUTS: [&[u8]; 2] = [
    b"Error: account/read failed: account/read failed: workspace routing discovery timed out (code -32603)\n",
    b"Error: account/read failed: workspace routing discovery timed out (code -32603)\n",
];

// Only replace an exact, standalone startup failure. Stop inspecting on the
// first different byte, including an unsent draft, and stream everything else.
fn forward(mut input: impl Read, mut output: impl Write) -> std::io::Result<bool> {
    let mut buf = [0; 128];
    let mut len = 0;
    loop {
        let n = input.read(&mut buf[len..])?;
        if n == 0 {
            if TIMEOUTS.contains(&&buf[..len]) {
                return Ok(true);
            }
            output.write_all(&buf[..len])?;
            return Ok(false);
        }
        len += n;
        if !TIMEOUTS.iter().any(|line| line.starts_with(&buf[..len])) {
            output.write_all(&buf[..len])?;
            std::io::copy(&mut input, &mut output)?;
            return Ok(false);
        }
    }
}

fn retry_ready() -> bool {
    // Never read or replay input. A closed tty, pending input or a suspended
    // job leaves the next launch to the user.
    let mut stdin = libc::pollfd {
        fd: libc::STDIN_FILENO,
        events: libc::POLLIN,
        revents: 0,
    };
    unsafe { libc::tcgetpgrp(stdin.fd) == libc::getpgrp() && libc::poll(&mut stdin, 1, 0) == 0 }
}

pub(super) fn run(
    mut command: Command,
    reference: &NativeAgentSession,
    store: &Path,
    started: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let mut ack = Some(started);
    command.env("RUST_LIB_BACKTRACE", "0");
    for attempt in 0..2 {
        let mut permit = acquire()?;
        ensure!(
            reference.config_dir.canonicalize()? == store,
            "The saved Codex store changed during recovery"
        );
        validate_resume_history(reference, store)?;
        if attempt > 0 {
            ensure!(
                retry_ready() && matches!(codex_has_history_writer(reference), Ok(false)),
                "{RETRY}"
            );
        }
        let begin = Instant::now();
        let mut child = command
            .stderr(Stdio::piped())
            .spawn()
            .context("Codex could not start")?;
        let err = child.stderr.take().expect("piped Codex stderr");
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(forward(err, std::io::stderr()).unwrap_or(false));
        });
        if let Some(ack) = ack.take()
            && ack().is_err()
        {
            eprintln!("con: Could not confirm startup. Check this terminal before retrying.");
        }
        let mut linked = false;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            linked = codex_has_history_writer(reference).unwrap_or(true);
            if linked || begin.elapsed() >= STARTUP {
                drop(permit.take());
                break child.wait()?;
            }
            thread::sleep(Duration::from_millis(100));
        };
        drop(permit);
        // Descendants can inherit stderr. A missing EOF is never retry evidence.
        let timeout = rx.recv_timeout(Duration::from_millis(250)).unwrap_or(false);
        if status.success() {
            return Ok(());
        }
        ensure!(
            timeout,
            "Check the terminal before choosing Resume Agent Session."
        );
        ensure!(
            attempt == 0
                && status.code() == Some(1)
                && !linked
                && begin.elapsed() < STARTUP
                && retry_ready(),
            "{RETRY}"
        );
        eprintln!("con: Workspace connection timed out. Retrying once in 2 seconds…");
        thread::sleep(Duration::from_secs(2));
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_helpers_release_slots_without_unlinking() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let first = try_slot(&root).unwrap().unwrap();
        let second = try_slot(&root).unwrap().unwrap();
        assert!(try_slot(&root).unwrap().is_none());
        let inherited = first.0.try_clone().unwrap();
        drop(first);
        assert!(try_slot(&root).unwrap().is_some());
        drop(inherited);
        drop(second);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_complete_standalone_diagnostic_is_replaced() {
        for line in TIMEOUTS {
            let mut out = Vec::new();
            assert!(forward((&line[..18]).chain(&line[18..]), &mut out).unwrap());
            assert!(out.is_empty());
            for text in [&line[..18], b"Unsent draft:\n", b"\xff\x00"] {
                let input = [line, text].concat();
                assert!(!forward(&input[..], &mut out).unwrap());
                assert_eq!(out, input);
                out.clear();
            }
            assert!(!forward(&line[..18], &mut out).unwrap());
            assert_eq!(out, &line[..18]);
        }
    }
}
