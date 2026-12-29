//! Observe only the exec'd TUI's native presence descriptor. No profile edits,
//! server-wide history scans, transcript reads or terminal output parsing.
use super::*;
use std::{ffi::OsString, time::Duration};

pub(super) fn default_environment() -> bool {
    [
        "ANTIGRAVITY_CONVERSATION_ID",
        "ANTIGRAVITY_ROOT_CONVERSATION_ID",
        "ANTIGRAVITY_APP_DATA_DIR",
        "ANTIGRAVITY_CONFIG_REL_DIR",
        "ANTIGRAVITY_GEMINI_DIR",
    ]
    .iter()
    .all(|key| std::env::var_os(key).is_none())
}

pub(super) fn interactive(args: &[OsString]) -> bool {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let Some(arg) = arg.to_str() else {
            return false;
        };
        match arg.split('=').next().unwrap_or("") {
            "--continue" | "-c" | "--no-server" | "--sandbox" => {}
            "--model"
            | "--mode"
            | "--effort"
            | "--conversation"
            | "--resume"
            | "-r"
            | "--agent"
            | "--prompt-interactive"
            | "-i"
            | "--add-dir" => {
                if !arg.contains('=') && args.next().is_none() {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

pub(super) fn start(executable: &Path) {
    let (Ok(cli), Ok(path)) = (std::env::current_exe(), executable.canonicalize()) else {
        return;
    };
    // The launcher immediately execs agy, preserving PID, signals and TTY.
    let _observer = Command::new(cli)
        .args([
            "native-session",
            "observe-agy",
            &std::process::id().to_string(),
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub(super) fn history(store: &Path, id: &str) -> Option<PathBuf> {
    if uuid::Uuid::parse_str(id).ok()?.to_string() != id {
        return None;
    }
    let db = store.join("conversations").join(format!("{id}.db"));
    (db.is_file() && db.canonicalize().ok()? == db).then_some(db)
}

fn current(store: &Path, paths: &[PathBuf]) -> Option<NativeAgentSession> {
    let presence = store.join("presence");
    let mut locks = paths
        .iter()
        .filter(|p| p.parent() == Some(&presence) && p.extension().is_some_and(|s| s == "lock"));
    let lock = locks.next()?;
    if locks.next().is_some() || lock.canonicalize().ok()? != *lock {
        return None;
    }
    let id = lock.file_stem()?.to_str()?;
    Some(NativeAgentSession {
        agent: "antigravity".into(),
        session_id: id.into(),
        config_dir: store.into(),
        cwd: std::env::current_dir().ok()?.canonicalize().ok()?,
        transcript_path: Some(history(store, id)?),
        ..Default::default()
    })
}

pub(super) fn observe(pid: u32, executable: &Path) -> Result<()> {
    let origin = std::env::var("CON_TERMINAL_CONTEXT")?;
    let socket = std::env::var_os("CON_SOCKET_PATH").context("Missing socket")?;
    let mut linked = None;
    let mut connected = false;
    let mut failures = 0;
    let mut attempts = 0;
    // getppid tracks the actual exec lineage, including after PID reuse.
    let is_parent = || unsafe { libc::getppid() } == pid as i32 && pid > 1;
    while is_parent() {
        std::thread::sleep(Duration::from_millis(if linked.is_some() {
            1500
        } else {
            500
        }));
        if !is_parent() {
            break;
        }
        if con_process::read_process(pid).is_none_or(|p| p.identity.executable != executable) {
            attempts += 1;
            if connected || attempts >= 6 {
                break;
            }
            continue;
        }
        connected = true;
        let Ok(store) = config_dir("antigravity") else {
            continue;
        };
        let Ok(paths) = con_agent::handoff::process_open_paths(pid as i32) else {
            continue;
        };
        let Some(reference) = current(&store, &paths) else {
            continue;
        };
        if linked.as_ref() == Some(&reference) || !is_parent() {
            continue;
        }
        if report(
            Path::new(&socket),
            &origin,
            Some(reference.clone()),
            None,
            None,
        )
        .is_ok()
        {
            linked = Some(reference);
            failures = 0;
        } else {
            failures += 1;
            if failures >= 3 {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_interactive_invocations_are_observed() {
        assert!(interactive(&[]));
        assert!(interactive(&[
            "--model".into(),
            "example".into(),
            "--no-server".into()
        ]));
        for flag in [
            "--print",
            "--remote-control",
            "--remote-agent",
            "--server",
            "--project",
            "--settings",
            "agentview",
            "acp",
            "conversations",
            "login",
        ] {
            assert!(!interactive(&[flag.into()]));
        }
    }

    #[test]
    fn ambiguous_or_missing_histories_do_not_link() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(uuid::Uuid::new_v4().to_string());
        let presence = root.join("presence");
        std::fs::create_dir_all(&presence).unwrap();
        std::fs::create_dir(root.join("conversations")).unwrap();
        let id = uuid::Uuid::new_v4();
        let lock = presence.join(format!("{id}.lock"));
        std::fs::write(&lock, "").unwrap();
        assert!(current(&root, std::slice::from_ref(&lock)).is_none());
        let db = root.join(format!("conversations/{id}.db"));
        std::fs::write(&db, "history").unwrap();
        assert!(current(&root, std::slice::from_ref(&lock)).is_some());
        assert!(current(&root, &[lock.clone(), presence.join("another.lock")]).is_none());
        std::fs::remove_file(&db).unwrap();
        std::os::unix::fs::symlink(&lock, &db).unwrap();
        assert!(current(&root, &[lock]).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
