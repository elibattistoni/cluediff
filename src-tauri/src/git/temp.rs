//! ClueDiff's temporary folders.
//!
//! Everything lives in one private folder per user: `cluediff-<uid>` in the
//! user's cache folder on Unix (see [`private_bases`]), `cluediff` in the
//! system temp folder on Windows, which is already per user. Where that
//! folder is shared (a `/tmp` without a home folder), another user could
//! create it first to read or swap what ClueDiff puts there, so ClueDiff
//! uses it only if it is a real folder owned by the current user and closed
//! to everyone else.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Name prefix of the folders that hold worktree snapshots.
pub(crate) const SNAPSHOT_PREFIX: &str = "snapshot";
/// Name prefix of the empty folders the "ask why" agent runs in (see
/// `ask/agent.rs`): one per question, deleted when its answer is there.
pub(crate) const ASK_PREFIX: &str = "ask";
/// Name prefix of the folders that hold a pull request's downloaded commits
/// (see [`super::pull`]).
pub(crate) const PULL_PREFIX: &str = "pull";
/// A folder unused for longer than this is a leftover, even if a process with
/// its maker's id runs (see [`maker_has_ended`]): the system gives the ids of
/// ended processes to new ones. A snapshot lives as long as the app keeps its
/// comparison (the last few), and each file preview marks it as used (see
/// [`TempDir::mark_in_use`]). Building one is bounded by the git timeouts
/// (minutes at most).
const STALE_SNAPSHOT_AGE: Duration = Duration::from_secs(60 * 60);
/// File in a temporary folder whose modification time says when the folder
/// was last used.
const IN_USE: &str = "in-use";

/// The current user's private ClueDiff folder, created on first use: its
/// resolved path, the only one used (the folder checked is the one used,
/// even if a symlink above it changes later).
pub(crate) fn private_dir() -> Result<PathBuf, String> {
    #[cfg(test)]
    if let Some(dir) = PRIVATE_DIR.with(|dir| dir.borrow().clone()) {
        return Ok(dir);
    }
    static DIR: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    DIR.get_or_init(|| private_dir_in(&private_bases())).clone()
}

