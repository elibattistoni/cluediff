//! Read-only access to git through the `git` command.
//!
//! ClueDiff never writes to a repository it inspects, and treats it as
//! untrusted. Every git call goes through the hardened runner in
//! [`runner`]; its module comment lists each protection and why. Git never
//! reads the repository's own git folder: ClueDiff finds it and reads its
//! config itself, and git runs in a private copy of it (see [`view`]).
//!
//! A comparison has two sides, A and B. Each is a revision (branch, commit)
//! or a worktree, including its uncommitted and untracked files (ignored
//! files are left out, like `git status`). A worktree is turned into a git
//! tree without touching the repository: its files are hashed, the objects
//! git doesn't already have go to a temporary object directory, and a
//! temporary index builds the tree there. Both sides are then plain trees.
//! The repository's object store is untrusted too: the file list comes
//! from a diff in a private git folder that never reads it, and a second
//! diff in the repository only pairs renames (see `changes`).
//!
//! Worktree files are read only if they are tracked, or untracked and not
//! ignored, never through a symlink, never from a FIFO or device, and only
//! if the file opened is the one that was checked. ClueDiff opens them
//! itself, folder by folder through handles (see [`disk`]): git never
//! hashes a worktree file or scans a worktree, and never reads one of its
//! files: ignore rules come from private copies (see [`ignore`]). A submodule shows the commit it has
//! checked out, read by ClueDiff without git and without its files (see
//! [`submodule`]).

mod browse;
mod commits;
mod context;
mod disk;
mod ignore;
mod lineage;
mod pull;
mod request;
mod runner;
mod submodule;
mod temp;
mod view;
mod which;

pub use browse::FolderListing;
pub use context::{AskContext, AskSide, CommitNote, PullText, Selection};
#[cfg(test)]
pub use context::{Excerpt, FileExcerpt, MAX_DESCRIPTION_BYTES};
pub use lineage::{BranchBase, MergedBranch, branch_base, merged_branches};
pub use pull::{Pulled, Remote};
pub use request::{Request, detached};
pub use temp::remove_stale_snapshots;
pub(crate) use temp::{ASK_PREFIX, TempDir, private_dir};
pub use which::{
    CAN_CHOOSE as CAN_CHOOSE_GIT, CANT_CHOOSE as CANT_CHOOSE_GIT, GitInfo, choose as choose_git,
    folder as git_folder, info as git_info, load_settings, use_automatic as use_automatic_git,
};

use commits::CommitCopy;
use disk::{Kind, OpenWorktree, Stat};
use runner::{DEFAULT_TIMEOUT, DIFF_FLAGS, Git, ensure_supported_git};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use submodule::CheckedOut;
use temp::SNAPSHOT_PREFIX;
use view::{Budget, Location, MetaFolder, Repo, View, git_text, is_network_path};

/// Timeout for one of a snapshot's or a diff's longer git calls (e.g.
/// hashing every new file at once). The request's deadline (see
/// [`request`]) ends it sooner.
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(120);
/// Larger files are reported as too large instead of being returned.
pub const MAX_FILE_SIZE: u64 = 5 * 1024 * 1024;
/// Most bytes a preview reads to check a file too large to show: its size
/// is reported only once its content hashes to its object id. Git's output
/// limit for one call (see [`runner::MAX_OUTPUT`]).
const MAX_CHECKED_SIZE: u64 = runner::MAX_OUTPUT as u64;
/// Content with a NUL byte in its first 8000 bytes is binary: git's own
/// check, without the repository's attributes (see [`classify`]).
const BINARY_CHECK_BYTES: usize = 8000;
const MAX_COMMITS: u32 = 1000;
/// Largest `skip` for [`list_commits`]: git reads it as a signed 32-bit
/// number and refuses a larger one.
pub const MAX_COMMIT_SKIP: u32 = i32::MAX as u32;
/// Time allowed for checking all of a repository's listed worktrees (two
/// git calls each), so a repository listing thousands of fake ones can't
/// stall the app. Running out is an error, never a partial list.
const WORKTREE_CHECK_BUDGET: Duration = Duration::from_secs(30);
/// Most threads hashing a worktree's files (see [`hash_files`]).
const HASH_THREADS: usize = 8;
/// Most folder handles the extra hashing threads of all requests hold
/// together (see [`hash_threads`] and [`HandleShare`]). The requests'
/// own threads hold their handles apart from these; together they stay
/// within the files the app may hold open once it raised its limit (see
/// [`raise_open_files_limit`]).
const HASH_HANDLES: usize = 128;
/// The folder handles the extra hashing threads of all requests hold now.
static HASH_HANDLES_HELD: AtomicUsize = AtomicUsize::new(0);

/// How many files the app asks to hold open at start (see
/// [`raise_open_files_limit`]): macOS's `OPEN_MAX`.
#[cfg(unix)]
const OPEN_FILES: libc::rlim_t = 10_240;

/// Raises how many files the app may hold open to [`OPEN_FILES`], or the
/// system's hard limit if that is lower, and never lowers it. A macOS app
/// starts with 256, which overlapping comparisons of a deep worktree can
/// pass: each request holds a handle for every folder of the path it reads,
/// and its hashing threads more (see [`HASH_HANDLES`]). Called once at
/// start; when the system refuses, the app goes on with the limit it has.
/// (Windows has no such limit for the handles ClueDiff uses.)
#[cfg(unix)]
pub fn raise_open_files_limit() -> std::io::Result<()> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit only writes the limit it reads into `limit`.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let wanted = OPEN_FILES.min(limit.rlim_max);
    if limit.rlim_cur >= wanted {
        return Ok(());
    }
    limit.rlim_cur = wanted;
    // SAFETY: setrlimit only reads `limit`.
    if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// The steps this thread's comparisons reached, with when: read by the
    /// large-repository measurement (`large_repo_cost` in the tests).
    static STEPS: std::cell::RefCell<Vec<(&'static str, Instant)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Records that the current comparison reached step `name` (tests only;
/// nothing in the app).
fn step(name: &'static str) {
    #[cfg(test)]
    STEPS.with(|steps| steps.borrow_mut().push((name, Instant::now())));
    #[cfg(not(test))]
    let _ = name;
}

// ---------------------------------------------------------------------------
// Types shared with the UI
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    /// Short name for display, e.g. `main` or `origin/main`.
    pub name: String,
    /// Full ref, e.g. `refs/remotes/origin/main`. Use this as the revision:
    /// a local branch and a remote one can share a short name.
    pub refname: String,
    pub commit: String,
    pub remote: bool,
    /// Checked out in the worktree the repo path points to.
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub id: String,
    pub short_id: String,
    pub author: String,
    /// Author date, ISO 8601.
    pub date: String,
    pub summary: String,
    /// Full ids of the parents, first parent first: none for a first
    /// (root) commit, two or more for a merge.
    pub parents: Vec<String>,
    /// A shallow clone cut the history here: git hides this commit's
    /// parents, but the commit names them, so `parents` holds them all the
    /// same. Their trees may not be in the clone: comparing with the first
    /// parent then fails. (A first commit has no parents and isn't shallow,
    /// even when the clone's depth stops at it.)
    pub shallow: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    /// `None` in a repository with no commits yet.
    pub head: Option<String>,
    /// Short branch name; `None` when the HEAD is detached.
    pub branch: Option<String>,
    /// The main worktree (the one that holds `.git`).
    pub main: bool,
    /// The worktree that holds the folder passed to [`list_worktrees`], as
    /// git sees it. Comparing path text instead would miss symlinks, a
    /// different letter case, and a `\` in a Unix folder name.
    pub opened: bool,
    /// The folder that was checked, every link in `path` followed: the one
    /// to open as a tab. Not for the page.
    #[serde(skip)]
    pub real: Option<PathBuf>,
}

/// One side of a comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Side {
    /// A branch, tag or commit.
    Rev { rev: String },
    /// A worktree of the repository, with uncommitted and untracked files.
    Worktree { path: String },
    /// No files: the side A of a first (root) commit, which has no parent.
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    /// E.g. a file became a symlink.
    TypeChanged,
}

/// A file that differs between A and B.
///
/// Paths are kept as git stores them: bytes, which need not be UTF-8 (Linux
/// allows any bytes but `/` and NUL in a file name). Turning them into text
/// would give two names the same text, or a name no file has. The page gets
/// a display label for each path and an [`id`](Self::id) that names this
/// file exactly (see the `Serialize` impl).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub kind: ChangeKind,
    /// Path in B (in A for a deleted file).
    pub path: Vec<u8>,
    /// Path in A, for renamed and copied files.
    pub old_path: Option<Vec<u8>>,
    /// The file in A and in B, as the comparison saw them.
    old: Blob,
    new: Blob,
}

/// One side of a changed file, from `git diff --raw`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Blob {
    /// Git mode; [`NO_MODE`] when the file doesn't exist on this side.
    mode: String,
    oid: String,
}

/// `git diff --raw`'s mode for "no file on this side".
const NO_MODE: &str = "000000";

impl ChangedFile {
    /// Names this file exactly, among the files of any comparison: two
    /// different paths (or old paths) never share an id. It depends only on
    /// the paths, so the page keeps its selection after a Refresh. A UTF-8
    /// path without `\` is its own id.
    pub fn id(&self) -> String {
        file_id(self.old_path.as_deref(), &self.path)
    }
}

/// What the page gets for a changed file: its id, and labels to display.
impl Serialize for ChangedFile {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct ForPage {
            kind: ChangeKind,
            id: String,
            path: String,
            old_path: Option<String>,
        }
        ForPage {
            kind: self.kind,
            id: self.id(),
            path: label(&self.path),
            old_path: self.old_path.as_deref().map(label),
        }
        .serialize(serializer)
    }
}

/// A git path as text for display: valid UTF-8 as it is, every other byte
/// as `\xFF`. Two paths can share a label (a file may really be named
/// `a\xFF`): use [`file_id`] to tell them apart.
pub fn label(path: &[u8]) -> String {
    escape(path, false)
}

/// [`ChangedFile::id`]: each path escaped like [`label`], with `\` also
/// escaped (as `\\`) so that no two paths share an escape; a rename or copy
/// joins its old path and path with a NUL, which no git path contains.
pub(crate) fn file_id(old_path: Option<&[u8]>, path: &[u8]) -> String {
    match old_path {
        Some(old) => format!("{}\0{}", escape(old, true), escape(path, true)),
        None => escape(path, true),
    }
}

fn escape(path: &[u8], backslash: bool) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(path.len());
    for chunk in path.utf8_chunks() {
        if backslash {
            out.push_str(&chunk.valid().replace('\\', "\\\\"));
        } else {
            out.push_str(chunk.valid());
        }
        for byte in chunk.invalid() {
            // Writing to a String never fails.
            let _ = write!(out, "\\x{byte:02X}");
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FileContent {
    /// The file doesn't exist on this side.
    Missing,
    Text {
        text: String,
    },
    Binary {
        size: u64,
    },
    TooLarge {
        size: u64,
    },
}

/// Lines a changed file adds and removes, as `git diff --numstat` counts
/// them. Binary, too large and unreadable files have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineCounts {
    pub added: u64,
    pub removed: u64,
}

/// Most files one `line_counts` request counts: the page asks for the rows
/// it shows, and the request holds their content (see [`FETCH_BUDGET`]).
pub const MAX_COUNTED_FILES: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContents {
    pub old: FileContent,
    pub new: FileContent,
}

// ---------------------------------------------------------------------------
// Listing
// ---------------------------------------------------------------------------

/// Local and remote-tracking branches. Symbolic refs such as `origin/HEAD`
/// only point at another branch and are left out, and so are branches whose
/// name isn't UTF-8 (Linux allows it): the page names a branch by its text,
/// and a lossy name could resolve to another branch.
pub fn list_branches(repo: &Path) -> Result<Vec<Branch>, String> {
    request::scoped(Request::Listing, || branches(repo))
}

/// [`list_branches`], inside its request.
fn branches(repo: &Path) -> Result<Vec<Branch>, String> {
    ensure_supported_git()?;
    let (_, view) = open(repo)?;
    let out = view
        .git()
        .args([
            "for-each-ref",
            "--format=%(refname)%00%(objectname)%00%(HEAD)%00%(symref)",
            "refs/heads",
            "refs/remotes",
        ])
        .run()?;
    let mut branches = Vec::new();
    // A ref name holds no newline or other control character.
    for line in out.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        let fields: Vec<&str> = line.split('\0').collect();
        let [refname, commit, head, symref] = fields[..] else {
            return Err(format!("unexpected git for-each-ref output: {line:?}"));
        };
        if !symref.is_empty() {
            continue;
        }
        let (name, remote) = if let Some(name) = refname.strip_prefix("refs/heads/") {
            (name, false)
        } else if let Some(name) = refname.strip_prefix("refs/remotes/") {
            (name, true)
        } else {
            continue;
        };
        branches.push(Branch {
            name: name.to_string(),
            refname: refname.to_string(),
            commit: commit.to_string(),
            remote,
            current: head == "*",
        });
    }
    Ok(branches)
}

/// Commits reachable from `rev`, newest first: at most `limit`, after
/// leaving out the `skip` newest (at most [`MAX_COMMIT_SKIP`]). In
/// `--topo-order`, for the History graph (T210): a commit always comes
/// before its parents, even with wrong clocks, and a branch's commits stay
/// together. The view turns off git's commit-graph file (`commitGraph =
/// false`), so that walks the whole history for each page: about 400 ms at
/// 83,000 commits (docs/git-graph.md; accepted for now, T211 would walk
/// once per tip). To page
/// through a branch's history while it may grow, pass the first page's
/// newest commit id as `rev`. `rev` names one commit (a branch, tag or
/// commit), never a range like `a..b` or `HEAD^!`: that leaves out parents,
/// which is an error here.
pub fn list_commits(repo: &Path, rev: &str, skip: u32, limit: u32) -> Result<Vec<Commit>, String> {
    request::scoped(Request::Listing, || commits(repo, rev, skip, limit))
}

/// [`list_commits`], inside its request.
fn commits(repo: &Path, rev: &str, skip: u32, limit: u32) -> Result<Vec<Commit>, String> {
    ensure_supported_git()?;
    check_rev(rev)?;
    if skip > MAX_COMMIT_SKIP {
        return Err(format!("skip {skip} is over {MAX_COMMIT_SKIP}"));
    }
    let limit = limit.clamp(1, MAX_COMMITS);
    let (_, view) = open(repo)?;
    // Only the order comes from here: the ids, how short git shows them in
    // this repository, and the parents the walk followed. With the commits
    // before the page: another one under an id there would lead the walk
    // past some of the page's, in silence.
    let skip = skip as usize;
    let most = (skip + limit as usize).min(MAX_COMMIT_SKIP as usize);
    let out = view
        .git()
        .args([
            "log",
            "--no-show-signature",
            "--topo-order",
            &format!("--max-count={most}"),
            "--format=tformat:%h %H %P",
            "--end-of-options",
            rev,
            "--",
        ])
        .max_output(commits::MAX_LISTED)
        .run()?;
    let out = std::str::from_utf8(&out).map_err(|_| "unexpected git log output".to_owned())?;
    // How short each id is shown, the id and the parents.
    let walked: Vec<(&str, &str, &str)> = out
        .lines()
        .map(|line| {
            let mut fields = line.splitn(3, ' ');
            Some((fields.next()?, fields.next()?, fields.next()?))
        })
        .collect::<Option<_>>()
        .ok_or_else(|| "unexpected git log output".to_owned())?;
    let mut ids: Vec<&str> = walked.iter().map(|(_, id, _)| *id).collect();
    // An id asked for is checked with them: the walk starts there, and a tag
    // put in its place would lead to another commit, a tree to none.
    ids.extend(is_oid(rev).then_some(rev));
    let left_out = |id: &str| {
        format!(
            "git leaves commit {id} out of this repository's history: the repository is \
             damaged, or someone changed its files. `git fsck` in it says more"
        )
    };
    // What the page shows comes from checked copies (see [`commits`]).
    let copy = CommitCopy::of(view.git(), view.object_format(), &ids)?;
    ids.truncate(walked.len());
    // The commit asked for always comes first, unless one below it names it
    // as a parent: git then lists none at all, without an error.
    if ids.is_empty() {
        return Err(left_out(rev));
    }
    let named = copy.parents(&ids)?;
    let named = String::from_utf8_lossy(&named);
    let mut cut = HashSet::new();
    let mut lines = named.lines();
    for (_, id, parents) in &walked {
        let real = lines
            .next()
            .and_then(|line| line.strip_prefix(id)?.strip_prefix(' '))
            .ok_or_else(|| "git log answered with other commits".to_owned())?;
        if real == *parents {
            continue;
        }
        // Git hides the parents of a commit where a shallow clone cut the
        // history, as if it were a first commit. Any other difference: the
        // walk read another commit under this id.
        if !(parents.is_empty() && view.is_shallow()) {
            return Err(other_content("commit", id));
        }
        cut.insert(*id);
    }
    // The walk came to its end: every parent must be in it. Another commit
    // further down, under an id the list doesn't get to, can name a newer one
    // as its parent; git then waits for it, and leaves out both and all that
    // is only below them, in silence.
    if walked.len() < most {
        let listed: HashSet<&str> = ids.iter().copied().collect();
        let missing = named
            .lines()
            .zip(&ids)
            .filter(|(_, id)| !cut.contains(*id))
            .flat_map(|(line, _)| line.split(' ').skip(1))
            .find(|parent| !parent.is_empty() && !listed.contains(parent));
        if let Some(id) = missing {
            return Err(left_out(id));
        }
    }
    let page = ids.get(skip..).unwrap_or_default();
    if page.is_empty() {
        return Ok(Vec::new());
    }
    let mut commits = copy.read(page)?;
    for (commit, (short_id, ..)) in commits.iter_mut().zip(&walked[skip..]) {
        if commit.id.starts_with(short_id) {
            commit.short_id = (*short_id).to_owned();
        }
        commit.shallow = cut.contains(commit.id.as_str());
    }
    Ok(commits)
}

/// The `--format` of a `git log -z` that [`logged`] reads. NUL between
/// fields and between commits: no field can contain a NUL, so a control
/// character in a name can't shift the fields.
const LOG_FORMAT: &str = "--format=format:%H%x00%h%x00%an%x00%aI%x00%s%x00%P";

/// The commits `log`, a `git log -z` with [`LOG_FORMAT`], lists.
fn logged(log: Git) -> Result<Vec<Commit>, String> {
    let out = log.run()?;
    if out.is_empty() {
        return Ok(Vec::new());
    }
    let fields: Vec<String> = out
        .split(|b| *b == 0)
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect();
    let (commits, rest) = fields.as_chunks::<6>();
    if !rest.is_empty() {
        return Err(format!(
            "unexpected git log output: {} fields",
            fields.len()
        ));
    }
    Ok(commits
        .iter()
        .map(|[id, short_id, author, date, summary, parents]| Commit {
            id: id.clone(),
            short_id: short_id.clone(),
            author: author.clone(),
            date: date.clone(),
            summary: summary.clone(),
            parents: parents
                .split(' ')
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect(),
            shallow: false,
        })
        .collect())
}

/// The repository that holds the folder `dir`, found by ClueDiff itself,
/// and its private view (see [`view`]).
fn open(dir: &Path) -> Result<(Repo, View), String> {
    let (repo, deadline) = locate(dir)?;
    let view = View::of(&repo, Budget::new(deadline))?;
    Ok((repo, view))
}

/// The repository that holds the folder `dir`, found by ClueDiff itself,
/// and the deadline for building its view: the whole request's (see
/// [`request`]); outside one, [`DEFAULT_TIMEOUT`].
fn locate(dir: &Path) -> Result<(Repo, Instant), String> {
    let deadline = request::deadline().unwrap_or_else(|| Instant::now() + DEFAULT_TIMEOUT);
    let (_, location) = locate_by(dir, deadline).map_err(|e| e.to_string())?;
    Ok((Repo::at(location, deadline)?, deadline))
}

/// The remotes of the repository that holds the folder `repo`: each name
/// and the address it fetches from. Text from an untrusted config: only
/// [`crate::pulls`] reads it, and takes a GitHub owner and name from it.
pub fn remotes(repo: &Path) -> Result<Vec<(String, String)>, String> {
    request::scoped(Request::Listing, || {
        ensure_supported_git()?;
        let (repo, deadline) = locate(repo)?;
        view::remotes(&repo.location, deadline)
    })
}

/// The repository's worktrees, main worktree first. Bare and missing
/// worktrees are left out, and so is any entry that isn't really a worktree
/// of this repository (see [`own_worktree`]).
pub fn list_worktrees(repo: &Path) -> Result<Vec<Worktree>, String> {
    request::scoped(Request::Listing, || {
        ensure_supported_git()?;
        own_worktrees(repo, WORKTREE_CHECK_BUDGET)
    })
}

/// What to watch while the page compares sides of a repository (see
/// `watch.rs`). Canonical paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchTargets {
    /// The worktrees of the worktree sides.
    pub worktrees: Vec<PathBuf>,
    /// The git folder all worktrees share: the refs, and each worktree's
    /// `HEAD` and index.
    pub common: PathBuf,
}

/// Most sides one watch may name: the page compares two.
const MAX_WATCHED_SIDES: usize = 2;

/// Whether `path` is a folder now, looked up inside the one of the watched
/// folders `roots` (canonical, from [`watch_targets`]) that holds it: the
/// root is opened as a comparison opens a worktree, from the top of its
/// disk one part at a time, and so is each folder below it, never following
/// a link ([`disk::OpenWorktree`]); never by the path itself, which an
/// agent could meanwhile lead elsewhere through a swapped folder. Nothing
/// stays open after. `false` when `path` is in none of them, is gone or a
/// symlink, or can't be looked at.
pub fn is_watched_folder(roots: &[PathBuf], path: &Path) -> bool {
    let Some(root) = roots
        .iter()
        .filter(|root| path.starts_with(root))
        .max_by_key(|root| root.as_os_str().len())
    else {
        return false;
    };
    let Ok(inside) = path.strip_prefix(root) else {
        return false;
    };
    if inside.as_os_str().is_empty() {
        return true;
    }
    let Ok(mut open) = disk::OpenWorktree::open(root) else {
        return false;
    };
    matches!(open.stat(inside), Ok(Some(stat)) if stat.kind == disk::Kind::Folder)
}

