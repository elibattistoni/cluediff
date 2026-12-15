//! Linux: the watched folders, through inotify (T311).
//!
//! inotify watches one folder at a time, not what is below it, so each
//! folder takes a watch of its own, added here. `notify` adds them by path:
//! a folder an agent swaps for a symlink at that moment is then watched
//! wherever the link leads. So ClueDiff adds them itself:
//!
//! - **Through the folder held open.** Each folder is opened as a comparison
//!   opens it, relative to the one above and without following a link
//!   ([`git::walk_watched_folder`]), and its watch is added to that handle
//!   (`/proc/self/fd/<n>`, which leads to the open folder itself, whatever
//!   its name leads to by then). Without `/proc` no watch can be added: an
//!   error, and the page polls.
//! - **The watch first, the listing after**, so a folder made in between is
//!   in the listing, in an event, or both.
//! - **A folder made, moved in or moved away**: the watches known at its path
//!   are dropped, and what is there now is gone through again, once all the
//!   events read together are looked at ([`Folders::handle`]): a folder
//!   renamed a hundred times is gone through once. One step for every case,
//!   so the order of the events (e.g. two folders swapped in one call)
//!   doesn't matter. A folder moved out of the worktree while it was gone
//!   through can have got watches; its event is already waiting, and drops
//!   them. For a folder removed, or a watched worktree itself moved or
//!   removed, the watches are only dropped.
//! - **At most [`Limits::folders`] folders at any time**, those made later
//!   included: the user's other tools share the watches. Each walk also
//!   looks at no more than [`Limits::entries`] entries. Past a limit the
//!   error is told, and the page also refreshes on a timer.
//! - **Events dropped by the system** (more came than its queue holds): some
//!   folders may have no watch. All are dropped and added again, at most
//!   every [`Limits::rebuild_every`], so a build writing faster than the
//!   events are read doesn't keep ClueDiff walking the disk. If that fails,
//!   the watcher ends: watches missing some changes would be worse than the
//!   page's polling.
//!
//! What an event means is decided in the parent module, from the same
//! `notify` events as on the other systems. Reads are not asked for: each
//! comparison opens every file it hashes.

use crate::git;
use notify::Event;
use notify::event::{
    CreateKind, DataChange, EventKind, MetadataKind, ModifyKind, RemoveKind, RenameMode,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::{CString, OsStr};
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How much one watcher may take.
#[derive(Clone, Copy, Debug)]
pub(super) struct Limits {
    /// Most folders watched at once: each takes one of the user's inotify
    /// watches (often a few tens of thousands in all, shared with editors
    /// and other tools).
    folders: usize,
    /// Most entries (files and folders) looked at to find the folders: in
    /// all of them together at the start, then for each folder made later.
    entries: usize,
    /// Shortest time from one rebuild to the next.
    rebuild_every: Duration,
}

pub(super) const LIMITS: Limits = Limits {
    folders: 20_000,
    entries: 200_000,
    rebuild_every: Duration::from_secs(10),
};

/// What is asked of inotify: changes, never reads.
const CHANGES: u32 = libc::IN_ATTRIB
    | libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_DELETE_SELF
    | libc::IN_MODIFY
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_MOVE_SELF;

/// A running watcher. Dropping it ends its thread, which then gives the
/// watches back.
pub(super) struct Watcher {
    stop: Arc<Stop>,
}

impl Watcher {
    /// Watches the folders `roots` (canonical) with all their subfolders,
    /// and calls `tell` with each event, from one thread.
    pub(super) fn start(
        roots: &[PathBuf],
        limits: Limits,
        tell: impl FnMut(notify::Result<Event>) + Send + 'static,
    ) -> Result<Self, String> {
        let cant = |e: io::Error| format!("couldn't start watching for changes: {e}");
        let stop = Arc::new(Stop::new().map_err(cant)?);
        let folders = Folders::watch(roots, limits, stop.clone())?;
        std::thread::Builder::new()
            .name("watch-inotify".into())
            .spawn(move || run(folders, tell))
            .map_err(cant)?;
        Ok(Self { stop })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.ask();
    }
}

/// Tells the thread to end, also while it waits for events or goes through
/// folders.
struct Stop {
    asked: AtomicBool,
    /// An `eventfd`: readable once asked.
    wake: OwnedFd,
}

impl Stop {
    fn new() -> io::Result<Self> {
        // SAFETY: no pointers; the result is checked.
        let wake = owned(unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) })?;
        Ok(Self {
            asked: AtomicBool::new(false),
            wake,
        })
    }

    fn ask(&self) {
        self.asked.store(true, Ordering::SeqCst);
        let one = 1u64.to_ne_bytes();
        // SAFETY: an open descriptor and the 8 bytes an eventfd takes. It
        // can't fail: the count is far from full.
        unsafe { libc::write(self.wake.as_raw_fd(), one.as_ptr().cast(), one.len()) };
    }

    fn asked(&self) -> bool {
        self.asked.load(Ordering::SeqCst)
    }
}

