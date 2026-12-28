//! Process lifetime leases. Never unlink a lock file: a waiting launcher could
//! otherwise lock the old inode while another process locks its replacement.
use con_core::session::{GlobalHistoryState, Session};
use std::{
    fs::{File, OpenOptions},
    io,
    path::Path,
    sync::OnceLock,
};

static WRITERS: OnceLock<Writers> = OnceLock::new();

struct Writers {
    layout: Option<File>,
    history: Option<File>,
}

pub fn init() {
    WRITERS.get_or_init(|| {
        Writers::acquire(
            &Session::session_path(),
            &GlobalHistoryState::history_path(),
        )
    });
}

pub fn owns_layout() -> bool {
    WRITERS
        .get()
        .is_some_and(|writers| writers.layout.is_some())
}

pub fn owns_history() -> bool {
    WRITERS
        .get()
        .is_some_and(|writers| writers.history.is_some())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveLimit {
    Temporary,
    History,
}

pub fn save_limit() -> Option<SaveLimit> {
    WRITERS.get()?.limit()
}

impl Writers {
    fn limit(&self) -> Option<SaveLimit> {
        if self.layout.is_none() {
            Some(SaveLimit::Temporary)
        } else if self.history.is_none() {
            Some(SaveLimit::History)
        } else {
            None
        }
    }

    fn acquire(layout: &Path, history: &Path) -> Self {
        // Never promote a stale secondary snapshot after the owner quits.
        // Claim layout first so two concurrent launches cannot split the pair.
        let layout = claim(layout);
        let history = layout.as_ref().and_then(|_| claim(history));
        Self { layout, history }
    }
}

fn claim(path: &Path) -> Option<File> {
    match lock(path) {
        Ok(file) => Some(file),
        Err(error) => {
            log::warn!(
                "Not saving {} in this process ({error}). Use New Window in the original instance or restart con after closing other instances.",
                path.display()
            );
            None
        }
    }
}

fn lock(path: &Path) -> io::Result<File> {
    // History writes follow existing dotfile links. Lock the same destination.
    let target = match path.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => path.canonicalize()?,
        Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
        _ => path.to_owned(),
    };
    let sidecar = target.with_added_extension("writer.lock");
    if let Some(parent) = sidecar.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match sidecar.symlink_metadata() {
        Ok(meta) if !meta.is_file() => {
            return Err(io::Error::other("expected regular writer lock"));
        }
        Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(sidecar)?;
    file.try_lock()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn competing_launch_survives_replacement_and_releases_on_exit() {
        const CHILD: &str = "CON_TEST_STATE_WRITER_DIR";
        if let Some(dir) = std::env::var_os(CHILD) {
            let dir = Path::new(&dir);
            let writers = Writers::acquire(&dir.join("session.json"), &dir.join("history.json"));
            let expected = dir.join("available").exists();
            assert_eq!(writers.limit(), (!expected).then_some(SaveLimit::Temporary));
            assert_eq!(writers.layout.is_some(), expected);
            assert_eq!(writers.history.is_some(), expected);
            let isolated = Writers::acquire(&dir.join("other.json"), &dir.join("history.json"));
            assert_eq!(isolated.limit(), Some(SaveLimit::History));
            assert!(isolated.layout.is_some());
            assert!(isolated.history.is_none());
            std::fs::write(dir.join("checked"), []).unwrap();
            // Bypass destructors to exercise kernel cleanup on abrupt exit.
            std::process::exit(0);
        }
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let launch = || {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "state_writer::tests::competing_launch_survives_replacement_and_releases_on_exit"])
                .env(CHILD, dir)
                .status().unwrap();
            assert!(status.success());
            std::fs::remove_file(dir.join("checked")).unwrap();
        };
        let layout = dir.join("session.json");
        let history = dir.join("history.json");
        let owner = Writers::acquire(&layout, &history);
        assert!(owner.layout.is_some() && owner.history.is_some());
        for path in [&layout, &history] {
            con_update::write_atomic(path, b"old").unwrap();
            con_update::write_atomic(path, b"new").unwrap();
        }
        launch();
        drop(owner);
        std::fs::write(dir.join("available"), []).unwrap();
        launch();
        let next = Writers::acquire(&layout, &history);
        assert!(next.layout.is_some() && next.history.is_some());
    }

    #[cfg(unix)]
    #[test]
    fn history_alias_contends_and_lock_links_are_rejected() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let history = root.path().join("history.json");
        std::fs::write(&history, b"{}").unwrap();
        let alias = root.path().join("alias.json");
        symlink(&history, &alias).unwrap();
        let owner = lock(&history).unwrap();
        assert_eq!(lock(&alias).unwrap_err().kind(), io::ErrorKind::WouldBlock);
        drop(owner);
        let other = root.path().join("other.json");
        symlink(&history, other.with_added_extension("writer.lock")).unwrap();
        assert!(lock(&other).is_err());
    }
}
