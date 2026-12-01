//! Read-only access to git through the `git` command.
//!
//! Whylens never writes to a repository it inspects. Some git commands that
//! look read-only are not, and a repository's own config can make git run
//! programs. So every git call goes through [`Git`], a hardened runner that:
//!
//! - stops "read" commands from rewriting `.git/index`
//!   (`GIT_OPTIONAL_LOCKS=0`, `diff.autoRefreshIndex=false`,
//!   `core.untrackedCache=false`, `core.splitIndex=false`);
//! - stops repo config from running programs (`core.fsmonitor=false`,
//!   `log.showSignature=false`, and `--no-ext-diff --no-textconv` on every
//!   diff; worktree files are hashed with `--no-filters`, so clean filters
//!   never run);
//! - never fetches (`GIT_NO_LAZY_FETCH=1` for partial clones,
//!   `GIT_TERMINAL_PROMPT=0`);
//! - ignores `GIT_*` variables inherited from the environment;
//! - kills git after a timeout, so a stalled git can't hang the app.
//!
//! A comparison has two sides, A and B. Each is a revision (branch, commit)
//! or a worktree, including its uncommitted and untracked files. A worktree
//! is turned into a git tree without touching the repository: its files are
//! hashed, the objects git doesn't already have go to a temporary object
//! directory, and a temporary index builds the tree there. Diffs then read
//! the repository plus that directory (as an alternate), so both sides are
//! plain trees and git's own rename detection works for every combination.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Timeout for one ordinary git call.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout for hashing a whole worktree.
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(120);
/// Larger files are reported as too large instead of being returned.
pub const MAX_FILE_SIZE: u64 = 5 * 1024 * 1024;
/// Git's own binary check looks for a NUL byte in the first 8000 bytes.
const BINARY_CHECK_BYTES: usize = 8000;
const MAX_COMMITS: u32 = 1000;
/// Name prefix of the temporary folders that hold worktree snapshots.
const SNAPSHOT_PREFIX: &str = "whylens-snapshot";
/// A snapshot folder older than this is a leftover: a snapshot lives only
/// for one comparison (seconds), so a running comparison is never touched.
const STALE_SNAPSHOT_AGE: Duration = Duration::from_secs(60 * 60);

/// `-c` settings passed to every git call. They override every config file.
const HARDENED_CONFIG: &[&str] = &[
    "core.fsmonitor=false",
    "diff.autoRefreshIndex=false",
    "core.untrackedCache=false",
    "core.splitIndex=false",
    "log.showSignature=false",
    "core.quotePath=false",
];

/// Environment set on every git call, after removing all inherited `GIT_*`.
const HARDENED_ENV: &[(&str, &str)] = &[
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_LITERAL_PATHSPECS", "1"),
    ("GIT_PAGER", "cat"),
];

/// Flags added to every `git diff`: no external diff tool, no textconv.
const DIFF_FLAGS: &[&str] = &["--no-ext-diff", "--no-textconv", "--no-color"];

// ---------------------------------------------------------------------------
// Hardened runner
// ---------------------------------------------------------------------------

/// One hardened git call. Every git command in Whylens goes through this.
pub(crate) struct Git {
    dir: PathBuf,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    stdin: Option<Vec<u8>>,
    timeout: Duration,
}