/// The watcher's thread: until it is stopped, or inotify itself fails.
fn run(mut folders: Folders, mut tell: impl FnMut(notify::Result<Event>)) {
    let stop = folders.stop.clone();
    let mut buffer = vec![0; 64 * 1024];
    // When to add all the watches again, after the system dropped events.
    let mut rebuild_at: Option<Instant> = None;
    let mut rebuilt: Option<Instant> = None;
    loop {
        if let Err(e) = wait(&folders.inotify, &stop.wake, rebuild_at) {
            return tell(Err(notify::Error::io(e)));
        }
        if stop.asked() {
            return;
        }
        if rebuild_at.is_some_and(|at| at <= Instant::now()) {
            rebuild_at = None;
            let done = folders.rebuild();
            if stop.asked() {
                return;
            }
            rebuilt = Some(Instant::now());
            if let Err(e) = done {
                return tell(Err(error(e)));
            }
            // After the walk: it can have missed changes until then.
            tell(Ok(anywhere()));
            continue;
        }
        let read = match read(&folders.inotify, &mut buffer) {
            Ok(read) => read,
            Err(e) => return tell(Err(notify::Error::io(e))),
        };
        if folders.handle(&raw_events(&buffer[..read]), &mut tell) {
            let now = Instant::now();
            let earliest = rebuilt.map_or(now, |at| at + folders.limits.rebuild_every);
            rebuild_at.get_or_insert(earliest.max(now));
            tell(Ok(anywhere()));
        }
    }
}

/// A change that could be anywhere.
fn anywhere() -> Event {
    Event::new(EventKind::Any)
}

fn error(message: String) -> notify::Error {
    notify::Error::generic(&message)
}

/// The watched folders and their inotify watches.
struct Folders {
    inotify: OwnedFd,
    roots: Vec<PathBuf>,
    limits: Limits,
    stop: Arc<Stop>,
    /// Each watched folder's watch. In path order, where a folder comes
    /// right before all it holds.
    by_path: BTreeMap<PathBuf, i32>,
    /// The same, by watch. In one inotify the system gives a number out again
    /// only after some two thousand million others, so an event waiting for a
    /// dropped watch finds nothing.
    by_watch: HashMap<i32, PathBuf>,
}

impl Folders {
    /// Watches `roots`, each with its subfolders.
    fn watch(roots: &[PathBuf], limits: Limits, stop: Arc<Stop>) -> Result<Self, String> {
        let mut folders = Self {
            inotify: inotify()?,
            roots: roots.to_vec(),
            limits,
            stop,
            by_path: BTreeMap::new(),
            by_watch: HashMap::new(),
        };
        folders.add_roots()?;
        Ok(folders)
    }

    /// Drops all the watches and adds them again.
    fn rebuild(&mut self) -> Result<(), String> {
        // The old inotify is closed here, with its watches and the events
        // still waiting, before the first new watch.
        self.inotify = inotify()?;
        self.by_path.clear();
        self.by_watch.clear();
        self.add_roots()
    }

    fn add_roots(&mut self) -> Result<(), String> {
        let mut entries = self.limits.entries;
        for root in self.roots.clone() {
            self.add(&root, &root, &mut entries)?;
            if !self.by_path.contains_key(&root) {
                return Err(format!("couldn't watch {}: not a folder", root.display()));
            }
        }
        Ok(())
    }

    /// Watches the folder `from` in the watched folder `root`, with its
    /// subfolders. A folder already watched at its path (one root inside
    /// another) was gone through then.
    fn add(&mut self, root: &Path, from: &Path, entries: &mut usize) -> Result<(), String> {
        git::walk_watched_folder(root, from, entries, |path, folder| {
            if self.stop.asked() {
                return Err("the watch was stopped".into());
            }
            self.add_one(path, folder)
        })
        .map_err(|e| {
            if e == git::TOO_MANY_ENTRIES {
                self.too_many()
            } else {
                e
            }
        })
    }

    /// Adds a watch to the open folder `folder`, found at `path`. Returns
    /// false when it was already watched there.
    fn add_one(&mut self, path: &Path, folder: BorrowedFd<'_>) -> Result<bool, String> {
        if !self.by_path.contains_key(path) && self.by_path.len() >= self.limits.folders {
            return Err(self.too_many());
        }
        let watch = add_watch(&self.inotify, folder)
            .map_err(|e| format!("couldn't watch {}: {}", path.display(), explained(&e)))?;
        match self.by_watch.insert(watch, path.to_path_buf()) {
            Some(before) if before == path => return Ok(false),
            // The same folder under another path (moved while gone through,
            // or mounted twice): known by the last one.
            Some(before) => {
                self.by_path.remove(&before);
            }
            None => {}
        }
        if let Some(other) = self.by_path.insert(path.to_path_buf(), watch)
            && other != watch
        {
            self.drop_watch(other);
        }
        Ok(true)
    }

    fn too_many(&self) -> String {
        format!(
            "too many folders to watch, which would use up the inotify watches: \
             more than {} folders or {} files and folders",
            self.limits.folders, self.limits.entries
        )
    }

    /// Drops the watches known at `path` and below it.
    fn forget(&mut self, path: &Path) {
        let known: Vec<PathBuf> = self
            .by_path
            .range(path.to_path_buf()..)
            .map(|(known, _)| known)
            .take_while(|known| known.starts_with(path))
            .cloned()
            .collect();
        for known in known {
            if let Some(watch) = self.by_path.remove(&known) {
                self.drop_watch(watch);
            }
        }
    }