/// Linux: calls `each` with every folder at and below `from` (in the watched
/// folder `root`, or `root` itself; both absolute), as its path and the
/// folder held open, before what it holds is listed: so a watch added
/// through the handle misses nothing made after the listing. `each` says
/// whether to go on inside the folder.
///
/// `root` is opened as a comparison opens a worktree, from the top of its
/// disk one part at a time, and so is each folder below it, never following
/// a link ([`disk::OpenWorktree`]): a folder swapped for a link since it was
/// listed is left out, as one that is gone. A folder that can't be opened or
/// listed is an error.
///
/// `entries` is how many files and folders may still be looked at; it is
/// counted down, and running out is an error ([`TOO_MANY_ENTRIES`]). One
/// listing's time limit, or what is left of the current request's.
#[cfg(target_os = "linux")]
pub fn walk_watched_folder(
    root: &Path,
    from: &Path,
    entries: &mut usize,
    mut each: impl FnMut(&Path, std::os::fd::BorrowedFd<'_>) -> Result<bool, String>,
) -> Result<(), String> {
    request::scoped(Request::Listing, || {
        let inside = from
            .strip_prefix(root)
            .map_err(|_| format!("{} is not in {}", from.display(), root.display()))?;
        let mut walk = disk::OpenWorktree::open(root)?;
        let mut left = vec![inside.to_path_buf()];
        while let Some(dir) = left.pop() {
            let shown = if dir.as_os_str().is_empty() {
                root.to_path_buf()
            } else {
                root.join(&dir)
            };
            #[cfg(test)]
            walk_step(WalkStep::Opening, &shown);
            // Gone, or not a folder any more (e.g. now a link).
            let Some(folder) = walk.handle(&dir)? else {
                continue;
            };
            #[cfg(test)]
            walk_step(WalkStep::Opened, &shown);
            if !each(&shown, folder)? {
                continue;
            }
            // Through the same handle. At most the entries still allowed,
            // plus one to know.
            let names = match walk.list_at_most(&dir, entries.saturating_add(1))? {
                Some(Some(names)) if names.len() <= *entries => names,
                Some(_) => return Err(TOO_MANY_ENTRIES.into()),
                None => continue,
            };
            *entries -= names.len();
            for name in names {
                let path = dir.join(name);
                if matches!(walk.stat(&path)?, Some(stat) if stat.kind == disk::Kind::Folder) {
                    left.push(path);
                }
            }
        }
        Ok(())
    })
}

/// [`walk_watched_folder`] looked at all the entries it may.
#[cfg(target_os = "linux")]
pub const TOO_MANY_ENTRIES: &str = "too many files and folders to look through";

/// Tests: a moment in [`walk_watched_folder`], for a folder it goes through.
#[cfg(all(test, target_os = "linux"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WalkStep {
    /// Listed as a folder, about to be opened.
    Opening,
    /// Held open, about to be handed to `each`.
    Opened,
}

#[cfg(all(test, target_os = "linux"))]
thread_local! {
    /// Tests: called on this thread at each [`WalkStep`].
    #[allow(clippy::type_complexity)]
    pub(crate) static WALK_STEP: std::cell::RefCell<Option<Box<dyn FnMut(WalkStep, &Path)>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(all(test, target_os = "linux"))]
fn walk_step(step: WalkStep, path: &Path) {
    WALK_STEP.with_borrow_mut(|hook| {
        if let Some(hook) = hook {
            hook(step, path);
        }
    });
}

/// Fails once the current request's deadline has passed.
pub fn check_deadline() -> Result<(), String> {
    request::check()
}

/// What to watch while the page compares `sides` of the repository at
/// `repo`. Each worktree side is checked as a comparison checks it: one of
/// the repository's own worktrees, not holding ClueDiff's private folder
/// (its snapshots would start the next refresh), and so is the repository.
/// Nothing is read from the worktrees.
pub fn watch_targets(repo: &Path, sides: &[Side]) -> Result<WatchTargets, String> {
    if sides.len() > MAX_WATCHED_SIDES {
        return Err(format!("at most {MAX_WATCHED_SIDES} sides can be watched"));
    }
    request::scoped(Request::Listing, || {
        let (repo, _) = locate(repo)?;
        view::outside_repository(&private_dir()?, &repo.location)?;
        let mut worktrees = Vec::new();
        for side in sides {
            let Some(found) = side_worktree(&repo, side)? else {
                continue;
            };
            if let Some(path) = found.location.worktree
                && !worktrees.contains(&path)
            {
                worktrees.push(path);
            }
        }
        Ok(WatchTargets {
            worktrees,
            common: repo.location.common.clone(),
        })
    })
}

/// [`list_worktrees`] with the time budget passed in.
fn own_worktrees(dir: &Path, budget: Duration) -> Result<Vec<Worktree>, String> {
    // One deadline from the start: finding the repository included (and
    // never past the request's).
    let deadline = request::deadline_or(Instant::now() + budget);
    let too_slow = || {
        format!(
            "checking this repository's worktrees took longer than {}s",
            budget.as_secs()
        )
    };
    let past_deadline = |e: String| {
        if Instant::now() >= deadline {
            too_slow()
        } else {
            e
        }
    };
    let (_, location) = locate_by(dir, deadline).map_err(|e| past_deadline(e.to_string()))?;
    let repo = Repo::at(location, deadline).map_err(past_deadline)?;
    let view = View::of(&repo, Budget::new(deadline)).map_err(past_deadline)?;
    // `None` when the folder isn't inside a worktree (e.g. the `.git` folder):
    // then no worktree is marked as opened.
    let opened = repo.location.worktree.clone();
    let mut own = Vec::new();
    for listed in listed_worktrees(&repo, deadline).map_err(past_deadline)? {
        match own_worktree(&repo, &listed, deadline) {
            Ok(Some(found)) => {
                let (head, branch) = worktree_head(&view, &repo, &listed.git_dir, deadline)
                    .map_err(past_deadline)?;
                own.push(Worktree {
                    path: listed.path,
                    head,
                    branch,
                    main: listed.main,
                    opened: opened.is_some() && opened == found.location.worktree,
                    real: found.location.worktree,
                });
            }
            Ok(None) => {}
            // Never a shorter list: a check that couldn't finish is an error.
            Err(e) => return Err(past_deadline(e)),
        }
    }
    Ok(own)
}

/// A worktree as the repository's metadata lists it, unchecked: the
/// metadata can name any folder.
#[derive(Debug, Clone)]
struct Listed {
    /// The path as `git worktree list` shows it. The page shows it and sends
    /// it back unchanged to name the worktree.
    path: String,
    main: bool,
    /// Its git folder in the repository: the common folder for the main
    /// worktree, `<common>/worktrees/<id>` for a linked one.
    git_dir: PathBuf,
}

/// Most worktree records read: real repositories have a handful, and each
/// record costs a few small reads.
const MAX_WORKTREE_RECORDS: usize = 10_000;

/// The worktrees the repository's metadata lists, as `git worktree list`
/// does: the main worktree (the folder that holds the common `.git`
/// folder), then each record in `<common>/worktrees`, by path. Read by
/// ClueDiff from the repository's files, without git, before `deadline`.
/// A linked `worktrees` folder is an error: it could lead to another
/// repository's records. The records are read relative to the common folder,
/// opened without following a symlink (see [`MetaFolder`]).
fn listed_worktrees(repo: &Repo, deadline: Instant) -> Result<Vec<Listed>, String> {
    let common = &repo.location.common;
    let mut listed = Vec::new();
    if common.file_name() == Some(".git".as_ref())
        && let Some(top) = common.parent()
    {
        listed.push(Listed {
            path: git_text(top),
            main: true,
            git_dir: common.clone(),
        });
    }
    let Some(records) = MetaFolder::open(common)?.folder("worktrees".as_ref())? else {
        return Ok(listed);
    };
    let Some(names) = records.list(MAX_WORKTREE_RECORDS)? else {
        return Err(format!(
            "{}: more than {MAX_WORKTREE_RECORDS} worktree records",
            records.path().display()
        ));
    };
    let mut linked = Vec::new();
    for name in names {
        if Instant::now() >= deadline {
            return Err(format!(
                "{}: took too long to list",
                records.path().display()
            ));
        }
        let record = records.path().join(&name);
        // A record that isn't a real folder, or has no readable `gitdir`
        // file, is one git can't use either (prunable): left out.
        let Ok(Some(folder)) = records.folder(&name) else {
            continue;
        };
        let Ok(Some(bytes)) = folder.read_small("gitdir".as_ref()) else {
            continue;
        };
        let Some(path) = linked_path(&record, &bytes) else {
            continue;
        };
        linked.push(Listed {
            path,
            main: false,
            git_dir: record,
        });
    }
    linked.sort_by(|a, b| a.path.cmp(&b.path));
    listed.extend(linked);
    Ok(listed)
}

/// The path of a linked worktree from its record's `gitdir` file (the path
/// of its `.git` file), as git shows it: trailing whitespace and the final
/// `/.git` removed. A relative path (`worktree.useRelativePaths`) is
/// relative to the record's folder.
fn linked_path(record: &Path, gitdir: &[u8]) -> Option<String> {
    let text = gitdir.trim_ascii_end();
    let text = text.strip_suffix(b"/.git").unwrap_or(text);
    if text.is_empty() {
        return None;
    }
    let path = disk_path_any(text)?;
    if path.is_absolute() {
        return Some(String::from_utf8_lossy(text).into_owned());
    }
    // Lexically, like `a/b/../c` → `a/c`: nothing on disk is touched here.
    let mut joined = record.to_path_buf();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                joined.pop();
            }
            Component::CurDir => {}
            other => joined.push(other),
        }
    }
    Some(git_text(&joined))
}

/// A path read from a file of the repository: any bytes on Unix, UTF-8 on
/// Windows.
#[cfg(unix)]
fn disk_path_any(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

#[cfg(not(unix))]
fn disk_path_any(bytes: &[u8]) -> Option<PathBuf> {
    std::str::from_utf8(bytes).ok().map(PathBuf::from)
}

/// The HEAD of the worktree whose git folder is `git_dir`: its commit
/// (`None` before the first commit) and its branch (`None` when detached).
fn worktree_head(
    view: &View,
    repo: &Repo,
    git_dir: &Path,
    deadline: Instant,
) -> Result<(Option<String>, Option<String>), String> {
    let private = view.worktree_dir_for(repo, git_dir)?;
    let branch = view
        .git_at(&private)
        .args(["branch", "--show-current"])
        .deadline(deadline)
        .run()?;
    let branch = Some(output_line(&branch)).filter(|b| !b.is_empty());
    // "<oid> <type> <size>", or "HEAD missing" before the first commit.
    let head = view
        .git_at(&private)
        .args(["cat-file", "--batch-check"])
        .stdin(b"HEAD\n".to_vec())
        .deadline(deadline)
        .run()?;
    let head = output_line(&head)
        .split(' ')
        .next()
        .filter(|oid| is_oid(oid) && !is_null_oid(oid))
        .map(str::to_owned);
    Ok((head, branch))
}

fn is_null_oid(oid: &str) -> bool {
    !oid.is_empty() && oid.bytes().all(|b| b == b'0')
}

/// A one-line git answer without git's line ending. Only that one newline
/// goes: a path can itself end with a newline.
fn output_line(out: &[u8]) -> String {
    let out = out.strip_suffix(b"\n").unwrap_or(out);
    String::from_utf8_lossy(out).into_owned()
}

/// Why a path couldn't be resolved.
#[derive(Debug)]
enum Unresolved {
    /// The answer is no: the file system (or git) said so.
    No(String),
    /// No answer: the deadline passed, or too many folders aren't answering.
    /// Never to be taken as "no".
    Undecided(String),
}

impl std::fmt::Display for Unresolved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::No(e) | Self::Undecided(e) => f.write_str(e),
        }
    }
}

/// `fs::canonicalize`, given up at `deadline`.
///
/// Resolving a path touches the disk outside git, so git's deadlines don't
/// cover it, and the repository's metadata can list any folder, e.g. one on
/// a network drive that doesn't answer. The work runs in a helper thread and
/// the caller stops waiting at the deadline. A helper given up on stays
/// blocked until the system call returns; it holds nothing but its own path.
/// Each helper holds a permit from the moment it is started until it ends,
/// and at most [`MAX_RESOLVERS`] exist, so repeated Refreshes against a hung
/// drive can't pile up threads. Normal resolutions take microseconds.
#[cfg(test)]
fn canonicalize_by(path: &Path, deadline: Instant) -> Result<PathBuf, Unresolved> {
    canonicalize_with(resolvers(), path, deadline)
}

/// `look(path)`, given up at the current request's deadline like
/// [`canonicalize_by`]: for a look at the disk outside the git core. Done in
/// the request's own thread, one at a drive that doesn't answer would keep
/// the request's place after its deadline, and enough of them stop every tab.
pub fn look_at<T: Send + 'static>(
    path: &Path,
    look: impl FnOnce(&Path) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    let deadline = request::deadline_or(Instant::now() + DEFAULT_TIMEOUT);
    resolve_with(resolvers(), path, deadline, look).map_err(|e| e.to_string())
}

/// The canonical form of `path` and the repository that holds it (see
/// [`Location::find`]), given up at `deadline` like [`canonicalize_by`]:
/// finding the git folder reads files in and above `path`.
///
/// `path` must be canonical itself: it is the real path of a folder the user
/// opened (see `repos.rs`). One that now leads elsewhere, through a link put
/// in its place or in place of a folder above it, is refused, so its tab
/// never shows another repository (CD-377).
fn locate_by(path: &Path, deadline: Instant) -> Result<(PathBuf, Location), Unresolved> {
    resolve_with(resolvers(), path, deadline, |path| {
        let canonical = fs::canonicalize(path)?;
        if canonical != path {
            return Err(io::Error::other(crate::repos::LEADS_ELSEWHERE));
        }
        let location = Location::find(&canonical)?;
        Ok((canonical, location))
    })
}

/// Most helper threads alive at once.
const MAX_RESOLVERS: usize = 32;

/// Counts the live helper threads of [`canonicalize_by`] (and, in a pool
/// of their own, of requests: see [`request::detached`]).
struct Resolvers {
    running: std::sync::atomic::AtomicUsize,
    /// Most helpers alive at once.
    cap: usize,
}

static RESOLVERS: Resolvers = Resolvers::new();

impl Resolvers {
    const fn new() -> Self {
        Self::with_cap(MAX_RESOLVERS)
    }

    const fn with_cap(cap: usize) -> Self {
        Self {
            running: std::sync::atomic::AtomicUsize::new(0),
            cap,
        }
    }

    /// A permit for one helper, if fewer than its cap run.
    fn permit(&'static self) -> Option<ResolverPermit> {
        use std::sync::atomic::Ordering;
        self.running
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                (n < self.cap).then_some(n + 1)
            })
            .ok()
            .map(|_| ResolverPermit(self))
    }
}

/// One live helper, counted until dropped (when the helper ends).
struct ResolverPermit(&'static Resolvers);

impl Drop for ResolverPermit {
    fn drop(&mut self) {
        self.0
            .running
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The counter [`canonicalize_by`] uses: the app-wide one, or in a test the
/// one it set for its own thread.
fn resolvers() -> &'static Resolvers {
    #[cfg(test)]
    if let Some(own) = TEST_RESOLVERS.get() {
        return own;
    }
    &RESOLVERS
}

#[cfg(test)]
thread_local! {
    static TEST_RESOLVERS: std::cell::Cell<Option<&'static Resolvers>> =
        const { std::cell::Cell::new(None) };
}

/// [`canonicalize_by`] counting helpers in `resolvers`.
#[cfg(test)]
fn canonicalize_with(
    resolvers: &'static Resolvers,
    path: &Path,
    deadline: Instant,
) -> Result<PathBuf, Unresolved> {
    resolve_with(resolvers, path, deadline, |path| fs::canonicalize(path))
}

/// `op(path)` in a helper thread counted in `resolvers`, given up at
/// `deadline` (see [`canonicalize_by`]).
fn resolve_with<T: Send + 'static>(
    resolvers: &'static Resolvers,
    path: &Path,
    deadline: Instant,
    op: impl FnOnce(&Path) -> io::Result<T> + Send + 'static,
) -> Result<T, Unresolved> {
    use std::sync::mpsc::RecvTimeoutError;
    let shown = path.display().to_string();
    let too_slow = || Unresolved::Undecided(format!("{shown}: took too long to resolve"));
    if Instant::now() >= deadline {
        return Err(too_slow());
    }
    let Some(permit) = resolvers.permit() else {
        return Err(Unresolved::Undecided(format!(
            "{shown}: too many folders are not answering (a hung network drive?)"
        )));
    };
    let path = path.to_path_buf();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("cluediff-canonicalize".into())
        .spawn(move || {
            // Freed when the file system answers, not when the caller stops
            // waiting.
            let _permit = permit;
            // Never blocks (room for one); nobody may be listening any more.
            wait_if_slow(&path);
            let _ = tx.send(op(&path));
        })
        .map_err(|e| Unresolved::Undecided(format!("{shown}: {e}")))?;
    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(Ok(resolved)) => Ok(resolved),
        Ok(Err(e)) => Err(Unresolved::No(format!("{shown}: {e}"))),
        Err(RecvTimeoutError::Timeout) => Err(too_slow()),
        Err(RecvTimeoutError::Disconnected) => Err(Unresolved::Undecided(format!(
            "{shown}: path resolution stopped unexpectedly"
        ))),
    }
}

/// In tests, waits while `path` is in [`SLOW_PATHS`], like a hung network
/// drive.
fn wait_if_slow(_path: &Path) {
    #[cfg(test)]
    let path = _path;
    #[cfg(test)]
    if SLOW_PATHS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .any(|slow| slow == path)
    {
        // Until the test takes the path off the list (10 s at most).
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until
            && SLOW_PATHS
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .any(|slow| slow == path)
        {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Paths that [`wait_if_slow`] holds up, like a hung network drive.
#[cfg(test)]
static SLOW_PATHS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// The worktree `listed` names, if it really is a worktree of `repo`: the
/// folder at `listed.path` holds a `.git` that leads to `listed.git_dir`, in
/// the repository's common folder, and no `core.worktree` makes git use
/// another folder; a main worktree also isn't bare. A crafted repository can
/// list another project as one of its worktrees, or point `core.worktree`
/// elsewhere; both fail this check. ClueDiff checks the listed folder's
/// `.git` against the git folder the repository names for it (see
/// [`Location::listed`]): a `.git` that is a symlink, or that points to
/// any other git folder, is never followed (git would read the config of
/// whatever repository the listed folder holds).
///
/// `Ok(Some(the worktree))` (its folder canonical) for a worktree of the
/// repository, `Ok(None)` for anything else, and an error when the answer
/// isn't known (deadline passed, or too many folders not answering): a
/// check cut short must not look like a rejection.
fn own_worktree(repo: &Repo, listed: &Listed, deadline: Instant) -> Result<Option<Repo>, String> {
    // Windows: even resolving a path on another computer connects to it
    // (sending the user's login hash). The repository's metadata names this
    // path, so it is never touched.
    if is_network_path(&listed.path) {
        return Ok(None);
    }
    let (git_dir, common) = (listed.git_dir.clone(), repo.location.common.clone());
    let checked = resolve_with(
        resolvers(),
        Path::new(&listed.path),
        deadline,
        move |path| {
            let path = fs::canonicalize(path)?;
            let location = Location::listed(&path, &git_dir, &common)?;
            Ok((path, location))
        },
    );
    let (path, location) = match checked {
        Ok(found) => found,
        Err(Unresolved::Undecided(e)) => return Err(e),
        Err(Unresolved::No(_)) => return Ok(None),
    };
    let Some(location) = location else {
        if Instant::now() >= deadline {
            return Err(format!("{}: took too long to check", path.display()));
        }
        return Ok(None);
    };
    let found = repo.sibling(location, deadline)?;
    let settings = &found.settings;
    if settings.worktree_moved || (listed.main && settings.bare == Some(true)) {
        return Ok(None);
    }
    Ok(Some(found))
}

// ---------------------------------------------------------------------------
// Comparing
// ---------------------------------------------------------------------------

/// A comparison of A and B, kept so that its file previews show exactly
/// what its file list was computed from: an agent may change the worktree
/// in between. Holds both sides as git trees, the private view of the
/// repository and the snapshot folders they need (deleted when this is
/// dropped) and the files that differ.
pub struct Comparison {
    view: View,
    a: Resolved,
    b: Resolved,
    /// What B is, as the page asked for it: an ask reads B's commit message
    /// (see [`context`]).
    b_side: Side,
    /// Of a whole pull request: what an ask says instead of B's message.
    pull: Option<PullText>,
    alternates: Option<OsString>,
    files: Vec<ChangedFile>,
    /// The private git folder the file list came from (see
    /// [`private_diff`]): checked copies of the revision sides' trees. Kept
    /// so that browsing B's folders (see [`browse`]) reads the same trees.
    trees: Trees,
    /// B's folders, by path, once a browse asked for them (see [`browse`]).
    folders: std::sync::Mutex<Option<std::sync::Arc<browse::Folders>>>,
}

/// What a comparison collects besides the files that differ.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Name each worktree side's ignored files (see
    /// [`Comparison::take_ignored_files`]). Off by default, and then they
    /// aren't even collected.
    pub ignored_names: bool,
    /// How many ignored names a worktree side collects and keeps.
    pub ignored_limits: IgnoredLimits,
}

/// How many ignored names a worktree side collects and keeps, so that a
/// worktree with many ignored files next to tracked ones (e.g. thousands
/// of `*.o` in a source folder) can't make a huge list or reply. Past a
/// limit the list is cut short (see [`Comparison::ignored_cut_short`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IgnoredLimits {
    /// Entries the extra walk through ignored folders that hold tracked
    /// files visits, tracked or not: that walk is done only for names (see
    /// [`untracked`]), so it stops here instead of using up the request's
    /// deadline. The main walk has no such limit: it visits those entries
    /// for the comparison anyway, and grouping (see [`collapse_ignored`])
    /// needs all of them.
    pub found: usize,
    /// Names kept, the first ones in git's order.
    pub names: usize,
    /// Bytes of the kept names' labels (UTF-8, before JSON).
    pub bytes: usize,
}

impl Default for IgnoredLimits {
    fn default() -> Self {
        Self {
            found: 100_000,
            names: 10_000,
            bytes: 1024 * 1024,
        }
    }
}

/// [`compare_with`] with the default options (tests).
#[cfg(test)]
pub fn compare(repo: &Path, a: &Side, b: &Side) -> Result<Comparison, String> {
    compare_with(repo, a, b, Options::default())
}

/// Compares A and B: the files that differ, with git's rename detection,
/// and what `options` asks for. One request (see [`request`]): everything
/// it does shares one deadline.
pub fn compare_with(
    repo: &Path,
    a: &Side,
    b: &Side,
    options: Options,
) -> Result<Comparison, String> {
    request::scoped(Request::Comparison, || compare_sides(repo, a, b, options))
}

/// [`compare_with`], inside its request.
fn compare_sides(repo: &Path, a: &Side, b: &Side, options: Options) -> Result<Comparison, String> {
    step("start");
    ensure_supported_git()?;
    let (repo, deadline) = locate(repo)?;
    // Both worktree sides are checked before git runs in the view.
    let worktree_a = side_worktree(&repo, a)?;
    let worktree_b = side_worktree(&repo, b)?;
    step("repository and worktrees checked");
    let view = View::of(&repo, Budget::new(deadline))?;
    step("view built");
    compare_in(
        view,
        a,
        b,
        [worktree_a.as_ref(), worktree_b.as_ref()],
        options,
    )
}

/// Compares A and B in the repository seen through `view`; `worktrees` are
/// the worktree sides', found and checked by [`side_worktree`].
fn compare_in(
    view: View,
    a: &Side,
    b: &Side,
    worktrees: [Option<&Repo>; 2],
    options: Options,
) -> Result<Comparison, String> {
    let same_worktree = a == b && matches!(a, Side::Worktree { .. });
    let b_side = b.clone();
    let a = resolve(&view, a, worktrees[0], options)?;
    step("side A resolved");
    // A worktree compared with itself: one snapshot for both sides. A
    // second would take as long again on a large worktree, and could only
    // differ by what changed in between.
    let b = match same_worktree {
        true => a.same_again(),
        false => resolve(&view, b, worktrees[1], options)?,
    };
    step("side B resolved");
    let alternates = alternates(&[&a, &b])?;
    let trees = Trees::of(&view, [&a, &b])?;
    let files = changes(&view, &trees, &a, &b, &alternates)?;
    step("diffed");
    Ok(Comparison {
        view,
        a,
        b,
        b_side,
        pull: None,
        alternates,
        files,
        trees,
        folders: std::sync::Mutex::new(None),
    })
}

/// Paths of each worktree side that were left out of the comparison, so
/// the page names them. Labels, as for [`ChangedFile`] paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PerSide {
    pub a: Vec<String>,
    pub b: Vec<String>,
}