impl Git {
    /// A git call that runs in `dir` (`git -C <dir>`).
    pub(crate) fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            args: Vec::new(),
            env: Vec::new(),
            stdin: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub(crate) fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    pub(crate) fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }

    pub(crate) fn env(mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.env
            .push((key.as_ref().to_owned(), value.as_ref().to_owned()));
        self
    }

    pub(crate) fn stdin(mut self, data: Vec<u8>) -> Self {
        self.stdin = Some(data);
        self
    }

    pub(crate) fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new("git");
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(&key);
            }
        }
        for (key, value) in HARDENED_ENV {
            cmd.env(key, value);
        }
        for (key, value) in &self.env {
            cmd.env(key, value);
        }
        cmd.arg("-C").arg(&self.dir);
        for setting in HARDENED_CONFIG {
            cmd.arg("-c").arg(setting);
        }
        cmd.args(&self.args);
        cmd
    }

    /// Name of the git subcommand, for error messages.
    fn name(&self) -> String {
        self.args
            .first()
            .map(|a| a.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Runs git and returns its stdout. Fails on a non-zero exit or timeout.
    pub(crate) fn run(self) -> Result<Vec<u8>, String> {
        let name = self.name();
        let mut cmd = self.command();
        cmd.stdin(if self.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| format!("could not run git: {e}"))?;

        // Pipes are drained in threads so git never blocks on a full pipe.
        if let (Some(data), Some(mut pipe)) = (self.stdin, child.stdin.take()) {
            thread::spawn(move || {
                // Git may exit before reading everything; that's not an error here.
                let _ = pipe.write_all(&data);
            });
        }
        let stdout = read_in_thread(child.stdout.take());
        let stderr = read_in_thread(child.stderr.take());

        let deadline = Instant::now() + self.timeout;
        let mut pause = Duration::from_millis(1);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(e) => return Err(format!("git {name}: {e}")),
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                // The reader threads aren't joined: a grandchild may still
                // hold the pipes open.
                return Err(format!(
                    "git {name} timed out after {}s",
                    self.timeout.as_secs_f32()
                ));
            }
            thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(50));
        };

        let stdout = stdout.join().unwrap_or_default();
        let stderr = stderr.join().unwrap_or_default();
        if !status.success() {
            return Err(format!(
                "git {name} failed: {}",
                String::from_utf8_lossy(&stderr).trim()
            ));
        }
        Ok(stdout)
    }
}

fn read_in_thread<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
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