    /// Watches the folder at `path` now, if any, with its subfolders. Only
    /// when the folder above it is watched, whose events say when this one
    /// is moved away: it isn't once its worktree was moved, whatever took
    /// its place.
    fn add_at(&mut self, path: &Path) -> Result<(), String> {
        if !path
            .parent()
            .is_some_and(|up| self.by_path.contains_key(up))
        {
            return Ok(());
        }
        // Looked up from the innermost watched folder above it.
        let Some(root) = self
            .roots
            .iter()
            .filter(|root| path.starts_with(root) && path != root.as_path())
            .max_by_key(|root| root.as_os_str().len())
            .cloned()
        else {
            return Ok(());
        };
        let mut entries = self.limits.entries;
        self.add(&root, path, &mut entries)
    }

    /// Gives `watch` back.
    fn drop_watch(&mut self, watch: i32) {
        self.by_watch.remove(&watch);
        // SAFETY: an open descriptor. Fails only when the system already
        // dropped the watch (its folder was removed).
        unsafe { libc::inotify_rm_watch(self.inotify.as_raw_fd(), watch) };
    }

    /// Keeps the watches in step with events read together, then tells them.
    /// Told last: what was made in a new folder before its watch is then
    /// covered by the folder's event. Returns whether the system dropped
    /// events.
    fn handle(&mut self, events: &[Raw<'_>], tell: &mut impl FnMut(notify::Result<Event>)) -> bool {
        let mut dropped = false;
        // Where a folder was made or moved: no watch is known there or below
        // from its event until all the events are looked at.
        let mut renew = BTreeSet::new();
        let mut heard = Vec::new();
        for raw in events {
            if raw.mask & libc::IN_Q_OVERFLOW != 0 {
                dropped = true;
            } else if let Some(event) = self.look_at(raw, &mut renew) {
                heard.push(event);
            }
        }
        // In path order: a folder comes right before all it holds, which is
        // gone through with it.
        let mut last: Option<&PathBuf> = None;
        for path in &renew {
            if last.is_some_and(|last| path.starts_with(last)) {
                continue;
            }
            last = Some(path);
            let added = self.add_at(path);
            if self.stop.asked() {
                return dropped;
            }
            if let Err(e) = added {
                tell(Err(error(e)));
            }
        }
        // A watched folder inside one of them, gone with it. After the
        // errors: the page shows the first trouble, and they say more.
        for root in &self.roots {
            if !self.by_path.contains_key(root) && renew.iter().any(|path| root.starts_with(path)) {
                tell(Ok(
                    Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(root.clone())
                ));
            }
        }
        for event in heard {
            tell(Ok(event));
        }
        dropped
    }

    /// Drops the watches that `raw` makes out of date, and adds to `renew`
    /// the path to go through again. Returns the event to tell, if any.
    fn look_at(&mut self, raw: &Raw<'_>, renew: &mut BTreeSet<PathBuf>) -> Option<Event> {
        // `None`: a watch dropped since.
        let folder = self.by_watch.get(&raw.watch)?.clone();
        let has = |bits: u32| raw.mask & bits != 0;
        if has(libc::IN_IGNORED) {
            // The system dropped the watch: the folder is gone.
            self.by_watch.remove(&raw.watch);
            if self.by_path.get(&folder) == Some(&raw.watch) {
                self.by_path.remove(&folder);
            }
            return None;
        }
        if has(libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) {
            // The folder above tells the same, unless it isn't watched.
            if !self.roots.contains(&folder) {
                return None;
            }
            // Now somewhere else, or nowhere: the page polls from here on.
            self.forget(&folder);
        }
        let path = match raw.name {
            Some(name) => folder.join(name),
            None => folder,
        };
        if has(libc::IN_ISDIR) && has(libc::IN_DELETE) {
            // The system keeps its watch, and says nothing more, for as long
            // as any program holds the removed folder open (a shell in it).
            // One made since under this name has its own event, after this.
            self.forget(&path);
        }
        let moved = libc::IN_CREATE | libc::IN_MOVED_FROM | libc::IN_MOVED_TO;
        if has(libc::IN_UNMOUNT) || (has(libc::IN_ISDIR) && has(moved)) {
            self.forget(&path);
            renew.insert(path.clone());
        }
        Some(Event::new(kind(raw.mask)).add_path(path))
    }
}

/// What happened, as `notify` says it.
fn kind(mask: u32) -> EventKind {
    let has = |bits: u32| mask & bits != 0;
    let folder = has(libc::IN_ISDIR);
    if has(libc::IN_CREATE) {
        EventKind::Create(if folder {
            CreateKind::Folder
        } else {
            CreateKind::File
        })
    } else if has(libc::IN_DELETE) {
        EventKind::Remove(if folder {
            RemoveKind::Folder
        } else {
            RemoveKind::File
        })
    } else if has(libc::IN_DELETE_SELF | libc::IN_UNMOUNT) {
        EventKind::Remove(RemoveKind::Folder)
    } else if has(libc::IN_MOVED_FROM | libc::IN_MOVE_SELF) {
        EventKind::Modify(ModifyKind::Name(RenameMode::From))
    } else if has(libc::IN_MOVED_TO) {
        EventKind::Modify(ModifyKind::Name(RenameMode::To))
    } else if has(libc::IN_MODIFY) {
        EventKind::Modify(ModifyKind::Data(DataChange::Any))
    } else if has(libc::IN_ATTRIB) {
        EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any))
    } else {
        EventKind::Any
    }
}

/// One event as inotify writes it.
struct Raw<'a> {
    watch: i32,
    mask: u32,
    /// The entry in the watched folder; `None` for the folder itself.
    name: Option<&'a OsStr>,
}