/// Why a side's ignored names were cut short.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CutShort {
    /// Past [`IgnoredLimits::names`] or [`IgnoredLimits::bytes`]: the names
    /// kept are the first ones in git's order.
    Limit,
    /// The extra walk stopped at [`IgnoredLimits::found`]: some folders
    /// that hold tracked files weren't fully listed, so the names kept
    /// aren't the first ones.
    Walk,
}

/// For each side, whether and why its ignored names were cut short.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct IgnoredCutShort {
    pub a: Option<CutShort>,
    pub b: Option<CutShort>,
}

impl Comparison {
    /// The files that differ between A and B.
    pub fn files(&self) -> &[ChangedFile] {
        &self.files
    }

    /// Each side's untracked folders that hold an entry named `.git` (e.g.
    /// a nested repository): neither walked nor compared.
    pub fn nested_folders(&self) -> PerSide {
        let labels = |side: &Resolved| side.nested.iter().map(|p| label(p)).collect();
        PerSide {
            a: labels(&self.a),
            b: labels(&self.b),
        }
    }

    /// Each side's files and symlinks with more than one name (hard links):
    /// never read, since one can be a file outside the worktree. A tracked one keeps the
    /// content the index has; an untracked one is left out.
    pub fn linked_files(&self) -> PerSide {
        let labels = |side: &Resolved| side.linked.iter().map(|p| label(p)).collect();
        PerSide {
            a: labels(&self.a),
            b: labels(&self.b),
        }
    }

    /// Each worktree side's ignored files and folders (a folder's label
    /// ends in `/`), as `git status --ignored` lists them: names only, and
    /// only with [`Options::ignored_names`]. Taken out of the comparison, so
    /// a comparison kept for its previews doesn't hold them. At most
    /// [`Options::ignored_limits`] of them (see [`Self::ignored_cut_short`]);
    /// the labels were made inside the
    /// comparison's request, so its deadline covers them.
    ///
    /// On its own side, an ignored file is never read (only the `.gitignore`
    /// files and the user's excludes file are, for their rules, see
    /// [`ignore`]) and isn't compared, so [`file_contents`](Self::file_contents)
    /// refuses it. The same path can still be a change when the other side
    /// tracks it (e.g. a deleted file), with that side's content.
    pub fn take_ignored_files(&mut self) -> PerSide {
        PerSide {
            a: std::mem::take(&mut self.a.ignored),
            b: std::mem::take(&mut self.b.ignored),
        }
    }

    /// Whether and why a side's ignored names (see
    /// [`Self::take_ignored_files`]) were cut short at a limit of
    /// [`Options::ignored_limits`].
    pub fn ignored_cut_short(&self) -> IgnoredCutShort {
        IgnoredCutShort {
            a: self.a.ignored_cut_short,
            b: self.b.ignored_cut_short,
        }
    }

    /// The old content (in A) and the new content (in B) of the file of
    /// [`files`](Self::files) with this [`id`](ChangedFile::id), as the
    /// comparison saw them. Any other id is refused: the page reads only
    /// what the list shows. One request (see [`request`]), with a deadline
    /// of its own.
    pub fn file_contents(&self, id: &str) -> Result<FileContents, String> {
        request::scoped(Request::Preview, || self.contents(id, ReadFor::Preview))
    }

    /// [`file_contents`](Self::file_contents), inside its request.
    fn contents(&self, id: &str, purpose: ReadFor) -> Result<FileContents, String> {
        let Some(file) = self.files.iter().find(|f| f.id() == id) else {
            return Err(format!("{id:?} is not a changed file of this comparison"));
        };
        self.contents_of(file, purpose)
    }

    /// [`contents`](Self::contents) of `file`, one of [`files`](Self::files).
    fn contents_of(&self, file: &ChangedFile, purpose: ReadFor) -> Result<FileContents, String> {
        self.view.mark_in_use().map_err(|_| snapshot_gone())?;
        for side in [&self.a, &self.b] {
            side.keep_snapshot()?;
        }
        let old_path = file.old_path.as_deref().unwrap_or(&file.path);
        let contents = (|| {
            Ok(FileContents {
                old: self.read(&self.a, &file.old, old_path, purpose)?,
                new: self.read(&self.b, &file.new, &file.path, purpose)?,
            })
        })();
        contents.map_err(|e: String| self.explain(e))
    }

    /// Added and removed lines of each file in `ids` (ids from the list), in
    /// the same order: `None` for a binary or too large file, and for one that
    /// can't be read now (the preview says why). The files are read as a
    /// preview reads them (so checked against git's object ids), then
    /// counted by `git diff --no-index --numstat` on private copies: git's
    /// own counting, but without `.gitattributes`, filters or textconv. A
    /// few git calls for all the files, not some for each (see
    /// [`Fetched`] and [`count_lines`]). One request (see [`request`]), with
    /// a deadline of its own; at most [`MAX_COUNTED_FILES`] files.
    pub fn line_counts(&self, ids: &[String]) -> Result<Vec<Option<LineCounts>>, String> {
        request::scoped(Request::Preview, || self.counts(ids))
    }

    /// [`line_counts`](Self::line_counts), inside its request.
    fn counts(&self, ids: &[String]) -> Result<Vec<Option<LineCounts>>, String> {
        if ids.len() > MAX_COUNTED_FILES {
            return Err(format!("at most {MAX_COUNTED_FILES} files at a time"));
        }
        if let Some(id) = ids
            .iter()
            .find(|id| !self.files.iter().any(|f| &f.id() == *id))
        {
            return Err(format!("{id:?} is not a changed file of this comparison"));
        }
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let tmp = TempDir::new_in(&private_dir()?, SNAPSHOT_PREFIX)
            .map_err(|e| format!("temporary folder: {e}"))?;
        let git_dir = private_git_dir(self.view.object_format(), tmp.path(), "git")?;
        for folder in COPY_FOLDERS {
            fs::create_dir(tmp.path().join(folder))
                .map_err(|e| format!("temporary folder: {e}"))?;
        }
        let files: Vec<&ChangedFile> = ids
            .iter()
            .filter_map(|id| self.files.iter().find(|f| &f.id() == id))
            .collect();
        let mut fetched = self.check_objects(&files);
        let mut counts = vec![None; files.len()];
        // The copies not counted yet, and their bytes: git's diff of two
        // folders holds every pair it compares until it ends, so the copies
        // are counted before they would pass `FETCH_BUDGET`, by their real
        // size (a file read again from disk isn't in the planned groups).
        let mut copied = Vec::new();
        let mut pending = 0;
        for group in fetched.groups(self, &files) {
            request::check()?;
            self.fetch_blobs(&mut fetched, &files[group.clone()]);
            for i in group {
                request::check()?;
                // A file that can't be read has no counts; a request that ran
                // out of time fails at the next check.
                let Ok(contents) = self.contents_of(files[i], ReadFor::Counts(&fetched)) else {
                    continue;
                };
                let Some((old, new)) = copy_texts(&contents) else {
                    continue;
                };
                let size = (old.len() + new.len()) as u64;
                if !copied.is_empty() && pending + size > FETCH_BUDGET {
                    self.count_copies(tmp.path(), &git_dir, &mut copied, &mut counts)?;
                    pending = 0;
                }
                write_copies(tmp.path(), i, old, new).map_err(|e| self.explain(e))?;
                copied.push(i);
                pending += size;
            }
            fetched.blobs.clear();
        }
        // A last file cut short by the deadline counted as unreadable.
        request::check()?;
        self.count_copies(tmp.path(), &git_dir, &mut copied, &mut counts)?;
        Ok(counts)
    }

    /// Counts the copies `copied` in the private folder `tmp` (see
    /// [`count_lines`]) into `counts`, by index, then removes them and
    /// empties `copied`.
    fn count_copies(
        &self,
        tmp: &Path,
        git_dir: &Path,
        copied: &mut Vec<usize>,
        counts: &mut [Option<LineCounts>],
    ) -> Result<(), String> {
        if copied.is_empty() {
            return Ok(());
        }
        request::check()?;
        let mut found = count_lines(tmp, git_dir).map_err(|e| self.explain(e))?;
        for &i in copied.iter() {
            // Git lists only the pairs that differ.
            counts[i] = found.remove(&i).unwrap_or(Some(LineCounts {
                added: 0,
                removed: 0,
            }));
        }
        if let Some(n) = found.keys().next() {
            return Err(format!("git counted a copy that wasn't written: {n}"));
        }
        remove_copies(tmp, copied)?;
        copied.clear();
        Ok(())
    }

    /// The `cat-file --batch-check` answers [`read`](Self::read) would ask
    /// for to read both sides of `files`, in one call per store (see
    /// [`object_info`](Self::object_info)): each worktree side's private
    /// snapshot folder first, then the repository plus the snapshots for the
    /// ids not found there. A call that fails leaves its answers out: the
    /// read then asks file by file, as a preview does.
    fn check_objects(&self, files: &[&ChangedFile]) -> Fetched {
        let mut fetched = Fetched::default();
        let mut private: Vec<(PathBuf, Vec<String>)> = Vec::new();
        for (side, blob) in self.blobs_of(files) {
            if let Some(dir) = side.objects_dir() {
                match private.iter_mut().find(|(d, _)| *d == dir) {
                    Some((_, oids)) => push_new(oids, &blob.oid),
                    None => private.push((dir, vec![blob.oid.clone()])),
                }
            }
        }
        for (dir, oids) in &private {
            fetched.add_info(Some(dir), oids, self.batch_info(Some(dir), oids));
        }
        let mut shared = Vec::new();
        for (side, blob) in self.blobs_of(files) {
            let in_private = side.objects_dir().is_some_and(|dir| {
                matches!(
                    fetched.info.get(&(Some(dir), blob.oid.clone())),
                    Some(Info::Blob(_))
                )
            });
            if !in_private {
                push_new(&mut shared, &blob.oid);
            }
        }
        fetched.add_info(None, &shared, self.batch_info(None, &shared));
        fetched
    }

    /// Each side of `files` that [`read`](Self::read) reads from an object
    /// store: neither a missing side nor a submodule.
    fn blobs_of<'a>(
        &'a self,
        files: &'a [&'a ChangedFile],
    ) -> impl Iterator<Item = (&'a Resolved, &'a Blob)> + 'a {
        files
            .iter()
            .flat_map(|f| [(&self.a, &f.old), (&self.b, &f.new)])
            .filter(|(_, blob)| !matches!(blob.mode.as_str(), NO_MODE | "160000"))
    }

    /// `cat-file --batch-check`'s answers for `oids` in `store`, in that
    /// order (see [`object_info`](Self::object_info)); `None` when git
    /// fails or answers for other ids.
    fn batch_info(&self, store: Option<&Path>, oids: &[String]) -> Option<Vec<Info>> {
        if oids.is_empty() {
            return None;
        }
        let input: String = oids.iter().map(|oid| format!("{oid}\n")).collect();
        let out = self
            .git_in(store)
            .args(["cat-file", "--batch-check"])
            .stdin(input.into_bytes())
            .run()
            .ok()?;
        let out = out.strip_suffix(b"\n")?;
        let lines: Vec<&[u8]> = out.split(|b| *b == b'\n').collect();
        if lines.len() != oids.len() {
            return None;
        }
        let infos: Vec<Info> = lines
            .into_iter()
            .zip(oids)
            .map(|(line, oid)| parse_info(String::from_utf8_lossy(line).into_owned(), oid))
            .collect();
        // An answer for another id means the lines are out of step.
        if infos.iter().any(|i| matches!(i, Info::Other(_))) {
            return None;
        }
        Some(infos)
    }

    /// Reads into `fetched` the blobs [`read`](Self::read) would read for
    /// `files` (at most [`MAX_FILE_SIZE`] bytes each, as their
    /// `--batch-check` answer says), in one `cat-file --batch` call per
    /// store. Each blob is checked as [`read_blob`](Self::read_blob) checks
    /// one (see [`checked_blob`]); a call that fails, or an answer that is
    /// cut short, leaves the rest out: the read asks for those file by file.
    fn fetch_blobs(&self, fetched: &mut Fetched, files: &[&ChangedFile]) {
        let mut stores: Vec<(Option<PathBuf>, Vec<String>, u64)> = Vec::new();
        for (side, blob) in self.blobs_of(files) {
            let Some((store, size)) = fetched.store_of(side, &blob.oid) else {
                continue;
            };
            match stores.iter_mut().find(|(s, _, _)| *s == store) {
                Some((_, oids, total)) => {
                    if !oids.contains(&blob.oid) {
                        oids.push(blob.oid.clone());
                        *total += size;
                    }
                }
                None => stores.push((store, vec![blob.oid.clone()], size)),
            }
        }
        for (store, oids, total) in stores {
            let input: String = oids.iter().map(|oid| format!("{oid}\n")).collect();
            // "<oid> <type> <size>\n<content>\n" each; a header is under 100
            // bytes.
            let Ok(out) = self
                .git_in(store.as_deref())
                .args(["cat-file", "--batch"])
                .stdin(input.into_bytes())
                .max_output(total as usize + 256 * oids.len())
                .run()
            else {
                continue;
            };
            for (answer, oid) in split_batch(&out, &oids).into_iter().zip(&oids) {
                let format = self.view.object_format();
                // Only a request out of time fails: the read then fails too.
                let Ok(answer) = checked_blob(format, answer.to_vec(), oid, MAX_FILE_SIZE) else {
                    break;
                };
                fetched.blobs.insert((store.clone(), oid.clone()), answer);
            }
        }
    }

    /// The error `e` of a request that read this comparison's temporary
    /// folders. One removed while reading (e.g. by another window's
    /// cleanup) makes git fail on a missing object: say what to do.
    fn explain(&self, e: String) -> String {
        let with_snapshot = self.a.snapshot.is_some() || self.b.snapshot.is_some();
        if self.view.is_gone()
            || self.a.snapshot_gone()
            || self.b.snapshot_gone()
            || !self.trees.tmp.path().exists()
        {
            snapshot_gone()
        } else if with_snapshot && !e.contains("press Refresh") {
            // Part of a snapshot folder may be gone (cleanup removes it
            // file by file): keep git's error, say what may help.
            format!("{e} (if this comparison's temporary files were removed, press Refresh)")
        } else {
            e
        }
    }

    /// The content of one side of a changed file: `blob` is that side as the
    /// diff listed it, at `path` in that side's tree, read for `purpose`.
    fn read(
        &self,
        side: &Resolved,
        blob: &Blob,
        path: &[u8],
        purpose: ReadFor,
    ) -> Result<FileContent, String> {
        match blob.mode.as_str() {
            NO_MODE => return Ok(FileContent::Missing),
            "160000" => {
                return match side.unreadable.get(path) {
                    Some(why) => Err(unreadable_submodule(path, why)),
                    None => Ok(submodule_commit(&blob.oid)),
                };
            }
            _ => {}
        }
        // A worktree side's own objects come from its private snapshot folder
        // first, where the repository can't put another object under the
        // same id (see `read_blob`). Anything else (the repository's objects,
        // which the snapshot didn't need to copy) from the repository plus
        // the snapshots.
        let private = side.objects_dir();
        let mut store = None;
        let mut info = None;
        if let Some(dir) = &private
            && let found @ Info::Blob(_) = self.info_for(purpose, Some(dir), &blob.oid)?
        {
            store = Some(dir.as_path());
            info = Some(found);
        }
        let from_repository = store.is_none();
        let outcome = self.read_object(store, info, blob, path, purpose);
        // The repository's copy of a worktree file's object: the repository
        // can put other bytes, or another size, under that id (also after
        // the comparison). The file on disk is still the one the snapshot
        // hashed if it hashes to the listed id.
        let found = side
            .disk
            .as_ref()
            .filter(|_| from_repository)
            .and_then(|disk| Some((disk, disk.files.get(path)?)));
        match (outcome, found) {
            (Ok(FileContent::TooLarge { .. }) | Err(_), Some((disk, found))) => {
                // A read that ran out of time says so, and opens nothing
                // after the deadline.
                request::check()?;
                self.read_again(disk, found, &blob.oid, path)
            }
            (outcome, _) => outcome,
        }
    }

    /// [`read`](Self::read) from `store` (see [`object_info`]), where git
    /// found `info`, if already asked.
    ///
    /// The size git reports comes from the object store, which the
    /// repository can fill (see [`read_blob`]): a planted object could make a
    /// small file look too large. So a file is "too large" only once its
    /// content, up to [`MAX_CHECKED_SIZE`] bytes, hashed to the listed id;
    /// past that, its preview isn't available, without a size. Line counts
    /// don't need the size: for them such a file isn't read at all.
    ///
    /// [`object_info`]: Self::object_info
    /// [`read_blob`]: Self::read_blob
    fn read_object(
        &self,
        store: Option<&Path>,
        info: Option<Info>,
        blob: &Blob,
        path: &[u8],
        purpose: ReadFor,
    ) -> Result<FileContent, String> {
        let info = match info {
            Some(info) => info,
            None => self.info_for(purpose, store, &blob.oid)?,
        };
        let size = match info {
            Info::Blob(size) => size,
            // E.g. in a partial clone: ClueDiff never downloads it.
            Info::Missing => return Err(not_available(path)),
            Info::Other(line) => return Err(format!("unexpected git cat-file output: {line:?}")),
        };
        if size > MAX_FILE_SIZE && matches!(purpose, ReadFor::Counts(_)) {
            // An error, not a size: the size is unchecked. A small worktree
            // file is still read again from disk (see `read`).
            return Err(format!("{}: too large to count", label(path)));
        }
        if size > MAX_CHECKED_SIZE {
            return Err(too_large_to_check(path));
        }
        let limit = if size > MAX_FILE_SIZE {
            MAX_CHECKED_SIZE
        } else {
            MAX_FILE_SIZE
        };
        let changed = || format!("{} changed while being read; press Refresh", label(path));
        let fetched = match purpose {
            ReadFor::Counts(fetched) if limit == MAX_FILE_SIZE => fetched.blob(store, &blob.oid),
            _ => None,
        };
        let answer = match fetched {
            Some(answer) => answer,
            None => self.read_blob(store, &blob.oid, limit)?,
        };
        match answer {
            // Checked: its real size.
            Answer::Blob(bytes) if bytes.len() as u64 > MAX_FILE_SIZE => {
                Ok(FileContent::TooLarge {
                    size: bytes.len() as u64,
                })
            }
            Answer::Blob(bytes) => Ok(classify(bytes)),
            Answer::Missing => Err(not_available(path)),
            Answer::Invalid => Err(changed()),
        }
    }

    /// The worktree file `found` read again from disk, through folder
    /// handles (see [`disk`]), if it is still object `oid`; else an error that
    /// asks for a Refresh. `found` was small enough to preview when it was
    /// listed, so a file now too large changed too: its size is never taken
    /// from the repository.
    fn read_again(
        &self,
        disk: &Disk,
        found: &OnDisk,
        oid: &str,
        path: &[u8],
    ) -> Result<FileContent, String> {
        let changed = || format!("{} changed while being read; press Refresh", label(path));
        let bytes = OpenWorktree::open(&disk.worktree)
            .and_then(|mut wt| wt.read(&found.native, &found.stat, MAX_FILE_SIZE))
            .map_err(|_| changed())?;
        if bytes.len() as u64 > MAX_FILE_SIZE {
            return Err(changed());
        }
        let len = bytes.len() as u64;
        let hashed = disk::blob_id(self.view.object_format(), len, &mut bytes.as_slice())
            .map_err(|_| changed())?;
        if hashed == oid {
            Ok(classify(bytes))
        } else {
            Err(changed())
        }
    }

    /// What `cat-file --batch-check` says about `oid`, in `store` only (a
    /// snapshot's private object folder) or, with `None`, in the repository
    /// plus the snapshots.
    fn object_info(&self, store: Option<&Path>, oid: &str) -> Result<Info, String> {
        let out = self
            .git_in(store)
            .args(["cat-file", "--batch-check"])
            .stdin(format!("{oid}\n").into_bytes())
            .run()?;
        Ok(parse_info(output_line(&out), oid))
    }

    /// [`object_info`](Self::object_info), from the answers a line counts
    /// request already has if `purpose` is one (see [`Fetched`]).
    fn info_for(&self, purpose: ReadFor, store: Option<&Path>, oid: &str) -> Result<Info, String> {
        match purpose {
            ReadFor::Counts(fetched) => match fetched.info(store, oid) {
                Some(info) => Ok(info),
                None => self.object_info(store, oid),
            },
            ReadFor::Preview => self.object_info(store, oid),
        }
    }

    /// The content of blob `oid` from `store` (see [`object_info`]), only
    /// if it really is that blob: [`Answer::Invalid`] when git returns
    /// another type, more than `limit` bytes, or bytes that don't hash to
    /// `oid`; an error when git fails. Checked by [`checked_blob`].
    ///
    /// [`object_info`]: Self::object_info
    fn read_blob(&self, store: Option<&Path>, oid: &str, limit: u64) -> Result<Answer, String> {
        // "<oid> <type> <size>\n<content>\n"; the header is under 100 bytes.
        let out = self
            .git_in(store)
            .args(["cat-file", "--batch"])
            .stdin(format!("{oid}\n").into_bytes())
            .max_output(limit as usize + 256)
            .run()?;
        checked_blob(self.view.object_format(), out, oid, limit)
    }

    /// Git in the repository's view, also reading the snapshots' objects.
    fn git(&self) -> Git {
        let git = self.view.git();
        match &self.alternates {
            Some(alt) => git.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", alt),
            None => git,
        }
    }

    /// [`git`](Self::git), or git reading only the object folder `store`.
    fn git_in(&self, store: Option<&Path>) -> Git {
        match store {
            Some(objects) => self.view.git().env("GIT_OBJECT_DIRECTORY", objects),
            None => self.git(),
        }
    }
}

