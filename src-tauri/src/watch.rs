//! Watching the compared worktrees and the repository's git folder, so the
//! page refreshes on its own while agents work (T160).
//!
//! The system tells ClueDiff that something changed (FSEvents on macOS and
//! ReadDirectoryChangesW on Windows, through `notify`; inotify on Linux,
//! through our own `linux.rs`); nothing is read because of it. The page then
//! compares again, as a Refresh does.
//!
//! - **Which changes count** ([`counts`]): anything in a compared worktree,
//!   and in the git folder what a comparison or a listing reads: what can
//!   move a branch or `HEAD`, the index, the settings and exclude rules,
//!   `shallow`, and the worktree records. Objects, reflogs and git's `.lock`
//!   files don't count: a commit also moves a ref. Reading a file doesn't
//!   count either (nor does Linux's watcher ask for it): each comparison
//!   opens every file it hashes, so counting them would start the next
//!   refresh forever.
//! - **When the page hears of them** ([`Debounce`]): [`QUIET`] after the
//!   last change, never letter by letter; while changes keep coming (a
//!   build, an agent writing many files), at least every [`MAX_WAIT`].
//!   However many events come, the handler only updates one small state
//!   ([`Shared`]), and the deadline is checked whenever the thread wakes.
//! - **Missed changes** (an error, or the system saying it dropped events)
//!   are told once as [`Signal::Trouble`]: the page then also refreshes on
//!   a timer, since a folder created meanwhile may not be watched. On Linux
//!   dropped events aren't trouble: the folders are gone through again.
//! - **Symlinks are not followed**: a link to `/` in a worktree would make
//!   inotify watch the whole disk, one watch per folder. On Linux each watch
//!   is added through the folder held open, never by its path, and from a
//!   limited number of watches (see `linux.rs`).
//! - **Nothing is looked at by a path an event names**: each lookup opens
//!   the watched folder as a comparison opens a worktree, from the top of
//!   its disk without following a link ([`git::is_watched_folder`]), and
//!   closes it again: a watch holds no handle of its own.
//!
//! One watch at a time: each `watch_sides` call replaces the last, and a
//! slow call that finishes after a newer one, or after its tab was closed,
//! is dropped (see [`Watching`]).

use crate::git::{self, WatchTargets};
use crate::repos::RepoId;
use notify::Event;
use notify::event::{EventKind, MetadataKind, ModifyKind};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod linux;

/// How long the folders must stay unchanged before the page hears of it.
pub const QUIET: Duration = Duration::from_millis(1500);
/// Longest wait from a burst's first change while changes keep coming.
pub const MAX_WAIT: Duration = Duration::from_secs(10);

/// What the page hears, through its channel.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Signal {
    /// Something that can change what the page shows changed: compare again.
    Changed,
    /// The system reported an error: some changes may go unseen (e.g. a new
    /// folder that couldn't be watched). Sent once per watch; the page then
    /// also refreshes on a timer.
    Trouble { error: String },
}

/// A running watch. Dropping it stops watching, and its debounce thread
/// ends with it.
pub struct Watch {
    shared: Arc<Shared>,
    _watcher: SystemWatcher,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.shared.close();
    }
}

/// Starts watching `targets` and calls `tell` with each [`Signal`].
pub fn start(
    targets: WatchTargets,
    tell: impl Fn(Signal) + Send + 'static,
) -> Result<Watch, String> {
    start_with(targets, QUIET, MAX_WAIT, tell)
}

/// [`start`] with the debounce's timings (shorter in tests).
pub(crate) fn start_with(
    targets: WatchTargets,
    quiet: Duration,
    max_wait: Duration,
    tell: impl Fn(Signal) + Send + 'static,
) -> Result<Watch, String> {
    let roots = roots(&targets);
    let folders = roots.clone();
    // Finding the targets may have taken the request's whole time.
    git::check_deadline()?;
    let shared = Arc::new(Shared::new(Debounce::new(quiet, max_wait)));
    let heard = shared.clone();
    let handler = move |event: notify::Result<Event>| match event {
        Ok(event) if event.need_rescan() => heard.trouble("the system dropped some changes".into()),
        Ok(event) if root_lost(&event, &folders) => {
            heard.trouble("a watched folder was moved or removed".into())
        }
        Ok(event)
            if counts(&event, &targets) && !(cfg!(windows) && folder_touched(&event, &folders)) =>
        {
            heard.changed()
        }
        Ok(_) => {}
        Err(e) => heard.trouble(e.to_string()),
    };
    let watcher = watch_folders(&roots, handler)?;
    let worker = shared.clone();
    std::thread::Builder::new()
        .name("watch-debounce".into())
        .spawn(move || debounce(&worker, tell))
        .map_err(|e| format!("couldn't start watching for changes: {e}"))?;
    Ok(Watch {
        shared,
        _watcher: watcher,
    })
}