/// The events in `bytes`, which inotify fills with whole ones: the watch,
/// the mask, a cookie and the name's length (4 bytes each), then the name,
/// padded with NULs.
fn raw_events(mut bytes: &[u8]) -> Vec<Raw<'_>> {
    let mut events = Vec::new();
    while let Some((head, rest)) = bytes.split_first_chunk::<16>() {
        let field = |at: usize| [head[at], head[at + 1], head[at + 2], head[at + 3]];
        let len = u32::from_ne_bytes(field(12)) as usize;
        let Some((name, rest)) = rest.split_at_checked(len) else {
            break;
        };
        let name = name.split(|byte| *byte == 0).next().unwrap_or_default();
        events.push(Raw {
            watch: i32::from_ne_bytes(field(0)),
            mask: u32::from_ne_bytes(field(4)),
            name: (!name.is_empty()).then(|| OsStr::from_bytes(name)),
        });
        bytes = rest;
    }
    events
}

/// A new inotify, without watches.
fn inotify() -> Result<OwnedFd, String> {
    // SAFETY: no pointers; the result is checked.
    owned(unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) }).map_err(|e| {
        let why = match e.raw_os_error() {
            Some(libc::EMFILE) => "too many programs watch folders, or too many files are open \
                 (see fs.inotify.max_user_instances)"
                .into(),
            _ => e.to_string(),
        };
        format!("couldn't start watching for changes: {why}")
    })
}

/// Watches the open folder `folder` itself, not what its name leads to.
fn add_watch(inotify: &OwnedFd, folder: BorrowedFd<'_>) -> io::Result<i32> {
    // The system's own link to the open folder, the only way to name a
    // handle to inotify. It isn't the folder's path: no name is looked up.
    let path = CString::new(format!("/proc/self/fd/{}", folder.as_raw_fd()))?;
    // SAFETY: an open descriptor and a valid C string; checked.
    let watch = unsafe {
        libc::inotify_add_watch(
            inotify.as_raw_fd(),
            path.as_ptr(),
            CHANGES | libc::IN_ONLYDIR,
        )
    };
    if watch < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(watch)
}

/// Why a watch couldn't be added: inotify says "no space left on device"
/// for its own limit.
fn explained(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::ENOSPC) => {
            "all the inotify watches are in use (see fs.inotify.max_user_watches)".into()
        }
        _ => e.to_string(),
    }
}

/// Waits for events, for the stop, or until `until`.
fn wait(inotify: &OwnedFd, wake: &OwnedFd, until: Option<Instant>) -> io::Result<()> {
    let timeout = until.map_or(-1, |until| {
        // Rounded up, so it isn't woken just before.
        let left = until.saturating_duration_since(Instant::now());
        i32::try_from(left.as_micros().div_ceil(1000)).unwrap_or(i32::MAX)
    });
    let poll = |fd: &OwnedFd| libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let mut fds = [poll(inotify), poll(wake)];
    // SAFETY: a valid array of that length; the result is checked.
    if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) } < 0 {
        let e = io::Error::last_os_error();
        // The caller looks at everything again anyway.
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
    Ok(())
}

/// Reads the events waiting into `buffer`; 0 when there are none.
fn read(inotify: &OwnedFd, buffer: &mut [u8]) -> io::Result<usize> {
    // SAFETY: an open descriptor and a buffer of that length; checked.
    let read = unsafe {
        libc::read(
            inotify.as_raw_fd(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
        )
    };
    usize::try_from(read).or_else(|_| {
        let e = io::Error::last_os_error();
        match e.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted => Ok(0),
            _ => Err(e),
        }
    })
}

