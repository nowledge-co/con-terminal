//! Opt-in, deterministic CPU measurements. Never read the user's shell.
use super::VtScreen;
use std::time::Instant;

#[test]
#[ignore = "manual performance probe; run with --ignored --nocapture"]
fn portable_frame_latency() {
    const LINE: &str =
        "\x1b[32mworkspace\x1b[0m | 中文 e\u{301} 👩‍💻 | \x1b[48;2;33;42;49m  ready  \x1b[0m\r\n";
    for (cols, rows) in [(100, 30), (200, 60)] {
        for workload in ["key", "scroll", "tui", "resize"] {
            let screen = VtScreen::new(cols, rows, None).unwrap();
            screen.feed(LINE.repeat(rows as usize).as_bytes());
            let mut samples = Vec::with_capacity(300);
            let mut dirty = 0;
            let mut cache = super::RenderFrame::default();
            for n in 0..320 {
                let start = Instant::now();
                match workload {
                    "key" => screen.feed(if n % 2 == 0 { b"\rA" } else { b"\rB" }),
                    "scroll" => screen.feed(LINE.as_bytes()),
                    "tui" => screen.feed(if n % 2 == 0 {
                        b"\x1b[4;1H\x1b[34m123\x1b[m\x1b[9;1HX"
                    } else {
                        b"\x1b[4;1H456\x1b[9;1HY"
                    }),
                    _ => screen.resize(cols - (n % 2), rows, 8, 16).unwrap(),
                }
                let frame = screen.refresh_frame(&mut cache).expect("complete frame");
                screen.acknowledge_snapshot(frame.generation);
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(
                    frame.cells.len(),
                    usize::from(frame.cols) * usize::from(rows)
                );
                if n >= 20 {
                    samples.push(elapsed);
                    dirty += frame.dirty_rows.len();
                }
            }
            samples.sort_unstable();
            eprintln!(
                "{cols}x{rows} {workload} feed_to_snapshot_ns p50={} p95={} p99={} dirty_rows={:.1}",
                samples[149],
                samples[284],
                samples[296],
                dirty as f64 / 300.
            );
        }
    }
}

#[cfg(windows)]
const BURST: &str = "\x1b[32mready\x1b[m workspace | 中文 | 012345678901234567890123456789\r\n";

#[cfg(windows)]
#[test]
#[ignore = "subprocess fixture for conpty_transport"]
fn output_fixture() {
    use std::io::Write;
    // Redirected test runners can supply inherited pipe handles on Windows.
    // Address the attached pseudoconsole explicitly, even under SSH.
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .open("CONOUT$")
        .unwrap();
    for _ in 0..65536 {
        out.write_all(BURST.as_bytes()).unwrap();
    }
    out.write_all(b"CON_BENCH_COMPLETE\r\n").unwrap();
    out.flush().unwrap();
}

/// Same deterministic writer and ConPTY transport with and without parser
/// work. Count delivered bytes separately: conhost rewrites the VT stream.
#[cfg(windows)]
#[test]
#[ignore = "manual real ConPTY throughput probe"]
fn conpty_transport() {
    use crate::windows::conpty::{ConPty, PtySize};
    use std::{sync::mpsc, time::Duration};
    let exe = std::env::current_exe().unwrap();
    let command = format!(
        r#""{}" --exact vt::bench::output_fixture --ignored --nocapture"#,
        exe.display()
    );
    for parse in [false, true] {
        let screen = VtScreen::new(200, 60, None).unwrap();
        let (send, recv) = mpsc::channel();
        let mut bytes = 0usize;
        let mut chunks = 0usize;
        let mut tail = Vec::new();
        let marker = b"CON_BENCH_COMPLETE";
        let mut first = None;
        let start = Instant::now();
        let child = ConPty::spawn(
            &command,
            exe.parent(),
            PtySize {
                cols: 200,
                rows: 60,
            },
            move |data| {
                let first = *first.get_or_insert_with(Instant::now);
                if parse {
                    screen.feed(data);
                }
                bytes += data.len();
                chunks += 1;
                tail.extend_from_slice(data);
                if tail.windows(marker.len()).any(|w| w == marker) {
                    let _ =
                        send.send((bytes, chunks, first.duration_since(start), first.elapsed()));
                }
                tail.drain(..tail.len().saturating_sub(marker.len() - 1));
            },
            || {},
        )
        .unwrap();
        let (bytes, chunks, startup, elapsed) = recv
            .recv_timeout(Duration::from_secs(60))
            .expect("ConPTY never delivered final marker");
        eprintln!(
            "conpty parse={parse} source_bytes={} delivered={bytes} chunks={chunks} first_byte_ms={:.2} source_MB_s={:.2}",
            BURST.len() * 65536,
            startup.as_secs_f64() * 1000.,
            (BURST.len() * 65536) as f64 / elapsed.as_secs_f64() / 1e6
        );
        drop(child);
    }
}