/// The system's watcher: dropping it stops it.
#[cfg(target_os = "linux")]
type SystemWatcher = linux::Watcher;
#[cfg(not(target_os = "linux"))]
type SystemWatcher = notify::RecommendedWatcher;

/// Watches the folders `roots` with all their subfolders, not following
/// symlinks, and calls `handler` with each event.
#[cfg(target_os = "linux")]
fn watch_folders(
    roots: &[PathBuf],
    handler: impl FnMut(notify::Result<Event>) + Send + 'static,
) -> Result<SystemWatcher, String> {
    linux::Watcher::start(roots, linux::LIMITS, handler)
}
#[cfg(not(target_os = "linux"))]
fn watch_folders(
    roots: &[PathBuf],
    handler: impl FnMut(notify::Result<Event>) + Send + 'static,
) -> Result<SystemWatcher, String> {
    use notify::{Config, RecursiveMode, Watcher};
    let config = Config::default().with_follow_symlinks(false);
    let mut watcher = SystemWatcher::new(handler, config)
        .map_err(|e| format!("couldn't start watching for changes: {e}"))?;
    for root in roots {
        watcher
            .watch(root, RecursiveMode::Recursive)
            .map_err(|e| format!("couldn't watch {}: {e}", root.display()))?;
    }
    Ok(watcher)
}

/// What the watcher's handler hands the debounce thread: one small state,
/// however many events come (a queue would grow with a burst, and could
/// keep the thread from ever seeing its deadline pass).
pub(crate) struct Shared {
    state: Mutex<Pending>,
    woken: Condvar,
}

struct Pending {
    timing: Debounce,
    /// The first error not told yet.
    trouble: Option<String>,
    /// Trouble was told: once per watch.
    told_trouble: bool,
    /// The watch was dropped: the thread ends.
    closed: bool,
}

impl Shared {
    pub(crate) fn new(timing: Debounce) -> Self {
        Self {
            state: Mutex::new(Pending {
                timing,
                trouble: None,
                told_trouble: false,
                closed: false,
            }),
            woken: Condvar::new(),
        }
    }

    /// A change that counts.
    pub(crate) fn changed(&self) {
        self.lock().timing.changed(Instant::now());
        self.woken.notify_one();
    }

    /// Some changes may have been missed (`error` says why). The first is
    /// told as trouble, on which the page compares again (and then also
    /// on a timer); a later one is a change like any other.
    pub(crate) fn trouble(&self, error: String) {
        let mut pending = self.lock();
        if pending.told_trouble {
            pending.timing.changed(Instant::now());
        } else if pending.trouble.is_none() {
            pending.trouble = Some(error);
        }
        drop(pending);
        self.woken.notify_one();
    }

    /// Ends the debounce thread.
    pub(crate) fn close(&self) {
        self.lock().closed = true;
        self.woken.notify_one();
    }

    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The debounce thread: tells the page what [`Shared`] holds, when it is
/// due, until the watch is dropped. `tell` runs outside the lock.
pub(crate) fn debounce(shared: &Shared, tell: impl Fn(Signal)) {
    let mut pending = shared.lock();
    loop {
        if pending.closed {
            return;
        }
        if let Some(error) = pending.trouble.take() {
            pending.told_trouble = true;
            drop(pending);
            tell(Signal::Trouble { error });
            pending = shared.lock();
            continue;
        }
        let now = Instant::now();
        if pending.timing.fire(now) {
            drop(pending);
            tell(Signal::Changed);
            pending = shared.lock();
            continue;
        }
        pending = match pending.timing.due() {
            None => shared
                .woken
                .wait(pending)
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            Some(due) => match shared.woken.wait_timeout(pending, due - now) {
                Ok((pending, _)) => pending,
                Err(poisoned) => poisoned.into_inner().0,
            },
        };
    }
}

/// When to tell the page about a burst of changes: [`QUIET`] after its last
/// change, or [`MAX_WAIT`] after its first, whichever comes first. Only
/// times, no threads: tested with made-up instants.
#[derive(Debug, Clone)]
pub(crate) struct Debounce {
    quiet: Duration,
    max_wait: Duration,
    /// First and last change of the burst not told yet.
    burst: Option<(Instant, Instant)>,
}

impl Debounce {
    pub(crate) fn new(quiet: Duration, max_wait: Duration) -> Self {
        Self {
            quiet,
            max_wait,
            burst: None,
        }
    }