/// `out`, one `cat-file --batch` answer for blob `oid` in object format
/// `format`, only if it really is that blob: [`Answer::Invalid`] when git
/// returned another type, more than `limit` bytes, or bytes that don't
/// hash to `oid`; an error only when the request ran out of time.
///
/// Git doesn't check that an object's content matches its id when it
/// reads it, and it looks in the repository's own object store before the
/// snapshots': the repository (an agent) can put other bytes under the same
/// id, also after the size was checked. `cat-file --batch` returns type,
/// size and content in one answer and never follows a tag (`cat-file blob`
/// would); hashing the content again proves it is the object the
/// comparison listed. The hash is ClueDiff's own (as for a file read from
/// disk, see [`disk::blob_id`]): no copy of up to `limit` bytes for another
/// git, and content crafted to collide is refused.
fn checked_blob(format: &str, mut out: Vec<u8>, oid: &str, limit: u64) -> Result<Answer, String> {
    let content = match batch_payload(&out, oid, limit) {
        Ok(content) => content,
        Err(other) => return Ok(other),
    };
    // Within the request's deadline, like any git call.
    let mut timed = request::Timed::new(&out[content.clone()]);
    let len = content.len() as u64;
    match disk::blob_id(format, len, &mut timed) {
        Ok(hashed) if hashed == oid => {
            // The content, in git's own output: no second copy.
            out.truncate(content.end);
            out.drain(..content.start);
            Ok(Answer::Blob(out))
        }
        Err(e) if e.kind() == io::ErrorKind::TimedOut => Err(e.to_string()),
        // Another object, or content crafted to collide.
        _ => Ok(Answer::Invalid),
    }
}

/// What a file's content is read for.
#[derive(Clone, Copy)]
enum ReadFor<'a> {
    /// A preview: a file too large to show gets its checked size.
    Preview,
    /// Line counts: a file too large to show has none, so it isn't read.
    /// Git's answers come from the request's batched calls where it has
    /// them.
    Counts(&'a Fetched),
}

/// Most bytes of content (both sides) a line counts request reads ahead in
/// one group (see [`Fetched::groups`], by the sizes git reports), and about
/// the most bytes of copies one diff compares (by their real size, see
/// [`Comparison::counts`]): neither ClueDiff nor git holds all of a request
/// of [`MAX_COUNTED_FILES`] large files in memory.
const FETCH_BUDGET: u64 = 16 * 1024 * 1024;

/// The folders of a line counts request's private copies: `a/<n>` and
/// `b/<n>` are the two sides of its `n`th file (see [`count_lines`]).
const COPY_FOLDERS: [&str; 2] = ["a", "b"];

/// Git's answers for one line counts request, from a few batched
/// `cat-file` calls (see [`Comparison::check_objects`] and
/// [`Comparison::fetch_blobs`]), so that reading each file starts no git
/// of its own. Only a shortcut: an answer that isn't here is asked for
/// file by file, as a preview does, and every blob here passed the same
/// check as one read alone (see [`checked_blob`]). Keys: the store (see
/// [`Comparison::object_info`]) and the object id.
#[derive(Default)]
struct Fetched {
    /// `cat-file --batch-check` answers.
    info: HashMap<(Option<PathBuf>, String), Info>,
    /// Checked `cat-file --batch` answers, read with the limit
    /// [`MAX_FILE_SIZE`].
    blobs: HashMap<(Option<PathBuf>, String), Answer>,
}

impl Fetched {
    fn info(&self, store: Option<&Path>, oid: &str) -> Option<Info> {
        self.info
            .get(&(store.map(Path::to_path_buf), oid.to_owned()))
            .cloned()
    }

    fn blob(&self, store: Option<&Path>, oid: &str) -> Option<Answer> {
        self.blobs
            .get(&(store.map(Path::to_path_buf), oid.to_owned()))
            .cloned()
    }

    /// Keeps `answers`, `cat-file --batch-check`'s for `oids` in `store`.
    fn add_info(&mut self, store: Option<&Path>, oids: &[String], answers: Option<Vec<Info>>) {
        for (oid, info) in oids.iter().zip(answers.into_iter().flatten()) {
            self.info
                .insert((store.map(Path::to_path_buf), oid.clone()), info);
        }
    }

    /// Where [`Comparison::read`] reads blob `oid` of `side` from, and its
    /// size as git reported it (unchecked: only to plan the reads), when
    /// it is a blob of at most [`MAX_FILE_SIZE`] bytes: the side's private
    /// snapshot folder if git found it there, else the repository.
    fn store_of(&self, side: &Resolved, oid: &str) -> Option<(Option<PathBuf>, u64)> {
        let private = side.objects_dir();
        let (store, info) = match private.as_deref().and_then(|dir| self.info(Some(dir), oid)) {
            Some(found @ Info::Blob(_)) => (private, found),
            _ => (None, self.info(None, oid)?),
        };
        match info {
            Info::Blob(size) if size <= MAX_FILE_SIZE => Some((store, size)),
            _ => None,
        }
    }

    /// `files` split into runs whose blobs to read come to at most
    /// [`FETCH_BUDGET`] bytes (a run of one file may come to more), by
    /// index into `files`.
    fn groups(
        &self,
        comparison: &Comparison,
        files: &[&ChangedFile],
    ) -> Vec<std::ops::Range<usize>> {
        let mut groups = Vec::new();
        let (mut start, mut total) = (0, 0);
        for (i, file) in files.iter().enumerate() {
            let size: u64 = comparison
                .blobs_of(std::slice::from_ref(file))
                .filter_map(|(side, blob)| self.store_of(side, &blob.oid))
                .map(|(_, size)| size)
                .sum();
            if i > start && total + size > FETCH_BUDGET {
                groups.push(start..i);
                (start, total) = (i, 0);
            }
            total += size;
        }
        groups.push(start..files.len());
        groups
    }
}

/// Adds `oid` to `oids` unless it is there already.
fn push_new(oids: &mut Vec<String>, oid: &str) {
    if !oids.iter().any(|o| o == oid) {
        oids.push(oid.to_owned());
    }
}

/// Parses `line`, `cat-file --batch-check`'s answer for `oid`.
fn parse_info(line: String, oid: &str) -> Info {
    match line.split(' ').collect::<Vec<_>>()[..] {
        [found, "blob", size] if found == oid => match size.parse() {
            Ok(size) => Info::Blob(size),
            Err(_) => Info::Other(line),
        },
        [found, "missing"] if found == oid => Info::Missing,
        _ => Info::Other(line),
    }
}

/// `out`, `cat-file --batch`'s answers for `oids` in that order, split into
/// one answer each (as [`batch_payload`] reads one). Stops at the first
/// that isn't for its id or is cut short: those after it are left out.
fn split_batch<'a>(out: &'a [u8], oids: &[String]) -> Vec<&'a [u8]> {
    let mut answers = Vec::new();
    let mut rest = out;
    for oid in oids {
        let Some(newline) = rest.iter().position(|b| *b == b'\n') else {
            break;
        };
        let Ok(header) = std::str::from_utf8(&rest[..newline]) else {
            break;
        };
        let end = match header.split(' ').collect::<Vec<_>>()[..] {
            [found, "missing"] if found == oid => newline + 1,
            [found, _, size] if found == oid => match size.parse::<usize>() {
                // The content, then a newline.
                Ok(size) => match newline.checked_add(size).and_then(|e| e.checked_add(2)) {
                    Some(end) if end <= rest.len() && rest[end - 1] == b'\n' => end,
                    _ => break,
                },
                Err(_) => break,
            },
            _ => break,
        };
        answers.push(&rest[..end]);
        rest = &rest[end..];
    }
    answers
}

/// What `cat-file --batch-check` says about an object.
#[derive(Clone)]
enum Info {
    Blob(u64),
    Missing,
    /// Another type, or an answer for another id: the whole line.
    Other(String),
}

/// What `cat-file --batch` returned for an object.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Answer {
    /// A blob within the size limit asked for, complete.
    Blob(Vec<u8>),
    /// Git doesn't have it (any more).
    Missing,
    /// Anything else: another type or id, too large, cut short.
    Invalid,
}

/// Parses a `cat-file --batch` answer for `oid`: "<oid> <type> <size>\n"
/// then the content and a newline, or "<oid> missing\n". A blob of more
/// than [`MAX_FILE_SIZE`] bytes is [`Answer::Invalid`].
fn parse_batch(out: &[u8], oid: &str) -> Answer {
    match batch_payload(out, oid, MAX_FILE_SIZE) {
        Ok(content) => Answer::Blob(out[content].to_vec()),
        Err(answer) => answer,
    }
}

/// Where the content of a blob of up to `limit` bytes is in `out`, a
/// `cat-file --batch` answer for `oid` (see [`parse_batch`]); any other
/// answer as [`Answer::Missing`] or [`Answer::Invalid`].
fn batch_payload(out: &[u8], oid: &str, limit: u64) -> Result<std::ops::Range<usize>, Answer> {
    let Some(newline) = out.iter().position(|b| *b == b'\n') else {
        return Err(Answer::Invalid);
    };
    let Ok(header) = std::str::from_utf8(&out[..newline]) else {
        return Err(Answer::Invalid);
    };
    let size = match header.split(' ').collect::<Vec<_>>()[..] {
        [found, "missing"] if found == oid && out.len() == newline + 1 => {
            return Err(Answer::Missing);
        }
        [found, "blob", size] if found == oid => size,
        _ => return Err(Answer::Invalid),
    };
    // The limit first: a declared size can be anything.
    match size.parse::<u64>() {
        Ok(size) if size <= limit => match out[newline + 1..].strip_suffix(b"\n") {
            Some(content) if content.len() as u64 == size => Ok(newline + 1..out.len() - 1),
            _ => Err(Answer::Invalid),
        },
        _ => Err(Answer::Invalid),
    }
}

/// `--raw` gives each file's mode and object id on both sides: previews
/// read those objects, and never hand a path back to git.
const RAW: &[&str] = &["--raw", "-z", "--no-abbrev"];

/// The files that differ between A and B, with git's rename detection.
///
/// Git doesn't check that an object's content matches its id when it reads
/// it, and an object store can hold two objects under one id (e.g. one
/// loose, one in a pack): git reads one of them, and the repository's
/// store comes before the snapshots'. An agent can work out a snapshot
/// tree's id in advance (it knows the worktree), or take a commit's tree
/// id, and plant another tree under it for as long as the review lasts:
/// files would drop out of the list or be swapped. So the list comes from
/// a diff that can't see the repository's store (see [`private_diff`]).
/// Rename detection reads file contents, most of which only the repository
/// has: a second diff, in the repository, only pairs renames (see
/// [`with_renames`]).
fn changes(
    view: &View,
    trees: &Trees,
    a: &Resolved,
    b: &Resolved,
    alternates: &Option<OsString>,
) -> Result<Vec<ChangedFile>, String> {
    let listed = parse_raw(&private_diff(trees, [a, b], alternates.as_ref())?)?;
    let has = |kind| listed.iter().any(|f| f.kind == kind);
    if !(has(ChangeKind::Added) && has(ChangeKind::Deleted)) {
        return Ok(listed); // Nothing to pair.
    }
    let trees = [a.tree.as_str(), b.tree.as_str()];
    let hints = diff(view, alternates, &[RAW, &["-M"], &trees].concat())?;
    Ok(with_renames(listed, parse_raw(&hints)?))
}

/// `git diff --raw --no-renames` of two sides in the private git folder
/// `trees`, which never reads the repository's object store (see
/// [`Trees`]), also reading the `snapshots` object folders, if any.
/// Without rename detection, the diff reads trees only.
fn private_diff(
    trees: &Trees,
    sides: [&Resolved; 2],
    snapshots: Option<&OsString>,
) -> Result<Vec<u8>, String> {
    trees
        .git(snapshots)
        .arg("diff")
        .args(DIFF_FLAGS)
        .args(RAW)
        .args(["--no-renames", &sides[0].tree, &sides[1].tree])
        .run()
}

/// A private git folder, in a temporary folder of its own, that holds
/// checked copies of a comparison's revision sides' trees (see
/// [`copy_trees`]) and never reads the repository's object store: the file
/// list comes from a diff there (see [`changes`]), and browsing B's folders
/// reads its trees there too (see [`browse`]). A worktree side's trees are
/// in its snapshot folder, which git reads as an extra object folder.
/// Deleted when dropped.
struct Trees {
    tmp: TempDir,
    git_dir: PathBuf,
}

impl Trees {
    /// The folder for `sides`, with their revision trees copied in.
    fn of(view: &View, sides: [&Resolved; 2]) -> Result<Self, String> {
        let tmp = TempDir::new_in(&private_dir()?, SNAPSHOT_PREFIX)
            .map_err(|e| format!("temporary folder: {e}"))?;
        let git_dir = private_git_dir(view.object_format(), tmp.path(), "git")?;
        let revs: Vec<&str> = sides
            .iter()
            .filter(|side| side.snapshot.is_none())
            .map(|side| side.tree.as_str())
            .collect();
        copy_trees(view, &git_dir, &revs)?;
        Ok(Self { tmp, git_dir })
    }

    /// Git in this folder, also reading the object folders `snapshots`.
    fn git(&self, snapshots: Option<&OsString>) -> Git {
        let git = Git::new(self.tmp.path()).env("GIT_DIR", &self.git_dir);
        match snapshots {
            Some(snapshots) => git.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", snapshots),
            None => git,
        }
    }

    /// Marks the folder as in use, like a snapshot folder (see
    /// [`Resolved::keep_snapshot`]); an error if it was already removed.
    fn keep(&self) -> Result<(), String> {
        self.tmp.mark_in_use().map_err(|_| snapshot_gone())
    }
}

/// Copies every tree under the trees `trees` of the repository seen through
/// `view` (no file content) into the private git folder `git_dir`. Git makes the
/// copy from the repository's objects, and each copied object gets the id
/// of the bytes it holds: a tree the repository holds under another id is
/// missing from the copy, which is an error that names it (26 ms to look
/// for one among 5,000 trees).
fn copy_trees(view: &View, git_dir: &Path, trees: &[&str]) -> Result<(), String> {
    if trees.is_empty() {
        return Ok(());
    }
    if let Some(bad) = trees.iter().find(|t| !is_oid(t)) {
        return Err(format!("unexpected tree id: {bad:?}"));
    }
    let revs: String = trees.iter().map(|tree| format!("{tree}\n")).collect();
    let pack = view
        .git()
        .args([
            "pack-objects",
            "-q",
            "--stdout",
            "--revs",
            "--filter=blob:none",
            // A delta names its base by its place in the pack, not by the
            // id the repository claims for it.
            "--delta-base-offset",
        ])
        .stdin(revs.into_bytes())
        .timeout(SNAPSHOT_TIMEOUT)
        .run()?;
    Git::new(git_dir)
        .env("GIT_DIR", git_dir)
        .args(["index-pack", "--stdin"])
        .stdin(pack)
        .timeout(SNAPSHOT_TIMEOUT)
        .run()?;
    // "?<id>" for each tree that is missing.
    let out = Git::new(git_dir)
        .env("GIT_DIR", git_dir)
        .args([
            "rev-list",
            "--objects",
            "--no-object-names",
            "--filter=blob:none",
            "--missing=print",
        ])
        .args(trees)
        .arg("--")
        .timeout(SNAPSHOT_TIMEOUT)
        .run()?;
    match String::from_utf8_lossy(&out)
        .lines()
        .find_map(|line| line.strip_prefix('?'))
    {
        Some(id) => Err(other_content("folder listing", id)),
        None => Ok(()),
    }
}

/// The error for the object `id` when the repository holds other content
/// under it. `kind` is what the page calls the object.
fn other_content(kind: &str, id: &str) -> String {
    format!(
        "this repository holds other content under the id of {kind} {id}: it is damaged, or \
         someone changed its files. `git fsck` in it says more"
    )
}

/// `listed` (from [`private_diff`]), with the renames that `hints` (the
/// repository's diff with rename detection) pair. The repository can make
/// its diff list anything, so a hint only joins a deleted and an added file
/// of `listed` that have the same mode and content on each side as the
/// hint; every other hint is ignored, and every file of `listed` stays, in
/// its order. Git scores a rename by the files' contents, which the
/// repository can also swap: a pairing can still be wrong (two unrelated
/// files shown as one rename), but a preview always shows both real files.
fn with_renames(listed: Vec<ChangedFile>, hints: Vec<ChangedFile>) -> Vec<ChangedFile> {
    let at: HashMap<String, usize> = listed
        .iter()
        .enumerate()
        .map(|(i, f)| (f.id(), i))
        .collect();
    let mut kept: Vec<Option<ChangedFile>> = listed.into_iter().map(Some).collect();
    for hint in hints {
        if hint.kind != ChangeKind::Renamed {
            continue;
        }
        let Some(old_path) = &hint.old_path else {
            continue;
        };
        let find = |path: &[u8], kind| {
            at.get(&file_id(None, path))
                .copied()
                .filter(|&i| kept[i].as_ref().is_some_and(|f| f.kind == kind))
        };
        let (Some(deleted), Some(added)) = (
            find(old_path, ChangeKind::Deleted),
            find(&hint.path, ChangeKind::Added),
        ) else {
            continue;
        };
        let same = kept[deleted].as_ref().is_some_and(|f| f.old == hint.old)
            && kept[added].as_ref().is_some_and(|f| f.new == hint.new);
        if same {
            // Where git lists a rename: at its new path.
            kept[deleted] = None;
            kept[added] = Some(hint);
        }
    }
    kept.into_iter().flatten().collect()
}

/// A new, empty git folder at `<tmp>/<name>` with the object format
/// `format` (`sha1` or `sha256`), created without a template (so without
/// hooks). Git run with it as `GIT_DIR` never reads the repository's config.
fn private_git_dir(format: &str, tmp: &Path, name: &str) -> Result<PathBuf, String> {
    let git_dir = tmp.join(name);
    Git::new(tmp)
        .args(["init", "--bare", "--quiet", "--template="])
        .arg(format!("--object-format={format}"))
        .arg(&git_dir)
        .run()?;
    Ok(git_dir)
}

/// `git diff` with the hardened diff flags, reading extra object directories.
fn diff(view: &View, alternates: &Option<OsString>, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut git = view.git().arg("diff").args(DIFF_FLAGS).args(args);
    if let Some(alt) = alternates {
        git = git.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", alt);
    }
    git.run()
}

/// A side turned into a git tree. `snapshot` holds the temporary object
/// directory of a worktree side; it is deleted when this is dropped (with
/// the other side, if a worktree is compared with itself: see
/// [`Resolved::same_again`]).
struct Resolved {
    tree: String,
    snapshot: Option<std::sync::Arc<TempDir>>,
    /// A worktree side's untracked folders that hold a `.git` entry, by
    /// path as git stores it: left out of the snapshot (see [`untracked`]).
    nested: Vec<Vec<u8>>,
    /// A worktree side's files with more than one name (hard links), by
    /// path as git stores it: never read (see [`Comparison::linked_files`]).
    linked: Vec<Vec<u8>>,
    /// A worktree side's ignored files and folders, as labels, a folder's
    /// with a final `/`: names only, never read, at most
    /// [`Options::ignored_limits`] (see [`Comparison::take_ignored_files`]).
    ignored: Vec<String>,
    /// Whether and why `ignored` was cut short.
    ignored_cut_short: Option<CutShort>,
    /// A worktree side's submodules whose checked-out commit couldn't be
    /// read safely, by path as git stores it, with why. Each is in the
    /// tree under a random id, never a real commit, so it shows as changed
    /// and its preview gives the reason (see [`submodule`]); in a worktree
    /// compared with itself both sides share that id, and browsing B says
    /// the reason (see [`Comparison::unchanged_file`]).
    unreadable: HashMap<Vec<u8>, String>,
    /// A worktree side's files, as the snapshot found them on disk; shared
    /// with [`same_again`](Self::same_again).
    disk: Option<std::sync::Arc<Disk>>,
}

/// The files of a worktree side that are small enough to preview, as the
/// snapshot found them on disk: a preview reads one again when the
/// repository's copy of its object can't be used (see
/// [`Comparison::read`]).
struct Disk {
    /// The worktree, canonical.
    worktree: PathBuf,
    /// By path, as git stores it.
    files: HashMap<Vec<u8>, OnDisk>,
}

impl Resolved {
    /// This worktree side again, for the other side of a comparison of the
    /// worktree with itself: the same tree, snapshot folder, lists and
    /// files found on disk (browsing B reads its files, see
    /// [`Comparison::unchanged_file`]).
    fn same_again(&self) -> Self {
        Self {
            tree: self.tree.clone(),
            snapshot: self.snapshot.clone(),
            nested: self.nested.clone(),
            linked: self.linked.clone(),
            ignored: self.ignored.clone(),
            ignored_cut_short: self.ignored_cut_short,
            unreadable: self.unreadable.clone(),
            disk: self.disk.clone(),
        }
    }

    /// Marks the snapshot folder as in use, so that cleanup at the start of
    /// another ClueDiff window doesn't take it for a leftover; an error if it
    /// was already removed.
    fn keep_snapshot(&self) -> Result<(), String> {
        match &self.snapshot {
            Some(dir) => dir.mark_in_use().map_err(|_| snapshot_gone()),
            None => Ok(()),
        }
    }

    /// True when the snapshot objects this side needs no longer exist.
    fn snapshot_gone(&self) -> bool {
        self.objects_dir().is_some_and(|dir| !dir.exists())
    }

    fn objects_dir(&self) -> Option<PathBuf> {
        self.snapshot
            .as_ref()
            .map(|dir| dir.path().join("git").join("objects"))
    }
}

fn snapshot_gone() -> String {
    "this comparison's temporary files are gone; press Refresh".to_owned()
}