#[cfg(test)]
thread_local! {
    /// Tests: the private folder of calls on this thread, instead of the
    /// user's.
    pub(crate) static PRIVATE_DIR: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// The private folder in the first of `bases` whose resolved path git can
/// be given (see [`fit_for_git`]), created if needed. A folder that can't
/// be used (e.g. one another user made) is an error, never a reason to try
/// the next.
pub(crate) fn private_dir_in(bases: &[PathBuf]) -> Result<PathBuf, String> {
    let mut unfit = None;
    for base in bases {
        let dir = ensure_private_dir(&base.join(private_dir_name()))?;
        #[cfg(unix)]
        let dir = fs::canonicalize(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if fit_for_git(&dir) {
            return Ok(dir);
        }
        unfit = Some(dir);
    }
    let shown = unfit.map_or_else(String::new, |dir| format!(" {}", dir.display()));
    Err(format!(
        "temporary folder{shown}: its path holds a character git can't take in a list of \
         folders (a newline, or `{}`)",
        LIST_SEPARATOR as char
    ))
}

/// Where the private folder may live, in order. On Unix, first the user's
/// cache folder (`~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or
/// `~/.cache` elsewhere): it is usually on the same disk as the user's
/// repositories, so a view can hard-link their object files (see
/// `view.rs`), which the system temp folder may not allow (on many Linux
/// systems it is in memory). Then the system temp folder, the only one on
/// Windows.
fn private_bases() -> Vec<PathBuf> {
    #[cfg(unix)]
    let cache = user_cache_dir().filter(|cache| {
        // `~/.cache` may not exist yet: created closed to others, as the
        // XDG specification asks.
        let mut builder = private_dir_builder();
        builder.recursive(true);
        builder.create(cache).is_ok()
    });
    #[cfg(not(unix))]
    let cache = None;
    cache.into_iter().chain([std::env::temp_dir()]).collect()
}

/// The user's cache folder, if the environment names an absolute one.
#[cfg(unix)]
fn user_cache_dir() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(target_os = "macos") {
        absolute("HOME").map(|home| home.join("Library").join("Caches"))
    } else {
        absolute("XDG_CACHE_HOME").or_else(|| absolute("HOME").map(|home| home.join(".cache")))
    }
}

/// What separates the folders in git's lists of them (`PATH`-style).
const LIST_SEPARATOR: u8 = if cfg!(windows) { b';' } else { b':' };

/// False for a folder whose path git couldn't be given: one holding the
/// list separator (git takes lists of object folders,
/// `GIT_ALTERNATE_OBJECT_DIRECTORIES`) or a newline (`git hash-object
/// --stdin-paths` reads one path per line).
pub(crate) fn fit_for_git(path: &Path) -> bool {
    !path
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .any(|&b| b == LIST_SEPARATOR || b == b'\n')
}

#[cfg(unix)]
fn private_dir_name() -> String {
    // SAFETY: getuid has no preconditions and can't fail.
    format!("cluediff-{}", unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn private_dir_name() -> String {
    "cluediff".to_string()
}

/// A folder builder that creates folders with mode 0700 on Unix.
fn private_dir_builder() -> fs::DirBuilder {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
}

/// Creates `path` (mode 0700 on Unix) if needed, and checks it is a real
/// folder, not a symlink, owned by the current user and closed to others.
pub(crate) fn ensure_private_dir(path: &Path) -> Result<PathBuf, String> {
    let fail = |why: &str| format!("temporary folder {}: {why}", path.display());
    match private_dir_builder().create(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(fail(&e.to_string())),
    }
    let meta = fs::symlink_metadata(path).map_err(|e| fail(&e.to_string()))?;
    if !meta.is_dir() {
        return Err(fail("not a folder (a symlink or a file is in the way)"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: getuid has no preconditions and can't fail.
        if meta.uid() != unsafe { libc::getuid() } {
            return Err(fail("owned by another user"));
        }
        if meta.mode() & 0o077 != 0 {
            return Err(fail("other users can access it"));
        }
    }
    Ok(path.to_path_buf())
}

/// A private temporary folder, deleted on drop.
pub(crate) struct TempDir(PathBuf);

impl TempDir {
    /// A new folder in the system temp folder (used by tests).
    #[cfg(test)]
    pub(crate) fn new(prefix: &str) -> io::Result<Self> {
        Self::new_in(&std::env::temp_dir(), prefix)
    }

    /// A new folder `<prefix>-<pid>-<time>-<counter>` inside `base`. The
    /// clean-up at start reads the process id (see [`maker_has_ended`]).
    pub(crate) fn new_in(base: &Path, prefix: &str) -> io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        for _ in 0..100 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("{prefix}-{}-{nanos}-{n}", std::process::id()));
            match private_dir_builder().create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("could not create a temporary folder"))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// Records that the folder is in use now; an error if it is gone.
    pub(crate) fn mark_in_use(&self) -> io::Result<()> {
        fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.0.join(IN_USE))?
            .set_modified(SystemTime::now())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Deletes the folder `path` on a thread of its own, so that nothing waits
/// for it. Best effort: if the thread can't start or deleting fails, the
/// folder stays until the temporary folder holding it is deleted.
pub(crate) fn remove_in_background(path: PathBuf) {
    let _ = std::thread::Builder::new()
        .name("cluediff-cleanup".to_owned())
        .spawn(move || fs::remove_dir_all(path));
}

/// Deletes snapshot folders (and agent folders, see [`ASK_PREFIX`], and
/// downloaded commits, see [`PULL_PREFIX`]) left
/// behind, e.g. by a crash or a force quit in the middle of a comparison
/// (then `Drop` never runs): they can hold copies of the user's files. Called
/// once at app start; returns how many folders were deleted. Not every OS
/// cleans its temp folder (Windows doesn't), so the app does.
pub fn remove_stale_snapshots() -> usize {
    let Ok(dir) = private_dir() else {
        return 0;
    };
    let now = SystemTime::now();
    // An agent's folder is used for two minutes at most (see `ask/agent.rs`).
    remove_stale_dirs(&dir, SNAPSHOT_PREFIX, STALE_SNAPSHOT_AGE, now)
        + remove_stale_dirs(&dir, ASK_PREFIX, STALE_SNAPSHOT_AGE, now)
        + remove_stale_dirs(&dir, PULL_PREFIX, STALE_SNAPSHOT_AGE, now)
}

/// Deletes the folders in `base` named `<prefix>-…` whose maker has ended
/// (see [`maker_has_ended`]), whatever their age, and those not used for
/// longer than `max_age` at `now`: the later of the folder's time and its
/// in-use mark's. Symlinks and files are left alone, and folders that can't
/// be deleted are skipped.
pub(crate) fn remove_stale_dirs(
    base: &Path,
    prefix: &str,
    max_age: Duration,
    now: SystemTime,
) -> usize {
    let Ok(entries) = fs::read_dir(base) else {
        return 0;
    };
    let prefix = format!("{prefix}-");
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(id) = name.strip_prefix(&prefix) else {
            continue;
        };
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let marked = fs::symlink_metadata(path.join(IN_USE))
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok());
        let stale = [meta.modified().ok(), marked]
            .into_iter()
            .flatten()
            .max()
            .and_then(|used| now.duration_since(used).ok())
            .is_some_and(|age| age > max_age);
        if meta.is_dir() && (stale || maker_has_ended(id)) && fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// True if the process that made a temporary folder has ended, so nobody
/// needs the folder any more. A git or an agent it started can outlive a
/// crash for a moment and still write there: if deleting the folder then
/// fails, a later start does it. `id` is the folder's name after its prefix,
/// `<pid>-<time>-<counter>` (see [`TempDir::new_in`]). False when that can't
/// be told: no process id there, or a process with that id runs, be it the
/// maker or a later one given the same id.
#[cfg(unix)]
fn maker_has_ended(id: &str) -> bool {
    let pid = id.split('-').next().and_then(|pid| pid.parse().ok());
    // 0 and negative numbers mean process groups to `kill`.
    let Some(pid) = pid.filter(|&pid: &i32| pid > 0) else {
        return false;
    };
    // SAFETY: signal 0 sends nothing, it only checks that the process exists.
    let found = unsafe { libc::kill(pid, 0) } == 0;
    // Any other error (`EPERM`: another user's process) means it exists.
    !found && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

/// Not checked on Windows (paused, see docs/platforms.md): only the age counts.
#[cfg(not(unix))]
fn maker_has_ended(_id: &str) -> bool {
    false
}

#[cfg(all(test, unix))]
mod owner_tests {
    use super::*;

    /// Another user created the current user's private folder first, closed
    /// (mode 0700) so that only the owner check can refuse it. Needs a second
    /// user account, so it is ignored by default: CI creates that user and
    /// the folder, then runs this test alone, with CLUEDIFF_FOREIGN_DIR set
    /// to the folder's path.
    #[test]
    #[ignore = "needs a folder made by another user, see .github/workflows/ci.yml"]
    fn the_private_folder_made_by_another_user_is_refused() {
        let expected = std::env::var_os("CLUEDIFF_FOREIGN_DIR")
            .expect("CLUEDIFF_FOREIGN_DIR must name the folder made by another user");
        let path = private_bases()[0].join(private_dir_name());
        assert_eq!(path, Path::new(&expected), "not the folder CI made");

        let err = private_dir().expect_err("a folder owned by another user must be refused");
        assert!(err.ends_with("owned by another user"), "{err}");
    }
}