    /// A change at `now`.
    pub(crate) fn changed(&mut self, now: Instant) {
        let first = self.burst.map_or(now, |(first, _)| first);
        self.burst = Some((first, now));
    }

    /// When the page should hear of the burst; `None` without one.
    pub(crate) fn due(&self) -> Option<Instant> {
        self.burst
            .map(|(first, last)| (last + self.quiet).min(first + self.max_wait))
    }

    /// At `now`: whether to tell the page. If so, the burst is told and a
    /// change after this starts a new one.
    pub(crate) fn fire(&mut self, now: Instant) -> bool {
        match self.due() {
            Some(due) if due <= now => {
                self.burst = None;
                true
            }
            _ => false,
        }
    }
}

/// The folders to watch, each with all its subfolders: the worktrees and
/// the git folder shared by all worktrees, which holds the refs and each
/// worktree's `HEAD` and index. The main worktree holds the git folder
/// (`.git`), which is then not watched twice.
fn roots(targets: &WatchTargets) -> Vec<PathBuf> {
    let mut roots = targets.worktrees.clone();
    if !roots
        .iter()
        .any(|worktree| targets.common.starts_with(worktree))
    {
        roots.push(targets.common.clone());
    }
    roots
}

/// Whether `event` can change what the page shows.
pub(crate) fn counts(event: &Event, targets: &WatchTargets) -> bool {
    // The system may have dropped events: compare again.
    if event.need_rescan() {
        return true;
    }
    match event.kind {
        EventKind::Access(_)
        | EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime)) => false,
        // Without a path the change could be anywhere.
        _ if event.paths.is_empty() => true,
        // The git folder itself created, moved or replaced whole (inside
        // the main worktree it is no root of its own: see `root_lost`).
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
            if event.paths.iter().any(|path| path == &targets.common) =>
        {
            true
        }
        _ => event.paths.iter().any(|path| path_counts(path, targets)),
    }
}

/// Whether `event` only says that a folder was modified. Windows says so
/// when an entry in it changes, e.g. a file's access time when ClueDiff
/// reads it; what really changes in a folder (a file written, added,
/// removed or renamed) comes as an event of its own. Looked up through the
/// watched folders ([`git::is_watched_folder`]), never by path.
/// A folder's permissions changed alone are missed (see
/// docs/known-limits.md).
fn folder_touched(event: &Event, roots: &[PathBuf]) -> bool {
    matches!(
        event.kind,
        EventKind::Modify(ModifyKind::Any | ModifyKind::Metadata(_))
    ) && event
        .paths
        .iter()
        .all(|path| git::is_watched_folder(roots, path))
}

/// Whether `event` says a watched folder itself was moved or removed: its
/// watch may now be on nothing, so changes would go unseen.
fn root_lost(event: &Event, roots: &[PathBuf]) -> bool {
    matches!(
        event.kind,
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    ) && event
        .paths
        .iter()
        .any(|path| roots.iter().any(|root| path == root))
}

/// Whether a change at `path` can change what the page shows.
fn path_counts(path: &Path, targets: &WatchTargets) -> bool {
    match path.strip_prefix(&targets.common) {
        Ok(inside) => git_path_counts(inside),
        // A worktree's file, or somewhere unexpected: compare again rather
        // than miss it.
        Err(_) => true,
    }
}

/// Whether a change at `path` in the shared git folder can change what a
/// comparison or a listing reads: the refs and each worktree's `HEAD`, the
/// indexes, the settings (`config`, `config.worktree`), the exclude rules
/// (`info/exclude`), `shallow`, and the worktree records (`worktrees/<id>`
/// with its `gitdir`). A folder above them replaced whole counts too.
fn git_path_counts(path: &Path) -> bool {
    let parts: Vec<&OsStr> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name),
            _ => None,
        })
        .collect();
    let Some(last) = parts.last() else {
        return false;
    };
    // Git writes `<file>.lock` and renames it into place: the rename counts.
    if last.as_encoded_bytes().ends_with(b".lock") {
        return false;
    }
    let is = |part: &OsStr, names: &[&str]| names.iter().any(|name| part == OsStr::new(name));
    let read = |part: &OsStr| {
        is(
            part,
            &[
                "HEAD",
                "packed-refs",
                "index",
                "config",
                "config.worktree",
                "shallow",
            ],
        )
    };
    match parts.as_slice() {
        [file] => read(file) || is(file, &["refs", "reftable", "info", "worktrees"]),
        [folder, ..] if is(folder, &["refs", "reftable"]) => true,
        [folder, file] if is(folder, &["info"]) => is(file, &["exclude"]),
        // A worktree added, removed or moved (`gitdir`), its own refs and
        // `HEAD`, its index and its settings; not its reflogs.
        [folder, _] => is(folder, &["worktrees"]),
        [folder, _, inside, ..] if is(folder, &["worktrees"]) => {
            !is(inside, &["logs", "ORIG_HEAD", "FETCH_HEAD", "locked"])
        }
        _ => false,
    }
}