/// The worktree of a worktree side, found among the repository's own (see
/// [`find_worktree`]) and checked not to hold ClueDiff's private folder
/// (see [`view::outside_repository`]). Called for both sides before the
/// view is built: once git runs in it for one side, a check of the other
/// would come too late.
fn side_worktree(repo: &Repo, side: &Side) -> Result<Option<Repo>, String> {
    let Side::Worktree { path } = side else {
        return Ok(None);
    };
    let worktree = find_worktree(repo, path)?;
    view::outside_repository(&private_dir()?, &worktree.location)?;
    Ok(Some(worktree))
}

/// The tree of `side`; for a worktree side, of `worktree`, its worktree
/// found and checked by [`side_worktree`].
fn resolve(
    view: &View,
    side: &Side,
    worktree: Option<&Repo>,
    options: Options,
) -> Result<Resolved, String> {
    match side {
        Side::Rev { rev } => {
            check_rev(rev)?;
            Ok(Resolved {
                tree: commits::tree_of_revision(view, rev)?,
                snapshot: None,
                nested: Vec::new(),
                linked: Vec::new(),
                ignored: Vec::new(),
                ignored_cut_short: None,
                unreadable: HashMap::new(),
                disk: None,
            })
        }
        Side::Empty => Ok(Resolved {
            tree: empty_tree(view.object_format()).to_string(),
            snapshot: None,
            nested: Vec::new(),
            linked: Vec::new(),
            ignored: Vec::new(),
            ignored_cut_short: None,
            unreadable: HashMap::new(),
            disk: None,
        }),
        Side::Worktree { path } => match worktree {
            Some(worktree) => snapshot(
                view,
                worktree,
                options.ignored_names.then_some(options.ignored_limits),
            ),
            None => Err(format!("{path}: worktree not checked")),
        },
    }
}

/// Id of the empty tree in object format `format` (`sha1` or `sha256`).
/// Git knows this tree without storing it, so it needs no object.
fn empty_tree(format: &str) -> &'static str {
    if format == "sha256" {
        "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321"
    } else {
        "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
    }
}

fn alternates(sides: &[&Resolved]) -> Result<Option<OsString>, String> {
    let dirs: Vec<PathBuf> = sides.iter().filter_map(|s| s.objects_dir()).collect();
    if dirs.is_empty() {
        return Ok(None);
    }
    std::env::join_paths(dirs)
        .map(Some)
        .map_err(|e| format!("bad temporary path: {e}"))
}

/// The worktree of `repo` at `path`. Rejects any folder that isn't one of
/// the repository's worktrees.
///
/// `path` comes from the page, so it must be exactly a path that
/// [`list_worktrees`] returned (the UI sends those back unchanged), and it is
/// matched as a string before anything touches the disk. Opening the page's
/// path first would tell the page which paths exist, and on Windows a
/// `\\server\share` path would make the system connect to that server.
fn find_worktree(repo: &Repo, path: &str) -> Result<Repo, String> {
    let not_ours = || format!("{path} is not a worktree of this repository");
    let deadline = request::deadline_or(Instant::now() + WORKTREE_CHECK_BUDGET);
    let listed = listed_worktrees(repo, deadline)?;
    let Some(listed) = listed.iter().find(|wt| wt.path == path) else {
        return Err(not_ours());
    };
    // From here on, only the repository's own listing is used, never the
    // page's string.
    match own_worktree(repo, listed, deadline) {
        Ok(Some(found)) => Ok(found),
        Ok(None) => Err(not_ours()),
        Err(e) if Instant::now() >= deadline => {
            Err(format!("checking worktree {path} took too long: {e}"))
        }
        Err(e) => Err(format!("checking worktree {path}: {e}")),
    }
}

// ---------------------------------------------------------------------------
// Worktree snapshot
// ---------------------------------------------------------------------------

/// Where the content of one snapshot entry comes from.
enum Source {
    /// Already an object id: submodules (the commit checked out, see
    /// [`add_submodule`]) and sparse (skip-worktree) entries.
    Oid(String),
    /// A regular file, read and hashed by ClueDiff itself, only if it is
    /// still the file that was listed (see [`hash_entries`]).
    File(OnDisk),
    /// A symlink: its target, as git stores it.
    Bytes(Vec<u8>),
}

/// A worktree file as found on disk.
struct OnDisk {
    /// Its path relative to the worktree, spelled as its folders list it
    /// (see [`on_disk`]): every disk access uses this spelling, never git's,
    /// so the file system never resolves a name to another file.
    native: PathBuf,
    /// What it was when it was listed.
    stat: Stat,
}

struct Entry {
    mode: &'static str,
    source: Source,
}

/// Snapshot entries by path, as git stores it (bytes: see [`ChangedFile`]).
type Entries = BTreeMap<Vec<u8>, Entry>;

/// Object ids of snapshot entries, by path.
type Oids = HashMap<Vec<u8>, String>;

/// One line of `git ls-files -s -t`: "<tag> <mode> <oid> <stage>\t<path>".
struct IndexEntry<'a> {
    tag: &'a str,
    mode: &'a str,
    oid: &'a str,
    path: &'a [u8],
}

fn parse_index_entry(record: &[u8]) -> Result<IndexEntry<'_>, String> {
    let bad = || format!("unexpected git ls-files output: {:?}", label(record));
    let tab = record.iter().position(|b| *b == b'\t').ok_or_else(bad)?;
    let (meta, path) = (&record[..tab], &record[tab + 1..]);
    let meta = std::str::from_utf8(meta).map_err(|_| bad())?;
    let fields: Vec<&str> = meta.split(' ').collect();
    let [tag, mode, oid, stage] = fields[..] else {
        return Err(bad());
    };
    if !matches!(stage, "0" | "1" | "2" | "3") {
        return Err(bad());
    }
    Ok(IndexEntry {
        tag,
        mode,
        oid,
        path,
    })
}

/// Turns a worktree's files (tracked, staged, modified, untracked; not
/// ignored) into a git tree without writing to the repository.
///
/// The tree is built in a private, empty git folder (`<tmp>/git`, created
/// without a template, so without hooks). Writing an index makes git run
/// hooks, and a repository can declare hooks in its config, which no
/// setting turns off; in the private folder git never reads that config.
/// The repository's objects are read through `view`; `wt` is a checked
/// worktree of it (see [`side_worktree`]).
/// With `ignored_names`, the snapshot also names the worktree's ignored
/// files (see [`untracked`]), within those limits (see [`ignored_labels`]).
fn snapshot(
    view: &View,
    wt: &Repo,
    ignored_names: Option<IgnoredLimits>,
) -> Result<Resolved, String> {
    let worktree = wt
        .location
        .worktree
        .as_deref()
        .ok_or_else(|| "not a worktree".to_owned())?;
    // `wt` was checked not to hold the private folder (see `side_worktree`).
    let private = private_dir()?;
    let tmp =
        TempDir::new_in(&private, SNAPSHOT_PREFIX).map_err(|e| format!("temporary folder: {e}"))?;
    let git_dir = private_git_dir(view.object_format(), tmp.path(), "git")?;
    let objects = git_dir.join("objects");
    let index = tmp.path().join("index");

    let checkout = Checkout::of(&wt.settings);
    let mut disk = OpenWorktree::open(worktree)?;
    let mut entries = Entries::new();
    let mut lookups = Lookups::default();
    let mut linked = Vec::new();
    let mut unreadable = HashMap::new();
    let mut submodule_budget = submodule::Budget::new();

    let cached = read_index(view, &wt.location.git_dir, tmp.path())?;
    let mut tracked = Vec::new();
    let mut sparse_dirs = Vec::new();
    for record in split_nul(&cached) {
        let entry = parse_index_entry(record)?;
        if entry.mode == "040000" {
            sparse_dirs.push((entry.path.to_vec(), entry.oid.to_string()));
        } else {
            tracked.push(Tracked {
                path: entry.path.to_vec(),
                mode: entry.mode.to_string(),
                oid: entry.oid.to_string(),
                skip_worktree: entry.tag == "S",
            });
        }
    }
    tracked.extend(expand_sparse(view, &git_dir, &sparse_dirs)?);
    step("snapshot: index read");
    for entry in &tracked {
        // A tree, or a crafted index, can hold names git never checks out
        // (e.g. `..` or `.git`), which git's index tool would leave out:
        // fail instead.
        if !is_checkout_path(&entry.path) {
            return Err(format!(
                "unexpected path in the index: {:?}",
                label(&entry.path)
            ));
        }
        if entries.contains_key(&entry.path) {
            continue; // Unmerged paths have one entry per stage.
        }
        if entry.mode == "160000" {
            let found = add_submodule(
                &mut disk,
                entry,
                &wt.location.git_dir,
                view.object_format(),
                checkout,
                &mut entries,
                &mut lookups,
                &mut submodule_budget,
            )?;
            match found {
                SubmoduleAs::Added => {}
                SubmoduleAs::Linked => linked.push(entry.path.clone()),
                SubmoduleAs::Unreadable(why) => {
                    unreadable.insert(entry.path.clone(), why);
                }
            }
            continue;
        }
        // A skip-worktree file present on disk anyway is read from disk,
        // as git does in a sparse checkout.
        let found = add_from_disk(
            &mut disk,
            &entry.path,
            Some(index_mode(&entry.mode)),
            checkout,
            &mut entries,
            &mut lookups,
        )?;
        // A file with more than one name is never read: it keeps the
        // content the index has, and the page names it.
        if found == OnDiskAs::Linked {
            linked.push(entry.path.clone());
            entries.insert(
                entry.path.clone(),
                Entry {
                    mode: index_mode(&entry.mode),
                    source: Source::Oid(entry.oid.clone()),
                },
            );
            continue;
        }
        // Skip-worktree files with nothing at their path: what the index
        // says. Something else there (e.g. a folder) means the file is
        // gone, as git sees it.
        if entry.skip_worktree && found == OnDiskAs::Absent {
            entries.insert(
                entry.path.clone(),
                Entry {
                    mode: index_mode(&entry.mode),
                    source: Source::Oid(entry.oid.clone()),
                },
            );
        }
    }

    step("snapshot: tracked files found on disk");
    // Untracked files, without ignored ones (see `untracked`).
    let mut rules = ignore::Rules::new(view, &wt.settings, &mut disk, &tracked, tmp.path())?;
    let found = untracked(
        view,
        &mut disk,
        &tracked,
        checkout,
        &mut lookups,
        &mut rules,
        ignored_names.map(|limits| limits.found),
    )?;
    // The rules' copies are no longer needed: deleted in the background.
    drop(rules);
    let (ignored, ignored_cut_short) = match ignored_names {
        Some(limits) => {
            let (labels, limited) = ignored_labels(&found.ignored, limits);
            let cut_short = if found.ignored_walk_cut {
                Some(CutShort::Walk)
            } else if limited {
                Some(CutShort::Limit)
            } else {
                None
            };
            (labels, cut_short)
        }
        None => (Vec::new(), None),
    };
    for path in &found.files {
        if entries.contains_key(path) {
            continue;
        }
        let added = add_from_disk(&mut disk, path, None, checkout, &mut entries, &mut lookups)?;
        if added == OnDiskAs::Linked {
            linked.push(path.clone());
        }
    }
    linked.sort();
    drop_shadowed(&mut entries)?;
    step("snapshot: untracked files found");

    let oids = hash_entries(view, &mut disk, &objects, &entries)?;
    step("snapshot: files hashed");

    // Git checks every path first, in a temporary index: one its rules
    // reject fails the snapshot (see `write_index`). Paths go in as the
    // exact bytes git listed.
    let mut info = Vec::new();
    for (path, entry) in &entries {
        let oid = &oids[path];
        info.extend_from_slice(format!("{} {oid}\t", entry.mode).as_bytes());
        info.extend_from_slice(path);
        info.push(0);
    }
    write_index(tmp.path(), &git_dir, &index, info)?;
    step("snapshot: index written");
    let tree = write_trees(tmp.path(), &git_dir, view.object_format(), &entries, &oids)?;
    step("snapshot: tree written");

    let files = entries
        .into_iter()
        .filter_map(|(path, entry)| match entry.source {
            Source::File(found) if found.stat.len <= MAX_FILE_SIZE => Some((path, found)),
            _ => None,
        })
        .collect();
    Ok(Resolved {
        tree,
        snapshot: Some(std::sync::Arc::new(tmp)),
        nested: found.nested,
        linked,
        ignored,
        ignored_cut_short,
        unreadable,
        disk: Some(std::sync::Arc::new(Disk {
            worktree: worktree.to_path_buf(),
            files,
        })),
    })
}

/// What [`untracked`] found.
#[derive(Default)]
struct Untracked {
    /// Untracked files and symlinks that aren't ignored, by path as git
    /// stores it.
    files: Vec<Vec<u8>>,
    /// Untracked folders, not ignored, that hold an entry named `.git` (in
    /// any letter case): neither walked nor compared.
    nested: Vec<Vec<u8>>,
    /// With `ignored_names` only: ignored files and symlinks, and ignored
    /// folders with a final `/`, as `git status --ignored` lists them (see
    /// [`collapse_ignored`]): names only, never read, and an untracked
    /// ignored folder is never walked.
    ignored: Vec<Vec<u8>>,
    /// Whether the extra walk through ignored folders that hold tracked
    /// files stopped at its limit (see [`IgnoredFound`]).
    ignored_walk_cut: bool,
}

/// The ignored entries [`untracked`] met, before [`collapse_ignored`]
/// groups them, and what is left of the extra walk's limit (see
/// [`IgnoredLimits::found`]).
struct IgnoredFound {
    files: Vec<Vec<u8>>,
    dirs: Vec<Vec<u8>>,
    room: usize,
    walk_cut: bool,
}

impl IgnoredFound {
    fn new(room: usize) -> Self {
        Self {
            files: Vec::new(),
            dirs: Vec::new(),
            room,
            walk_cut: false,
        }
    }

    /// Counts one entry the extra walk visits, whatever it is; none left
    /// stops that walk and marks the list cut short.
    fn visit(&mut self) -> bool {
        if self.room == 0 {
            self.walk_cut = true;
            return false;
        }
        self.room -= 1;
        true
    }
}

/// The names of `paths` (ignored entries, see [`Untracked::ignored`]) as
/// labels for the page, cut short at `limits.names` names or `limits.bytes`
/// bytes of labels: the first ones in git's order, and whether any was left
/// out. Only the kept ones are converted.
fn ignored_labels(paths: &[Vec<u8>], limits: IgnoredLimits) -> (Vec<String>, bool) {
    let mut labels = Vec::new();
    let mut bytes = 0;
    for path in paths {
        if labels.len() == limits.names {
            return (labels, true);
        }
        let label = label(path);
        bytes += label.len();
        if bytes > limits.bytes {
            return (labels, true);
        }
        labels.push(label);
    }
    (labels, false)
}

/// The worktree's untracked files that aren't ignored, as `git ls-files
/// --others --exclude-standard` would list them, found by ClueDiff itself,
/// and with `ignored_names` (the most ignored entries to collect, see
/// [`IgnoredFound`]) the names of the ignored ones (see
/// [`Untracked::ignored`]).
///
/// Git's own scan checks every untracked folder for a nested repository:
/// it follows a `.git` file there to any path and opens `HEAD` where it
/// points (a FIFO there blocks git; on Windows a `//server/share` path makes
/// the system connect to that server), and no setting turns that off.
/// Telling git to skip such folders isn't enough: the agent can add one
/// after ClueDiff looked. So ClueDiff walks the worktree itself, through
/// folder handles, and git only says which of the paths found are ignored
/// (see [`ignore::Rules::ignored`], which never looks for nested
/// repositories). One question per folder depth, so an ignored folder
/// (e.g. `node_modules`) is never walked. Each folder's rules are copied
/// into `rules` before its entries are asked about, and each folder asked
/// about is added to its mirror (see [`ignore`]).
///
/// As git does: entries named `.git` are skipped (in any letter case with
/// `core.ignoreCase`, also when matching tracked paths); folders that hold
/// tracked files are walked; submodules and ignored folders are not; FIFOs,
/// sockets and devices are left out. Unlike git, every untracked folder
/// holding an entry named `.git` in any letter case is left out and listed
/// in [`Untracked::nested`], so the page can say so: git leaves out only
/// the valid repositories, silently.
///
/// Ignored names: a folder that an ignore rule matches and that holds no
/// tracked file is one name, never walked, even when it is empty (git
/// looks inside and leaves out an empty one; ClueDiff doesn't walk an
/// ignored folder, which can be huge or unreadable). One that holds
/// tracked files is listed instead, as git does: everything untracked
/// below it is ignored (git can't re-include a path below an excluded
/// folder), so its entries are named without asking git, and an untracked
/// folder there is one name. These folders are listed only for names:
/// nothing below them is ever added to the comparison.
fn untracked(
    view: &View,
    disk: &mut OpenWorktree,
    tracked: &[Tracked],
    checkout: Checkout,
    lookups: &mut Lookups,
    rules: &mut ignore::Rules,
    ignored_names: Option<usize>,
) -> Result<Untracked, String> {
    let fold = |path: &[u8]| {
        if checkout.ignore_case {
            path.to_ascii_lowercase()
        } else {
            path.to_vec()
        }
    };
    let mut tracked_files = HashSet::new();
    let mut tracked_dirs = HashSet::new();
    let mut submodules = HashSet::new();
    for entry in tracked {
        tracked_files.insert(fold(&entry.path));
        if entry.mode == "160000" {
            submodules.insert(fold(&entry.path));
        }
        for (at, byte) in entry.path.iter().enumerate() {
            if *byte == b'/' {
                tracked_dirs.insert(fold(&entry.path[..at]));
            }
        }
    }
    let is_dot_git = |name: &std::ffi::OsStr, any_case: bool| {
        name == ".git" || (any_case && name.eq_ignore_ascii_case(".git"))
    };

    let mut found = Untracked::default();
    // With `ignored_names`: ignored files and folders met, the untracked
    // folders walked (paths as git stores them), for `collapse_ignored`,
    // and the ignored folders that hold tracked files (path on disk, git
    // path), listed for names only.
    let mut met = ignored_names.map(IgnoredFound::new);
    let mut untracked_dirs: Vec<Vec<u8>> = Vec::new();
    let mut excluded: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    // The folders of one depth: (path on disk, path as git stores it).
    let mut level: Vec<(PathBuf, Vec<u8>)> = vec![(PathBuf::new(), Vec::new())];
    while !level.is_empty() {
        // (path on disk, git path, untracked)
        let mut dirs: Vec<(PathBuf, Vec<u8>, bool)> = Vec::new();
        let mut files: Vec<Vec<u8>> = Vec::new();
        for (native, git) in &level {
            let Some(names) = listing(disk, &mut lookups.listings, native)? else {
                continue; // Gone, or swapped for a symlink.
            };
            let mut names: Vec<OsString> = names.iter().cloned().collect();
            names.sort();
            rules.read_folder(view, disk, lookups, native, git)?;
            for name in names {
                if is_dot_git(&name, checkout.ignore_case) {
                    continue;
                }
                let Some(git_name) = git_name(&name, checkout) else {
                    continue;
                };
                let child = child_path(git, &git_name);
                let child_native = native.join(&name);
                let Some(stat) = disk.stat(&child_native)? else {
                    continue;
                };
                let key = fold(&child);
                match stat.kind {
                    Kind::Folder if submodules.contains(&key) => {}
                    Kind::Folder => {
                        dirs.push((child_native, child, !tracked_dirs.contains(&key)));
                    }
                    Kind::File | Kind::Symlink if !tracked_files.contains(&key) => {
                        files.push(child);
                    }
                    Kind::File | Kind::Symlink | Kind::Other => {}
                }
            }
        }
        let asked: Vec<Vec<u8>> = dirs
            .iter()
            .map(|(_, git, _)| git.clone())
            .chain(files.iter().cloned())
            .collect();
        let ignored = if asked.is_empty() {
            HashSet::new()
        } else {
            for (_, git, _) in &dirs {
                rules.add_folder(git)?;
            }
            for file in &files {
                rules.check_file(file)?;
            }
            rules.ignored(view, &asked)?
        };
        for file in files {
            if !ignored.contains(&file) {
                found.files.push(file);
            } else if let Some(met) = &mut met {
                met.files.push(file);
            }
        }
        level = Vec::new();
        for (native, git, untracked) in dirs {
            // An ignored folder is never walked for untracked files: all
            // of them are ignored. One without tracked files is never
            // listed at all (it may not be readable).
            if ignored.contains(&git) {
                match &mut met {
                    Some(met) if untracked => met.dirs.push(git),
                    Some(_) => excluded.push((native, git)),
                    None => {}
                }
                continue;
            }
            let holds_git = untracked
                && listing(disk, &mut lookups.listings, &native)?
                    .is_some_and(|names| names.iter().any(|n| is_dot_git(n, true)));
            if holds_git {
                found.nested.push(git);
            } else {
                if untracked && met.is_some() {
                    untracked_dirs.push(git.clone());
                }
                level.push((native, git));
            }
        }
    }
    // Ignored folders that hold tracked files: their untracked entries,
    // for names only (see above). Every entry visited counts against the
    // walk's limit, tracked or not; past it the walk stops.
    while let Some(met) = met.as_mut().filter(|met| !met.walk_cut)
        && let Some((native, git)) = excluded.pop()
    {
        // No visit left: the next folder isn't even read, and the list is
        // cut short (it may hold names).
        if met.room == 0 {
            met.walk_cut = true;
            break;
        }
        let Some(names) = listing(disk, &mut lookups.listings, &native)? else {
            continue; // Gone, or swapped for a symlink.
        };
        let mut names: Vec<OsString> = names.iter().cloned().collect();
        names.sort();
        for name in names {
            if !met.visit() {
                break;
            }
            if is_dot_git(&name, checkout.ignore_case) {
                continue;
            }
            let Some(git_name) = git_name(&name, checkout) else {
                continue;
            };
            let child = child_path(&git, &git_name);
            let child_native = native.join(&name);
            let Some(stat) = disk.stat(&child_native)? else {
                continue;
            };
            let key = fold(&child);
            match stat.kind {
                Kind::Folder if submodules.contains(&key) => {}
                Kind::Folder if tracked_dirs.contains(&key) => excluded.push((child_native, child)),
                Kind::Folder => met.dirs.push(child),
                Kind::File | Kind::Symlink if !tracked_files.contains(&key) => {
                    met.files.push(child);
                }
                Kind::File | Kind::Symlink | Kind::Other => {}
            }
        }
    }
    found.files.sort();
    found.nested.sort();
    if let Some(met) = met {
        found.ignored = collapse_ignored(
            met.files,
            met.dirs,
            &untracked_dirs,
            found.files.iter().chain(&found.nested),
        );
        found.ignored_walk_cut = met.walk_cut;
    }
    Ok(found)
}

