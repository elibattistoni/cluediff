//! Read-only access to git through the `git` command.
//!
//! Whylens never writes to a repository it inspects, and treats it as
//! untrusted. Every git call goes through the hardened runner in
//! [`runner`]; its module comment lists each protection and why.
//!
//! A comparison has two sides, A and B. Each is a revision (branch, commit)
//! or a worktree, including its uncommitted and untracked files (ignored
//! files are left out, like `git status`). A worktree is turned into a git
//! tree without touching the repository: its files are hashed, the objects
//! git doesn't already have go to a temporary object directory, and a
//! temporary index builds the tree there. Diffs then read the repository
//! plus that directory (as an alternate), so both sides are plain trees and
//! git's own rename detection works for every combination.
//!
//! Worktree files are read only if git lists them (tracked, or untracked
//! and not ignored), never through a symlink, never from a FIFO or device,
//! and only if the file opened is the one that was checked.

mod runner;
mod temp;

pub use runner::version;
pub use temp::remove_stale_snapshots;

use runner::{DIFF_FLAGS, Git, MAX_OUTPUT, ensure_supported_git};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use temp::{SNAPSHOT_PREFIX, TempDir, private_dir};

/// Timeout for hashing a whole worktree.
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(120);
/// Larger files are reported as too large instead of being returned.
pub const MAX_FILE_SIZE: u64 = 5 * 1024 * 1024;
/// Git's own binary check looks for a NUL byte in the first 8000 bytes.
const BINARY_CHECK_BYTES: usize = 8000;
const MAX_COMMITS: u32 = 1000;
/// Time allowed for checking all of a repository's listed worktrees (two
/// git calls each), so a repository listing thousands of fake ones can't
/// stall the app. Running out is an error, never a partial list.
const WORKTREE_CHECK_BUDGET: Duration = Duration::from_secs(30);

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
}