/// The page's current watch (at most one: one window, the repo tab shown).
#[derive(Default)]
pub struct Watching(Mutex<Current>);

#[derive(Default)]
struct Current {
    /// The newest order a call has started with.
    started: u64,
    /// The ticket of the call `watch` belongs to.
    kept: u64,
    /// The tab `watch` watches for.
    repo: Option<RepoId>,
    watch: Option<Watch>,
}

/// When the page made a `watch_sides` call: later tickets are newer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket(u64);

impl Watching {
    /// Call when a `watch_sides` call starts.
    pub fn start(&self, order: u64) -> Ticket {
        let mut current = self.lock();
        current.started = current.started.max(order);
        Ticket(order)
    }

    /// Keeps `watch` (or none: watching failed) for the call for `repo`
    /// started with `ticket`, unless a newer call already kept its own, or
    /// the tab isn't `open` any more. Returns whether it was kept, and the
    /// watch to drop: the one replaced, or this one if refused. The caller
    /// drops it outside the lock.
    pub fn keep(
        &self,
        ticket: Ticket,
        repo: &RepoId,
        watch: Option<Watch>,
        open: impl FnOnce() -> bool,
    ) -> (bool, Option<Watch>) {
        let mut current = self.lock();
        // Asked under the lock: a tab closed after this is found by `forget`.
        if ticket.0 <= current.kept || !open() {
            return (false, watch);
        }
        current.kept = ticket.0;
        current.repo = Some(repo.clone());
        (true, std::mem::replace(&mut current.watch, watch))
    }

    /// Stops watching for `repo`, whose tab was closed; another tab's watch
    /// stays. Returns the watch to drop.
    pub fn forget(&self, repo: &RepoId) -> Option<Watch> {
        let mut current = self.lock();
        if current.repo.as_ref() != Some(repo) {
            return None;
        }
        current.repo = None;
        current.watch.take()
    }

    /// Stops watching (the app is quitting). A
    /// `watch_sides` call still starting is refused when it ends (`keep`),
    /// so it can't start watching again after this.
    pub fn clear(&self) -> Option<Watch> {
        let mut current = self.lock();
        current.kept = current.started;
        current.watch.take()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Current> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, AccessMode, CreateKind, DataChange, Flag, RemoveKind};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn tells_once_the_folders_stay_quiet() {
        let t0 = Instant::now();
        let mut d = Debounce::new(1500 * MS, 10_000 * MS);
        assert_eq!(d.due(), None);
        d.changed(t0);
        d.changed(t0 + 1000 * MS);
        // 1.5 s after the last change, not the first.
        assert_eq!(d.due(), Some(t0 + 2500 * MS));
        assert!(!d.fire(t0 + 2499 * MS));
        assert!(d.fire(t0 + 2500 * MS));
        // Told: nothing more until the next change.
        assert_eq!(d.due(), None);
        assert!(!d.fire(t0 + 60_000 * MS));
    }

    #[test]
    fn tells_at_least_every_max_wait_while_changes_go_on() {
        let t0 = Instant::now();
        let mut d = Debounce::new(1500 * MS, 10_000 * MS);
        // A change every 100 ms for 25 s, checked as the thread would.
        let mut told = Vec::new();
        for step in 0..250 {
            let now = t0 + step * 100 * MS;
            if d.fire(now) {
                told.push(step * 100);
            }
            d.changed(now);
        }
        assert_eq!(told, [10_000, 20_000]);
        // Then quiet: told 1.5 s after the last change.
        assert_eq!(d.due(), Some(t0 + 26_400 * MS));
    }

    fn targets() -> WatchTargets {
        WatchTargets {
            worktrees: vec![PathBuf::from("/r"), PathBuf::from("/wt")],
            common: PathBuf::from("/r/.git"),
        }
    }