/// Git path `name` in folder `folder` (`""` for the top).
fn child_path(folder: &[u8], name: &[u8]) -> Vec<u8> {
    let mut child = folder.to_vec();
    if !child.is_empty() {
        child.push(b'/');
    }
    child.extend_from_slice(name);
    child
}

/// The ignored entries the untracked walk met, as `git status --ignored`
/// lists them: each ignored file, and each ignored folder with a final `/`
/// (never walked, so its files are never named; see [`untracked`] for one
/// that holds tracked files), sorted. As git does, an
/// untracked folder (no tracked file below it) that holds ignored entries
/// and nothing else that counts is one line too: `logs/` for a folder of
/// `*.log` files. What counts: a file or symlink that isn't ignored, or a
/// folder holding a `.git` entry (`kept`); empty folders, FIFOs, sockets
/// and devices don't, as in git. Only the outermost such folder is named.
fn collapse_ignored<'a>(
    files: Vec<Vec<u8>>,
    dirs: Vec<Vec<u8>>,
    untracked_dirs: &[Vec<u8>],
    kept: impl Iterator<Item = &'a Vec<u8>>,
) -> Vec<Vec<u8>> {
    use std::collections::BTreeSet;
    // The folders named as one line, found with sets that borrow `files`
    // and `dirs`, so that those can then be moved into the list, not copied.
    let collapsed: HashSet<Vec<u8>> = {
        let kept: BTreeSet<&[u8]> = kept.map(Vec::as_slice).collect();
        let ignored: BTreeSet<&[u8]> = files.iter().chain(&dirs).map(Vec::as_slice).collect();
        // Whether `set` holds a path below folder `dir`: such paths sort
        // together, right after `dir/`.
        let holds = |set: &BTreeSet<&[u8]>, dir: &[u8]| {
            let mut prefix = dir.to_vec();
            prefix.push(b'/');
            set.range(prefix.as_slice()..)
                .next()
                .is_some_and(|path| path.starts_with(&prefix))
        };
        let all_ignored: HashSet<&[u8]> = untracked_dirs
            .iter()
            .map(Vec::as_slice)
            .filter(|dir| holds(&ignored, dir) && !holds(&kept, dir))
            .collect();
        // Only the outermost: one inside another is named by that one.
        all_ignored
            .iter()
            .filter(|dir| !parents(dir).any(|parent| all_ignored.contains(parent)))
            .map(|dir| dir.to_vec())
            .collect()
    };
    let below_collapsed = |path: &[u8]| parents(path).any(|parent| collapsed.contains(parent));
    let as_folder = |mut dir: Vec<u8>| {
        dir.push(b'/');
        dir
    };
    let mut listed: Vec<Vec<u8>> = files
        .into_iter()
        .filter(|file| !below_collapsed(file))
        .chain(
            dirs.into_iter()
                .filter(|dir| !below_collapsed(dir))
                .map(as_folder),
        )
        .chain(collapsed.iter().cloned().map(as_folder))
        .collect();
    listed.sort();
    listed
}

/// The folders above git path `path`, innermost last (`a` and `a/b` for
/// `a/b/c`).
fn parents(path: &[u8]) -> impl Iterator<Item = &[u8]> {
    path.iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'/')
        .map(move |(at, _)| &path[..at])
}

/// The name git gives entry `name` of a worktree folder: converted as git
/// does on macOS with `core.precomposeUnicode` (see [`git_precompose`]).
/// `None` for a name git can't store (not UTF-8, on Windows).
fn git_name(name: &std::ffi::OsStr, checkout: Checkout) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    if checkout.precompose
        && let Some(converted) = git_precompose(name)
    {
        return Some(path_bytes(Path::new(&converted)));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = checkout;
    #[cfg(unix)]
    {
        Some(path_bytes(Path::new(name)))
    }
    #[cfg(not(unix))]
    {
        name.to_str().map(|n| n.as_bytes().to_vec())
    }
}

/// The worktree's index as `git ls-files -z -s -t --sparse` lists it, read
/// from a copy in a private git folder that has no objects and its own
/// config.
///
/// Read in the repository, the index can be turned into another form on
/// the way, as the repository's config asks: a sparse index (folders kept
/// as one tree id each) is expanded from the repository's object store,
/// which can hold another tree under that id, and a full index is made
/// sparse, which can write trees to that store. In the private folder,
/// git can do neither: it is first read as a full index; if it is sparse,
/// git can't expand it, says so on stderr (and goes on without those
/// folders, exiting with success), and it is read again as a sparse index,
/// which the private config allows (cone mode, one top-level pattern), so
/// git keeps it as it is. Its sparse folders are expanded from checked
/// copies (see [`expand_sparse`]). Anything git writes to stderr fails the
/// read. For a split index, the shared part it uses (named in it, see
/// [`shared_index_id`]) is copied next to it, so the repository's copy is
/// never touched; older shared parts git keeps for a while are not. The
/// copies count against the view's copy budget (see
/// [`View::copy_within_budget`]), so a huge index can't fill the temporary
/// folder. `from` is the worktree's git folder
/// (canonical), opened without following a symlink and the index files read
/// relative to it (see [`MetaFolder`]).
fn read_index(view: &View, from: &Path, tmp: &Path) -> Result<Vec<u8>, String> {
    // Git may replace the index and remove an old shared part while it is
    // copied: one more try, from a new copy. The first try's bytes are
    // given back once its copies are gone.
    let mut charged = 0;
    read_index_copy(view, from, tmp, "index-git", &mut charged).or_else(|_| {
        if fs::remove_dir_all(tmp.join("index-git")).is_ok() {
            view.give_back(charged);
        }
        read_index_copy(view, from, tmp, "index-git-2", &mut 0)
    })
}

/// The id of the shared index a split index uses (`sharedindex.<id>` next
/// to it), from its `link` extension; `None` when it isn't split. `index`
/// is ClueDiff's own copy, `len` bytes long, read as it goes (never held in
/// memory: it can be as large as the copy budget). The entries are only
/// stepped over and the checksum isn't checked (`git ls-files` doesn't check
/// it either); every step must end before the checksum, and the extensions
/// exactly there. A malformed index can't name another file: the id is hex,
/// and the agent's index is its own anyway. `hash_len`: 20 bytes for SHA-1,
/// 32 for SHA-256.
fn shared_index_id(
    index: impl io::BufRead,
    len: u64,
    hash_len: usize,
) -> Result<Option<String>, String> {
    let mut scan = IndexScan {
        index,
        at: 0,
        end: len
            .checked_sub(hash_len as u64)
            .ok_or_else(malformed_index)?,
    };
    let header: [u8; 12] = scan.bytes()?;
    let version = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
    let count = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
    if &header[..4] != b"DIRC" || !(2..=4).contains(&version) {
        return Err(malformed_index());
    }
    for n in 0..count {
        if n % 4096 == 0 {
            request::check()?;
        }
        // Times, dev, inode, mode, uid, gid and size (40 bytes), the object
        // id, the flags and, if they say so (version 3 and later), more.
        let mut fixed = 40 + hash_len as u64;
        scan.skip(fixed)?;
        let flags = u16::from_be_bytes(scan.bytes()?);
        fixed += 2;
        if flags & 0x4000 != 0 {
            if version < 3 {
                return Err(malformed_index());
            }
            scan.skip(2)?;
            fixed += 2;
        }
        if version == 4 {
            // How many bytes to remove from the end of the previous name (a
            // number of 1 or more bytes, the last without the top bit), then
            // the bytes to add.
            while scan.bytes::<1>()?[0] & 0x80 != 0 {}
            scan.skip_name()?;
        } else {
            // The name and its NUL, then up to 7 more NULs, to a multiple
            // of 8 bytes.
            let name = scan.skip_name()? - 1;
            let size = (fixed + name + 8) & !7;
            scan.skip(size - (fixed + name + 1))?;
        }
    }
    // Extensions (a signature, the data's size, the data), up to the checksum.
    let mut id = None;
    while scan.at < scan.end {
        request::check()?;
        let header: [u8; 8] = scan.bytes()?;
        let size = u64::from(u32::from_be_bytes([
            header[4], header[5], header[6], header[7],
        ]));
        if &header[..4] == b"link" {
            let mut oid = vec![0; hash_len];
            scan.read(&mut oid)?;
            scan.skip(
                size.checked_sub(hash_len as u64)
                    .ok_or_else(malformed_index)?,
            )?;
            // A null id: no shared part (git reads none).
            id = oid
                .iter()
                .any(|&b| b != 0)
                .then(|| oid.iter().map(|b| format!("{b:02x}")).collect());
        } else {
            scan.skip(size)?;
        }
    }
    Ok(id)
}

fn malformed_index() -> String {
    "the worktree's index is malformed".to_owned()
}

/// [`shared_index_id`]'s reader: `at` bytes read so far, never past `end`
/// (where the checksum starts).
struct IndexScan<R> {
    index: R,
    at: u64,
    end: u64,
}

impl<R: io::BufRead> IndexScan<R> {
    /// Counts `n` more bytes; an error if they would go past `end`.
    fn advance(&mut self, n: u64) -> Result<(), String> {
        match self.at.checked_add(n) {
            Some(at) if at <= self.end => {
                self.at = at;
                Ok(())
            }
            _ => Err(malformed_index()),
        }
    }

    fn read(&mut self, into: &mut [u8]) -> Result<(), String> {
        self.advance(into.len() as u64)?;
        self.index
            .read_exact(into)
            .map_err(|e| format!("the worktree's index: {e}"))
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut bytes = [0; N];
        self.read(&mut bytes)?;
        Ok(bytes)
    }

    fn skip(&mut self, n: u64) -> Result<(), String> {
        self.advance(n)?;
        let skipped = io::copy(&mut (&mut self.index).take(n), &mut io::sink())
            .map_err(|e| format!("the worktree's index: {e}"))?;
        if skipped != n {
            return Err(malformed_index());
        }
        Ok(())
    }

    /// Skips a NUL-terminated name, without keeping it; its length, the NUL
    /// included.
    fn skip_name(&mut self) -> Result<u64, String> {
        let mut n = 0;
        loop {
            let buf = self
                .index
                .fill_buf()
                .map_err(|e| format!("the worktree's index: {e}"))?;
            // Only up to the checksum.
            let left = usize::try_from(self.end - self.at).unwrap_or(usize::MAX);
            let buf = &buf[..buf.len().min(left)];
            if buf.is_empty() {
                return Err(malformed_index());
            }
            let (used, done) = match buf.iter().position(|&b| b == 0) {
                Some(i) => (i + 1, true),
                None => (buf.len(), false),
            };
            self.advance(used as u64)?;
            self.index.consume(used);
            n += used as u64;
            if done {
                return Ok(n);
            }
        }
    }
}

/// One try of [`read_index`], in the private git folder `<tmp>/<name>`;
/// adds the bytes it copies to `charged`.
fn read_index_copy(
    view: &View,
    from: &Path,
    tmp: &Path,
    name: &str,
    charged: &mut u64,
) -> Result<Vec<u8>, String> {
    let git_dir = private_git_dir(view.object_format(), tmp, name)?;
    let folder = MetaFolder::open(from)?;
    let index = git_dir.join("index");
    view.copy_within_budget(&folder, "index".as_ref(), &index, charged)?;
    let hash_len = if view.object_format() == "sha256" {
        32
    } else {
        20
    };
    let id = match fs::File::open(&index) {
        Ok(file) => {
            let len = file
                .metadata()
                .map_err(|e| format!("{}: {e}", index.display()))?
                .len();
            // Timed: every refill of the buffer stops at the deadline.
            let file = request::Timed::new(file);
            shared_index_id(io::BufReader::with_capacity(64 << 10, file), len, hash_len)?
        }
        // No index: git reads none.
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", index.display())),
    };
    if let Some(id) = id {
        let shared = format!("sharedindex.{id}");
        view.copy_within_budget(&folder, shared.as_ref(), &git_dir.join(&shared), charged)?;
    }
    let info = git_dir.join("info");
    fs::create_dir(&info).map_err(|e| format!("{}: {e}", info.display()))?;
    fs::write(info.join("sparse-checkout"), "/*\n!/*/\n")
        .map_err(|e| format!("{}: {e}", info.display()))?;
    let read = |sparse: &str| {
        Git::new(tmp)
            .env("GIT_DIR", &git_dir)
            .args([
                "-c",
                "core.sparseCheckout=true",
                "-c",
                "core.sparseCheckoutCone=true",
                "-c",
                "sparse.expectFilesOutsideOfPatterns=true",
                "-c",
                "advice.sparseIndexExpanded=false",
                "-c",
            ])
            .arg(format!("index.sparse={sparse}"))
            .args(["ls-files", "-z", "-s", "-t", "--sparse"])
            .timeout(SNAPSHOT_TIMEOUT)
            .fail_on_stderr_except(skipped_optional_extension)
            .run()
    };
    read("false").or_else(|_| read("true"))
}

/// Git's note that it skipped an index extension it doesn't know whose
/// name starts with a capital letter: such extensions are optional (see
/// git's `gitformat-index`), e.g. written by another git version or tool.
fn skipped_optional_extension(line: &str) -> bool {
    line.strip_prefix("ignoring ")
        .and_then(|rest| rest.strip_suffix(" extension"))
        .is_some_and(|name| name.len() == 4 && name.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// A path can't be both a file and a folder in a tree, and git's index
/// tool silently keeps only one of them. The worktree wins: an entry known
/// only from the index (a skip-worktree file not on disk, or a submodule)
/// gives way to what was found on disk, e.g. a file `out` that replaced the
/// sparse folder `out/`. Any other such conflict is an error.
fn drop_shadowed(entries: &mut Entries) -> Result<(), String> {
    let from_index = |entry: &Entry| matches!(entry.source, Source::Oid(_));
    let mut shadowed = Vec::new();
    for (path, entry) in entries.iter() {
        for (at, byte) in path.iter().enumerate() {
            let Some(parent) = (*byte == b'/').then(|| &path[..at]) else {
                continue;
            };
            let Some(parent_entry) = entries.get(parent) else {
                continue;
            };
            match (from_index(parent_entry), from_index(entry)) {
                (false, true) => shadowed.push(path.clone()),
                (true, false) => shadowed.push(parent.to_vec()),
                _ => {
                    return Err(format!("{} is both a file and a folder", label(parent)));
                }
            }
        }
    }
    for path in shadowed {
        entries.remove(&path);
    }
    Ok(())
}

/// A tracked file, as the index (or a sparse folder of it) lists it.
struct Tracked {
    path: Vec<u8>,
    mode: String,
    oid: String,
    /// Not expected on disk: outside the sparse-checkout patterns.
    skip_worktree: bool,
}

/// The files of a sparse index's sparse folders `dirs` (path ending in `/`,
/// tree id). The trees are copied from the repository into the snapshot's
/// private git folder `git_dir` (see [`copy_trees`]) and listed there, so a
/// tree the repository holds under another id makes the snapshot fail
/// instead of listing other files.
fn expand_sparse(
    view: &View,
    git_dir: &Path,
    dirs: &[(Vec<u8>, String)],
) -> Result<Vec<Tracked>, String> {
    let trees: Vec<&str> = dirs.iter().map(|(_, tree)| tree.as_str()).collect();
    copy_trees(view, git_dir, &trees)?;
    let mut files = Vec::new();
    for (dir, tree) in dirs {
        let out = Git::new(git_dir)
            .env("GIT_DIR", git_dir)
            .args(["ls-tree", "-r", "-z", "--end-of-options", tree])
            .run()?;
        // "<mode> <type> <oid>\t<path>"
        for record in split_nul(&out) {
            let bad = || format!("unexpected git ls-tree output: {:?}", label(record));
            let tab = record.iter().position(|b| *b == b'\t').ok_or_else(bad)?;
            let meta = std::str::from_utf8(&record[..tab]).map_err(|_| bad())?;
            let [mode, _kind, oid] = meta.split(' ').collect::<Vec<_>>()[..] else {
                return Err(bad());
            };
            let mut path = dir.clone();
            if !path.ends_with(b"/") {
                path.push(b'/');
            }
            path.extend_from_slice(&record[tab + 1..]);
            files.push(Tracked {
                path,
                mode: mode.to_string(),
                oid: oid.to_string(),
                skip_worktree: true,
            });
        }
    }
    Ok(files)
}

/// Writes the index `index` with the entries `info` (`update-index
/// --index-info -z` records) in the private git folder `git_dir`, where the
/// repository's config (and its hooks) is never read. Git leaves out a path
/// its rules reject (e.g. `git~1/x`, which Windows reads as `.git/x`),
/// says so on stderr and exits with success: that fails the call instead.
fn write_index(tmp: &Path, git_dir: &Path, index: &Path, info: Vec<u8>) -> Result<(), String> {
    Git::new(tmp)
        .args(["update-index", "-z", "--index-info"])
        .env("GIT_DIR", git_dir)
        .env("GIT_INDEX_FILE", index)
        .stdin(info)
        .timeout(SNAPSHOT_TIMEOUT)
        .fail_on_stderr()
        .run()?;
    Ok(())
}

/// How the worktree's checkout stores what the file system may not support,
/// from the repository's config (read by ClueDiff, see [`view::Settings`]).
/// `git status` reads the same settings.
#[derive(Clone, Copy)]
struct Checkout {
    /// `core.fileMode`: the executable bit on disk counts. When false, a
    /// tracked file keeps the index's mode and a new one is not executable.
    file_mode: bool,
    /// `core.symlinks`: when false, git checks a symlink out as a plain file
    /// holding its target, and still counts it as a symlink.
    symlinks: bool,
    /// `core.precomposeUnicode` (macOS): git converts the names it reads
    /// from disk to composed Unicode (see [`git_precompose`]). When false,
    /// git keeps each spelling as it is (see [`on_disk`]).
    precompose: bool,
    /// `core.ignoreCase`: git matches tracked paths and ignore rules
    /// without letter case, and skips `.git` entries in any letter case.
    ignore_case: bool,
}

impl Checkout {
    fn of(settings: &view::Settings) -> Self {
        Self {
            // No executable bit to trust on Windows.
            file_mode: cfg!(unix) && settings.file_mode,
            symlinks: settings.symlinks,
            precompose: cfg!(target_os = "macos") && settings.precompose,
            ignore_case: settings.ignore_case,
        }
    }
}

fn index_mode(mode: &str) -> &'static str {
    match mode {
        "100755" => "100755",
        "120000" => "120000",
        _ => "100644",
    }
}

/// Adds the file at `path` as it is on disk. Deleted files, directories,
/// special files and files under a symlinked directory (outside the
/// worktree) are skipped, and so is a file with more than one name (see
/// [`Comparison::linked_files`]). `tracked_mode` is the index's mode, if
/// tracked.
fn add_from_disk(
    disk: &mut OpenWorktree,
    path: &[u8],
    tracked_mode: Option<&'static str>,
    checkout: Checkout,
    entries: &mut Entries,
    lookups: &mut Lookups,
) -> Result<OnDiskAs, String> {
    let Some((native, stat)) = find_on_disk(disk, path, checkout, lookups)? else {
        return Ok(OnDiskAs::Absent);
    };
    let entry = match stat.kind {
        // A hard link to a symlink would show another symlink's target.
        Kind::File | Kind::Symlink if stat.links != 1 => return Ok(OnDiskAs::Linked),
        Kind::Symlink => Entry {
            mode: "120000",
            source: Source::Bytes(path_bytes(&disk.read_link(&native, &stat)?)),
        },
        Kind::File => Entry {
            mode: file_mode(&stat, tracked_mode, checkout),
            source: Source::File(OnDisk { native, stat }),
        },
        Kind::Folder | Kind::Other => return Ok(OnDiskAs::Other),
    };
    entries.insert(path.to_vec(), entry);
    Ok(OnDiskAs::Added)
}

/// What [`add_from_disk`] found at a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnDiskAs {
    /// Nothing (or nothing reachable without following a symlink).
    Absent,
    /// A file or symlink, now an entry.
    Added,
    /// A file or symlink with more than one name: not added.
    Linked,
    /// A folder or a special file: not added.
    Other,
}

/// What is at the git path `path` of the worktree, without following a
/// symlink, and its spelling on disk (see [`on_disk`]); `None` when nothing
/// is there under that name.
fn find_on_disk(
    disk: &mut OpenWorktree,
    path: &[u8],
    checkout: Checkout,
    lookups: &mut Lookups,
) -> Result<Option<(PathBuf, Stat)>, String> {
    if !is_plain_git_path(path) {
        return Ok(None);
    }
    // A name this system can't have on disk isn't there, like a deleted file.
    let Some(relative) = disk_path(path) else {
        return Ok(None);
    };
    if !is_safe_relative(&relative) {
        return Ok(None);
    }
    let convert: Option<&GitSpelling> = if checkout.precompose {
        Some(&git_precompose)
    } else {
        None
    };
    let Some(native) = on_disk(disk, &relative, convert, lookups)? else {
        return Ok(None);
    };
    Ok(disk.stat(&native)?.map(|stat| (native, stat)))
}

/// Adds the submodule `entry` of the index as `git diff` sees it in the
/// worktree, never entering it but to read its commit (see [`submodule`]):
///
/// - a folder: the commit it has checked out; without a `.git` (not
///   initialized), the index's commit, unchanged;
/// - a file or symlink in its place: that, a type change;
/// - nothing, or a special file: deleted (outside a sparse checkout, the
///   index's commit); but with `core.ignoreCase`, where git finds the folder
///   under another letter case (see [`other_case_on_disk`]), unreadable.
///
/// A commit that can't be read safely is never replaced by the index's: the
/// entry gets a random id, so the submodule shows as changed. What is read
/// is spent from `budget`, shared by all of the snapshot's submodules.
#[allow(clippy::too_many_arguments)]
fn add_submodule(
    disk: &mut OpenWorktree,
    entry: &Tracked,
    git_dir: &Path,
    format: &'static str,
    checkout: Checkout,
    entries: &mut Entries,
    lookups: &mut Lookups,
    budget: &mut submodule::Budget,
) -> Result<SubmoduleAs, String> {
    let gitlink = |oid: String| Entry {
        mode: "160000",
        source: Source::Oid(oid),
    };
    let Some((native, stat)) = find_on_disk(disk, &entry.path, checkout, lookups)? else {
        if entry.skip_worktree {
            entries.insert(entry.path.clone(), gitlink(entry.oid.clone()));
        } else if checkout.ignore_case
            && let Some(other) = other_case_on_disk(disk, &entry.path, checkout, lookups)?
        {
            entries.insert(entry.path.clone(), gitlink(made_up_oid(format)));
            return Ok(SubmoduleAs::Unreadable(format!(
                "its folder's name differs in letter case (`{}`)",
                label(&other)
            )));
        }
        return Ok(SubmoduleAs::Added);
    };
    match stat.kind {
        Kind::Folder => {}
        Kind::File | Kind::Symlink => {
            let found = add_from_disk(disk, &entry.path, None, checkout, entries, lookups)?;
            // Never read: it keeps the index's commit, and the page names it.
            if found == OnDiskAs::Linked {
                entries.insert(entry.path.clone(), gitlink(entry.oid.clone()));
                return Ok(SubmoduleAs::Linked);
            }
            return Ok(SubmoduleAs::Added);
        }
        Kind::Other => return Ok(SubmoduleAs::Added),
    }
    let oid = if disk.stat(&native.join(".git"))?.is_none() {
        entry.oid.clone()
    } else {
        match submodule::checked_out(&disk.root().join(&native), git_dir, format, budget) {
            CheckedOut::NotInitialized => entry.oid.clone(),
            CheckedOut::Commit(oid) => oid,
            CheckedOut::Unreadable(why) => {
                entries.insert(entry.path.clone(), gitlink(made_up_oid(format)));
                return Ok(SubmoduleAs::Unreadable(why));
            }
        }
    };
    entries.insert(entry.path.clone(), gitlink(oid));
    Ok(SubmoduleAs::Added)
}