/// One side of a comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Side {
    /// A branch, tag or commit.
    Rev { rev: String },
    /// A worktree of the repository, with uncommitted and untracked files.
    Worktree { path: String },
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub kind: ChangeKind,
    /// Path in B (in A for a deleted file).
    pub path: String,
    /// Path in A, for renamed and copied files.
    pub old_path: Option<String>,
    pub binary: bool,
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
/// only point at another branch and are left out.
pub fn list_branches(repo: &Path) -> Result<Vec<Branch>, String> {
    ensure_supported_git()?;
    let out = Git::new(repo)
        .args([
            "for-each-ref",
            "--format=%(refname)%00%(objectname)%00%(HEAD)%00%(symref)",
            "refs/heads",
            "refs/remotes",
        ])
        .run()?;
    let mut branches = Vec::new();
    for line in String::from_utf8_lossy(&out).lines() {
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

/// The most recent commits reachable from `rev`, newest first.
pub fn list_commits(repo: &Path, rev: &str, limit: u32) -> Result<Vec<Commit>, String> {
    ensure_supported_git()?;
    check_rev(rev)?;
    let limit = limit.clamp(1, MAX_COMMITS);
    // NUL between fields and between commits: no field can contain a NUL,
    // so a control character in a name can't shift the fields.
    let out = Git::new(repo)
        .args([
            "log",
            "--no-show-signature",
            "-z",
            &format!("--max-count={limit}"),
            "--format=format:%H%x00%h%x00%an%x00%aI%x00%s",
            "--end-of-options",
            rev,
            "--",
        ])
        .run()?;
    if out.is_empty() {
        return Ok(Vec::new());
    }
    let fields: Vec<String> = out
        .split(|b| *b == 0)
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect();
    let (commits, rest) = fields.as_chunks::<5>();
    if !rest.is_empty() {
        return Err(format!(
            "unexpected git log output: {} fields",
            fields.len()
        ));
    }
    Ok(commits
        .iter()
        .map(|[id, short_id, author, date, summary]| Commit {
            id: id.clone(),
            short_id: short_id.clone(),
            author: author.clone(),
            date: date.clone(),
            summary: summary.clone(),
        })
        .collect())
}

/// The repository's worktrees, main worktree first. Bare and prunable
/// (missing) worktrees are left out, and so is any entry that isn't really
/// a worktree of this repository (see [`is_own_worktree`]).
pub fn list_worktrees(repo: &Path) -> Result<Vec<Worktree>, String> {
    ensure_supported_git()?;
    own_worktrees(repo, WORKTREE_CHECK_BUDGET)
}

/// [`list_worktrees`] with the time budget passed in.
fn own_worktrees(repo: &Path, budget: Duration) -> Result<Vec<Worktree>, String> {
    // One deadline from the start: listing included.
    let deadline = Instant::now() + budget;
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
    let listed = listed_worktrees(repo, deadline).map_err(past_deadline)?;
    let common = common_dir(repo, deadline).map_err(past_deadline)?;
    // `None` when the folder isn't inside a worktree (e.g. the `.git` folder):
    // then no worktree is marked as opened.
    let opened = top_level(repo, deadline).ok();
    let mut own = Vec::new();
    for wt in &listed {
        match is_own_worktree(&common, Path::new(&wt.path), deadline) {
            Some(true) => own.push(Worktree {
                opened: opened.as_deref().is_some_and(|top| {
                    canonicalize_by(Path::new(&wt.path), deadline).is_ok_and(|p| p == top)
                }),
                ..wt.clone()
            }),
            Some(false) => {}
            None => return Err(too_slow()),
        }
    }
    Ok(own)
}

/// What `git worktree list` says, unchecked: the repository's metadata can
/// list any folder.
fn listed_worktrees(repo: &Path, deadline: Instant) -> Result<Vec<Worktree>, String> {
    let out = Git::new(repo)
        .args(["worktree", "list", "--porcelain", "-z"])
        .deadline(deadline)
        .run()?;
    let mut worktrees = Vec::new();
    let mut current: Option<(Worktree, bool)> = None;
    let mut first = true;
    // Records are NUL-separated lines; an empty line ends a record.
    for line in out.split(|b| *b == 0) {
        let line = String::from_utf8_lossy(line);
        if line.is_empty() {
            if let Some((wt, false)) = current.take() {
                worktrees.push(wt);
            }
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((&line, ""));
        if key == "worktree" {
            current = Some((
                Worktree {
                    path: value.to_string(),
                    head: None,
                    branch: None,
                    main: first,
                    opened: false,
                },
                false,
            ));
            first = false;
            continue;
        }
        let Some((wt, skip)) = current.as_mut() else {
            continue;
        };
        match key {
            "HEAD" => wt.head = Some(value.to_string()).filter(|h| !is_null_oid(h)),
            "branch" => {
                wt.branch = Some(
                    value
                        .strip_prefix("refs/heads/")
                        .unwrap_or(value)
                        .to_string(),
                )
            }
            "bare" | "prunable" => *skip = true,
            _ => {}
        }
    }
    if let Some((wt, false)) = current {
        worktrees.push(wt);
    }
    Ok(worktrees)
}

fn is_null_oid(oid: &str) -> bool {
    !oid.is_empty() && oid.bytes().all(|b| b == b'0')
}

/// The repository's common git folder (shared by all its worktrees).
fn common_dir(dir: &Path, deadline: Instant) -> Result<PathBuf, String> {
    let out = Git::new(dir)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .deadline(deadline)
        .run()?;
    let path = output_line(&out);
    canonicalize_by(Path::new(&path), deadline).map_err(|e| format!("git folder {e}"))
}

/// A one-line git answer without git's line ending. Only that one newline
/// goes: a path can itself end with a newline.
fn output_line(out: &[u8]) -> String {
    let out = out.strip_suffix(b"\n").unwrap_or(out);
    String::from_utf8_lossy(out).into_owned()
}

/// The top folder of the worktree that holds `dir`, with symlinks resolved.
fn top_level(dir: &Path, deadline: Instant) -> Result<PathBuf, String> {
    let out = Git::new(dir)
        .args(["rev-parse", "--path-format=absolute", "--show-toplevel"])
        .deadline(deadline)
        .run()?;
    let path = output_line(&out);
    canonicalize_by(Path::new(&path), deadline).map_err(|e| format!("worktree folder {e}"))
}

/// `fs::canonicalize`, given up at `deadline`.
///
/// Resolving a path touches the disk outside git, so git's deadlines don't
/// cover it, and the repository's metadata can list any folder, e.g. one on
/// a network drive that doesn't answer. The work runs in a helper thread and
/// the caller stops waiting at the deadline. A blocked helper stays blocked
/// until the system call returns; it holds nothing but its own path.
fn canonicalize_by(path: &Path, deadline: Instant) -> Result<PathBuf, String> {
    let shown = path.display().to_string();
    let path = path.to_path_buf();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("whylens-canonicalize".into())
        .spawn(move || {
            // The receiver may have stopped waiting: nothing to tell then.
            let _ = tx.send(resolve_path(&path));
        })
        .map_err(|e| format!("{shown}: {e}"))?;
    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(result) => result.map_err(|e| format!("{shown}: {e}")),
        Err(_) => Err(format!("{shown}: took too long to resolve")),
    }
}

/// `fs::canonicalize`; in tests, slow for the paths in [`SLOW_PATHS`].
fn resolve_path(path: &Path) -> io::Result<PathBuf> {
    #[cfg(test)]
    if SLOW_PATHS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .any(|slow| slow == path)
    {
        std::thread::sleep(Duration::from_secs(10));
    }
    fs::canonicalize(path)
}

/// Paths that [`resolve_path`] resolves slowly, like a hung network drive.
#[cfg(test)]
static SLOW_PATHS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// True when git, run in `path`, sees `path` as its top folder and uses the
/// repository's git folder (`common`). A crafted repository can list
/// another project as one of its worktrees, or point `core.worktree`
/// elsewhere; both fail this check.
///
/// `None` when `deadline` passed before the answer was known: a check cut
/// short must not look like a rejection.
fn is_own_worktree(common: &Path, path: &Path, deadline: Instant) -> Option<bool> {
    let own = canonicalize_by(path, deadline).is_ok_and(|path| {
        top_level(&path, deadline).is_ok_and(|top| top == path)
            && common_dir(&path, deadline).is_ok_and(|c| c == common)
    });
    if !own && Instant::now() >= deadline {
        return None;
    }
    Some(own)
}

// ---------------------------------------------------------------------------
// Comparing
// ---------------------------------------------------------------------------

/// The files that differ between A and B, with git's rename detection.
pub fn changed_files(repo: &Path, a: &Side, b: &Side) -> Result<Vec<ChangedFile>, String> {
    ensure_supported_git()?;
    let a = resolve(repo, a)?;
    let b = resolve(repo, b)?;
    let alternates = alternates(&[&a, &b])?;
    let trees = [a.tree.as_str(), b.tree.as_str()];

    let name_status = diff(
        repo,
        &alternates,
        &[&["--name-status", "-z", "-M"][..], &trees].concat(),
    )?;
    let numstat = diff(
        repo,
        &alternates,
        &[&["--numstat", "-z", "-M"][..], &trees].concat(),
    )?;
    let binary = parse_numstat_binary(&numstat)?;

    let mut files = parse_name_status(&name_status)?;
    for file in &mut files {
        file.binary = binary.contains(&file.path);
    }
    Ok(files)
}

/// The old content (in A) and the new content (in B) of one changed file.
/// `old_path` is the path in A when the file was renamed or copied.
pub fn file_contents(
    repo: &Path,
    a: &Side,
    b: &Side,
    path: &str,
    old_path: Option<&str>,
) -> Result<FileContents, String> {
    ensure_supported_git()?;
    Ok(FileContents {
        old: read_file(repo, a, old_path.unwrap_or(path))?,
        new: read_file(repo, b, path)?,
    })
}

/// `git diff` with the hardened diff flags, reading extra object directories.
fn diff(repo: &Path, alternates: &Option<OsString>, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut git = Git::new(repo).arg("diff").args(DIFF_FLAGS).args(args);
    if let Some(alt) = alternates {
        git = git.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", alt);
    }
    git.run()
}

/// A side turned into a git tree. `snapshot` holds the temporary object
/// directory of a worktree side; it is deleted when this is dropped.
struct Resolved {
    tree: String,
    snapshot: Option<TempDir>,
}

impl Resolved {
    fn objects_dir(&self) -> Option<PathBuf> {
        self.snapshot
            .as_ref()
            .map(|dir| dir.path().join("git").join("objects"))
    }
}

fn resolve(repo: &Path, side: &Side) -> Result<Resolved, String> {
    match side {
        Side::Rev { rev } => {
            check_rev(rev)?;
            let out = Git::new(repo)
                .args(["rev-parse", "--verify", "--end-of-options"])
                .arg(format!("{rev}^{{tree}}"))
                .run()?;
            Ok(Resolved {
                tree: String::from_utf8_lossy(&out).trim().to_string(),
                snapshot: None,
            })
        }
        Side::Worktree { path } => {
            let worktree = find_worktree(repo, path)?;
            snapshot(&worktree)
        }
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

/// The canonical path of the worktree of `repo` at `path`. Rejects any
/// folder that isn't one of the repository's worktrees.
///
/// `path` comes from the page, so it must be exactly a path that
/// [`list_worktrees`] returned (the UI sends those back unchanged), and it is
/// matched as a string before anything touches the disk. Opening the page's
/// path first would tell the page which paths exist, and on Windows a
/// `\\server\share` path would make the system connect to that server.
fn find_worktree(repo: &Path, path: &str) -> Result<PathBuf, String> {
    let not_ours = || format!("{path} is not a worktree of this repository");
    // One deadline from the start: listing included.
    let deadline = Instant::now() + WORKTREE_CHECK_BUDGET;
    let listed = listed_worktrees(repo, deadline)?;
    let Some(listed) = listed.iter().find(|wt| wt.path == path) else {
        return Err(not_ours());
    };
    // From here on, only git's own listing is used, never the page's string.
    let wanted = match canonicalize_by(Path::new(&listed.path), deadline) {
        Ok(path) => path,
        Err(_) if Instant::now() >= deadline => {
            return Err(format!("checking worktree {path} took too long"));
        }
        Err(_) => return Err(not_ours()),
    };
    match is_own_worktree(&common_dir(repo, deadline)?, &wanted, deadline) {
        Some(true) => Ok(wanted),
        Some(false) => Err(not_ours()),
        None => Err(format!("checking worktree {path} took too long")),
    }
}

// ---------------------------------------------------------------------------
// Worktree snapshot
// ---------------------------------------------------------------------------

/// Where the content of one snapshot entry comes from.
enum Source {
    /// Already an object id: submodules and sparse (skip-worktree) entries.
    Oid(String),
    /// A regular file, hashed by git from its path.
    File,
    /// A symlink: its target, as git stores it.
    Bytes(Vec<u8>),
    /// A regular file whose name git's `--stdin-paths` would change (a
    /// newline or a carriage return in it): Whylens reads it itself, with
    /// the checks of `read_checked`, when hashing. Holds the metadata seen
    /// when the file was listed.
    Checked(fs::Metadata),
}

struct Entry {
    mode: &'static str,
    source: Source,
}

/// One line of `git ls-files -s -t`: "<tag> <mode> <oid> <stage>\t<path>".
struct IndexEntry<'a> {
    tag: &'a str,
    mode: &'a str,
    oid: &'a str,
    path: &'a str,
}

fn parse_index_entry(record: &str) -> Result<IndexEntry<'_>, String> {
    let bad = || format!("unexpected git ls-files output: {record:?}");
    let (meta, path) = record.split_once('\t').ok_or_else(bad)?;
    let fields: Vec<&str> = meta.split(' ').collect();
    let [tag, mode, oid, _stage] = fields[..] else {
        return Err(bad());
    };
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
/// `worktree` must be canonical.
fn snapshot(worktree: &Path) -> Result<Resolved, String> {
    let tmp = TempDir::new_in(&private_dir()?, SNAPSHOT_PREFIX)
        .map_err(|e| format!("temporary folder: {e}"))?;
    let format = Git::new(worktree)
        .args(["rev-parse", "--show-object-format"])
        .run()?;
    let git_dir = tmp.path().join("git");
    Git::new(tmp.path())
        .args(["init", "--bare", "--quiet", "--template="])
        .arg(format!("--object-format={}", output_line(&format)))
        .arg(&git_dir)
        .run()?;
    let objects = git_dir.join("objects");
    let index = tmp.path().join("index");

    let checkout = Checkout::of(worktree)?;
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut symlink_dirs: HashMap<PathBuf, bool> = HashMap::new();

    let cached = Git::new(worktree)
        .args(["ls-files", "-z", "-s", "-t"])
        .run()?;
    for record in split_nul(&cached) {
        let record = String::from_utf8_lossy(record);
        let entry = parse_index_entry(&record)?;
        if entries.contains_key(entry.path) {
            continue; // Unmerged paths have one entry per stage.
        }
        // Submodules and sparse entries: what the index says.
        if entry.mode == "160000" || entry.tag == "S" {
            let mode = if entry.mode == "160000" {
                "160000"
            } else {
                index_mode(entry.mode)
            };
            entries.insert(
                entry.path.to_string(),
                Entry {
                    mode,
                    source: Source::Oid(entry.oid.to_string()),
                },
            );
            continue;
        }
        add_from_disk(
            worktree,
            entry.path,
            Some(index_mode(entry.mode)),
            checkout,
            &mut entries,
            &mut symlink_dirs,
        )?;
    }

    // Untracked files, without ignored ones. Nested repositories show up as
    // "dir/" and are left out.
    let others = Git::new(worktree)
        .args(["ls-files", "-z", "--others", "--exclude-standard"])
        .run()?;
    for path in split_nul(&others) {
        let path = String::from_utf8_lossy(path);
        if path.ends_with('/') || entries.contains_key(path.as_ref()) {
            continue;
        }
        add_from_disk(
            worktree,
            &path,
            None,
            checkout,
            &mut entries,
            &mut symlink_dirs,
        )?;
    }

    let oids = hash_entries(worktree, &objects, &entries)?;

    // Build the tree in a temporary index and object directory.
    let mut info = Vec::new();
    for (path, entry) in &entries {
        let oid = &oids[path];
        info.extend_from_slice(format!("{} {oid}\t{path}", entry.mode).as_bytes());
        info.push(0);
    }
    // In the private git folder only: the repository's config is not read.
    Git::new(tmp.path())
        .args(["update-index", "-z", "--index-info"])
        .env("GIT_DIR", &git_dir)
        .env("GIT_INDEX_FILE", &index)
        .stdin(info)
        .timeout(SNAPSHOT_TIMEOUT)
        .run()?;
    // `--missing-ok`: blobs the repository already has aren't in the
    // private folder, and git must not look for them in (and touch) the
    // repository's object store while writing.
    let tree = Git::new(tmp.path())
        .args(["write-tree", "--missing-ok"])
        .env("GIT_DIR", &git_dir)
        .env("GIT_INDEX_FILE", &index)
        .run()?;

    Ok(Resolved {
        tree: String::from_utf8_lossy(&tree).trim().to_string(),
        snapshot: Some(tmp),
    })
}

/// How the worktree's checkout stores what the file system may not support,
/// from the repository's config. `git status` reads the same settings.
#[derive(Clone, Copy)]
struct Checkout {
    /// `core.fileMode`: the executable bit on disk counts. When false, a
    /// tracked file keeps the index's mode and a new one is not executable.
    file_mode: bool,
    /// `core.symlinks`: when false, git checks a symlink out as a plain file
    /// holding its target, and still counts it as a symlink.
    symlinks: bool,
}

impl Checkout {
    fn of(worktree: &Path) -> Result<Self, String> {
        Ok(Self {
            // No executable bit to trust on Windows.
            file_mode: cfg!(unix) && config_bool(worktree, "core.fileMode", true)?,
            symlinks: config_bool(worktree, "core.symlinks", true)?,
        })
    }
}

/// A boolean setting of the repository's config, as git reads it.
fn config_bool(dir: &Path, key: &str, default: bool) -> Result<bool, String> {
    let out = Git::new(dir)
        .args(["config", "--type=bool", "--default"])
        .arg(default.to_string())
        .args(["--get", key])
        .run()?;
    match output_line(&out).as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("unexpected git config value for {key}: {other:?}")),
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
/// worktree) are skipped. `tracked_mode` is the index's mode, if tracked.
fn add_from_disk(
    worktree: &Path,
    path: &str,
    tracked_mode: Option<&'static str>,
    checkout: Checkout,
    entries: &mut BTreeMap<String, Entry>,
    symlink_dirs: &mut HashMap<PathBuf, bool>,
) -> Result<(), String> {
    if !is_safe_relative(path) || has_symlink_parent(worktree, path, symlink_dirs) {
        return Ok(());
    }
    let full = worktree.join(path);
    let meta = match fs::symlink_metadata(&full) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{path}: {e}")),
    };
    let entry = if meta.file_type().is_symlink() {
        let target = fs::read_link(&full).map_err(|e| format!("{path}: {e}"))?;
        Entry {
            mode: "120000",
            source: Source::Bytes(path_bytes(&target)),
        }
    } else if meta.is_file() {
        let mode = file_mode(&meta, tracked_mode, checkout);
        let source = if path.contains(['\n', '\r']) {
            Source::Checked(meta)
        } else {
            Source::File
        };
        Entry { mode, source }
    } else {
        return Ok(());
    };
    entries.insert(path.to_string(), entry);
    Ok(())
}

/// Object ids for every entry. Content the repository doesn't have yet is
/// written to the temporary object directory, never to the repository.
fn hash_entries(
    worktree: &Path,
    objects: &Path,
    entries: &BTreeMap<String, Entry>,
) -> Result<HashMap<String, String>, String> {
    let mut oids = HashMap::new();

    // Regular files: hash without writing, ask which objects are missing,
    // then write only those to the temporary directory.
    let files: Vec<&String> = entries
        .iter()
        .filter(|(_, e)| matches!(e.source, Source::File))
        .map(|(p, _)| p)
        .collect();
    if !files.is_empty() {
        let hashed = hash_paths(worktree, None, &files)?;
        let stdin = hashed.iter().fold(String::new(), |s, oid| s + oid + "\n");
        let check = Git::new(worktree)
            .args(["cat-file", "--batch-check"])
            .stdin(stdin.into_bytes())
            .timeout(SNAPSHOT_TIMEOUT)
            .run()?;
        let missing: HashSet<&str> = std::str::from_utf8(&check)
            .map_err(|e| format!("unexpected git cat-file output: {e}"))?
            .lines()
            .filter_map(|l| l.strip_suffix(" missing"))
            .collect();
        let to_write: Vec<&String> = files
            .iter()
            .zip(&hashed)
            .filter(|(_, oid)| missing.contains(oid.as_str()))
            .map(|(p, _)| *p)
            .collect();
        for (path, oid) in files.iter().zip(&hashed) {
            oids.insert((*path).clone(), oid.clone());
        }
        if !to_write.is_empty() {
            // The file may have changed since the first hash; keep what was written.
            let written = hash_paths(worktree, Some(objects), &to_write)?;
            for (path, oid) in to_write.iter().zip(written) {
                oids.insert((*path).clone(), oid);
            }
        }
    }

    // One at a time: at most one such file is in memory.
    for (path, entry) in entries {
        let bytes = match &entry.source {
            Source::File => continue,
            Source::Oid(oid) => {
                oids.insert(path.clone(), oid.clone());
                continue;
            }
            Source::Bytes(bytes) => bytes.clone(),
            Source::Checked(meta) => {
                let bytes = read_checked(worktree, &worktree.join(path), meta, MAX_OUTPUT as u64)?;
                if bytes.len() > MAX_OUTPUT {
                    return Err(format!("{path}: larger than {MAX_OUTPUT} bytes"));
                }
                bytes
            }
        };
        let out = Git::new(worktree)
            .args(["hash-object", "-w", "--no-filters", "--stdin"])
            .env("GIT_OBJECT_DIRECTORY", objects)
            .stdin(bytes)
            .run()?;
        oids.insert(path.clone(), output_line(&out));
    }
    Ok(oids)
}

/// `git hash-object --no-filters` on many paths: no clean filters run.
/// With `write_to`, objects are written there instead of the repository.
///
/// Each path is sent as `./<path>`: git's `--stdin-paths` unquotes a line
/// that starts with `"`, which would let a file named `"../x"` make git
/// read `../x`, outside the worktree. Paths with a newline or a carriage
/// return (which git would also change) never get here: see [`Source`].
fn hash_paths(
    worktree: &Path,
    write_to: Option<&Path>,
    paths: &[&String],
) -> Result<Vec<String>, String> {
    let stdin = paths.iter().fold(String::new(), |s, p| s + "./" + p + "\n");
    let mut git = Git::new(worktree).args(["hash-object", "--no-filters", "--stdin-paths"]);
    if let Some(objects) = write_to {
        git = git.arg("-w").env("GIT_OBJECT_DIRECTORY", objects);
    }
    let out = git
        .stdin(stdin.into_bytes())
        .timeout(SNAPSHOT_TIMEOUT)
        .run()?;
    let oids: Vec<String> = String::from_utf8_lossy(&out)
        .lines()
        .map(str::to_string)
        .collect();
    if oids.len() != paths.len() {
        return Err(format!(
            "git hash-object returned {} ids for {} files",
            oids.len(),
            paths.len()
        ));
    }
    Ok(oids)
}

// ---------------------------------------------------------------------------
// Reading files
// ---------------------------------------------------------------------------

fn read_file(repo: &Path, side: &Side, path: &str) -> Result<FileContent, String> {
    if !is_safe_relative(path) {
        return Err(format!("invalid path: {path:?}"));
    }
    match side {
        Side::Rev { rev } => read_file_at_rev(repo, rev, path),
        Side::Worktree { path: wt } => read_file_in_worktree(&find_worktree(repo, wt)?, path),
    }
}

fn read_file_at_rev(repo: &Path, rev: &str, path: &str) -> Result<FileContent, String> {
    check_rev(rev)?;
    // "<mode> <type> <oid> <size>\t<path>"
    let out = Git::new(repo)
        .args([
            "ls-tree",
            "-l",
            "-z",
            "--full-tree",
            "--end-of-options",
            rev,
            "--",
            path,
        ])
        .run()?;
    let Some(record) = split_nul(&out).next() else {
        return Ok(FileContent::Missing);
    };
    let record = String::from_utf8_lossy(record);
    let Some((meta, found)) = record.split_once('\t') else {
        return Err(format!("unexpected git ls-tree output: {record:?}"));
    };
    if found != path {
        return Ok(FileContent::Missing);
    }
    let fields: Vec<&str> = meta.split_whitespace().collect();
    let [_mode, kind, oid, size] = fields[..] else {
        return Err(format!("unexpected git ls-tree output: {record:?}"));
    };
    match kind {
        "blob" => {}
        "commit" => return Ok(submodule(oid)),
        _ => return Ok(FileContent::Missing),
    }
    // Git can't size an object it doesn't have (e.g. in a partial clone);
    // Whylens never downloads it.
    let size: u64 = size.parse().map_err(|_| not_available(path))?;
    read_blob(repo, oid, Some(size))
}

fn not_available(path: &str) -> String {
    format!(
        "{path}: the content isn't available locally (partial clone?); Whylens doesn't download it"
    )
}

/// A blob's content; `size` is looked up when not known yet.
fn read_blob(dir: &Path, oid: &str, size: Option<u64>) -> Result<FileContent, String> {
    let size = match size {
        Some(size) => size,
        None => {
            let out = Git::new(dir).args(["cat-file", "-s", oid]).run()?;
            String::from_utf8_lossy(&out)
                .trim()
                .parse()
                .map_err(|_| format!("unexpected git cat-file size for {oid}"))?
        }
    };
    if size > MAX_FILE_SIZE {
        return Ok(FileContent::TooLarge { size });
    }
    let bytes = Git::new(dir).args(["cat-file", "blob", oid]).run()?;
    Ok(classify(bytes))
}

/// How a submodule shows on both sides: the commit it points to.
fn submodule(oid: &str) -> FileContent {
    FileContent::Text {
        text: format!("Subproject commit {oid}\n"),
    }
}

/// A worktree file, read the same way the snapshot reads it, so the list
/// and the preview agree.
fn read_file_in_worktree(worktree: &Path, path: &str) -> Result<FileContent, String> {
    let cached = Git::new(worktree)
        .args(["ls-files", "-z", "-s", "-t", "--", path])
        .run()?;
    let mut tracked = None;
    for record in split_nul(&cached) {
        let record = String::from_utf8_lossy(record);
        let entry = parse_index_entry(&record)?;
        if entry.path == path {
            tracked = Some((
                entry.tag.to_string(),
                entry.mode.to_string(),
                entry.oid.to_string(),
            ));
            break;
        }
    }
    match &tracked {
        Some((_, mode, oid)) if mode == "160000" => return Ok(submodule(oid)),
        // Sparse checkout: not on disk, the index has the content.
        Some((tag, _, oid)) if tag == "S" => return read_blob(worktree, oid, None),
        Some(_) => {}
        None => {
            // Untracked: only if not ignored. An ignored file (e.g. `.env`)
            // is missing on this side and never read.
            let others = Git::new(worktree)
                .args([
                    "ls-files",
                    "-z",
                    "--others",
                    "--exclude-standard",
                    "--",
                    path,
                ])
                .run()?;
            if !split_nul(&others).any(|p| p == path.as_bytes()) {
                return Ok(FileContent::Missing);
            }
        }
    }
    if has_symlink_parent(worktree, path, &mut HashMap::new()) {
        return Ok(FileContent::Missing);
    }
    let full = worktree.join(path);
    let meta = match fs::symlink_metadata(&full) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(FileContent::Missing),
        Err(e) => return Err(format!("{path}: {e}")),
    };
    if meta.file_type().is_symlink() {
        let target = fs::read_link(&full).map_err(|e| format!("{path}: {e}"))?;
        return Ok(classify(path_bytes(&target)));
    }
    if !meta.is_file() {
        return Ok(FileContent::Missing);
    }
    let bytes = read_checked(worktree, &full, &meta, MAX_FILE_SIZE)?;
    if bytes.len() as u64 > MAX_FILE_SIZE {
        return Ok(FileContent::TooLarge {
            size: meta.len().max(bytes.len() as u64),
        });
    }
    Ok(classify(bytes))
}

/// Reads at most `cap + 1` bytes of the regular file at `full`, which
/// `checked` (from `symlink_metadata`) described. Between that check and
/// the read, a running agent could swap the file. So the file is opened
/// without following a symlink and without blocking on a FIFO, and must be
/// the same regular file, still inside `worktree` (canonical).
fn read_checked(
    worktree: &Path,
    full: &Path,
    checked: &fs::Metadata,
    cap: u64,
) -> Result<Vec<u8>, String> {
    let changed = || format!("{} changed while being read; try again", full.display());
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(full).map_err(|_| changed())?;
    let opened = file.metadata().map_err(|_| changed())?;
    if !opened.is_file() || !same_file(&opened, checked) {
        return Err(changed());
    }
    // A parent folder swapped for a symlink would put the file elsewhere.
    let canonical = fs::canonicalize(full).map_err(|_| changed())?;
    let still_here = canonical.starts_with(worktree)
        && fs::metadata(&canonical).is_ok_and(|m| same_file(&m, &opened));
    if !still_here {
        return Err(changed());
    }
    let mut bytes = Vec::new();
    file.take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", full.display()))?;
    Ok(bytes)
}

#[cfg(unix)]
fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

/// Without file ids in std on Windows, compare what is available.
#[cfg(not(unix))]
fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    a.len() == b.len() && a.modified().ok() == b.modified().ok()
}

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

