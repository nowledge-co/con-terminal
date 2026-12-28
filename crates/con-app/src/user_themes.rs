//! Follows the user's theme files, so a theme that another program rewrites
//! reaches the open windows without a restart.
//!
//! One watcher serves every window. It reports themes; each workspace decides
//! whether the theme is the one it shows.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use con_terminal::{TerminalTheme, UserTheme};
use futures::{
    StreamExt,
    channel::mpsc,
    future::{Either, select},
};
use gpui::{App, AppContext, AsyncApp, Context, Entity, EventEmitter, Global, Task, WeakEntity};
use notify::{
    EventKind, RecursiveMode, Watcher,
    event::{AccessKind, AccessMode},
};
use parking_lot::Mutex;

/// Gathers the events of one write, and paces a program that rewrites the
/// theme continuously, such as a color picker.
const COALESCE: Duration = Duration::from_millis(100);
/// How long an unfinished file must stay untouched before its colors count as
/// deliberate.
const SETTLE: Duration = Duration::from_secs(1);

/// A user theme file now holds these colors.
pub(crate) struct UserThemeChanged(pub(crate) TerminalTheme);

pub(crate) struct UserThemes {
    _task: Task<()>,
}

impl EventEmitter<UserThemeChanged> for UserThemes {}

struct SharedUserThemes(Entity<UserThemes>);
impl Global for SharedUserThemes {}

/// The app-wide watcher, started by the first window.
pub(crate) fn shared(cx: &mut App) -> Entity<UserThemes> {
    if let Some(shared) = cx.try_global::<SharedUserThemes>() {
        return shared.0.clone();
    }
    let themes = cx.new(|cx| UserThemes::watch(TerminalTheme::user_themes_dir(), cx));
    cx.set_global(SharedUserThemes(themes.clone()));
    themes
}

/// What changed since the last read.
#[derive(Debug, Default, PartialEq)]
struct Changes {
    names: BTreeSet<String>,
    /// The folder itself came, went or lost events: watch it anew and read all.
    folder: bool,
}

impl Changes {
    /// Returns whether the event matters to any theme.
    fn record(&mut self, event: &notify::Result<notify::Event>, dir: &Path) -> bool {
        let Ok(event) = event else {
            self.folder = true;
            return true;
        };
        if event.need_rescan() {
            self.folder = true;
            return true;
        }
        // Reading a theme is itself an access; only a finished write counts.
        if matches!(event.kind, EventKind::Access(access)
            if access != AccessKind::Close(AccessMode::Write))
        {
            return false;
        }
        let mut relevant = false;
        for path in &event.paths {
            if path == dir {
                // Windows also reports writes inside a folder as a change to it.
                if !matches!(event.kind, EventKind::Access(_)) {
                    self.folder = true;
                    relevant = true;
                }
            } else if path.parent() == Some(dir)
                && let Some(name) = TerminalTheme::user_theme_name(path)
            {
                self.names.insert(name);
                relevant = true;
            }
        }
        relevant
    }
}

struct ThemeFolder {
    dir: PathBuf,
    watcher: notify::RecommendedWatcher,
    changes: Arc<Mutex<Changes>>,
}

impl ThemeFolder {
    fn new(dir: PathBuf, mut wake: mpsc::Sender<()>) -> notify::Result<Self> {
        // Start with a full read: a theme may have changed since the first
        // window loaded it.
        let changes = Arc::new(Mutex::new(Changes {
            folder: true,
            ..Changes::default()
        }));
        let _ = wake.try_send(());
        let recorded = changes.clone();
        let event_dir = dir.clone();
        let mut watcher = notify::recommended_watcher(move |event| {
            if recorded.lock().record(&event, &event_dir) {
                // A bounded wake queue coalesces bursts without blocking the
                // native filesystem callback.
                let _ = wake.try_send(());
            }
        })?;
        // The parent tells when the folder is created or replaced.
        if let Some(parent) = dir.parent()
            && let Err(error) = watcher.watch(parent, RecursiveMode::NonRecursive)
        {
            log::warn!("Cannot watch {}: {error}", parent.display());
        }
        Ok(Self {
            dir,
            watcher,
            changes,
        })
    }

    fn watch_dir(&mut self) {
        let _ = self.watcher.unwatch(&self.dir);
        if self.dir.is_dir()
            && let Err(error) = self.watcher.watch(&self.dir, RecursiveMode::NonRecursive)
        {
            log::warn!("Cannot watch {}: {error}", self.dir.display());
        }
    }

    /// Read the themes that changed, and those left `unfinished` earlier.
    fn read(&mut self, unfinished: &BTreeSet<String>) -> Vec<(String, UserTheme)> {
        let Changes { mut names, folder } = std::mem::take(&mut *self.changes.lock());
        if folder {
            self.watch_dir();
            names.extend(TerminalTheme::user_theme_names(&self.dir));
        }
        names.extend(unfinished.iter().cloned());
        names
            .into_iter()
            .filter_map(|name| {
                let theme = TerminalTheme::read_user_theme(&self.dir, &name)?;
                Some((name, theme))
            })
            .collect()
    }
}

impl UserThemes {
    fn watch(dir: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            _task: cx.spawn(async move |this, cx| follow(dir, this, cx).await),
        }
    }
}