/// The git path of the folder on disk at `path` spelled with other letter
/// case (ASCII, as git's `core.ignoreCase` and the untracked walk fold it),
/// if any: on a case-insensitive volume git finds a submodule folder
/// renamed `Sub` to `sub` under its old name, and the untracked walk leaves
/// `sub` out, as the submodule. Only a single match counts: exactly one
/// entry of each folder's listing folds to that part of `path`, and the
/// last is a folder itself, not a file or a symlink (never followed).
/// Otherwise `None`: the submodule is deleted, as git sees it on a volume
/// that keeps such names apart. Only the folders' listings and the last
/// entry's type are read, never what is in it; each listing is folded once
/// per snapshot, however many submodules are missing under it.
fn other_case_on_disk(
    disk: &mut OpenWorktree,
    path: &[u8],
    checkout: Checkout,
    lookups: &mut Lookups,
) -> Result<Option<Vec<u8>>, String> {
    let mut native = PathBuf::new();
    let mut found = Vec::new();
    for part in path.split(|b| *b == b'/') {
        let Lookups {
            listings,
            by_folded_name,
            ..
        } = &mut *lookups;
        let Some(names) = listing(disk, listings, &native)? else {
            return Ok(None);
        };
        let folded = by_folded_name.entry(native.clone()).or_insert_with(|| {
            let mut map = Folded::new();
            for name in names {
                if let Some(git) = git_name(name, checkout) {
                    let key = git.to_ascii_lowercase();
                    map.entry(key).or_default().push((git, name.clone()));
                }
            }
            map
        });
        let matches = folded.get(&part.to_ascii_lowercase());
        let [(git, name)] = matches.map(Vec::as_slice).unwrap_or_default() else {
            return Ok(None);
        };
        if !found.is_empty() {
            found.push(b'/');
        }
        found.extend_from_slice(git);
        native.push(name);
    }
    if !disk
        .stat(&native)?
        .is_some_and(|stat| stat.kind == Kind::Folder)
    {
        return Ok(None);
    }
    Ok((found != path).then_some(found))
}

/// What [`add_submodule`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SubmoduleAs {
    /// Added as it is on disk, or left out (deleted).
    Added,
    /// A file or symlink with more than one name in its place: not read.
    Linked,
    /// Its commit couldn't be read safely: why.
    Unreadable(String),
}

/// A random object id in object format `format`, for a submodule whose
/// commit couldn't be read: unlike the index's commit, or any id an agent
/// could pick, it matches nothing on the other side (bar a 1 in 2^160
/// chance).
fn made_up_oid(format: &str) -> String {
    use std::hash::BuildHasher;
    let len = if format == "sha256" { 64 } else { 40 };
    // `RandomState` is seeded from the OS's random generator.
    let state = std::collections::hash_map::RandomState::new();
    let hex: String = (0..4u8)
        .map(|i| format!("{:016x}", state.hash_one(i)))
        .collect();
    hex[..len].to_owned()
}

/// What the snapshot learned about the worktree's folders (see
/// [`on_disk`]), each looked up once.
#[derive(Default)]
struct Lookups {
    /// Each folder's listing, by path relative to the worktree: `None` for
    /// a path that isn't a folder of the worktree (missing, a file, or a
    /// symlink).
    listings: HashMap<PathBuf, Option<HashSet<OsString>>>,
    /// For a folder whose entries git converts (macOS), the entries by the
    /// name git gives them.
    by_git_name: HashMap<PathBuf, HashMap<OsString, Vec<OsString>>>,
    /// For [`other_case_on_disk`], each folder's entries by the name git
    /// gives them folded to lowercase (ASCII).
    by_folded_name: HashMap<PathBuf, Folded>,
}

/// A folder's entries by the name git gives them folded to lowercase
/// (ASCII): that name, and the entry.
type Folded = HashMap<Vec<u8>, Vec<(Vec<u8>, OsString)>>;

/// How git spells a name it reads from disk, when that differs from the
/// name itself (see [`git_precompose`]).
type GitSpelling = dyn Fn(&std::ffi::OsStr) -> Option<OsString>;

/// The path of `relative` (git's spelling) as the worktree's folders spell
/// it, or `None` when it isn't on disk under its own name.
///
/// Opening a path also finds a file by another name: on a case-insensitive
/// file system (macOS and Windows by default) `SECRET.LOG` opens the ignored
/// `secret.log`, and Windows also opens a file by its 8.3 short name
/// (`LONGFI~1.TXT`), without trailing dots or spaces, or a device (`CON`).
/// So each part must be an entry of its folder's listing, spelled exactly
/// as git names it. One exception: when git converts the names it reads
/// from disk (`convert`: macOS with `core.precomposeUnicode`, where the
/// disk may keep an accent decomposed), a part also matches the one entry
/// that git's conversion turns into exactly that part, and only if git's
/// spelling opens that very entry, as git checks a tracked file. Git's own
/// name is never converted.
///
/// The caller then uses the returned spelling for every disk access, so the
/// file system is never asked to resolve a name. Folders are opened and
/// listed through handles (see [`disk`]), so no folder outside the
/// worktree is listed. A folder that exists but can't be listed completely
/// is an error, not a missing file: its files may still be readable by name.
fn on_disk(
    disk: &mut OpenWorktree,
    relative: &Path,
    convert: Option<&GitSpelling>,
    lookups: &mut Lookups,
) -> Result<Option<PathBuf>, String> {
    let mut native = PathBuf::new();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Ok(None);
        };
        let dir = native.clone();
        let Lookups {
            listings,
            by_git_name,
            ..
        } = &mut *lookups;
        let Some(names) = listing(disk, listings, &dir)? else {
            return Ok(None);
        };
        let found = if names.contains(name) {
            name.to_owned()
        } else {
            let Some(convert) = convert else {
                return Ok(None);
            };
            let converted = by_git_name.entry(dir.clone()).or_insert_with(|| {
                let mut map: HashMap<OsString, Vec<OsString>> = HashMap::new();
                for entry in names {
                    if let Some(git_name) = convert(entry) {
                        map.entry(git_name).or_default().push(entry.clone());
                    }
                }
                map
            });
            let [entry] = converted.get(name).map(Vec::as_slice).unwrap_or_default() else {
                return Ok(None);
            };
            let entry = entry.clone();
            if !same_entry(disk, &dir.join(name), &dir.join(&entry)) {
                return Ok(None);
            }
            entry
        };
        native.push(found);
    }
    Ok(Some(native))
}

/// The listing of folder `dir` (relative to the worktree), listed once.
fn listing<'a>(
    disk: &mut OpenWorktree,
    listings: &'a mut HashMap<PathBuf, Option<HashSet<OsString>>>,
    dir: &Path,
) -> Result<Option<&'a HashSet<OsString>>, String> {
    if !listings.contains_key(dir) {
        let listed = disk.list(dir)?;
        listings.insert(dir.to_path_buf(), listed);
    }
    Ok(listings[dir].as_ref())
}

/// True when both paths (not following a final symlink) are the same file.
fn same_entry(disk: &mut OpenWorktree, a: &Path, b: &Path) -> bool {
    match (disk.stat(a), disk.stat(b)) {
        (Ok(Some(a)), Ok(Some(b))) => a.same_file(&b),
        _ => false,
    }
}

/// The name git gives a file it reads from disk, when it differs from the
/// file's own name: git on macOS with `core.precomposeUnicode` converts a
/// non-ASCII name with `iconv` from "UTF-8-MAC" to "UTF-8" (composing
/// decomposed accents, but keeping e.g. the ohm sign), and keeps the name as
/// it is when that fails (git's `compat/precompose_utf8.c`). The same
/// system `iconv` git links, so the same result.
#[cfg(target_os = "macos")]
fn git_precompose(name: &std::ffi::OsStr) -> Option<OsString> {
    use std::ffi::{c_char, c_int, c_void};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    #[link(name = "iconv")]
    unsafe extern "C" {
        fn iconv_open(tocode: *const c_char, fromcode: *const c_char) -> *mut c_void;
        fn iconv(
            cd: *mut c_void,
            inbuf: *mut *mut c_char,
            inbytesleft: *mut usize,
            outbuf: *mut *mut c_char,
            outbytesleft: *mut usize,
        ) -> usize;
        fn iconv_close(cd: *mut c_void) -> c_int;
    }

    let bytes = name.as_bytes();
    if bytes.is_ascii() {
        return None;
    }
    // SAFETY: both arguments are NUL-terminated string literals.
    let cd = unsafe { iconv_open(c"UTF-8".as_ptr(), c"UTF-8-MAC".as_ptr()) };
    if cd as usize == usize::MAX {
        return None;
    }
    let mut input = bytes.to_vec();
    // Composing never makes a name longer; room to spare all the same.
    let mut output = vec![0u8; bytes.len() * 4 + 16];
    let mut in_ptr = input.as_mut_ptr().cast::<c_char>();
    let mut in_left = input.len();
    let mut out_ptr = output.as_mut_ptr().cast::<c_char>();
    let mut out_left = output.len();
    // SAFETY: `cd` is an open descriptor. The pointers and counts describe
    // `input` and `output`, which live until after the calls, and iconv
    // writes at most `out_left` bytes. The second call (no input) writes any
    // pending output into the same buffer. `cd` is closed once, after use.
    let converted = unsafe {
        let ok = iconv(cd, &mut in_ptr, &mut in_left, &mut out_ptr, &mut out_left) != usize::MAX
            && iconv(
                cd,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut out_ptr,
                &mut out_left,
            ) != usize::MAX;
        iconv_close(cd);
        ok
    };
    if !converted || in_left != 0 {
        // Git keeps the name as it is.
        return None;
    }
    output.truncate(output.len() - out_left);
    (output != bytes).then(|| OsString::from_vec(output))
}

/// Git converts names only on macOS.
#[cfg(not(target_os = "macos"))]
fn git_precompose(_name: &std::ffi::OsStr) -> Option<OsString> {
    None
}

/// A git path as a path relative to the worktree. On Unix a file name is
/// bytes, so every git path maps exactly. On Windows a file name is UTF-16
/// text and Git for Windows writes paths as UTF-8, so a path that isn't
/// UTF-8 (committed on Linux) can't exist on disk: `None`.
#[cfg(unix)]
fn disk_path(path: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(path)))
}

/// On Windows a `\` in a git path would also separate folders (`dir\file`
/// would read `dir/file`) and a `:` would name an NTFS stream or a drive;
/// a part ending in a dot or space, or naming a device, is opened as
/// another file or the device (see [`opens_as_another_name`]). Git for
/// Windows doesn't check such names out either: `None` too.
#[cfg(not(unix))]
fn disk_path(path: &[u8]) -> Option<PathBuf> {
    std::str::from_utf8(path)
        .ok()
        .filter(|p| !p.contains(['\\', ':']) && !p.split('/').any(opens_as_another_name))
        .map(PathBuf::from)
}

/// True for a path part that Windows doesn't open under its own name: one
/// ending in a dot or space (trimmed, so `report.txt.` opens `report.txt`)
/// or a DOS device name, with or without an extension (`CON`, `nul.txt`,
/// `COM1`, `LPT²`).
#[cfg(any(windows, test))]
fn opens_as_another_name(part: &str) -> bool {
    if part.ends_with(['.', ' ']) {
        return true;
    }
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let numbered = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    numbered.is_some_and(|n| {
        let mut chars = n.chars();
        matches!(
            (chars.next(), chars.next()),
            (Some('0'..='9' | '¹' | '²' | '³'), None)
        )
    })
}

/// Object ids for every entry. Content the repository doesn't have yet is
/// written to the temporary object directory `objects`, never to the
/// repository.
///
/// Git would hash a worktree file by its path, which follows a symlink (or
/// a folder swapped for one) that an agent puts there after the file was
/// checked. So ClueDiff hashes every file itself, from the file it opened
/// through folder handles (see [`disk`]), only if it is still the file that
/// was listed. Git then only says which ids the repository already has.
/// New content is read again the same way and copied into private staging
/// files next to `objects`, which one git call writes as objects: a
/// thousand new files cost one git process, not a thousand. A file that
/// changes in between fails the snapshot ("try again"): git's id for the
/// copy must be the id ClueDiff computed, so an edit that keeps the length
/// is caught too.
fn hash_entries(
    view: &View,
    disk: &mut OpenWorktree,
    objects: &Path,
    entries: &Entries,
) -> Result<Oids, String> {
    let mut oids = HashMap::new();
    let mut staging = Staging::new(objects)?;
    // Paths whose content goes through `staging`, in staging order, with
    // a file's own path and the id ClueDiff computed for it (`None` for a
    // symlink).
    let mut staged: Vec<(&Vec<u8>, Option<FileCheck>)> = Vec::new();

    let files: Vec<(&Vec<u8>, &OnDisk)> = entries
        .iter()
        .filter_map(|(path, entry)| match &entry.source {
            Source::File(found) => Some((path, found)),
            _ => None,
        })
        .collect();
    let file_oids = hash_files(disk, view.object_format(), &files)?;
    let hashed: Vec<(&Vec<u8>, &OnDisk, String)> = files
        .into_iter()
        .zip(file_oids)
        .map(|((path, found), oid)| (path, found, oid))
        .collect();
    step("hash: worktree files hashed by ClueDiff");
    if !hashed.is_empty() {
        let stdin = hashed
            .iter()
            .fold(String::new(), |s, (_, _, oid)| s + oid + "\n");
        let check = view
            .git()
            .args(["cat-file", "--batch-check"])
            .stdin(stdin.into_bytes())
            .timeout(SNAPSHOT_TIMEOUT)
            .run()?;
        let missing: HashSet<&str> = std::str::from_utf8(&check)
            .map_err(|e| format!("unexpected git cat-file output: {e}"))?
            .lines()
            .filter_map(|l| l.strip_suffix(" missing"))
            .collect();
        step("hash: objects the repository lacks found");
        for (path, found, oid) in &hashed {
            if missing.contains(oid.as_str()) {
                let file = disk.open_file(&found.native, &found.stat)?;
                staging.add_file(file, &disk.root().join(&found.native))?;
                staged.push((path, Some((&found.native, oid.as_str()))));
            } else {
                oids.insert((*path).clone(), oid.clone());
            }
        }
    }

    for (path, entry) in entries {
        match &entry.source {
            Source::File(_) => {}
            Source::Oid(oid) => {
                oids.insert(path.clone(), oid.clone());
            }
            Source::Bytes(bytes) => {
                staging.add(bytes)?;
                staged.push((path, None));
            }
        }
    }

    for ((path, file), oid) in staged.into_iter().zip(staging.hash(view, objects)?) {
        if let Some((native, expected)) = file
            && oid != expected
        {
            return Err(disk::changed(&disk.root().join(native)));
        }
        oids.insert(path.clone(), oid);
    }
    Ok(oids)
}

