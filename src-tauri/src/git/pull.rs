//! The commits of a pull request (T320, PR tab): downloaded from GitHub when
//! the repository doesn't have them, into a folder of ClueDiff's own, and
//! compared there. The user's repository is never written to.
//!
//! **This is the only git call that may use the network.** It isn't made
//! with [`Git`](super::runner::Git), which always blocks it, and nothing
//! else can be asked of it ([`download`]):
//!
//! - **one address**, `https://github.com/<owner>/<name>.git`, from an owner
//!   and a name already checked (see `pulls.rs`); any other protocol is off
//!   (`GIT_ALLOW_PROTOCOL`), and a redirect isn't followed;
//! - **only commits named by id**, the ones GitHub's list gave: exactly what
//!   the list shows, even if someone pushes meanwhile. No branch name or
//!   other text of a stranger reaches the command;
//! - **only when one of them is missing**, and only when the user opens the
//!   pull request;
//! - **the repository's config is never read.** The download borrows the
//!   objects the repository has, so that only the missing ones travel, and
//!   for that git runs `for-each-ref` in the git folder it borrows from,
//!   with that folder's config. So it borrows from the private view (see
//!   [`super::view`]), never from the repository itself: an `include.path`
//!   there would be followed;
//! - **nothing of the user's git setup**: no config, no environment, no
//!   hooks, no tags, no submodules;
//! - **ClueDiff never sees the sign-in.** For github.com, git asks the
//!   user's own `gh` (`gh auth git-credential`), started by the path that
//!   was checked;
//! - a time limit, after which git and everything it started are killed, as
//!   they are when the app quits.
//!
//! What was downloaded is a stranger's: it is read like the repository's own
//! objects, by the hardened runner, and each file is hashed again before it
//! is shown (see `Comparison::read`).

use super::runner::{DEFAULT_TIMEOUT, Git, HARDENED_ENV, ensure_supported_git};
use super::temp::{PULL_PREFIX, TempDir, private_dir};
use super::view::View;
use super::{
    Commit, Comparison, Options, Request, Side, compare_in, is_oid, open, output_line,
    private_git_dir, request,
};
use crate::process::{Finished, finish};
use std::collections::HashSet;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// Most commits listed, the newest ones; [`Pulled::total`] counts them all.
const MOST_COMMITS: usize = 250;
/// Most bytes of git's messages read.
const MAX_MESSAGES: usize = 1024 * 1024;
/// Most characters of a message of git shown to the user.
const MAX_ERROR_CHARS: usize = 600;
const SHALLOW: &str = "this repository is a shallow clone: it doesn't have all the history this \
     pull request needs. Run `git fetch --unshallow` in it, then try again";
/// The `PATH` of the download: the system's, as for `gh`.
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// Where a download comes from.
#[derive(Debug, Clone)]
pub struct Remote {
    address: String,
    /// The only protocol git may use.
    protocol: &'static str,
    /// The user's `gh`, by its checked real path: what git asks for the
    /// sign-in to github.com.
    gh: Option<PathBuf>,
}

impl Remote {
    /// The repository `owner/name` on github.com, both already checked to
    /// hold only the characters GitHub allows.
    pub fn github(owner: &str, name: &str, gh: PathBuf) -> Self {
        Self {
            address: format!("https://github.com/{owner}/{name}.git"),
            protocol: "https",
            gh: Some(gh),
        }
    }

    /// Tests: a repository on this computer.
    #[cfg(test)]
    pub(super) fn local(address: String) -> Self {
        Self {
            address,
            protocol: "file",
            gh: None,
        }
    }
}

/// A pull request's commits, ready to compare.
pub struct Pulled {
    /// The private git folder that holds what was downloaded.
    folder: Arc<TempDir>,
    objects: PathBuf,
    /// Its newest commit.
    head: String,
    /// Where it split off from the branch it is to be merged into.
    split_off: String,
    /// Oldest first, at most [`MOST_COMMITS`], the newest ones.
    commits: Vec<Commit>,
    total: usize,
}