    fn at(kind: EventKind, path: &str) -> Event {
        Event::new(kind).add_path(PathBuf::from(path))
    }

    fn write() -> EventKind {
        EventKind::Modify(ModifyKind::Data(DataChange::Content))
    }

    #[test]
    fn counts_worktree_changes_and_moved_refs() {
        let t = targets();
        for path in [
            "/r/src/main.rs",
            "/wt/new folder/file",
            "/r/.git/HEAD",
            "/r/.git/index",
            "/r/.git/packed-refs",
            "/r/.git/refs/heads/feat/x",
            "/r/.git/refs/remotes/origin/main",
            "/r/.git/reftable/tables.list",
            "/r/.git/worktrees/wt",
            "/r/.git/worktrees/wt/HEAD",
            "/r/.git/worktrees/wt/index",
            "/r/.git/worktrees/wt/gitdir",
            "/r/.git/worktrees/wt/config.worktree",
            "/r/.git/worktrees/wt/refs/bisect/bad",
            "/r/.git/worktrees",
            "/r/.git/refs",
            "/r/.git/info",
            "/r/.git/info/exclude",
            "/r/.git/config",
            "/r/.git/config.worktree",
            "/r/.git/shallow",
            "/elsewhere/file",
        ] {
            assert!(counts(&at(write(), path), &t), "{path}");
        }
        let created = EventKind::Create(CreateKind::File);
        assert!(counts(&at(created, "/r/.git/refs/heads/new"), &t));
        let removed = EventKind::Remove(RemoveKind::Any);
        assert!(counts(&at(removed, "/wt/gone"), &t));
        // The git folder itself replaced or moved; merely modified, not.
        assert!(counts(
            &at(EventKind::Create(CreateKind::Folder), "/r/.git"),
            &t
        ));
        assert!(counts(&at(removed, "/r/.git"), &t));
        assert!(!counts(
            &at(EventKind::Modify(ModifyKind::Any), "/r/.git"),
            &t
        ));
    }

    #[test]
    fn skips_objects_logs_and_lock_files() {
        let t = targets();
        for path in [
            "/r/.git",
            "/r/.git/objects/ab/cdef",
            "/r/.git/objects/pack/pack-1.pack",
            "/r/.git/logs/HEAD",
            "/r/.git/logs/refs/heads/main",
            "/r/.git/index.lock",
            "/r/.git/refs/heads/main.lock",
            "/r/.git/worktrees/wt/index.lock",
            "/r/.git/worktrees/wt/logs/HEAD",
            "/r/.git/worktrees/wt/locked",
            "/r/.git/worktrees/wt/ORIG_HEAD",
            "/r/.git/ORIG_HEAD",
            "/r/.git/FETCH_HEAD",
            "/r/.git/info/attributes",
            "/r/.git/objects",
            "/r/.git/logs",
            "/r/.git/hooks/pre-commit",
        ] {
            assert!(!counts(&at(write(), path), &t), "{path}");
        }
    }