/// Returns the output of `git --version`, e.g. `git version 2.50.1`.
pub fn version() -> Result<String, String> {
    let out = Git::new(".").arg("--version").run()?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

// ---------------------------------------------------------------------------
// Types shared with the UI
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    /// Short name, e.g. `main` or `origin/main`.
    pub name: String,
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

/// Local and remote-tracking branches.
pub fn list_branches(repo: &Path) -> Result<Vec<Branch>, String> {
    let out = Git::new(repo)
        .args([
            "for-each-ref",
            "--format=%(refname)%00%(objectname)%00%(HEAD)",
            "refs/heads",
            "refs/remotes",
        ])
        .run()?;
    let mut branches = Vec::new();
    for line in String::from_utf8_lossy(&out).lines() {
        let mut fields = line.split('\0');
        let (Some(refname), Some(commit), Some(head)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (name, remote) = if let Some(name) = refname.strip_prefix("refs/heads/") {
            (name, false)
        } else if let Some(name) = refname.strip_prefix("refs/remotes/") {
            (name, true)
        } else {
            continue;
        };
        // `origin/HEAD` only points at another remote branch.
        if remote && name.ends_with("/HEAD") {
            continue;
        }
        branches.push(Branch {
            name: name.to_string(),
            commit: commit.to_string(),
            remote,
            current: head == "*",
        });
    }
    Ok(branches)
}

/// The most recent commits reachable from `rev`, newest first.
pub fn list_commits(repo: &Path, rev: &str, limit: u32) -> Result<Vec<Commit>, String> {
    check_rev(rev)?;
    let limit = limit.clamp(1, MAX_COMMITS);
    let out = Git::new(repo)
        .args([
            "log",
            "--no-show-signature",
            "-z",
            &format!("--max-count={limit}"),
            "--format=%H%x1f%h%x1f%an%x1f%aI%x1f%s",
            "--end-of-options",
            rev,
            "--",
        ])
        .run()?;
    let mut commits = Vec::new();
    for record in split_nul(&out) {
        let record = String::from_utf8_lossy(record);
        let fields: Vec<&str> = record.splitn(5, '\x1f').collect();
        let [id, short_id, author, date, summary] = fields[..] else {
            return Err(format!("unexpected git log output: {record:?}"));
        };
        commits.push(Commit {
            id: id.to_string(),
            short_id: short_id.to_string(),
            author: author.to_string(),
            date: date.to_string(),
            summary: summary.to_string(),
        });
    }
    Ok(commits)
}

/// The repository's worktrees, main worktree first. Bare and prunable
/// (missing) worktrees are left out.
pub fn list_worktrees(repo: &Path) -> Result<Vec<Worktree>, String> {
    let out = Git::new(repo)
        .args(["worktree", "list", "--porcelain", "-z"])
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

// ---------------------------------------------------------------------------
// Comparing
// ---------------------------------------------------------------------------

/// The files that differ between A and B, with git's rename detection.
pub fn changed_files(repo: &Path, a: &Side, b: &Side) -> Result<Vec<ChangedFile>, String> {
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
    Ok(FileContents {
        old: read_file(repo, a, old_path.unwrap_or(path))?,
        new: read_file(repo, b, path)?,
    })
}

/// A side turned into a git tree. `snapshot` holds the temporary object
/// directory of a worktree side; it is deleted when this is dropped.
struct Resolved {
    tree: String,
    snapshot: Option<TempDir>,
}

impl Resolved {
    fn objects_dir(&self) -> Option<PathBuf> {
        self.snapshot.as_ref().map(|dir| dir.path().join("objects"))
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
fn find_worktree(repo: &Path, path: &str) -> Result<PathBuf, String> {
    let wanted = fs::canonicalize(path).map_err(|e| format!("worktree {path}: {e}"))?;
    for wt in list_worktrees(repo)? {
        if fs::canonicalize(&wt.path).is_ok_and(|p| p == wanted) {
            return Ok(wanted);
        }
    }
    Err(format!("{path} is not a worktree of this repository"))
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
    /// Content hashed from bytes: symlink targets, and files whose path
    /// can't go through `--stdin-paths` (it contains a newline).
    Bytes(Vec<u8>),
}

struct Entry {
    mode: &'static str,
    source: Source,
}

/// Turns a worktree's files (tracked, staged, modified, untracked; not
/// ignored) into a git tree without writing to the repository.
fn snapshot(worktree: &Path) -> Result<Resolved, String> {
    let tmp = TempDir::new(SNAPSHOT_PREFIX).map_err(|e| format!("temporary folder: {e}"))?;
    let objects = tmp.path().join("objects");
    fs::create_dir(&objects).map_err(|e| format!("temporary folder: {e}"))?;
    let index = tmp.path().join("index");

    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut symlink_dirs: HashMap<PathBuf, bool> = HashMap::new();

    // Tracked files: "<tag> <mode> <oid> <stage>\t<path>".
    let cached = Git::new(worktree)
        .args(["ls-files", "-z", "-s", "-t"])
        .run()?;
    for record in split_nul(&cached) {
        let record = String::from_utf8_lossy(record);
        let Some((meta, path)) = record.split_once('\t') else {
            continue;
        };
        if entries.contains_key(path) {
            continue; // Unmerged paths have one entry per stage.
        }
        let fields: Vec<&str> = meta.split(' ').collect();
        let [tag, mode, oid, _stage] = fields[..] else {
            return Err(format!("unexpected git ls-files output: {record:?}"));
        };
        if mode == "160000" || tag == "S" {
            let mode = if mode == "160000" {
                "160000"
            } else {
                index_mode(mode)
            };
            entries.insert(
                path.to_string(),
                Entry {
                    mode,
                    source: Source::Oid(oid.to_string()),
                },
            );
            continue;
        }
        add_from_disk(
            worktree,
            path,
            Some(index_mode(mode)),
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
        add_from_disk(worktree, &path, None, &mut entries, &mut symlink_dirs)?;
    }

    let oids = hash_entries(worktree, &objects, &entries)?;

    // Build the tree in a temporary index and object directory.
    let mut info = Vec::new();
    for (path, entry) in &entries {
        let oid = &oids[path];
        info.extend_from_slice(format!("{} {oid}\t{path}", entry.mode).as_bytes());
        info.push(0);
    }
    Git::new(worktree)
        .args(["update-index", "-z", "--index-info"])
        .env("GIT_INDEX_FILE", &index)
        .env("GIT_OBJECT_DIRECTORY", &objects)
        .stdin(info)
        .timeout(SNAPSHOT_TIMEOUT)
        .run()?;
    // `--missing-ok`: blobs the repository already has aren't in the
    // temporary directory, and git must not look for them in (and touch)
    // the repository's object store while writing.
    let tree = Git::new(worktree)
        .args(["write-tree", "--missing-ok"])
        .env("GIT_INDEX_FILE", &index)
        .env("GIT_OBJECT_DIRECTORY", &objects)
        .run()?;

    Ok(Resolved {
        tree: String::from_utf8_lossy(&tree).trim().to_string(),
        snapshot: Some(tmp),
    })
}

fn index_mode(mode: &str) -> &'static str {
    match mode {
        "100755" => "100755",
        "120000" => "120000",
        _ => "100644",
    }
}

/// Adds the file at `path` as it is on disk. Deleted files, directories and
/// files under a symlinked directory (outside the worktree) are skipped.
/// `tracked_mode` is the file's mode in the index, for a tracked file.
fn add_from_disk(
    worktree: &Path,
    path: &str,
    tracked_mode: Option<&'static str>,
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
        let mode = file_mode(&meta, tracked_mode);
        let source = if path.contains('\n') {
            Source::Bytes(fs::read(&full).map_err(|e| format!("{path}: {e}"))?)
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

    for (path, entry) in entries {
        match &entry.source {
            Source::File => {}
            Source::Oid(oid) => {
                oids.insert(path.clone(), oid.clone());
            }
            Source::Bytes(bytes) => {
                let out = Git::new(worktree)
                    .args(["hash-object", "-w", "--no-filters", "--stdin"])
                    .env("GIT_OBJECT_DIRECTORY", objects)
                    .stdin(bytes.clone())
                    .run()?;
                oids.insert(
                    path.clone(),
                    String::from_utf8_lossy(&out).trim().to_string(),
                );
            }
        }
    }
    Ok(oids)
}

/// `git hash-object --no-filters` on many paths: no clean filters run.
/// With `write_to`, objects are written there instead of the repository.
fn hash_paths(
    worktree: &Path,
    write_to: Option<&Path>,
    paths: &[&String],
) -> Result<Vec<String>, String> {
    let stdin = paths.iter().fold(String::new(), |s, p| s + p + "\n");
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
        "commit" => {
            return Ok(FileContent::Text {
                text: format!("Subproject commit {oid}\n"),
            });
        }
        _ => return Ok(FileContent::Missing),
    }
    let size: u64 = size
        .parse()
        .map_err(|_| format!("unexpected git ls-tree size: {size:?}"))?;
    if size > MAX_FILE_SIZE {
        return Ok(FileContent::TooLarge { size });
    }
    let bytes = Git::new(repo).args(["cat-file", "blob", oid]).run()?;
    Ok(classify(bytes))
}

fn read_file_in_worktree(worktree: &Path, path: &str) -> Result<FileContent, String> {
    // Only files Whylens would list: tracked or untracked. Anything else,
    // e.g. an ignored `.env`, is missing on this side and never read.
    let listed = Git::new(worktree)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            path,
        ])
        .run()?;
    if !split_nul(&listed).any(|p| p == path.as_bytes()) {
        return Ok(FileContent::Missing);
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
    if meta.len() > MAX_FILE_SIZE {
        return Ok(FileContent::TooLarge { size: meta.len() });
    }
    let bytes = fs::read(&full).map_err(|e| format!("{path}: {e}"))?;
    Ok(classify(bytes))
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

/// Git mode of a regular file on disk: executable or not.
#[cfg(unix)]
fn file_mode(meta: &fs::Metadata, _tracked_mode: Option<&'static str>) -> &'static str {
    use std::os::unix::fs::PermissionsExt;
    if meta.permissions().mode() & 0o111 != 0 {
        "100755"
    } else {
        "100644"
    }
}

/// Without an executable bit on disk (Windows), keep the index's mode, as
/// git does with `core.fileMode=false`; otherwise every committed script
/// would look modified.
#[cfg(not(unix))]
fn file_mode(_meta: &fs::Metadata, tracked_mode: Option<&'static str>) -> &'static str {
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

// ---------------------------------------------------------------------------
// Temporary directory
// ---------------------------------------------------------------------------

/// A private temporary directory, deleted on drop.
pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new(prefix: &str) -> io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        for _ in 0..100 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("{prefix}-{}-{nanos}-{n}", std::process::id()));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("could not create a temporary directory"))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Deletes snapshot folders left behind in the system temp folder, e.g. by
/// a crash or a force quit in the middle of a comparison (then `Drop` never
/// runs). Called once at app start; returns how many folders were deleted.
/// Not every OS cleans its temp folder (Windows doesn't), so the app does.
pub fn remove_stale_snapshots() -> usize {
    remove_stale_dirs(
        &std::env::temp_dir(),
        SNAPSHOT_PREFIX,
        STALE_SNAPSHOT_AGE,
        SystemTime::now(),
    )
}

/// Deletes the folders in `base` named `<prefix>-…` that are older than
/// `max_age` at `now`. Symlinks and files are left alone, and folders that
/// can't be deleted (e.g. another user's, in a shared `/tmp`) are skipped.
fn remove_stale_dirs(base: &Path, prefix: &str, max_age: Duration, now: SystemTime) -> usize {
    let Ok(entries) = fs::read_dir(base) else {
        return 0;
    };
    let prefix = format!("{prefix}-");
    let mut removed = 0;
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(&prefix) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let stale = meta
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > max_age);
        if meta.is_dir() && stale && fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests;