#[cfg(windows)]
#[test]
#[ignore = "child of conpty_record_roundtrip"]
fn key_record_fixture() {
    use std::io::Write;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{Foundation::HANDLE, System::Console::*};
    if std::env::args().nth(1).as_deref() != Some("--exact") {
        return;
    }
    let input = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("CONIN$")
        .unwrap();
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .open("CONOUT$")
        .unwrap();
    let handle = HANDLE(input.as_raw_handle());
    // Assert the default console input mode without modifying it.
    let mut mode = CONSOLE_MODE::default();
    unsafe {
        GetConsoleMode(handle, &mut mode).unwrap();
        assert!(!mode.contains(ENABLE_VIRTUAL_TERMINAL_INPUT));
    }
    output.write_all(b"RECORD_READY\r\n").unwrap();
    for down in [true, false] {
        loop {
            let mut records = [INPUT_RECORD::default()];
            let mut count = 0;
            unsafe {
                ReadConsoleInputW(handle, &mut records, &mut count).unwrap();
            }
            if count == 0 || records[0].EventType != KEY_EVENT as u16 {
                continue;
            }
            // SAFETY: the union discriminator was checked above.
            let key = unsafe { records[0].Event.KeyEvent };
            assert_eq!(key.wVirtualKeyCode, 38);
            assert_eq!(key.wVirtualScanCode, 72);
            assert_eq!(key.bKeyDown.as_bool(), down);
            break;
        }
    }
    output.write_all(b"RECORD_OK\r\n").unwrap();
}

#[cfg(windows)]
#[test]
#[ignore = "requires Windows ConPTY and a linked libghostty-vt"]
fn conpty_record_roundtrip() {
    use super::{VtKeyAction, VtKeyEvent};
    use crate::windows::conpty::{ConPty, PtySize};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;
    let pty = ConPty::prepare().unwrap();
    let writer = pty.writer();
    let vt = Arc::new(
        VtScreen::new_with_write_pty(
            80,
            24,
            None,
            Some(Arc::new(move |data, class| writer.write_all(data, class))),
        )
        .unwrap(),
    );
    let reader = vt.clone();
    let exe = std::env::current_exe().unwrap();
    let (tx, rx) = mpsc::channel();
    let mut tail = Vec::new();
    let child = pty
        .spawn(
            &format!(
                r#""{}" --exact vt::bench::key_record_fixture --ignored --nocapture"#,
                exe.display()
            ),
            exe.parent(),
            PtySize { cols: 80, rows: 24 },
            move |data| {
                reader.feed(data);
                tail.extend_from_slice(data);
                for marker in ["RECORD_READY", "RECORD_OK"] {
                    if tail.windows(marker.len()).any(|s| s == marker.as_bytes()) {
                        let _ = tx.send(marker);
                        tail.clear();
                    }
                }
                tail.drain(..tail.len().saturating_sub(16));
            },
            || {},
        )
        .unwrap();
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).unwrap(),
        "RECORD_READY"
    );
    for action in [VtKeyAction::Press, VtKeyAction::Release] {
        let result = vt
            .send_conpty_key(&VtKeyEvent {
                key: "up",
                text: "",
                unshifted_codepoint: None,
                action,
                modifiers: Default::default(),
                consumed_modifiers: Default::default(),
            })
            .unwrap();
        assert!(result.output_accepted && result.report_releases);
    }
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).unwrap(),
        "RECORD_OK"
    );
    drop(child);
}