async fn follow(dir: PathBuf, themes: WeakEntity<UserThemes>, cx: &mut AsyncApp) {
    let executor = cx.background_executor().clone();
    let (wake, mut woken) = mpsc::channel(1);
    let mut folder = match executor
        .spawn(async move { ThemeFolder::new(dir, wake) })
        .await
    {
        Ok(folder) => folder,
        Err(error) => {
            log::warn!("Theme files are not followed: {error}");
            return;
        }
    };

    let mut unfinished = BTreeSet::new();
    loop {
        // Nothing runs here until a file changes. The timer exists only while
        // an unfinished theme waits for the rest of its write.
        let settled = if unfinished.is_empty() {
            if woken.next().await.is_none() {
                return;
            }
            false
        } else {
            match select(woken.next(), executor.timer(SETTLE)).await {
                Either::Left((None, _)) => return,
                Either::Left((Some(()), _)) => false,
                Either::Right(_) => true,
            }
        };
        if !settled {
            executor.timer(COALESCE).await;
            while woken.try_recv().is_ok() {}
        }

        let waiting = std::mem::take(&mut unfinished);
        let (returned, read) = executor
            .spawn({
                let waiting = waiting.clone();
                async move {
                    let read = folder.read(&waiting);
                    (folder, read)
                }
            })
            .await;
        folder = returned;

        for (name, theme) in read {
            let theme = match theme {
                UserTheme::Complete(theme) => theme,
                UserTheme::Partial(theme) if settled && waiting.contains(&name) => {
                    let Some(theme) = theme else { continue };
                    theme
                }
                UserTheme::Partial(_) => {
                    unfinished.insert(name);
                    continue;
                }
            };
            if themes
                .update(cx, |_, cx| cx.emit(UserThemeChanged(theme)))
                .is_err()
            {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use notify::{
        Event,
        event::{CreateKind, DataChange, ModifyKind, RenameMode},
    };

    use super::*;

    fn record(kind: EventKind, path: &str) -> (bool, Changes) {
        let mut changes = Changes::default();
        let event = Ok(Event::new(kind).add_path(PathBuf::from(path)));
        let relevant = changes.record(&event, Path::new("/con/themes"));
        (relevant, changes)
    }

    #[test]
    fn only_writes_to_theme_files_wake_the_watcher() {
        let write = EventKind::Modify(ModifyKind::Data(DataChange::Any));
        let (relevant, changes) = record(write, "/con/themes/Desk Theme.conf");
        assert!(relevant);
        assert_eq!(changes.names, BTreeSet::from(["desk-theme".to_string()]));

        for (kind, path) in [
            (write, "/con/con.conf"),
            (write, "/con/themes/old/desk"),
            // con's own reads must not make it read again.
            (
                EventKind::Access(AccessKind::Open(AccessMode::Any)),
                "/con/themes/desk",
            ),
            (
                EventKind::Access(AccessKind::Open(AccessMode::Any)),
                "/con/themes",
            ),
        ] {
            assert_eq!(record(kind, path), (false, Changes::default()), "{path}");
        }
    }

    #[test]
    fn a_new_folder_or_lost_events_read_everything_again() {
        for kind in [
            EventKind::Create(CreateKind::Folder),
            EventKind::Modify(ModifyKind::Name(RenameMode::To)),
        ] {
            assert!(record(kind, "/con/themes").1.folder);
        }
        let mut changes = Changes::default();
        let lost = Err(notify::Error::generic("events lost"));
        assert!(changes.record(&lost, Path::new("/con/themes")));
        assert!(changes.folder);
    }

    /// Reads until `done`, as the watcher task does, or fails after 10 seconds.
    fn read_until(
        folder: &mut ThemeFolder,
        woken: &mut mpsc::Receiver<()>,
        done: impl Fn(&(String, UserTheme)) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if woken.try_recv().is_ok() && folder.read(&BTreeSet::new()).iter().any(&done) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the theme change was not noticed");
    }

    #[test]
    fn follows_new_folders_replaced_files_and_replaced_folders() {
        let root = tempfile::tempdir().unwrap();
        // Paths in events use the spelling that was watched.
        let dir = root.path().join("themes");
        let (wake, mut woken) = mpsc::channel(1);
        let mut folder = ThemeFolder::new(dir.clone(), wake).unwrap();
        let shows = |expected: TerminalTheme| {
            move |(name, theme): &(String, UserTheme)| {
                name == "desk"
                    && matches!(theme, UserTheme::Complete(theme)
                        if theme.background == expected.background)
            }
        };

        // The folder appears after con started.
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("desk"), TerminalTheme::nord().to_ghostty_format()).unwrap();
        read_until(&mut folder, &mut woken, shows(TerminalTheme::nord()));

        // The usual atomic save: write beside the file, then rename over it.
        let temporary = dir.join("desk.tmp");
        std::fs::write(&temporary, TerminalTheme::dracula().to_ghostty_format()).unwrap();
        std::fs::rename(&temporary, dir.join("desk")).unwrap();
        read_until(&mut folder, &mut woken, shows(TerminalTheme::dracula()));

        // A dotfile manager swaps the whole folder.
        let next = root.path().join("next");
        std::fs::create_dir(&next).unwrap();
        std::fs::write(
            next.join("desk"),
            TerminalTheme::paper_light().to_ghostty_format(),
        )
        .unwrap();
        std::fs::rename(&dir, root.path().join("old")).unwrap();
        std::fs::rename(&next, &dir).unwrap();
        read_until(&mut folder, &mut woken, shows(TerminalTheme::paper_light()));
    }
}