/// The blob ids of the worktree files `files` (path as git stores it, and
/// as found on disk), in order. Hashing is most of a snapshot's time on a
/// large worktree (SHA-1 with collision detection: about 1.9 s for the
/// 65,000 files of `rust-lang/rust` on one thread), so up to
/// [`HASH_THREADS`] threads share it (fewer in a deep worktree, see
/// [`hash_threads`]). Each reads through its own copy of
/// the worktree's handle (see [`OpenWorktree::try_clone`]), under the
/// request's deadline (see [`request::within`]). The files go in runs of
/// neighbours in path order, which share their folders' handles, taken in
/// turn by whichever thread is free. After an error the threads stop, and
/// the error of the first file in path order that failed is returned.
fn hash_files(
    disk: &mut OpenWorktree,
    format: &str,
    files: &[(&Vec<u8>, &OnDisk)],
) -> Result<Vec<String>, String> {
    let deepest = files
        .iter()
        .map(|(_, found)| found.native.components().count())
        .max()
        .unwrap_or(0);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    // The request's own thread hashes too; the others take their handles
    // from the share of all requests, so overlapping comparisons stay
    // within it together, down to no extra thread.
    let share = HandleShare::take(
        &HASH_HANDLES_HELD,
        hash_threads(deepest, files.len(), cores) - 1,
        deepest.max(1),
    );
    let threads = share.threads + 1;
    if threads <= 1 {
        return files
            .iter()
            .map(|(_, found)| disk.blob_id(&found.native, &found.stat, format))
            .collect();
    }
    let runs: Vec<&[(&Vec<u8>, &OnDisk)]> =
        files.chunks(files.len().div_ceil(threads * 8)).collect();
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let carried = request::carry();
    let copies = (0..share.threads)
        .map(|_| disk.try_clone())
        .collect::<Result<Vec<_>, _>>()?;
    // Each thread: the ids of the runs it hashed, by run; or the first
    // failure, with its run. The request's own thread hashes too, so a
    // thread the system can't start (an error, never a panic, which would
    // end the app) leaves its share to the others.
    let done: Vec<Result<Vec<(usize, Vec<String>)>, (usize, String)>> =
        std::thread::scope(|scope| {
            let (runs, next, failed) = (&runs, &next, &failed);
            let mut workers = Vec::new();
            for mut copy in copies {
                if threads_refused() {
                    break;
                }
                let started = std::thread::Builder::new()
                    .name("cluediff-hash".to_owned())
                    .spawn_scoped(scope, move || {
                        request::within(carried, || {
                            hash_runs(&mut copy, format, runs, next, failed)
                        })
                    });
                match started {
                    Ok(worker) => workers.push(worker),
                    Err(_) => break,
                }
            }
            let mut done = vec![hash_runs(disk, format, runs, next, failed)];
            for worker in workers {
                // Only where a panic unwinds (tests): the app ends on one.
                done.push(
                    worker
                        .join()
                        .unwrap_or_else(|_| Err((0, "hashing stopped unexpectedly".to_owned()))),
                );
            }
            done
        });
    let mut by_run: Vec<Option<Vec<String>>> = vec![None; runs.len()];
    let mut first_error: Option<(usize, String)> = None;
    for result in done {
        match result {
            Ok(hashed) => {
                for (at, oids) in hashed {
                    by_run[at] = Some(oids);
                }
            }
            Err((at, e)) => {
                if first_error.as_ref().is_none_or(|(first, _)| at < *first) {
                    first_error = Some((at, e));
                }
            }
        }
    }
    if let Some((_, e)) = first_error {
        return Err(e);
    }
    // Without an error every run was hashed; a missing one would pair ids
    // with the wrong files.
    let runs = by_run
        .into_iter()
        .map(|oids| oids.ok_or_else(|| "hashing stopped unexpectedly".to_owned()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(runs.into_iter().flatten().collect())
}

/// One thread's share of [`hash_files`]: the runs of `runs` it takes in
/// turn through `next`, until none is left or one failed (`failed`). The
/// ids by run, or the first failure with its run.
fn hash_runs(
    disk: &mut OpenWorktree,
    format: &str,
    runs: &[&[(&Vec<u8>, &OnDisk)]],
    next: &AtomicUsize,
    failed: &AtomicBool,
) -> Result<Vec<(usize, Vec<String>)>, (usize, String)> {
    let mut hashed = Vec::new();
    loop {
        let at = next.fetch_add(1, Ordering::Relaxed);
        if at >= runs.len() || failed.load(Ordering::Relaxed) {
            return Ok(hashed);
        }
        let mut oids = Vec::with_capacity(runs[at].len());
        for (_, found) in runs[at] {
            match disk.blob_id(&found.native, &found.stat, format) {
                Ok(oid) => oids.push(oid),
                Err(e) => {
                    failed.store(true, Ordering::Relaxed);
                    return Err((at, e));
                }
            }
        }
        hashed.push((at, oids));
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: hashing threads can't be started, as when the system has no
    /// more (see [`hash_files`]).
    static NO_HASH_THREADS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// True when the tests refuse hashing threads (see [`NO_HASH_THREADS`]).
fn threads_refused() -> bool {
    #[cfg(test)]
    return NO_HASH_THREADS.get();
    #[cfg(not(test))]
    false
}

/// The folder handles some extra hashing threads hold, taken from the share
/// of all requests (`held` of [`HASH_HANDLES`]) and given back when dropped.
struct HandleShare<'a> {
    held: &'a AtomicUsize,
    /// How many extra threads the handles are for.
    threads: usize,
    handles: usize,
}

impl<'a> HandleShare<'a> {
    /// Handles for up to `threads` extra threads of `each` handles: for as
    /// many as are left in the share, maybe none.
    fn take(held: &'a AtomicUsize, threads: usize, each: usize) -> Self {
        let mut now = held.load(Ordering::Relaxed);
        loop {
            let threads = threads.min(HASH_HANDLES.saturating_sub(now) / each);
            let handles = threads * each;
            if handles == 0 {
                return HandleShare {
                    held,
                    threads: 0,
                    handles: 0,
                };
            }
            match held.compare_exchange_weak(
                now,
                now + handles,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    return HandleShare {
                        held,
                        threads,
                        handles,
                    };
                }
                Err(changed) => now = changed,
            }
        }
    }
}

impl Drop for HandleShare<'_> {
    fn drop(&mut self) {
        self.held.fetch_sub(self.handles, Ordering::Relaxed);
    }
}

/// How many threads hash `files` files whose deepest path has `deepest`
/// parts, on `cores` cores: up to [`HASH_THREADS`]. Each thread holds a
/// handle for every part of the path it reads (a copy of the worktree's,
/// and one per folder: see [`OpenWorktree`]), so a deep worktree gets fewer
/// threads, together within [`HASH_HANDLES`]; one thread uses the request's
/// own handles.
fn hash_threads(deepest: usize, files: usize, cores: usize) -> usize {
    cores
        .min(HASH_THREADS)
        .min(files)
        .min(HASH_HANDLES / deepest.max(1))
        .max(1)
}

/// The id of the tree of `entries` (with their ids `oids`), written with
/// every tree below it into the private git folder `git_dir` (in `tmp`):
/// the tree `git write-tree` writes for the same index. Every tree, also
/// one the repository holds: the list comes from a diff that never reads
/// the repository's store (see [`changes`]).
///
/// ClueDiff builds the trees itself and hands them to git as one pack:
/// `write-tree` writes a file per folder (about 4,900 for `rust-lang/rust`,
/// over 2 s, and as many to delete with the snapshot). `git index-pack`
/// computes each tree's id from its bytes and checks its format
/// (`--fsck-objects`, see [`TREE_FSCK`]); the root must then be there, as a
/// tree, under the id ClueDiff computed.
///
/// The folders are built in one pass over the paths, in order, without
/// recursion: a worktree can be nested deeper than a thread's stack allows.
fn write_trees(
    tmp: &Path,
    git_dir: &Path,
    format: &str,
    entries: &Entries,
    oids: &Oids,
) -> Result<String, String> {
    let mut trees = Vec::new();
    // The folders open in the pass, from the root down: name, and items.
    // In path order, everything below a folder comes in one run.
    let mut open: Vec<(&[u8], Vec<TreeItem>)> = vec![(&[], Vec::new())];
    for (path, entry) in entries {
        let mut parts: Vec<&[u8]> = path.split(|&b| b == b'/').collect();
        let name = parts.pop().unwrap_or_default();
        let kept = 1 + open[1..]
            .iter()
            .zip(&parts)
            .take_while(|((name, _), part)| name == *part)
            .count();
        while open.len() > kept {
            close_folder(&mut open, format, &mut trees)?;
        }
        for part in &parts[kept - 1..] {
            open.push((*part, Vec::new()));
        }
        let (_, items) = open.last_mut().expect("the root stays open");
        items.push(TreeItem::new(name, false, entry.mode, oids[path].clone()));
    }
    while open.len() > 1 {
        close_folder(&mut open, format, &mut trees)?;
    }
    let (_, items) = open.pop().expect("the root stays open");
    let root = tree_object(format, items, &mut trees)?;

    // Each tree once: folders with the same content share one.
    let mut seen = HashSet::new();
    trees.retain(|(oid, _)| seen.insert(oid.clone()));
    // Checked in a git folder of its own, which holds no file content (see
    // `TREE_FSCK`), then moved to the snapshot's.
    let checked = private_git_dir(format, tmp, "trees")?;
    Git::new(tmp)
        .env("GIT_DIR", &checked)
        .args(["index-pack", "--stdin", TREE_FSCK])
        .stdin(tree_pack(format, &trees)?)
        .timeout(SNAPSHOT_TIMEOUT)
        .run()?;
    let packs = checked.join("objects").join("pack");
    let into = git_dir.join("objects").join("pack");
    for file in fs::read_dir(&packs).map_err(|e| format!("{}: {e}", packs.display()))? {
        let name = file
            .map_err(|e| format!("{}: {e}", packs.display()))?
            .file_name();
        fs::rename(packs.join(&name), into.join(&name))
            .map_err(|e| format!("{}: {e}", into.join(&name).display()))?;
    }
    let _ = fs::remove_dir_all(&checked);
    let kind = Git::new(tmp)
        .env("GIT_DIR", git_dir)
        .args(["cat-file", "-t", &root])
        .run()?;
    if output_line(&kind) != "tree" {
        return Err(format!("the snapshot's tree {root} wasn't written"));
    }
    Ok(root)
}

/// How `index-pack` checks the snapshot's trees: their format (sorting,
/// duplicate names, modes) fails the snapshot. Git also checks the content
/// of `.gitattributes` and `.gitmodules` files, reading each whole into
/// memory, which `write-tree` never did: so the check runs in a git folder
/// with no file content (see [`write_trees`]), and the only reports left,
/// "missing" and "not a file" (e.g. a folder named `.gitmodules`), are
/// ignored. (A `.gitmodules` symlink never gets here: `write_index` refuses
/// it.)
const TREE_FSCK: &str = "--fsck-objects=\
    gitattributesBlob=ignore,gitattributesMissing=ignore,\
    gitmodulesBlob=ignore,gitmodulesMissing=ignore";

/// One entry of a tree being built (see [`write_trees`]).
struct TreeItem {
    /// The name, with a final `/` for a folder: git sorts a tree's entries
    /// by it.
    key: Vec<u8>,
    mode: &'static str,
    oid: String,
}

impl TreeItem {
    fn new(name: &[u8], folder: bool, mode: &'static str, oid: String) -> Self {
        let mut key = name.to_vec();
        if folder {
            key.push(b'/');
        }
        Self { key, mode, oid }
    }

    fn name(&self) -> &[u8] {
        self.key.strip_suffix(b"/").unwrap_or(&self.key)
    }
}

/// Closes the innermost open folder of [`write_trees`]: its tree goes into
/// `trees` and becomes an entry of the folder holding it.
fn close_folder(
    open: &mut Vec<(&[u8], Vec<TreeItem>)>,
    format: &str,
    trees: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), String> {
    let (name, items) = open.pop().expect("a folder below the root");
    let oid = tree_object(format, items, trees)?;
    let (_, parent) = open.last_mut().expect("the root stays open");
    parent.push(TreeItem::new(name, true, "40000", oid));
    Ok(())
}

/// The id of the tree holding `items`, in object format `format`; the tree
/// (id, content) is added to `trees`.
fn tree_object(
    format: &str,
    mut items: Vec<TreeItem>,
    trees: &mut Vec<(String, Vec<u8>)>,
) -> Result<String, String> {
    items.sort_by(|a, b| a.key.cmp(&b.key));
    let oid_len = if format == "sha256" { 64 } else { 40 };
    let mut content = Vec::new();
    for item in &items {
        if item.oid.len() != oid_len || !is_oid(&item.oid) {
            return Err(format!("unexpected object id {:?}", item.oid));
        }
        content.extend_from_slice(item.mode.as_bytes());
        content.push(b' ');
        content.extend_from_slice(item.name());
        content.push(0);
        for at in (0..oid_len).step_by(2) {
            let byte = u8::from_str_radix(&item.oid[at..at + 2], 16)
                .map_err(|e| format!("object id {:?}: {e}", item.oid))?;
            content.push(byte);
        }
    }
    let oid = disk::object_id(
        "tree",
        format,
        content.len() as u64,
        &mut content.as_slice(),
    )
    .map_err(|e| format!("tree: {e}"))?;
    trees.push((oid.clone(), content));
    Ok(oid)
}

/// A pack (version 2) of the trees `trees` (id, content), stored without
/// compression, for `git index-pack`.
fn tree_pack(format: &str, trees: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    const TREE: u8 = 2;
    let count = u32::try_from(trees.len()).map_err(|_| "too many folders".to_owned())?;
    let mut pack = b"PACK".to_vec();
    pack.extend_from_slice(&2u32.to_be_bytes());
    pack.extend_from_slice(&count.to_be_bytes());
    for (_, content) in trees {
        // The type and the size: 4 bits of it, then 7 bits a byte, low
        // bits first, each byte but the last with its top bit set.
        let mut size = content.len();
        let mut byte = (TREE << 4) | (size & 0x0f) as u8;
        size >>= 4;
        while size > 0 {
            pack.push(byte | 0x80);
            byte = (size & 0x7f) as u8;
            size >>= 7;
        }
        pack.push(byte);
        zlib_stored(&mut pack, content);
    }
    let checksum = disk::checksum(format, &pack);
    pack.extend_from_slice(&checksum);
    Ok(pack)
}

/// Appends `data` to `out` as a zlib stream of stored (uncompressed)
/// deflate blocks (RFC 1950 and 1951).
fn zlib_stored(out: &mut Vec<u8>, data: &[u8]) {
    // Deflate, 32 KiB window, no dictionary; a multiple of 31 as required.
    out.extend_from_slice(&[0x78, 0x01]);
    let mut blocks = data.chunks(usize::from(u16::MAX)).peekable();
    if data.is_empty() {
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none())); // Final block?
        let len = block.len() as u16; // At most `u16::MAX`.
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
}

/// A staged file's own path and the id ClueDiff computed for it.
type FileCheck<'a> = (&'a Path, &'a str);

/// Private copies of checked content, hashed together by one git call.
/// Removed when dropped.
struct Staging {
    dir: PathBuf,
    files: Vec<PathBuf>,
}

impl Staging {
    /// A new, empty staging folder next to `objects` (in the snapshot's
    /// private folder).
    fn new(objects: &Path) -> Result<Self, String> {
        let dir = objects.with_file_name("staging");
        fs::create_dir(&dir).map_err(|e| format!("temporary folder {}: {e}", dir.display()))?;
        Ok(Self {
            dir,
            files: Vec::new(),
        })
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), String> {
        let file = self.dir.join(self.files.len().to_string());
        fs::write(&file, bytes).map_err(|e| format!("temporary file {}: {e}", file.display()))?;
        self.files.push(file);
        Ok(())
    }

    /// Copies the open worktree file `source` (at `shown`, for messages),
    /// as long as it was when opened: one that grows or shrinks while
    /// being copied changed.
    fn add_file(&mut self, source: fs::File, shown: &Path) -> Result<(), String> {
        let len = source.metadata().map_err(|_| disk::changed(shown))?.len();
        let file = self.dir.join(self.files.len().to_string());
        let mut copy = fs::File::create_new(&file)
            .map_err(|e| format!("temporary file {}: {e}", file.display()))?;
        self.files.push(file);
        let mut source = request::Timed::new(source.take(len.saturating_add(1)));
        let copied =
            io::copy(&mut source, &mut copy).map_err(|e| format!("{}: {e}", shown.display()))?;
        if copied != len {
            return Err(disk::changed(shown));
        }
        Ok(())
    }

    /// Writes every staged file to `objects`; their ids, in staging order.
    fn hash(&self, view: &View, objects: &Path) -> Result<Vec<String>, String> {
        if self.files.is_empty() {
            return Ok(Vec::new());
        }
        // Absolute paths inside ClueDiff's own private folder: they never
        // start with `"`, and hold no newline.
        let mut stdin = Vec::new();
        for file in &self.files {
            stdin.extend_from_slice(path_bytes(file).as_slice());
            stdin.push(b'\n');
        }
        let out = view
            .git()
            .args(["hash-object", "-w", "--no-filters", "--stdin-paths"])
            .env("GIT_OBJECT_DIRECTORY", objects)
            .stdin(stdin)
            .timeout(SNAPSHOT_TIMEOUT)
            .run()?;
        let oids: Vec<String> = String::from_utf8_lossy(&out)
            .lines()
            .map(str::to_string)
            .collect();
        if oids.len() != self.files.len() {
            return Err(format!(
                "git hash-object returned {} ids for {} files",
                oids.len(),
                self.files.len()
            ));
        }
        Ok(oids)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

// ---------------------------------------------------------------------------
// Reading files
// ---------------------------------------------------------------------------

/// A file whose object git reports as larger than [`MAX_CHECKED_SIZE`]:
/// the size can't be checked, so it isn't shown (the object store can
/// report any size, see [`Comparison::read_object`]).
fn too_large_to_check(path: &[u8]) -> String {
    format!(
        "{}: no preview: git reports more than {} MiB for this file, too much to check",
        label(path),
        MAX_CHECKED_SIZE / (1024 * 1024)
    )
}

fn not_available(path: &[u8]) -> String {
    format!(
        "{}: the content isn't available locally (partial clone?); ClueDiff doesn't download it",
        label(path)
    )
}

/// How a submodule shows on both sides, as in `git diff`: the commit it
/// points to (on a worktree side, the commit it has checked out).
fn submodule_commit(oid: &str) -> FileContent {
    FileContent::Text {
        text: format!("Subproject commit {oid}\n"),
    }
}

/// The preview of a worktree's submodule whose checked-out commit couldn't
/// be read safely (see [`add_submodule`]).
fn unreadable_submodule(path: &[u8], why: &str) -> String {
    format!(
        "{}: ClueDiff can't safely read which commit this submodule has checked out ({why}), so it shows it as changed",
        label(path)
    )
}

/// The two sides of `contents` as texts to count: `None` when a side is
/// binary or too large, or holds text that isn't UTF-8 (the preview shows
/// it with U+FFFD, so two different lines could look the same). A missing
/// side is an empty text.
fn copy_texts(contents: &FileContents) -> Option<(&str, &str)> {
    fn text_of(c: &FileContent) -> Option<&str> {
        match c {
            FileContent::Missing => Some(""),
            FileContent::Text { text } if text.contains('\u{FFFD}') => None,
            FileContent::Text { text } => Some(text),
            FileContent::Binary { .. } | FileContent::TooLarge { .. } => None,
        }
    }
    Some((text_of(&contents.old)?, text_of(&contents.new)?))
}

/// Writes `old` and `new`, the two sides of the `n`th file of a line counts
/// request (see [`copy_texts`]), as `a/<n>` and `b/<n>` in the private
/// folder `tmp` (see [`count_lines`]).
fn write_copies(tmp: &Path, n: usize, old: &str, new: &str) -> Result<(), String> {
    for (folder, text) in COPY_FOLDERS.into_iter().zip([old, new]) {
        std::fs::write(tmp.join(folder).join(n.to_string()), text)
            .map_err(|e| format!("temporary file: {e}"))?;
    }
    Ok(())
}

/// Removes the copies `a/<n>` and `b/<n>` of each `n` in `copied` from the
/// private folder `tmp` (see [`write_copies`]), so the next diff doesn't
/// compare them again.
fn remove_copies(tmp: &Path, copied: &[usize]) -> Result<(), String> {
    for n in copied {
        for folder in COPY_FOLDERS {
            std::fs::remove_file(tmp.join(folder).join(n.to_string()))
                .map_err(|e| format!("temporary file: {e}"))?;
        }
    }
    Ok(())
}

/// Lines added and removed in each pair of copies `a/<n>` and `b/<n>` in
/// the private folder `tmp` (see [`write_copies`]; `git_dir` is its git
/// folder), by `n`: one `git diff --no-index --numstat` of the two folders,
/// which holds every pair in memory until it ends (so a request runs it
/// for at most about [`FETCH_BUDGET`] bytes of copies at a time). Git lists
/// only the pairs that differ; `None` for a pair it takes for binary.
fn count_lines(tmp: &Path, git_dir: &Path) -> Result<HashMap<usize, Option<LineCounts>>, String> {
    // `--no-index` exits with 1 when the files differ, and also when it can't
    // read a file (then it says so on stderr: any stderr fails the call).
    // The user's attributes (`* -diff`) would make git print "-  -" for
    // text, which `--text` doesn't undo: no attributes file at all. Nor the
    // user's or the system's config: Git for Windows sets `core.autocrlf`
    // there, and git then warns on stderr for every file ("LF will be
    // replaced by CRLF"), which fails the call; `core.safecrlf=false` would
    // hide a line-ending-only change, `core.bigFileThreshold` can make text
    // binary. `--no-renames`: every copy has its pair, by name.
    let [a, b] = COPY_FOLDERS;
    let out = Git::new(tmp)
        .env("GIT_DIR", git_dir)
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "core.attributesFile=/dev/null", "diff"])
        .args(DIFF_FLAGS)
        .args(["--no-index", "--no-renames", "--numstat", "-z", "--", a, b])
        .success_codes(&[0, 1])
        .fail_on_stderr()
        .run()?;
    parse_numstat(&out)
}

/// Parses `git diff --no-index --numstat -z` of the folders `a` and `b`:
/// for each pair that differs, "<added>\t<removed>\t\0a/<n>\0b/<n>\0"
/// (`-` for both when git takes the pair for binary: no counts), by `n`.
fn parse_numstat(out: &[u8]) -> Result<HashMap<usize, Option<LineCounts>>, String> {
    let unexpected = || {
        format!(
            "unexpected git numstat output: {:?}",
            String::from_utf8_lossy(&out[..out.len().min(200)])
        )
    };
    let [a, b] = COPY_FOLDERS;
    let number = |field: &[u8], folder: &str| -> Option<usize> {
        let name = std::str::from_utf8(field).ok()?;
        let n = name.strip_prefix(folder)?.strip_prefix('/')?;
        // Only the names `write_copies` gives: no sign, no leading zero.
        (n == "0" || !n.starts_with('0')).then_some(())?;
        n.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        n.parse().ok()
    };
    let mut counts = HashMap::new();
    let mut fields = out.split(|b| *b == 0);
    while let Some(stats) = fields.next() {
        if stats.is_empty() {
            // Only after the last record, which ends with NUL.
            return match fields.next() {
                None => Ok(counts),
                Some(_) => Err(unexpected()),
            };
        }
        let stats = std::str::from_utf8(stats).map_err(|_| unexpected())?;
        let (Some(old), Some(new)) = (fields.next(), fields.next()) else {
            return Err(unexpected());
        };
        let found = match stats.split('\t').collect::<Vec<_>>()[..] {
            ["-", "-", ""] => None,
            [added, removed, ""] => match (added.parse(), removed.parse()) {
                (Ok(added), Ok(removed)) => Some(LineCounts { added, removed }),
                _ => return Err(unexpected()),
            },
            _ => return Err(unexpected()),
        };
        match (number(old, a), number(new, b)) {
            (Some(n), Some(m)) if n == m && !counts.contains_key(&n) => {
                counts.insert(n, found);
            }
            _ => return Err(unexpected()),
        }
    }
    // The last record didn't end with NUL: cut short.
    Err(unexpected())
}

/// The one rule for "binary": a NUL byte in the first 8000 bytes, the check
/// git itself makes. Git would also follow the repository's attributes
/// (`binary`, `-diff`), but those are the repository's to set: an agent
/// could mark its text changes binary to keep them out of the diff.
fn classify(bytes: Vec<u8>) -> FileContent {
    let size = bytes.len() as u64;
    if bytes[..bytes.len().min(BINARY_CHECK_BYTES)].contains(&0) {
        FileContent::Binary { size }
    } else {
        FileContent::Text {
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }
}

// ---------------------------------------------------------------------------
// Parsing and validation
// ---------------------------------------------------------------------------

fn split_nul(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split(|b| *b == 0).filter(|s| !s.is_empty())
}

/// Parses `git diff --raw -z --no-abbrev`: for each file a record
/// ":<old mode> <new mode> <old oid> <new oid> <status>", then its path (two
/// paths, old first, for a rename or copy), each ended by a NUL. Paths stay
/// the bytes git wrote.
///
/// A malformed tree (git never writes one, but a repository can hold one)
/// can list one path twice with different content: git then lists the file
/// twice, and the two rows would share an id, so a preview couldn't tell
/// which one it shows. That is an error.
fn parse_raw(out: &[u8]) -> Result<Vec<ChangedFile>, String> {
    let mut tokens = split_nul(out);
    let mut files = Vec::new();
    while let Some(record) = tokens.next() {
        let bad = || format!("unexpected git diff output: {:?}", label(record));
        let meta = std::str::from_utf8(record)
            .ok()
            .and_then(|r| r.strip_prefix(':'))
            .ok_or_else(bad)?;
        let fields: Vec<&str> = meta.split(' ').collect();
        let [old_mode, new_mode, old_oid, new_oid, status] = fields[..] else {
            return Err(bad());
        };
        if ![old_oid, new_oid].iter().all(|oid| is_oid(oid)) {
            return Err(bad());
        }
        let mut path = || {
            tokens
                .next()
                .map(<[u8]>::to_vec)
                .ok_or_else(|| format!("git diff: missing path after {status}"))
        };
        let (kind, old_path, path) = match status.chars().next() {
            Some('A') => (ChangeKind::Added, None, path()?),
            Some('M') => (ChangeKind::Modified, None, path()?),
            Some('D') => (ChangeKind::Deleted, None, path()?),
            Some('T') => (ChangeKind::TypeChanged, None, path()?),
            Some('R') => {
                let old = path()?;
                (ChangeKind::Renamed, Some(old), path()?)
            }
            Some('C') => {
                let old = path()?;
                (ChangeKind::Copied, Some(old), path()?)
            }
            _ => return Err(format!("unexpected git diff status: {status:?}")),
        };
        let blob = |mode: &str, oid: &str| Blob {
            mode: mode.to_owned(),
            oid: oid.to_owned(),
        };
        files.push(ChangedFile {
            kind,
            path,
            old_path,
            old: blob(old_mode, old_oid),
            new: blob(new_mode, new_oid),
        });
    }
    let mut ids = HashSet::new();
    if let Some(twice) = files.iter().find(|f| !ids.insert(f.id())) {
        return Err(format!(
            "{} is listed twice: the repository has duplicate tree entries (`git fsck` reports them)",
            label(&twice.path)
        ));
    }
    Ok(files)
}

/// A full object id as git writes it: lowercase hex, SHA-1 or SHA-256.
fn is_oid(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A revision from the UI: never empty or option-like.
fn check_rev(rev: &str) -> Result<(), String> {
    if rev.is_empty() || rev.starts_with('-') || rev.contains(['\0', '\n']) {
        return Err(format!("invalid revision: {rev:?}"));
    }
    Ok(())
}

/// True when every `/`-separated part of a git path is a name: none empty
/// (a leading, trailing or doubled `/`), `.` or `..`. Git never writes such
/// a path, but the repository's index file can hold one, and building a
/// path would quietly drop the extra parts (`a/`, `a//b` and `a/./b` all
/// become a path to `a` or `a/b`): another file than git's.
fn is_plain_git_path(path: &[u8]) -> bool {
    path.split(|b| *b == b'/')
        .all(|part| !matches!(part, b"" | b"." | b".."))
}

/// A path git would check out: plain (see [`is_plain_git_path`]), and no
/// `.git` part in any letter case.
fn is_checkout_path(path: &[u8]) -> bool {
    is_plain_git_path(path)
        && !path
            .split(|b| *b == b'/')
            .any(|part| part.eq_ignore_ascii_case(b".git"))
}

/// A relative path inside the repository: no `..`, no absolute path. (Git
/// paths never hold a NUL: git's output is split on it.)
fn is_safe_relative(path: &Path) -> bool {
    !path.as_os_str().is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Git mode of a regular file on disk, as `git status` sees it.
fn file_mode(stat: &Stat, tracked_mode: Option<&'static str>, checkout: Checkout) -> &'static str {
    // A symlink checked out as a plain file (`core.symlinks=false`).
    if !checkout.symlinks && tracked_mode == Some("120000") {
        return "120000";
    }
    if checkout.file_mode {
        return if stat.executable { "100755" } else { "100644" };
    }
    // Without a trusted executable bit (Windows, `core.fileMode=false`), git
    // keeps the index's mode; otherwise every committed script would look
    // modified.
    match tracked_mode {
        Some("100755") => "100755",
        _ => "100644",
    }
}

#[cfg(unix)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().replace('\\', "/").into_bytes()
}

#[cfg(test)]
mod tests;