fn parse_name_status(out: &[u8]) -> Result<Vec<ChangedFile>, String> {
    let mut tokens = split_nul(out).map(|t| String::from_utf8_lossy(t).into_owned());
    let mut files = Vec::new();
    while let Some(status) = tokens.next() {
        let mut path = || {
            tokens
                .next()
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
        files.push(ChangedFile {
            kind,
            path,
            old_path,
            binary: false,
        });
    }
    Ok(files)
}

/// Paths (in B) that git counts as binary: numstat shows "-\t-".
fn parse_numstat_binary(out: &[u8]) -> Result<HashSet<String>, String> {
    let mut tokens = split_nul(out).map(|t| String::from_utf8_lossy(t).into_owned());
    let mut binary = HashSet::new();
    while let Some(token) = tokens.next() {
        let mut fields = token.splitn(3, '\t');
        let (Some(added), Some(_deleted), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("unexpected git diff --numstat output: {token:?}"));
        };
        let path = if path.is_empty() {
            // Rename: the old and new paths follow as their own tokens.
            tokens.next();
            tokens
                .next()
                .ok_or("git diff --numstat: missing renamed path")?
        } else {
            path.to_string()
        };
        if added == "-" {
            binary.insert(path);
        }
    }
    Ok(binary)
}

/// A revision from the UI: never empty or option-like.
fn check_rev(rev: &str) -> Result<(), String> {
    if rev.is_empty() || rev.starts_with('-') || rev.contains(['\0', '\n']) {
        return Err(format!("invalid revision: {rev:?}"));
    }
    Ok(())
}

/// A relative path inside the repository: no `..`, no absolute path.
fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\0')
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// True when a directory on the way to `path` is a symlink, i.e. the file
/// would be read from outside the worktree.
fn has_symlink_parent(worktree: &Path, path: &str, cache: &mut HashMap<PathBuf, bool>) -> bool {
    let mut dir = worktree.to_path_buf();
    let parents: Vec<_> = Path::new(path).components().collect();
    for component in &parents[..parents.len().saturating_sub(1)] {
        dir.push(component);
        let is_link = *cache.entry(dir.clone()).or_insert_with(|| {
            fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink())
        });
        if is_link {
            return true;
        }
    }
    false
}

/// Git mode of a regular file on disk, as `git status` sees it.
fn file_mode(
    meta: &fs::Metadata,
    tracked_mode: Option<&'static str>,
    checkout: Checkout,
) -> &'static str {
    // A symlink checked out as a plain file (`core.symlinks=false`).
    if !checkout.symlinks && tracked_mode == Some("120000") {
        return "120000";
    }
    if checkout.file_mode {
        return if is_executable(meta) {
            "100755"
        } else {
            "100644"
        };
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
fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &fs::Metadata) -> bool {
    false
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