fn owned(fd: libc::c_int) -> io::Result<OwnedFd> {
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a descriptor just opened, owned by nothing else.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{TempDir, WALK_STEP, WalkStep};
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    /// `<temp>/wt` with `src/deep` and `other` in it, the worktree, and
    /// `<temp>/outside` with `inner`, which must never be watched.
    struct Sample {
        _tmp: TempDir,
        wt: PathBuf,
        outside: PathBuf,
    }

    fn sample() -> Sample {
        let tmp = TempDir::new_in(&std::env::temp_dir(), "cluediff-inotify").unwrap();
        let top = fs::canonicalize(tmp.path()).unwrap();
        let (wt, outside) = (top.join("wt"), top.join("outside"));
        for folder in [
            wt.join("src/deep"),
            wt.join("other"),
            outside.join("inner/deep"),
        ] {
            fs::create_dir_all(folder).unwrap();
        }
        Sample {
            _tmp: tmp,
            wt,
            outside,
        }
    }

    fn limits(folders: usize, entries: usize) -> Limits {
        Limits {
            folders,
            entries,
            rebuild_every: Duration::ZERO,
        }
    }

    fn watch(roots: &[&Path], limits: Limits) -> Result<Folders, String> {
        let roots: Vec<PathBuf> = roots.iter().map(|root| root.to_path_buf()).collect();
        Folders::watch(&roots, limits, Arc::new(Stop::new().unwrap()))
    }

    /// The file ids the system itself says are watched.
    fn watched_ids(folders: &Folders) -> BTreeSet<u64> {
        let info = format!("/proc/self/fdinfo/{}", folders.inotify.as_raw_fd());
        fs::read_to_string(info)
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("inotify "))
            .map(|line| {
                let id = line.split(' ').find_map(|part| part.strip_prefix("ino:"));
                u64::from_str_radix(id.unwrap(), 16).unwrap()
            })
            .collect()
    }

    /// Every folder at and below `path`, without following links.
    fn all_folders(path: &Path) -> Vec<PathBuf> {
        let mut found = vec![path.to_path_buf()];
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                found.extend(all_folders(&entry.path()));
            }
        }
        found
    }

    /// Exactly the folders of `roots` are watched, each at its own path,
    /// for the system as for ClueDiff.
    #[track_caller]
    fn assert_watches(folders: &Folders, roots: &[&Path]) {
        let there: BTreeSet<PathBuf> = roots.iter().flat_map(|root| all_folders(root)).collect();
        let known: BTreeSet<PathBuf> = folders.by_path.keys().cloned().collect();
        assert_eq!(known, there);
        let ids = there.iter().map(|path| fs::metadata(path).unwrap().ino());
        assert_eq!(watched_ids(folders), ids.collect());
        assert_eq!(folders.by_watch.len(), folders.by_path.len());
        for (path, watch) in &folders.by_path {
            assert_eq!(folders.by_watch.get(watch), Some(path));
        }
    }

    /// What [`take_events`] heard.
    #[derive(Default)]
    struct Heard {
        events: Vec<Event>,
        errors: Vec<String>,
        overflowed: bool,
    }

    /// Handles all the events waiting, as the thread does.
    fn take_events(folders: &mut Folders) -> Heard {
        let mut heard = Heard::default();
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let read = read(&folders.inotify, &mut buffer).unwrap();
            if read == 0 {
                return heard;
            }
            let dropped = folders.handle(&raw_events(&buffer[..read]), &mut |event| match event {
                Ok(event) => heard.events.push(event),
                Err(e) => heard.errors.push(e.to_string()),
            });
            heard.overflowed |= dropped;
        }
    }

    /// Runs `act` once, when the walk on this thread reaches `step` at
    /// `path`.
    fn at_step(step: WalkStep, path: PathBuf, act: impl FnOnce() + 'static) {
        let mut act = Some(act);
        WALK_STEP.set(Some(Box::new(move |now, at| {
            if now == step
                && at == path
                && let Some(act) = act.take()
            {
                act();
            }
        })));
    }

    #[test]
    fn watches_every_folder_and_no_link() {
        let s = sample();
        symlink(&s.outside, s.wt.join("link")).unwrap();
        symlink("/", s.wt.join("src/root-link")).unwrap();
        let mut folders = watch(&[&s.wt], LIMITS).unwrap();
        assert_watches(&folders, &[&s.wt]);
        // Links made later, or moved in, aren't followed either.
        symlink(&s.outside, s.wt.join("later")).unwrap();
        fs::rename(s.wt.join("later"), s.wt.join("src/moved")).unwrap();
        assert!(take_events(&mut folders).errors.is_empty());
        assert_watches(&folders, &[&s.wt]);
    }

    /// The check of T311: a folder swapped for a link to a folder outside,
    /// at each moment of adding its watch, at the start and later.
    #[test]
    fn a_folder_swapped_for_a_link_is_never_watched_outside() {
        for step in [WalkStep::Opening, WalkStep::Opened] {
            for later in [false, true] {
                let s = sample();
                // Its folder is moved elsewhere in the worktree, as a swap
                // that hides it would.
                let (src, aside) = (s.wt.join("src"), s.wt.join("other/aside"));
                let swap = {
                    let (src, outside) = (src.clone(), s.outside.clone());
                    move || {
                        fs::rename(&src, &aside).unwrap();
                        symlink(&outside, &src).unwrap();
                    }
                };
                let mut folders = if later {
                    let hidden = s.wt.with_file_name("hidden");
                    fs::rename(&src, &hidden).unwrap();
                    let mut folders = watch(&[&s.wt], LIMITS).unwrap();
                    fs::rename(&hidden, &src).unwrap();
                    at_step(step, src.clone(), swap);
                    assert!(take_events(&mut folders).errors.is_empty());
                    folders
                } else {
                    at_step(step, src.clone(), swap);
                    watch(&[&s.wt], LIMITS).unwrap()
                };
                WALK_STEP.set(None);
                assert!(src.is_symlink(), "{step:?}, later {later}: not swapped");
                let outside: BTreeSet<u64> = all_folders(&s.outside)
                    .iter()
                    .map(|path| fs::metadata(path).unwrap().ino())
                    .collect();
                assert!(
                    watched_ids(&folders).is_disjoint(&outside),
                    "{step:?}, later {later}: watched outside the worktree"
                );
                // Once the swap's own events are handled, exactly the
                // worktree's folders.
                assert!(take_events(&mut folders).errors.is_empty());
                assert_watches(&folders, &[&s.wt]);
                fs::write(s.outside.join("inner/file"), "x").unwrap();
                assert!(take_events(&mut folders).events.is_empty());
            }
        }
    }

    /// A folder moved out of the worktree while it is held open keeps no
    /// watch once its event is handled.
    #[test]
    fn a_folder_moved_out_while_gone_through_is_dropped() {
        let s = sample();
        let (src, away) = (s.wt.join("src"), s.outside.join("away"));
        let from = src.clone();
        at_step(WalkStep::Opened, src, move || {
            fs::rename(&from, &away).unwrap();
        });
        let mut folders = watch(&[&s.wt], LIMITS).unwrap();
        WALK_STEP.set(None);
        assert!(take_events(&mut folders).errors.is_empty());
        assert_watches(&folders, &[&s.wt]);
    }

    /// The worktree itself swapped for a link: refused, not followed.
    #[test]
    fn a_worktree_swapped_for_a_link_is_not_watched() {
        let s = sample();
        fs::rename(&s.wt, s.wt.with_file_name("real")).unwrap();
        symlink(&s.outside, &s.wt).unwrap();
        assert!(watch(&[&s.wt], LIMITS).is_err());
    }

    #[test]
    fn follows_folders_made_moved_and_removed() {
        let s = sample();
        let mut folders = watch(&[&s.wt], LIMITS).unwrap();
        let mut check = |what: &str| {
            let heard = take_events(&mut folders);
            assert!(heard.errors.is_empty(), "{what}: {:?}", heard.errors);
            assert!(!heard.events.is_empty(), "{what}: nothing heard");
            assert_watches(&folders, &[&s.wt]);
        };
        fs::create_dir_all(s.wt.join("a/b/c")).unwrap();
        check("made");
        fs::write(s.wt.join("a/b/c/file"), "x").unwrap();
        check("a file in a new folder");
        fs::rename(s.wt.join("a"), s.wt.join("src/a2")).unwrap();
        check("moved within");
        fs::write(s.wt.join("src/a2/b/c/file"), "y").unwrap();
        check("a file in a moved folder");
        // The name is taken again before the events are read.
        fs::rename(s.wt.join("src/a2"), s.wt.join("a")).unwrap();
        fs::create_dir_all(s.wt.join("src/a2/new")).unwrap();
        check("moved and replaced");
        fs::rename(s.wt.join("a"), s.outside.join("a")).unwrap();
        check("moved out");
        fs::rename(s.outside.join("a"), s.wt.join("back")).unwrap();
        check("moved in");
        fs::remove_dir_all(s.wt.join("back")).unwrap();
        check("removed");
        // The system tells of a removed folder itself only once nobody holds
        // it open any more.
        fs::create_dir_all(s.wt.join("held/deep")).unwrap();
        check("made again");
        let held = [s.wt.join("held"), s.wt.join("held/deep")].map(|p| fs::File::open(p).unwrap());
        fs::remove_dir_all(s.wt.join("held")).unwrap();
        check("removed while held open");
        fs::create_dir_all(s.wt.join("held/deep")).unwrap();
        drop(held);
        check("its name taken again");
        // Names that start alike aren't one folder in the other.
        fs::create_dir_all(s.wt.join("sr")).unwrap();
        fs::create_dir_all(s.wt.join("src-2/x")).unwrap();
        check("names that start alike");
        fs::rename(s.wt.join("src"), s.wt.join("gone")).unwrap();
        check("one of them moved");
    }

    /// `RENAME_EXCHANGE` swaps two folders in one call, with both names
    /// taken all along.
    #[test]
    fn two_folders_swapped_in_one_call_stay_watched() {
        let s = sample();
        let mut folders = watch(&[&s.wt], LIMITS).unwrap();
        let name = |path: PathBuf| CString::new(path.as_os_str().as_bytes()).unwrap();
        let (a, b) = (name(s.wt.join("src")), name(s.wt.join("other")));
        // SAFETY: two valid C strings; checked.
        let done = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                a.as_ptr(),
                libc::AT_FDCWD,
                b.as_ptr(),
                libc::RENAME_EXCHANGE,
            )
        };
        assert_eq!(done, 0, "{}", io::Error::last_os_error());
        assert!(s.wt.join("other/deep").is_dir());
        assert!(take_events(&mut folders).errors.is_empty());
        assert_watches(&folders, &[&s.wt]);
    }

    /// Worktrees often sit inside the main one: each folder has one watch
    /// and counts once, and the inner one's removal is told as its own.
    #[test]
    fn a_worktree_inside_another_is_watched_once() {
        let s = sample();
        let inner = s.wt.join("src/deep");
        fs::create_dir_all(inner.join("lib")).unwrap();
        let all = all_folders(&s.wt).len();
        for roots in [[s.wt.as_path(), &inner], [&inner, s.wt.as_path()]] {
            let folders = watch(&roots, limits(all, 100)).unwrap();
            assert_watches(&folders, &[&s.wt]);
        }
        let mut folders = watch(&[&s.wt, &inner], LIMITS).unwrap();
        // A folder above the inner worktree is moved.
        fs::rename(s.wt.join("src"), s.wt.join("src2")).unwrap();
        let heard = take_events(&mut folders);
        assert!(
            heard
                .events
                .iter()
                .any(|e| matches!(e.kind, EventKind::Remove(_)) && e.paths == [inner.clone()]),
            "{:?}",
            heard.events
        );
    }

    #[test]
    fn a_root_moved_is_told() {
        let s = sample();
        let mut folders = watch(&[&s.wt], LIMITS).unwrap();
        fs::rename(&s.wt, s.wt.with_file_name("wt2")).unwrap();
        let heard = take_events(&mut folders);
        assert_eq!(heard.events.len(), 1, "{:?}", heard.events);
        assert_eq!(heard.events[0].paths, std::slice::from_ref(&s.wt));
        assert!(matches!(
            heard.events[0].kind,
            EventKind::Modify(ModifyKind::Name(_))
        ));
        // Nothing is watched at its new place.
        assert!(watched_ids(&folders).is_empty());
        assert!(folders.by_path.is_empty() && folders.by_watch.is_empty());
    }

    /// A folder made in the worktree, then the worktree moved and replaced,
    /// all read together: nothing is watched in the new one, whose own moves
    /// nobody would tell.
    #[test]
    fn a_worktree_moved_and_replaced_is_not_watched_in_part() {
        let s = sample();
        let mut folders = watch(&[&s.wt], LIMITS).unwrap();
        fs::create_dir(s.wt.join("new")).unwrap();
        fs::rename(&s.wt, s.wt.with_file_name("wt2")).unwrap();
        fs::create_dir_all(s.wt.join("new/deep")).unwrap();
        let heard = take_events(&mut folders);
        assert!(heard.errors.is_empty(), "{:?}", heard.errors);
        assert!(heard.events.iter().any(|e| e.paths == [s.wt.clone()]));
        assert!(folders.by_path.is_empty(), "{:?}", folders.by_path);
        assert!(watched_ids(&folders).is_empty());
    }

    /// The page shows the first trouble: an error says more than "moved or
    /// removed".
    #[test]
    fn errors_are_told_before_a_worktree_gone() {
        let s = sample();
        let inner = s.wt.join("src/deep");
        let mut folders = watch(&[&s.wt, &inner], limits(4, 100)).unwrap();
        // The inner worktree moves with `src`; one folder more than allowed.
        fs::rename(s.wt.join("src"), s.wt.join("src2")).unwrap();
        fs::create_dir(s.wt.join("z")).unwrap();
        let mut buffer = vec![0; 64 * 1024];
        let read = read(&folders.inotify, &mut buffer).unwrap();
        let mut told = Vec::new();
        folders.handle(&raw_events(&buffer[..read]), &mut |event| told.push(event));
        let error = told[0].as_ref().unwrap_err().to_string();
        assert!(error.contains("too many folders to watch"), "{error}");
        let gone = told[1].as_ref().unwrap();
        assert!(matches!(gone.kind, EventKind::Remove(_)), "{gone:?}");
        assert_eq!(gone.paths, [inner]);
    }

    /// Many renames of one folder, read together, are one walk of it.
    #[test]
    fn a_folder_renamed_many_times_is_gone_through_once() {
        let s = sample();
        let (src, other) = (s.wt.join("src"), s.wt.join("src2"));
        let mut folders = watch(&[&s.wt], LIMITS).unwrap();
        for _ in 0..50 {
            fs::rename(&src, &other).unwrap();
            fs::rename(&other, &src).unwrap();
        }
        let opened = std::rc::Rc::new(std::cell::Cell::new(0));
        let (count, deep) = (opened.clone(), src.join("deep"));
        WALK_STEP.set(Some(Box::new(move |step, at| {
            if step == WalkStep::Opened && at == deep {
                count.set(count.get() + 1);
            }
        })));
        let heard = take_events(&mut folders);
        WALK_STEP.set(None);
        assert!(heard.errors.is_empty());
        assert_eq!(heard.events.len(), 200);
        assert_eq!(opened.get(), 1);
        assert_watches(&folders, &[&s.wt]);
    }

    #[test]
    fn watches_up_to_a_limit_at_the_start() {
        let s = sample();
        // `wt`, `src`, `src/deep`, `other`; below `wt`: those and a file.
        fs::write(s.wt.join("file"), "x").unwrap();
        let start = |roots: &[&Path], folders, entries| {
            watch(roots, limits(folders, entries)).map(|f| f.by_path.len())
        };
        assert_eq!(start(&[&s.wt], 4, 4), Ok(4));
        let error = start(&[&s.wt], 3, 4).unwrap_err();
        assert!(error.contains("too many folders to watch"), "{error}");
        let error = start(&[&s.wt], 4, 3).unwrap_err();
        assert!(error.contains("too many folders to watch"), "{error}");
        // One budget for all the roots.
        let (src, other) = (s.wt.join("src"), s.wt.join("other"));
        assert_eq!(start(&[&src, &other], 3, 1), Ok(3));
        assert!(start(&[&src, &other], 2, 1).is_err());
        assert!(start(&[&src, &s.outside], 10, 2).is_err());
    }

    #[test]
    fn folders_made_later_count_towards_the_limit() {
        let s = sample();
        let mut folders = watch(&[&s.wt], limits(6, 100)).unwrap();
        fs::create_dir_all(s.wt.join("a/b")).unwrap();
        assert!(take_events(&mut folders).errors.is_empty());
        assert_watches(&folders, &[&s.wt]);
        // Two more than it may watch.
        fs::create_dir_all(s.wt.join("c/d")).unwrap();
        let errors = take_events(&mut folders).errors;
        assert!(
            errors
                .first()
                .is_some_and(|e| e.contains("too many folders to watch")),
            "{errors:?}"
        );
        assert_eq!(watched_ids(&folders).len(), 6);
        // Those removed make room again.
        fs::remove_dir_all(s.wt.join("a")).unwrap();
        fs::remove_dir_all(s.wt.join("c")).unwrap();
        take_events(&mut folders);
        fs::create_dir_all(s.wt.join("c/d")).unwrap();
        assert!(take_events(&mut folders).errors.is_empty());
        assert_watches(&folders, &[&s.wt]);
    }

    /// How many events the system keeps for one inotify.
    fn queue_length() -> usize {
        fs::read_to_string("/proc/sys/fs/inotify/max_queued_events")
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    /// Makes more events than the system keeps, then a folder whose event
    /// is dropped.
    fn overflow(wt: &Path) {
        // Two files in turn: the same event twice in a row is kept once.
        let files = [wt.join("one"), wt.join("two")].map(|path| fs::File::create(path).unwrap());
        for round in 0..=queue_length() {
            let mode = fs::Permissions::from_mode(0o600);
            files[round % 2].set_permissions(mode).unwrap();
        }
        fs::create_dir_all(wt.join("missed/deep")).unwrap();
    }

    #[test]
    fn dropped_events_are_made_up_for_by_a_rebuild() {
        let s = sample();
        let mut folders = watch(&[&s.wt], LIMITS).unwrap();
        overflow(&s.wt);
        assert!(take_events(&mut folders).overflowed);
        let missed = s.wt.join("missed");
        assert!(!folders.by_path.contains_key(&missed), "no event dropped");
        folders.rebuild().unwrap();
        assert_watches(&folders, &[&s.wt]);
        fs::write(missed.join("deep/file"), "x").unwrap();
        let heard = take_events(&mut folders);
        assert!(
            heard
                .events
                .iter()
                .any(|e| e.paths == [missed.join("deep/file")])
        );
    }

    /// A watcher of `wt` whose thread is held at its first event, reading no
    /// more, until the returned sender is dropped; and what it tells.
    fn held_watcher(
        wt: &Path,
    ) -> (
        Watcher,
        std::sync::mpsc::Sender<()>,
        std::sync::mpsc::Receiver<notify::Result<Event>>,
    ) {
        use std::sync::mpsc::channel;
        let (tell, heard) = channel();
        let (entered, at_first) = channel();
        let (release, held) = channel::<()>();
        let watcher = Watcher::start(&[wt.to_path_buf()], limits(100, 1000), move |event| {
            let _ = entered.send(());
            // An error once `release` is dropped: from then on, no wait.
            let _ = held.recv();
            let _ = tell.send(event);
        })
        .unwrap();
        fs::write(wt.join("first"), "x").unwrap();
        at_first.recv_timeout(Duration::from_secs(10)).unwrap();
        (watcher, release, heard)
    }

    /// The same through the thread: no error told, and the folder missed is
    /// watched after.
    #[test]
    fn the_thread_rebuilds_after_dropped_events() {
        let s = sample();
        let (_watcher, release, heard) = held_watcher(&s.wt);
        overflow(&s.wt);
        drop(release);
        // The folder missed: a file written in it is heard in the end (a
        // new change each time, until the rebuild is done).
        let file = s.wt.join("missed/deep/file");
        let end = Instant::now() + Duration::from_secs(20);
        let mut anywhere = 0;
        loop {
            assert!(Instant::now() < end, "the missed folder isn't watched");
            fs::write(&file, "x").unwrap();
            while let Ok(event) = heard.recv_timeout(Duration::from_millis(50)) {
                let event = event.unwrap();
                anywhere += usize::from(event.paths.is_empty());
                if event.paths == [file.clone()] {
                    // Told at the overflow and after the rebuild.
                    assert!(anywhere >= 2, "{anywhere}");
                    return;
                }
            }
        }
    }

    /// A rebuild that fails is told, and ends the watcher with its watches.
    #[test]
    fn a_failed_rebuild_ends_the_thread() {
        use std::sync::mpsc::RecvTimeoutError;
        let s = sample();
        let (_watcher, release, heard) = held_watcher(&s.wt);
        // The worktree's own move is among the events dropped.
        overflow(&s.wt);
        fs::rename(&s.wt, s.wt.with_file_name("wt2")).unwrap();
        drop(release);
        let mut errors = 0;
        loop {
            match heard.recv_timeout(Duration::from_secs(10)) {
                Ok(event) => errors += usize::from(event.is_err()),
                // The thread ended, and what it told with it.
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => panic!("the thread goes on"),
            }
        }
        assert_eq!(errors, 1);
    }

    /// Dropping the watcher gives its watches back: the thread ends.
    #[test]
    fn a_dropped_watcher_ends_its_thread() {
        let s = sample();
        let alive = Arc::new(());
        let held = alive.clone();
        let watcher = Watcher::start(std::slice::from_ref(&s.wt), LIMITS, move |_| {
            let _ = &held;
        })
        .unwrap();
        assert_eq!(Arc::strong_count(&alive), 2);
        drop(watcher);
        let end = Instant::now() + Duration::from_secs(10);
        while Arc::strong_count(&alive) > 1 {
            assert!(Instant::now() < end, "the thread goes on");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn reads_events_as_the_system_writes_them() {
        let mut bytes = Vec::new();
        let mut put = |watch: i32, mask: u32, name: &[u8]| {
            bytes.extend(watch.to_ne_bytes());
            for field in [mask, 0, name.len() as u32] {
                bytes.extend(field.to_ne_bytes());
            }
            bytes.extend(name);
        };
        put(1, libc::IN_CREATE, b"a \xff\0\0\0\0\0");
        put(2, libc::IN_MOVE_SELF, b"");
        put(-1, libc::IN_Q_OVERFLOW, b"");
        let events: Vec<_> = raw_events(&bytes)
            .iter()
            .map(|raw| (raw.watch, raw.mask, raw.name.map(OsStr::as_bytes)))
            .collect();
        assert_eq!(
            events,
            [
                (1, libc::IN_CREATE, Some(b"a \xff".as_slice())),
                (2, libc::IN_MOVE_SELF, None),
                (-1, libc::IN_Q_OVERFLOW, None),
            ]
        );
        // Cut short: what is whole.
        assert_eq!(raw_events(&bytes[..20]).len(), 0);
        assert_eq!(raw_events(&bytes[..30]).len(), 1);
    }
}