impl Pulled {
    /// The pull request that goes from `base` (a commit of the branch it is
    /// to be merged into) to `head`, in the repository that holds the folder
    /// `repo`; what is missing there comes from `from`. One request, with
    /// [`Request::Download`]'s limit; `stop` ends the download before.
    pub fn open(
        repo: &Path,
        from: &Remote,
        base: &str,
        head: &str,
        stop: &AtomicBool,
    ) -> Result<Self, String> {
        request::scoped(Request::Download, || {
            Self::get(repo, from, base, head, stop)
        })
    }

    /// [`open`](Self::open), inside its request.
    fn get(
        repo: &Path,
        from: &Remote,
        base: &str,
        head: &str,
        stop: &AtomicBool,
    ) -> Result<Self, String> {
        ensure_supported_git()?;
        for id in [base, head] {
            if !is_oid(id) {
                return Err(format!("unexpected commit id: {id:?}"));
            }
        }
        let (_, view) = open(repo)?;
        let folder = TempDir::new_in(&private_dir()?, PULL_PREFIX)
            .map_err(|e| format!("temporary folder: {e}"))?;
        let git_dir = private_git_dir(view.object_format(), folder.path(), "git")?;
        ignore_caches(&git_dir)?;
        // Where a shallow clone's history ends: without it git would take the
        // commits there for complete and fail on their parents.
        let shallow = view.copy_shallow(&git_dir)?;

        let missing = missing(&view, &[base, head])?;
        if !missing.is_empty() {
            download(&view, folder.path(), &git_dir, from, &missing, stop)?;
        }
        let objects = git_dir.join("objects");
        let git = || {
            Git::new(folder.path())
                .env("GIT_DIR", &git_dir)
                .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", view.objects_folder())
        };
        // Exit code 1: no common commit.
        let out = git()
            .args(["merge-base", base, head])
            .success_codes(&[0, 1])
            .run()?;
        let split_off = output_line(&out);
        if !is_oid(&split_off) {
            return Err(if shallow {
                SHALLOW.to_owned()
            } else {
                "this pull request has no commit in common with the branch it is to be merged into"
                    .to_owned()
            });
        }
        if shallow && is_cut(git(), &git_dir, base, head)? {
            return Err(SHALLOW.to_owned());
        }
        // Like GitHub's list: without the commits a merge brought in from the
        // base branch.
        let range = format!("{base}..{head}");
        let out = git().args(["rev-list", "--count", &range]).run()?;
        let counted = output_line(&out);
        let total = counted
            .parse()
            .map_err(|_| format!("unexpected git rev-list output: {counted:?}"))?;
        let mut commits = super::logged(git().args([
            "log",
            "--no-show-signature",
            "--topo-order",
            "-z",
            &format!("--max-count={MOST_COMMITS}"),
            super::LOG_FORMAT,
            "--end-of-options",
            &range,
            "--",
        ]))?;
        commits.reverse();
        Ok(Self {
            folder: Arc::new(folder),
            objects,
            head: head.to_owned(),
            split_off,
            commits,
            total,
        })
    }

    pub fn head(&self) -> &str {
        &self.head
    }

    pub fn split_off(&self) -> &str {
        &self.split_off
    }

    pub fn commits(&self) -> &[Commit] {
        &self.commits
    }

    /// How many commits the pull request has, listed or not.
    pub fn total(&self) -> usize {
        self.total
    }

    /// True once its folder no longer exists (another window's cleanup).
    pub fn is_gone(&self) -> bool {
        !self.objects.exists()
    }