    #[test]
    fn reading_a_file_never_counts() {
        let t = targets();
        for kind in [
            EventKind::Access(AccessKind::Open(AccessMode::Read)),
            EventKind::Access(AccessKind::Close(AccessMode::Read)),
            EventKind::Access(AccessKind::Read),
            EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime)),
        ] {
            assert!(!counts(&at(kind, "/r/src/main.rs"), &t), "{kind:?}");
        }
        // A mode change does count: the executable bit is compared.
        let mode = EventKind::Modify(ModifyKind::Metadata(MetadataKind::Permissions));
        assert!(counts(&at(mode, "/r/run.sh"), &t));
    }

    #[test]
    fn a_rescan_or_an_event_without_paths_counts() {
        let t = targets();
        let rescan = Event::new(EventKind::Other).set_flag(Flag::Rescan);
        assert!(counts(&rescan, &t));
        assert!(counts(&Event::new(EventKind::Any), &t));
    }

    #[test]
    fn the_main_worktree_holds_the_git_folder_watched_once() {
        assert_eq!(
            roots(&targets()),
            [PathBuf::from("/r"), PathBuf::from("/wt")]
        );
        let linked_only = WatchTargets {
            worktrees: vec![PathBuf::from("/wt")],
            common: PathBuf::from("/r/.git"),
        };
        assert_eq!(
            roots(&linked_only),
            [PathBuf::from("/wt"), PathBuf::from("/r/.git")]
        );
    }

    /// A fake watch: dropping it is all that matters here.
    fn kept(watching: &Watching, ticket: Ticket) -> bool {
        watching.keep(ticket, &tab("a"), None, || true).0
    }

    fn tab(name: &str) -> RepoId {
        serde_json::from_value(name.into()).unwrap()
    }

    /// A running watch of a folder of its own, removed when the test ends.
    fn running(name: &str) -> (Watch, RemovedAfter) {
        let dir = temp_folder(name);
        let targets = WatchTargets {
            common: dir.join(".git"),
            worktrees: vec![dir.clone()],
        };
        // Before the watch starts: removed also if it can't.
        let removed = RemovedAfter(dir);
        (start(targets, |_| {}).unwrap(), removed)
    }

    struct RemovedAfter(PathBuf);

    impl Drop for RemovedAfter {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The last tab closed while another one opened (CD-379): the close
    /// stops only the closed tab's watch, never the new one's.
    #[test]
    fn closing_a_tab_keeps_another_tabs_watch() {
        let watching = Watching::default();
        let (closed, opened) = (tab("closed"), tab("opened"));
        let (closed_watch, _closed_dir) = running("tab-closed");
        let (opened_watch, _opened_dir) = running("tab-opened");
        let first = watching.start(1);
        assert!(watching.keep(first, &closed, Some(closed_watch), || true).0);
        let second = watching.start(2);
        assert!(
            watching
                .keep(second, &opened, Some(opened_watch), || true)
                .0
        );
        assert!(watching.forget(&closed).is_none());
        assert!(watching.forget(&opened).is_some());
    }

    /// A tab closed while its watch was starting: refused, and handed back
    /// to be dropped.
    #[test]
    fn a_watch_for_a_closed_tab_is_refused() {
        let watching = Watching::default();
        let starting = watching.start(1);
        let (watch, _dir) = running("tab-gone");
        let (kept, dropped) = watching.keep(starting, &tab("a"), Some(watch), || false);
        assert!(!kept);
        assert!(dropped.is_some());
        assert!(watching.forget(&tab("a")).is_none());
    }

    #[test]
    fn a_slow_call_never_replaces_a_newer_watch() {
        let watching = Watching::default();
        let first = watching.start(1);
        let second = watching.start(2);
        assert!(kept(&watching, second));
        assert!(!kept(&watching, first));
        let third = watching.start(3);
        assert!(kept(&watching, third));
    }

    /// The page's second call ran first: the first one, running late, mustn't
    /// replace the watch of the tab shown, which already heard it succeeded.
    #[test]
    fn a_call_that_starts_late_never_replaces_a_newer_watch() {
        let watching = Watching::default();
        let second = watching.start(2);
        assert!(kept(&watching, second));
        let first = watching.start(1);
        assert!(!kept(&watching, first));
    }

    /// The last tab closed while a watch was starting: it isn't kept, and
    /// one started after is.
    #[test]
    fn a_watch_starting_when_cleared_is_refused() {
        let watching = Watching::default();
        let starting = watching.start(1);
        assert!(watching.clear().is_none());
        assert!(!kept(&watching, starting));
        let next = watching.start(2);
        assert!(kept(&watching, next));
    }

    /// Runs the debounce thread on its own state, counting what it tells.
    fn worker(
        quiet: Duration,
        max_wait: Duration,
    ) -> (
        Arc<Shared>,
        Arc<Mutex<Vec<Signal>>>,
        std::thread::JoinHandle<()>,
    ) {
        worker_after(quiet, max_wait, |_| {})
    }

    /// [`worker`], with `before` run on the state before the thread starts.
    fn worker_after(
        quiet: Duration,
        max_wait: Duration,
        before: impl FnOnce(&Shared),
    ) -> (
        Arc<Shared>,
        Arc<Mutex<Vec<Signal>>>,
        std::thread::JoinHandle<()>,
    ) {
        let shared = Arc::new(Shared::new(Debounce::new(quiet, max_wait)));
        before(&shared);
        let told = Arc::new(Mutex::new(Vec::new()));
        let (state, record) = (shared.clone(), told.clone());
        let thread = std::thread::spawn(move || {
            debounce(&state, |signal| record.lock().unwrap().push(signal))
        });
        (shared, told, thread)
    }

    #[test]
    fn the_worker_tells_on_time_while_changes_never_stop() {
        let (shared, told, thread) = worker(200 * MS, 400 * MS);
        // A change every millisecond for 1.3 s: the deadline is never
        // pushed past the maximum wait.
        let start = Instant::now();
        while start.elapsed() < 1300 * MS {
            shared.changed();
            std::thread::sleep(MS);
        }
        let during = told.lock().unwrap().len();
        assert!(
            (2..=4).contains(&during),
            "{during} signals in 1.3 s at a 400 ms maximum wait"
        );
        // Then quiet: the end of the burst is told too (unless the last
        // signal above already held it), and nothing is left waiting.
        let after = wait_for_len(&told, during + 1, 2000 * MS);
        assert!(
            (during..=during + 1).contains(&after),
            "{after} after {during}"
        );
        assert!(
            shared.lock().timing.due().is_none(),
            "a change was never told"
        );
        shared.close();
        thread.join().unwrap();
    }

    #[test]
    fn the_worker_tells_trouble_once_then_changes() {
        // Both errors wait before the worker starts, so they are one batch.
        let (shared, told, thread) = worker_after(100 * MS, 1000 * MS, |shared| {
            shared.trouble("dropped".into());
            shared.trouble("dropped again".into());
        });
        // The trouble alone: the page compares again on it, once.
        assert_eq!(wait_for_len(&told, 1, 2000 * MS), 1);
        std::thread::sleep(300 * MS);
        let trouble = Signal::Trouble {
            error: "dropped".into(),
        };
        assert_eq!(*told.lock().unwrap(), std::slice::from_ref(&trouble));
        // Later trouble is a change like any other.
        shared.trouble("dropped later".into());
        assert_eq!(wait_for_len(&told, 2, 2000 * MS), 2);
        assert_eq!(*told.lock().unwrap(), [trouble, Signal::Changed]);
        shared.close();
        thread.join().unwrap();
    }

    /// Waits up to `limit` for `told` to hold `len` signals; returns how
    /// many it holds then.
    fn wait_for_len(told: &Mutex<Vec<Signal>>, len: usize, limit: Duration) -> usize {
        let start = Instant::now();
        while told.lock().unwrap().len() < len && start.elapsed() < limit {
            std::thread::sleep(10 * MS);
        }
        told.lock().unwrap().len()
    }

    #[test]
    fn closing_ends_the_worker_even_mid_burst() {
        let (shared, told, thread) = worker(5000 * MS, 10_000 * MS);
        shared.changed();
        shared.close();
        thread.join().unwrap();
        assert!(told.lock().unwrap().is_empty());
    }

    #[test]
    fn a_folder_modified_is_only_touched() {
        let dir = temp_folder("touched");
        let roots = [dir.clone()];
        let touched = |event: &Event| folder_touched(event, &roots);
        let modified =
            |path: PathBuf| Event::new(EventKind::Modify(ModifyKind::Any)).add_path(path);
        assert!(touched(&modified(dir.join("src"))));
        assert!(touched(&modified(dir.clone())));
        // A file modified, a folder created, a path gone, or one outside
        // the watched folders: real changes.
        assert!(!touched(&modified(dir.join("src/file.txt"))));
        assert!(!touched(
            &Event::new(EventKind::Create(CreateKind::Folder)).add_path(dir.join("src"))
        ));
        assert!(!touched(&modified(dir.join("src/gone"))));
        assert!(!touched(&modified(std::env::temp_dir())));
        // A symlink to a folder is not looked through.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("src"), dir.join("link")).unwrap();
            assert!(!touched(&modified(dir.join("link"))));
            assert!(!touched(&modified(dir.join("link/file.txt"))));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_watched_folder_moved_or_removed_is_lost() {
        let dir = temp_folder("lost");
        let roots = [dir.clone()];
        let lost = |kind, path: &Path| root_lost(&Event::new(kind).add_path(path.into()), &roots);
        assert!(lost(EventKind::Remove(RemoveKind::Folder), &dir));
        assert!(lost(
            EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::From)),
            &dir
        ));
        assert!(!lost(
            EventKind::Remove(RemoveKind::Folder),
            &dir.join("src")
        ));
        assert!(!lost(EventKind::Modify(ModifyKind::Any), &dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // On the real file system: the system's own events, through the debounce.

    fn temp_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cluediff-watch-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git/objects")).unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/file.txt"), "one").unwrap();
        // FSEvents reports resolved paths (`/private/var`, not `/var`).
        std::fs::canonicalize(dir).unwrap()
    }

    /// Watches `dir` (worktree and git folder) with short timings, counting
    /// `Changed` signals.
    fn watch_counting(
        dir: &Path,
        quiet: Duration,
        max_wait: Duration,
    ) -> (Watch, Arc<AtomicUsize>) {
        // The setup's own writes, which FSEvents may still report: before
        // the watch, and counted from zero after its start.
        std::thread::sleep(300 * MS);
        let changed = Arc::new(AtomicUsize::new(0));
        let count = changed.clone();
        let targets = WatchTargets {
            worktrees: vec![dir.to_path_buf()],
            common: dir.join(".git"),
        };
        let watch = start_with(targets, quiet, max_wait, move |signal| {
            if signal == Signal::Changed {
                count.fetch_add(1, Ordering::SeqCst);
            }
        })
        .unwrap();
        // FSEvents starts reporting a moment after the stream starts.
        std::thread::sleep(300 * MS + 2 * quiet);
        changed.store(0, Ordering::SeqCst);
        (watch, changed)
    }

    fn wait_for(changed: &AtomicUsize, at_least: usize, within: Duration) -> usize {
        let end = Instant::now() + within;
        while changed.load(Ordering::SeqCst) < at_least && Instant::now() < end {
            std::thread::sleep(20 * MS);
        }
        changed.load(Ordering::SeqCst)
    }

    #[test]
    fn a_written_file_is_told_once() {
        let dir = temp_folder("write");
        let (_watch, changed) = watch_counting(&dir, 300 * MS, 5000 * MS);
        std::fs::write(dir.join("src/file.txt"), "two").unwrap();
        std::fs::write(dir.join("src/new.txt"), "new").unwrap();
        assert_eq!(wait_for(&changed, 1, Duration::from_secs(10)), 1);
        // Nothing more after the burst was told.
        std::thread::sleep(1000 * MS);
        assert_eq!(changed.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reading_files_and_writing_objects_tell_nothing() {
        let dir = temp_folder("read");
        let (_watch, changed) = watch_counting(&dir, 200 * MS, 5000 * MS);
        // The events that counted, with their kinds, to say which one if
        // this fails (it did once on Windows CI).
        let targets = WatchTargets {
            worktrees: vec![dir.clone()],
            common: dir.join(".git"),
        };
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        let check = targets.clone();
        let _raw = watch_folders(std::slice::from_ref(&dir), move |event| {
            let counted = event.as_ref().map_or(true, |e| counts(e, &check));
            if counted {
                record.lock().unwrap().push(format!("{event:?}"));
            }
        })
        .unwrap();
        std::thread::sleep(300 * MS);
        seen.lock().unwrap().clear();
        changed.store(0, Ordering::SeqCst);
        for _ in 0..20 {
            std::fs::read(dir.join("src/file.txt")).unwrap();
            let _ = std::fs::read_dir(dir.join("src")).unwrap().count();
        }
        std::fs::write(dir.join(".git/objects/ab"), "object").unwrap();
        std::fs::write(dir.join(".git/index.lock"), "lock").unwrap();
        std::thread::sleep(1500 * MS);
        assert_eq!(
            changed.load(Ordering::SeqCst),
            0,
            "events that counted: {:#?}",
            seen.lock().unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// No refresh storm: thousands of files written over about 2 s are
    /// told a few times, not once per file.
    #[test]
    fn many_writes_are_told_a_few_times() {
        let dir = temp_folder("storm");
        let (watch, changed) = watch_counting(&dir, 300 * MS, 1000 * MS);
        assert_eq!(watch.shared.lock().timing.max_wait, 1000 * MS);
        let start = Instant::now();
        let mut written = 0;
        // Pauses a busy machine makes between writes: each can end a burst
        // early and add a tell. That changes that never pause are still told
        // (the max wait) is checked by the debounce tests, not here.
        let mut pauses = 0;
        let mut last = start;
        // At least 200 files, however slow the machine writes them.
        while start.elapsed() < 2000 * MS || written < 200 {
            for _ in 0..50 {
                std::fs::write(dir.join(format!("src/f{written}.txt")), "x").unwrap();
                written += 1;
                if last.elapsed() >= 150 * MS {
                    pauses += 1;
                }
                last = Instant::now();
            }
            std::thread::sleep(10 * MS);
        }
        // At most about one tell per second of writing, plus the end. Only
        // one is sure: a busy machine may hand the writer all its turn at once.
        let writing = start.elapsed().as_secs();
        wait_for(&changed, 1, Duration::from_secs(10));
        std::thread::sleep(1000 * MS);
        let told = changed.load(Ordering::SeqCst);
        let most = writing as usize + 2 + pauses;
        assert!(
            (1..=most).contains(&told),
            "{told} tells for {written} files, {pauses} pauses, at most {most}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