    /// Tests: where the downloaded commits are.
    #[cfg(test)]
    pub(super) fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// What the pull request changes: all of it (from where it split off to
    /// its newest commit), or only its commit `commit`, compared with its
    /// first parent as in History. `repo` is the folder it was opened for.
    pub fn compare(&self, repo: &Path, commit: Option<&str>) -> Result<Comparison, String> {
        let (a, b) = match commit {
            None => (Some(&self.split_off), &self.head),
            Some(id) => {
                let commit = self
                    .commits
                    .iter()
                    .find(|c| c.id == id)
                    .ok_or_else(|| format!("{id:?} is not a commit of this pull request"))?;
                (commit.parents.first(), &commit.id)
            }
        };
        let a = a.map_or(Side::Empty, |rev| Side::Rev { rev: rev.clone() });
        let b = Side::Rev { rev: b.clone() };
        request::scoped(Request::Comparison, || {
            let (_, mut view) = open(repo)?;
            view.also_read(&self.objects, &self.folder)?;
            compare_in(view, &a, &b, [None, None], Options::default())
        })
    }
}

/// Turns off, for git in the private folder `git_dir`, the two files of the
/// borrowed object store it would otherwise trust. The view's own config
/// does so too (see `private_config` in [`super::view`]), but not for a git
/// that only borrows its objects.
fn ignore_caches(git_dir: &Path) -> Result<(), String> {
    std::fs::File::options()
        .append(true)
        .open(git_dir.join("config"))
        .and_then(|mut config| {
            config.write_all(b"[core]\n\tmultiPackIndex = false\n\tcommitGraph = false\n")
        })
        .map_err(|e| format!("temporary file: {e}"))
}

/// Whether the history of `base` or `head`, after where they split, reaches
/// a commit where a shallow clone cut it: there, commits are missing and
/// others look like first commits.
fn is_cut(git: Git, git_dir: &Path, base: &str, head: &str) -> Result<bool, String> {
    let out = git
        .args(["rev-list", "--max-parents=0", &format!("{base}...{head}")])
        .run()?;
    let cut = std::fs::read_to_string(git_dir.join("shallow"))
        .map_err(|e| format!("temporary file: {e}"))?;
    let cut: HashSet<&str> = cut.lines().collect();
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .any(|id| cut.contains(id)))
}

/// Which of the commits `ids` the repository doesn't have.
fn missing<'a>(view: &View, ids: &[&'a str]) -> Result<Vec<&'a str>, String> {
    let input: String = ids.iter().map(|id| format!("{id}\n")).collect();
    let out = view
        .git()
        .args(["cat-file", "--batch-check"])
        .stdin(input.into_bytes())
        .run()?;
    let out = String::from_utf8_lossy(&out);
    let answers: Vec<&str> = out.lines().collect();
    if answers.len() != ids.len() {
        return Err("unexpected git cat-file output".to_owned());
    }
    Ok(ids
        .iter()
        .zip(answers)
        .filter(|(id, answer)| !answer.starts_with(&format!("{id} commit ")))
        .map(|(id, _)| *id)
        .collect())
}

/// Downloads the commits `ids` from `from` into the private git folder
/// `git_dir` (in `folder`), with everything they need that the repository
/// seen through `view` doesn't have. See the module comment.
fn download(
    view: &View,
    folder: &Path,
    git_dir: &Path,
    from: &Remote,
    ids: &[&str],
    stop: &AtomicBool,
) -> Result<(), String> {
    // Elsewhere the view lets git read the repository's own object folder,
    // and the download would read the config next to it.
    if !cfg!(unix) {
        return Err("downloading commits isn't available on this system yet".to_owned());
    }
    let fallback = Instant::now() + DEFAULT_TIMEOUT;
    let deadline = request::deadline().unwrap_or(fallback);
    let mut cmd = command(view, folder, git_dir, from, deadline)?;
    for id in ids {
        cmd.arg(format!("+{id}:refs/cluediff/{id}"));
    }
    let limit = deadline.saturating_duration_since(Instant::now());
    let finished = finish(&mut cmd, "git fetch", limit, MAX_MESSAGES, stop)?;
    match finished.code {
        Some(0) => Ok(()),
        _ => Err(why(&finished)),
    }
}

/// The download's command, without the commits.
pub(super) fn command(
    view: &View,
    folder: &Path,
    git_dir: &Path,
    from: &Remote,
    deadline: Instant,
) -> Result<Command, String> {
    let mut hooks = OsString::from("core.hooksPath=");
    hooks.push(private_dir()?.join("no-hooks"));
    let mut cmd = Command::new(super::which::program(deadline)?);
    cmd.env_clear().env("PATH", PATH);
    // What `gh` needs to find its settings and the keychain.
    for name in ["HOME", "USER", "LOGNAME"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    for (key, value) in HARDENED_ENV {
        cmd.env(key, value);
    }
    cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ALLOW_PROTOCOL", from.protocol)
        .env("GIT_DIR", git_dir)
        .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", view.objects_folder())
        // For the `gh` git starts: only the sign-in (see `pulls.rs`).
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1")
        .env("GH_TELEMETRY", "false")
        .current_dir(folder)
        .args(["--no-pager", "--no-lazy-fetch", "--no-replace-objects"])
        .arg("-c")
        .arg(hooks)
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", "http.followRedirects=false"])
        // Kept as the one pack that comes. Git would unpack a small one, and
        // give each object it finds already there a new date: a file the
        // view shares with the repository (a hard link).
        .args(["-c", "fetch.unpackLimit=1"])
        // Git tells the server which commits it has, so that only the
        // others travel: those a remote has already, never the ids of the
        // user's unpublished ones.
        .args(["-c", "core.alternateRefsPrefixes=refs/remotes/"])
        // An empty one first: no other helper is asked.
        .args(["-c", "credential.helper="]);
    if let Some(gh) = &from.gh {
        cmd.arg("-c").arg(credential_helper(gh)?);
    }
    cmd.args([
        "fetch",
        "--quiet",
        "--no-tags",
        "--no-write-fetch-head",
        "--no-auto-maintenance",
        "--no-recurse-submodules",
        "--end-of-options",
    ])
    .arg(&from.address);
    Ok(cmd)
}

/// The setting that makes git ask `gh` for the sign-in, for github.com only.
/// Git runs it through a shell, so the path is quoted.
fn credential_helper(gh: &Path) -> Result<String, String> {
    let path = gh
        .to_str()
        .ok_or_else(|| format!("{}: not a path git can be given", gh.display()))?;
    Ok(format!(
        "credential.https://github.com.helper=!'{}' auth git-credential",
        path.replace('\'', r"'\''")
    ))
}

/// Why the download failed, from git's own words.
fn why(finished: &Finished) -> String {
    let said = String::from_utf8_lossy(&finished.stderr);
    let said = said.trim();
    let has = |signs: &[&str]| signs.iter().any(|sign| said.contains(sign));
    if has(&[
        "Could not resolve host",
        "Failed to connect",
        "Couldn't connect",
        "Could not connect",
        "timed out",
        "Connection reset",
    ]) {
        return "Couldn't reach GitHub. Check your connection, then try again.".to_owned();
    }
    if has(&[
        "Authentication failed",
        "could not read Username",
        "could not read Password",
        "Repository not found",
        "The requested URL returned error: 403",
    ]) {
        return "GitHub didn't let ClueDiff download the commits. Check that the account GitHub \
                CLI is signed in with can read this repository (`gh auth status`), then try again."
            .to_owned();
    }
    if has(&["not our ref", "couldn't find remote ref"]) {
        return "GitHub no longer has these commits. Press Refresh, then open the pull request \
                again."
            .to_owned();
    }
    match said {
        "" => "git ended without downloading the commits.".to_owned(),
        said => format!(
            "git fetch: {}",
            crate::pulls::shortened(said, MAX_ERROR_CHARS)
        ),
    }
}
