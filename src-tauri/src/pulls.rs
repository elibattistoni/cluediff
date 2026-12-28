//! The PR tab (T320): the pull requests of a repository on GitHub, asked through the user's own GitHub CLI (`gh`), what one of them changes
//! (its commits, downloaded by [`crate::git::Pulled`] when the repository
//! doesn't have them), and opening one of them in the browser.
//!
//! - **ClueDiff never handles the sign-in.** `gh` makes the request with the
//!   token it keeps itself: the token isn't read, passed on, logged or saved
//!   here, and the page never hears of it.
//! - **Only when the user asks.** The page calls [`Pulls::list`] when the
//!   open or the closed ones are shown and on Refresh, and
//!   [`Pulls::open_commits`] when a pull request is opened, never on its own
//!   while files change.
//! - **The repository is untrusted.** Its config names its remotes, so an
//!   agent can point them anywhere. Only a plain owner and name on
//!   github.com is taken from an address ([`GitHubRepo::parse`]), and `gh`
//!   gets nothing else from the repository: it runs in an empty private
//!   folder, with arguments ClueDiff writes. The tab names the repository
//!   the list is from. The worst a changed remote can do is to list another
//!   repository's pull requests, read-only.
//! - **Reading only.** The one command run here is `gh pr list`; git asks
//!   `gh auth git-credential` for the sign-in when it downloads.
//! - **The page names a pull request by its number and newest commit.** It
//!   opens only what a list kept here has, as GitHub gave it; the commit
//!   says which list, when a Refresh found newer ones meanwhile.
//! - **The program is checked** like git and the agents: only a `gh` nobody
//!   else on the computer could replace, started by its real path (see
//!   [`crate::program::look`]), with a fixed environment, a time limit and
//!   an output cap.
//!
//! Titles, names and descriptions are other people's text: the page shows
//! them as text only. "Ask why" about a whole pull request sends its title and
//! description, from what is kept here (see [`OpenedPull::compare`]).

use crate::git::{ASK_PREFIX, Pulled, Remote, TempDir, private_dir};
use crate::git::{Commit, Comparison, PullText};
use crate::process::{Finished, finish};
use crate::program::{Found, look};
use crate::repos::{CLOSED, RepoId};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long `gh` may take to answer.
const LIMIT: Duration = Duration::from_secs(30);
/// Most bytes read from `gh`: GitHub allows a description of 64 Ki
/// characters, and there are up to [`MOST_OPEN`] of them.
const MAX_OUTPUT: usize = 32 * 1024 * 1024;
/// Most pull requests in a list: see [`Which::most`].
const MOST_OPEN: usize = 100;
/// Enough for a look at what was merged lately (Elisa's choice, CD-436).
const MOST_CLOSED: usize = 30;
/// The `PATH` of `gh`: the system's, as for git and the agents.
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
/// Where `gh` may be, before the `PATH`: an app started from Finder doesn't
/// get the folders a shell profile adds.
const PLACES: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];
/// `gh`'s exit code when it isn't signed in (`gh help exit-codes`).
const NOT_SIGNED_IN: i32 = 4;
/// Most characters of a message of `gh` shown to the user.
const MAX_ERROR_CHARS: usize = 600;

/// Most pull requests kept open per tab, the last ones opened.
const KEPT_OPEN: usize = 3;

/// What is asked of each pull request: the fields of [`Listed`].
const FIELDS: &str = "number,title,author,state,isDraft,baseRefName,headRefName,headRefOid,baseRefOid,isCrossRepository,updatedAt,body";

/// A repository on github.com.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubRepo {
    owner: String,
    name: String,
}

impl GitHubRepo {
    /// The repository a remote's address leads to, if it is one on
    /// github.com: `https://github.com/owner/name.git`,
    /// `git@github.com:owner/name.git` or `ssh://git@github.com/owner/name`.
    /// A user name or password in the address is left out. Owner and name
    /// hold only the characters GitHub allows, so neither can be read as an
    /// option, another host or another page.
    pub fn parse(address: &str) -> Option<Self> {
        let path = match address.split_once("://") {
            Some((scheme, rest)) => {
                let (host, path) = rest.split_once('/')?;
                let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
                let known = match scheme.to_ascii_lowercase().as_str() {
                    "https" | "http" | "git" => is_host(host, &["github.com", "www.github.com"]),
                    "ssh" | "git+ssh" => {
                        is_host(host, &["github.com", "github.com:22", "ssh.github.com:443"])
                    }
                    _ => false,
                };
                known.then_some(path)?
            }
            // `user@host:path`, as ssh and git write it.
            None => {
                let (host, path) = address.split_once(':')?;
                let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
                is_host(host, &["github.com"]).then_some(path)?
            }
        };
        let path = path.trim_matches('/');
        let (owner, name) = path.split_once('/')?;
        let name = name.strip_suffix(".git").unwrap_or(name);
        let owner_ok = (1..=100).contains(&owner.len())
            && !owner.starts_with('-')
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        let name_ok = (1..=100).contains(&name.len())
            && !matches!(name, "." | "..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
        (owner_ok && name_ok).then(|| Self {
            owner: owner.to_owned(),
            name: name.to_owned(),
        })
    }

    /// The repository whose pull requests the tab lists: the remote
    /// `upstream` (in a fork, where the pull requests are), else `origin`,
    /// else the first one on github.com.
    fn of(remotes: &[(String, String)]) -> Option<Self> {
        let named = |wanted: &str| {
            remotes
                .iter()
                .filter(|(name, _)| name == wanted)
                .find_map(|(_, address)| Self::parse(address))
        };
        named("upstream")
            .or_else(|| named("origin"))
            .or_else(|| remotes.iter().find_map(|(_, address)| Self::parse(address)))
    }

    /// `owner/name`, for display.
    fn label(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    fn pull_request_address(&self, number: u32) -> String {
        format!(
            "https://github.com/{}/{}/pull/{number}",
            self.owner, self.name
        )
    }
}

fn is_host(host: &str, known: &[&str]) -> bool {
    known.iter().any(|k| host.eq_ignore_ascii_case(k))
}

/// What the PR tab shows. A failure that isn't one of these (no network,
/// no access) is an error instead.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PullRequests {
    /// No remote of the repository is on github.com.
    NotOnGithub,
    /// There is no `gh` to ask, and why.
    NoCli { error: String },
    /// `gh` isn't signed in to github.com (or its sign-in has expired).
    SignedOut,
    Listed {
        /// `owner/name` on github.com.
        github: String,
        /// The ones asked for, newest first.
        pulls: Vec<PullRequest>,
        /// There are more than those listed (see [`Which::most`]).
        more: bool,
    },
}

/// Which pull requests to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Which {
    /// Drafts included.
    Open,
    /// Merged, and closed without merging.
    Closed,
}

impl Which {
    /// `gh pr list`'s `--state`: its "closed" holds the merged ones too.
    fn state(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }

    /// Most of them listed. One more is asked for, to know whether there
    /// are more.
    fn most(self) -> usize {
        match self {
            Self::Open => MOST_OPEN,
            Self::Closed => MOST_CLOSED,
        }
    }

    /// `gh pr list`'s `--search`, for another order than the newest first:
    /// among the last 30 created, one merged today after months would be
    /// missing.
    fn search(self) -> Option<&'static str> {
        match self {
            Self::Open => None,
            Self::Closed => Some("sort:updated-desc"),
        }
    }
}

/// Whether a pull request is open, as GitHub says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "UPPERCASE"))]
pub enum State {
    Open,
    Merged,
    /// Closed without merging.
    Closed,
}

/// One pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    number: u32,
    title: String,
    /// The author's GitHub name; `null` for a deleted account.
    author: Option<String>,
    state: State,
    draft: bool,
    /// The branch it is to be merged into.
    base: String,
    /// The branch it comes from.
    head: String,
    /// The page sends them back to open it.
    ends: Ends,
    /// Which of the titles and descriptions listed with these commits this
    /// one has: sent back too, so that "ask why" sends the one on screen.
    version: usize,
    /// It comes from a fork.
    from_fork: bool,
    /// When it last changed, ISO 8601.
    updated: String,
    /// The description, in Markdown.
    body: String,
}

/// The two commits a pull request's changes are read from, as GitHub's list
/// gave them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ends {
    /// A commit of the branch it is to be merged into: the newest one there
    /// when the pull request last changed.
    base: String,
    /// Its newest commit.
    head: String,
}

/// A pull request of a list, as the page names it to open it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ListedPull {
    number: u32,
    ends: Ends,
    version: usize,
}

/// One pull request as `gh pr list --json` writes it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    number: u32,
    title: String,
    author: Option<Author>,
    state: State,
    is_draft: bool,
    base_ref_name: String,
    head_ref_name: String,
    head_ref_oid: String,
    base_ref_oid: String,
    is_cross_repository: bool,
    updated_at: String,
    body: String,
}

#[derive(Deserialize)]
struct Author {
    #[serde(default)]
    login: String,
}

impl From<Listed> for PullRequest {
    fn from(listed: Listed) -> Self {
        Self {
            number: listed.number,
            title: listed.title,
            author: listed
                .author
                .map(|author| author.login)
                .filter(|login| !login.is_empty()),
            state: listed.state,
            draft: listed.is_draft,
            base: listed.base_ref_name,
            head: listed.head_ref_name,
            ends: Ends {
                base: listed.base_ref_oid,
                head: listed.head_ref_oid,
            },
            // Given by `remember`.
            version: 0,
            from_fork: listed.is_cross_repository,
            updated: listed.updated_at,
            body: listed.body,
        }
    }
}

/// Opaque handle for a pull request opened by [`Pulls::open_commits`], e.g.
/// `"pull-1"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PullId(String);

/// The commits of a pull request, as the page gets them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullCommits {
    /// Names the pull request as opened, with exactly these commits.
    pull: PullId,
    /// Its newest commit.
    head: String,
    /// The commit where it split off from the branch it is to be merged into.
    split_off: String,
    /// Oldest first.
    commits: Vec<Commit>,
    /// How many it has: more than `commits` holds when there are very many,
    /// and then those are the newest.
    total: usize,
}

/// A repository a tab has listed, and its pull requests by number and
/// commits, from every answer: the page may still show an earlier one.
struct Known {
    github: GitHubRepo,
    /// With every title and description they were listed with, for "ask
    /// why": the place of each is its [`PullRequest::version`]. Never
    /// replaced, as answers come in any order and the page may show any.
    pulls: HashMap<(u32, Ends), Vec<PullText>>,
}

/// The GitHub repositories each open tab has listed. Usually one; another
/// when the remote changed since. The page opens only what is here, and
/// says which repository its list is from: answers can come in any order,
/// so the last one here may not be the one on screen.
#[derive(Default)]
pub struct Pulls {
    listed: Mutex<HashMap<RepoId, Vec<Known>>>,
    opened: Mutex<Opened>,
    /// Set when the app quits: what runs is stopped (see [`quit`](Self::quit)).
    quitting: AtomicBool,
    /// How many requests run, with a process or a folder of their own.
    running: AtomicUsize,
}

/// Counts a request as running until it is dropped.
struct Running<'a>(&'a AtomicUsize);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The pull requests opened last, oldest first: in the order they were asked
/// for, as downloads end in any order.
#[derive(Default)]
struct Opened {
    kept: VecDeque<Open>,
    last: u64,
}

struct Open {
    /// When it was last asked for.
    ticket: u64,
    id: PullId,
    repo: RepoId,
    ends: Ends,
    pulled: Arc<Pulled>,
    /// Its title and description, as the page shows them: they stay these.
    /// Edited since, it is kept as another one, with the same `pulled`.
    text: PullText,
}

/// A pull request the page has opened (see [`Pulls::opened_as`]).
pub struct OpenedPull {
    pulled: Arc<Pulled>,
    text: PullText,
}

impl OpenedPull {
    /// What it changes, or only its commit `commit` (see
    /// [`Pulled::compare`]). An ask about the whole of it sends its title and
    /// description: kept here, so the page can't put other text in their place.
    pub fn compare(&self, repo: &Path, commit: Option<&str>) -> Result<Comparison, String> {
        let comparison = self.pulled.compare(repo, commit)?;
        Ok(match commit {
            None => comparison.of_pull(self.text.clone()),
            Some(_) => comparison,
        })
    }
}

impl Opened {
    fn insert(&mut self, open: Open) {
        let at = self.kept.partition_point(|kept| kept.ticket < open.ticket);
        self.kept.insert(at, open);
    }
}

impl Open {
    /// Whether the tab `repo` opened it, with the commits `ends`, and they
    /// are still there.
    fn has(&self, repo: &RepoId, ends: &Ends) -> bool {
        self.repo == *repo && self.ends == *ends && !self.pulled.is_gone()
    }

    fn commits(&self) -> PullCommits {
        PullCommits {
            pull: self.id.clone(),
            head: self.pulled.head().to_owned(),
            split_off: self.pulled.split_off().to_owned(),
            commits: self.pulled.commits().to_vec(),
            total: self.pulled.total(),
        }
    }
}

impl Pulls {
    /// The pull requests of the repository in the folder `path`, the tab
    /// `repo`: the open or the closed ones. Takes up to [`LIMIT`], on the
    /// network: run it on a blocking thread. `open` says whether the tab is
    /// still open (see [`remember`](Self::remember)).
    pub fn list(
        &self,
        repo: RepoId,
        path: &Path,
        which: Which,
        open: impl FnOnce(&RepoId) -> bool,
    ) -> Result<PullRequests, String> {
        let _running = self.run()?;
        let remotes = crate::git::remotes(path)?;
        let Some(github) = GitHubRepo::of(&remotes) else {
            return Ok(PullRequests::NotOnGithub);
        };
        let gh = match find() {
            Ok(gh) => gh,
            Err(error) => return Ok(PullRequests::NoCli { error }),
        };
        let mut answer = list_with(&gh, &github, which, &self.quitting)?;
        if let PullRequests::Listed { pulls, .. } = &mut answer {
            self.remember(repo, github, pulls, open)?;
        }
        Ok(answer)
    }

    /// Keeps what a list gave, and sets each one's `version`, if the tab is
    /// still open: `open` is asked under the lock [`forget`](Self::forget)
    /// takes after the tab closes, so nothing stays for a closed one.
    fn remember(
        &self,
        repo: RepoId,
        github: GitHubRepo,
        pulls: &mut [PullRequest],
        open: impl FnOnce(&RepoId) -> bool,
    ) -> Result<(), String> {
        let mut listed = self.lock();
        if !open(&repo) {
            return Err(CLOSED.to_owned());
        }
        let listed = listed.entry(repo).or_default();
        let at = match listed.iter().position(|known| known.github == github) {
            Some(at) => at,
            None => {
                listed.push(Known {
                    github,
                    pulls: HashMap::new(),
                });
                listed.len() - 1
            }
        };
        for pull in pulls {
            let text = PullText::new(&pull.title, &pull.body);
            let key = (pull.number, pull.ends.clone());
            let texts = listed[at].pulls.entry(key).or_default();
            pull.version = texts.iter().position(|t| *t == text).unwrap_or_else(|| {
                texts.push(text);
                texts.len() - 1
            });
        }
        Ok(())
    }

    /// The commits of the pull request `listed` of `github` (as for
    /// [`open`](Self::open)), as a list gave it, for the tab
    /// `repo` with the folder `path`, kept for [`opened_as`](Self::opened_as). What
    /// the repository doesn't have is downloaded: up to
    /// [`Request::Download`](crate::git::Request)'s limit, on the network.
    /// `open` says whether the tab is still open (see [`keep`](Self::keep)).
    pub fn open_commits(
        &self,
        path: &Path,
        repo: RepoId,
        github: &str,
        listed: ListedPull,
        open: impl FnOnce(&RepoId) -> bool,
    ) -> Result<PullCommits, String> {
        // Until its folder is kept or deleted.
        let _running = self.run()?;
        let (from, text) = self.listed_in(&repo, github, &listed)?;
        let ends = listed.ends;
        let ticket = self.start();
        // Opened before, with no new commits since: nothing to ask again.
        if let Some(commits) = self.opened_before(ticket, &repo, &ends, &text) {
            return Ok(commits);
        }
        // The same commits, with an edited description or of another one.
        let pulled = match self.downloaded(&repo, &ends) {
            Some(pulled) => pulled,
            None => {
                let remote = Remote::github(&from.owner, &from.name, find()?);
                let stop = &self.quitting;
                Arc::new(Pulled::open(path, &remote, &ends.base, &ends.head, stop)?)
            }
        };
        self.keep(ticket, repo, ends, pulled, text, open)
    }

    /// Counts a request as running, unless the app is quitting. Counted
    /// first: [`quit`](Self::quit) waits for it, or it sees the quit here.
    fn run(&self) -> Result<Running<'_>, String> {
        self.running.fetch_add(1, Ordering::SeqCst);
        let running = Running(&self.running);
        if self.quitting.load(Ordering::SeqCst) {
            return Err(QUITTING.to_owned());
        }
        Ok(running)
    }

    /// Call when a pull request is asked for, before downloading it.
    fn start(&self) -> u64 {
        let mut opened = self.opened();
        opened.last += 1;
        opened.last
    }

    /// The pull request the tab `repo` has kept for `ends` with the title and
    /// description `text`, now its last opened one.
    fn opened_before(
        &self,
        ticket: u64,
        repo: &RepoId,
        ends: &Ends,
        text: &PullText,
    ) -> Option<PullCommits> {
        let mut opened = self.opened();
        let at = opened
            .kept
            .iter()
            .position(|o| o.has(repo, ends) && o.text == *text)?;
        let mut found = opened.kept.remove(at)?;
        let commits = found.commits();
        // A later request may have been here first.
        found.ticket = found.ticket.max(ticket);
        opened.insert(found);
        Some(commits)
    }

    /// The commits between `ends`, if a pull request the tab `repo` has kept
    /// has the same.
    fn downloaded(&self, repo: &RepoId, ends: &Ends) -> Option<Arc<Pulled>> {
        let opened = self.opened();
        let same = opened.kept.iter().find(|open| open.has(repo, ends))?;
        Some(Arc::clone(&same.pulled))
    }

    /// The repository `github`, if a list of the tab `repo` gave its pull
    /// request `pull`, and the title and description it had there.
    fn listed_in(
        &self,
        repo: &RepoId,
        github: &str,
        pull: &ListedPull,
    ) -> Result<(GitHubRepo, PullText), String> {
        let listed = self.lock();
        listed
            .get(repo)
            .and_then(|listed| listed.iter().find(|known| known.github.label() == github))
            .and_then(|known| {
                let texts = known.pulls.get(&(pull.number, pull.ends.clone()))?;
                Some((known.github.clone(), texts.get(pull.version)?.clone()))
            })
            .ok_or_else(|| NOT_LISTED.to_owned())
    }

    /// Keeps `pulled`, asked for with `ticket` for the tab `repo`, if that is
    /// still open (`open`, asked under the lock [`forget`](Self::forget) takes
    /// after the tab closes) and the app isn't quitting, and returns what the page gets. The pull request asked
    /// for longest ago in that tab makes room: this one, if it took longer
    /// than the ones asked for since.
    fn keep(
        &self,
        ticket: u64,
        repo: RepoId,
        ends: Ends,
        pulled: Arc<Pulled>,
        text: PullText,
        open: impl FnOnce(&RepoId) -> bool,
    ) -> Result<PullCommits, String> {
        // Dropped (and its folder deleted) after the lock is free.
        let mut _dropped = None;
        let mut opened = self.opened();
        if !open(&repo) {
            return Err(CLOSED.to_owned());
        }
        // Under the lock `quit` empties it with: nothing comes in after.
        if self.quitting.load(Ordering::SeqCst) {
            return Err(QUITTING.to_owned());
        }
        let kept = Open {
            ticket,
            id: PullId(format!("pull-{ticket}")),
            repo: repo.clone(),
            ends,
            pulled,
            text,
        };
        let answer = kept.commits();
        opened.insert(kept);
        let of_tab = |open: &Open| open.repo == repo;
        if opened.kept.iter().filter(|kept| of_tab(kept)).count() > KEPT_OPEN
            && let Some(oldest) = opened.kept.iter().position(of_tab)
        {
            _dropped = opened.kept.remove(oldest);
        }
        drop(opened);
        Ok(answer)
    }

    /// The pull request the tab `repo` opened as `pull`.
    pub fn opened_as(&self, repo: &RepoId, pull: &PullId) -> Result<OpenedPull, String> {
        self.opened()
            .kept
            .iter()
            .find(|open| open.id == *pull && open.repo == *repo)
            .map(|open| OpenedPull {
                pulled: Arc::clone(&open.pulled),
                text: open.text.clone(),
            })
            .ok_or_else(|| "this pull request is no longer open; open it again".to_owned())
    }

    /// Opens pull request `number` of `github` (`owner/name`, as a list of
    /// the tab `repo` named it) in the browser. The address is built here,
    /// and only for a repository that tab has listed.
    pub fn open(&self, repo: &RepoId, github: &str, number: u32) -> Result<(), String> {
        let address = self.address(repo, github, number)?;
        crate::guide::open_address("the pull request", &address)
    }

    fn address(&self, repo: &RepoId, github: &str, number: u32) -> Result<String, String> {
        self.lock()
            .get(repo)
            .and_then(|listed| listed.iter().find(|known| known.github.label() == github))
            .map(|known| known.github.pull_request_address(number))
            .ok_or_else(|| NOT_LISTED.to_owned())
    }

    /// Forgets the tab `repo`, once it is closed, and deletes what was
    /// downloaded for it.
    pub fn forget(&self, repo: &RepoId) {
        self.lock().remove(repo);
        let mut opened = self.opened();
        let (closed, kept) = std::mem::take(&mut opened.kept)
            .into_iter()
            .partition::<VecDeque<_>, _>(|open| open.repo == *repo);
        opened.kept = kept;
        drop(opened);
        drop(closed);
    }

    /// When the app quits: stops what runs (a program outlives the app that
    /// started it) and deletes everything downloaded. Waits for that, a
    /// second at most.
    pub fn quit(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        let limit = Instant::now() + Duration::from_secs(1);
        while self.running.load(Ordering::SeqCst) > 0 && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(5));
        }
        let kept = std::mem::take(&mut self.opened().kept);
        drop(kept);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<RepoId, Vec<Known>>> {
        self.listed.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn opened(&self) -> MutexGuard<'_, Opened> {
        self.opened.lock().unwrap_or_else(|e| e.into_inner())
    }
}

const QUITTING: &str = "ClueDiff is quitting";
const NOT_LISTED: &str = "press Refresh to list the pull requests first";

/// The user's `gh`, by its real path, or why there is none to start.
fn find() -> Result<PathBuf, String> {
    find_in(&candidates(std::env::var_os("PATH")))
}

/// Where `gh` may be, in order: [`PLACES`], then each absolute folder of
/// `path`.
fn candidates(path: Option<OsString>) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = PLACES.iter().map(|dir| Path::new(dir).join("gh")).collect();
    if let Some(path) = path {
        places.extend(
            std::env::split_paths(&path)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join("gh")),
        );
    }
    places
}

fn find_in(places: &[PathBuf]) -> Result<PathBuf, String> {
    let mut unguarded = None;
    for place in places {
        match look(place) {
            Found::Program(program) => return Ok(program),
            Found::Unguarded(why) => {
                unguarded.get_or_insert((place, why));
            }
            Found::Nothing => {}
        }
    }
    Err(match unguarded {
        Some((place, why)) => format!(
            "ClueDiff doesn't start the GitHub CLI at {}: someone else on this computer could \
             replace it, because {why}.",
            place.display()
        ),
        None => "GitHub CLI not found.".to_owned(),
    })
}

/// Asks `gh` for the pull requests of `github`. A search finds none, without
/// an error, in a repository that was renamed or that the user can't see:
/// then they are asked for without it.
fn list_with(
    gh: &Path,
    github: &GitHubRepo,
    which: Which,
    stop: &AtomicBool,
) -> Result<PullRequests, String> {
    if let Some(search) = which.search() {
        let found = ask(gh, github, which, Some(search), stop)?;
        if !matches!(&found, PullRequests::Listed { pulls, .. } if pulls.is_empty()) {
            return Ok(found);
        }
    }
    ask(gh, github, which, None, stop)
}

/// One request of `gh`, for [`list_with`].
fn ask(
    gh: &Path,
    github: &GitHubRepo,
    which: Which,
    search: Option<&str>,
    stop: &AtomicBool,
) -> Result<PullRequests, String> {
    // Empty and private, deleted afterwards: no repository to read there.
    let folder = TempDir::new_in(&private_dir()?, ASK_PREFIX)
        .map_err(|e| format!("temporary folder: {e}"))?;
    let mut cmd = Command::new(gh);
    cmd.args(["pr", "list", "--state", which.state(), "--json", FIELDS])
        .arg(format!("--limit={}", which.most() + 1))
        // With the host, or `gh` could take another one from its settings.
        .arg(format!("--repo=github.com/{}", github.label()))
        .args(search.map(|search| format!("--search={search}")))
        .current_dir(folder.path())
        .env_clear()
        .env("PATH", PATH)
        // Nothing but the request: no question, no check for a newer `gh`,
        // no usage data.
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1")
        .env("GH_TELEMETRY", "false")
        .env("NO_COLOR", "1");
    // Its settings, and the keychain that holds its token.
    for name in ["HOME", "USER", "LOGNAME"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    let finished = finish(&mut cmd, "GitHub CLI", LIMIT, MAX_OUTPUT, stop)?;
    answer(&finished, github, which)
}

/// What `gh` answered. Its own messages are shown only when ClueDiff has no
/// better words; they never hold the token.
fn answer(finished: &Finished, github: &GitHubRepo, which: Which) -> Result<PullRequests, String> {
    if finished.code == Some(0) {
        let mut pulls: Vec<PullRequest> = serde_json::from_slice::<Vec<Listed>>(&finished.stdout)
            .map_err(|_| {
                "Couldn't read GitHub CLI's answer. Update it, then press Refresh.".to_owned()
            })?
            .into_iter()
            .map(PullRequest::from)
            .collect();
        let more = pulls.len() > which.most();
        pulls.truncate(which.most());
        return Ok(PullRequests::Listed {
            github: github.label(),
            pulls,
            more,
        });
    }
    let said = String::from_utf8_lossy(&finished.stderr);
    let said = said.trim();
    if finished.code == Some(NOT_SIGNED_IN) || said.contains("HTTP 401") {
        return Ok(PullRequests::SignedOut);
    }
    let label = github.label();
    if said.contains("Could not resolve to a Repository") {
        return Err(format!(
            "GitHub has no repository {label}, or the account GitHub CLI is signed in with can't \
             see it."
        ));
    }
    // Go's words for a connection that failed, and `gh`'s own.
    if [
        "error connecting to",
        "dial tcp",
        "no such host",
        "i/o timeout",
    ]
    .iter()
    .any(|sign| said.contains(sign))
    {
        return Err("Couldn't reach GitHub. Check your connection, then press Refresh.".to_owned());
    }
    Err(match said {
        "" => "GitHub CLI ended without an answer.".to_owned(),
        said => format!("GitHub CLI: {}", shortened(said, MAX_ERROR_CHARS)),
    })
}

/// The first `most` characters of `text`.
pub(crate) fn shortened(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{AskSide, CommitNote, Selection};
    use crate::testing::write_script;

    fn repo(owner: &str, name: &str) -> GitHubRepo {
        GitHubRepo {
            owner: owner.to_owned(),
            name: name.to_owned(),
        }
    }

    fn finished(code: i32, stdout: &str, stderr: &str) -> Finished {
        Finished {
            code: Some(code),
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    /// The real path of `dir`, as a tab gives it: the system's temp folder
    /// can be behind a link.
    fn real(dir: &TempDir) -> std::path::PathBuf {
        std::fs::canonicalize(dir.path()).unwrap()
    }

    #[test]
    fn reads_a_github_address_however_it_is_written() {
        for address in [
            "https://github.com/octo/app.git",
            "https://github.com/octo/app",
            "https://github.com/octo/app/",
            "https://GitHub.com/octo/app.git",
            "https://www.github.com/octo/app",
            "https://someone:secret@github.com/octo/app.git",
            "http://github.com/octo/app",
            "git://github.com/octo/app.git",
            "git@github.com:octo/app.git",
            "github.com:octo/app",
            "git@github.com:/octo/app.git",
            "ssh://git@github.com/octo/app.git",
            "ssh://git@github.com:22/octo/app.git",
            "ssh://git@ssh.github.com:443/octo/app.git",
        ] {
            assert_eq!(
                GitHubRepo::parse(address),
                Some(repo("octo", "app")),
                "{address}"
            );
        }
        assert_eq!(
            GitHubRepo::parse("git@github.com:o-1/a_b.c.git"),
            Some(repo("o-1", "a_b.c"))
        );
    }

    #[test]
    fn refuses_every_other_address() {
        for address in [
            "",
            "/Users/me/app",
            "../app.git",
            "file:///github.com/octo/app",
            "https://gitlab.com/octo/app.git",
            "https://github.com.evil.test/octo/app",
            "https://github.com@evil.test/octo/app",
            "https://evil.test/github.com/octo/app",
            "git@evil.test:octo/app.git",
            "git@github.com:app.git",
            "https://github.com/octo",
            "https://github.com/octo/app/pulls",
            "https://github.com/octo/..",
            "https://github.com/octo/app?x=1",
            "https://github.com/octo/app#x",
            "https://github.com/-octo/app",
            "https://github.com/octo/a b",
            "https://github.com/octo/a\nb",
            "https://github.com/octo/.git",
            "ext::sh -c x github.com:octo/app",
        ] {
            assert_eq!(GitHubRepo::parse(address), None, "{address:?}");
        }
    }

    #[test]
    fn takes_upstream_then_origin_then_any_other() {
        let remotes = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(name, url)| ((*name).to_owned(), (*url).to_owned()))
                .collect()
        };
        let (mine, theirs) = ("git@github.com:me/app.git", "https://github.com/octo/app");
        let of = |list: &[(&str, &str)]| GitHubRepo::of(&remotes(list));
        assert_eq!(
            of(&[("origin", mine), ("upstream", theirs)]),
            Some(repo("octo", "app"))
        );
        assert_eq!(
            of(&[("other", theirs), ("origin", mine)]),
            Some(repo("me", "app"))
        );
        // An `upstream` that isn't on GitHub doesn't hide `origin`.
        assert_eq!(
            of(&[("upstream", "https://gitlab.com/a/b"), ("origin", mine)]),
            Some(repo("me", "app"))
        );
        assert_eq!(of(&[("other", theirs)]), Some(repo("octo", "app")));
        assert_eq!(of(&[("origin", "/srv/app.git")]), None);
        assert_eq!(of(&[]), None);
    }

    const ONE: &str = r#"{"author":{"is_bot":false,"login":"octo"},"baseRefName":"main","body":"Why.","headRefName":"fix/login","headRefOid":"0123456789012345678901234567890123456789","baseRefOid":"9876543210987654321098765432109876543210","isCrossRepository":true,"isDraft":false,"number":7,"state":"OPEN","title":"Fix login","updatedAt":"2026-12-14T20:56:37Z"}"#;

    #[test]
    fn lists_what_gh_answers() {
        let github = repo("octo", "app");
        let ghost = ONE.replace(r#"{"is_bot":false,"login":"octo"}"#, r#"{"login":""}"#);
        let out = format!("[{ONE},{ghost}]");
        let PullRequests::Listed {
            github: label,
            pulls,
            more,
        } = answer(&finished(0, &out, "a hint\n"), &github, Which::Open).unwrap()
        else {
            panic!("not a list");
        };
        assert_eq!((label.as_str(), more), ("octo/app", false));
        assert_eq!(pulls[0].number, 7);
        assert_eq!(pulls[0].author.as_deref(), Some("octo"));
        assert!(pulls[0].from_fork && !pulls[0].draft);
        assert_eq!(pulls[1].author, None);
        // The names the page reads (src/backend/types.ts).
        assert_eq!(
            serde_json::to_value(&pulls[0]).unwrap(),
            serde_json::json!({
                "number": 7, "title": "Fix login", "author": "octo",
                "state": "open", "draft": false,
                "base": "main", "head": "fix/login",
                "ends": {
                    "base": "9876543210987654321098765432109876543210",
                    "head": "0123456789012345678901234567890123456789",
                },
                "fromFork": true,
                "version": 0, "updated": "2026-12-14T20:56:37Z", "body": "Why.",
            })
        );

        for (which, most) in [(Which::Open, 100), (Which::Closed, 30)] {
            for (given, more) in [(most, false), (most + 1, true)] {
                let many = format!("[{}]", vec![ONE; given].join(","));
                let listed = answer(&finished(0, &many, ""), &github, which).unwrap();
                let PullRequests::Listed { pulls, more: m, .. } = listed else {
                    panic!("not a list");
                };
                assert_eq!((pulls.len(), m), (most, more), "{which:?}");
            }
        }
    }

    /// `gh`'s words for the state, and the ones the page reads.
    #[test]
    fn tells_merged_from_closed() {
        for (said, state) in [("OPEN", "open"), ("MERGED", "merged"), ("CLOSED", "closed")] {
            let one = ONE.replace(r#""state":"OPEN""#, &format!(r#""state":"{said}""#));
            let listed: Listed = serde_json::from_str(&one).unwrap();
            let pull = serde_json::to_value(PullRequest::from(listed)).unwrap();
            assert_eq!(pull["state"], state);
        }
        // The names the page sends (src/backend/types.ts).
        for (sent, which) in [("open", Which::Open), ("closed", Which::Closed)] {
            assert_eq!(serde_json::from_value::<Which>(sent.into()).unwrap(), which);
        }
    }

    /// The messages as `gh` 2.106.1 writes them (tried on 15 Dec 2026).
    #[test]
    fn says_why_there_is_no_list() {
        let github = repo("octo", "app");
        let of = |code, said| answer(&finished(code, "", said), &github, Which::Open);
        assert_eq!(
            of(
                4,
                "To get started with GitHub CLI, please run:  gh auth login"
            ),
            Ok(PullRequests::SignedOut)
        );
        assert_eq!(
            of(
                1,
                "HTTP 401: Bad credentials (https://api.github.com/graphql)"
            ),
            Ok(PullRequests::SignedOut)
        );
        let hidden = of(
            1,
            "GraphQL: Could not resolve to a Repository with the name 'octo/app'. (repository)",
        );
        assert!(hidden.unwrap_err().contains("no repository octo/app"));
        for offline in [
            "error connecting to api.github.com\ncheck your internet connection",
            r#"Post "https://api.github.com/graphql": dial tcp: lookup api.github.com: no such host"#,
        ] {
            assert!(
                of(1, offline)
                    .unwrap_err()
                    .contains("Check your connection")
            );
        }
        assert_eq!(of(1, "odd\n").unwrap_err(), "GitHub CLI: odd");
        assert!(of(1, "").unwrap_err().contains("without an answer"));
        assert!(
            answer(&finished(0, "not json", ""), &github, Which::Open)
                .unwrap_err()
                .contains("Couldn't read")
        );
    }

    /// `gh` gets only what ClueDiff writes: its arguments, an empty folder,
    /// and an environment without the app's own variables.
    #[test]
    fn starts_gh_with_nothing_from_the_repository() {
        let dir = TempDir::new("cluediff-gh-").unwrap();
        let (gh, seen) = (dir.path().join("gh"), dir.path().join("seen"));
        write_script(
            &gh,
            &format!(
                "#!/bin/sh\n{{ printf '%s\\n' \"$@\"; echo \"files:$(ls -A)\"; env; }} > '{}'\necho '[]'\n",
                seen.display()
            ),
        );
        let stop = AtomicBool::new(false);
        let listed = list_with(&gh, &repo("octo", "app"), Which::Open, &stop).unwrap();
        assert_eq!(
            listed,
            PullRequests::Listed {
                github: "octo/app".to_owned(),
                pulls: Vec::new(),
                more: false
            }
        );
        let asked = std::fs::read_to_string(&seen).unwrap();
        let lines: Vec<&str> = asked.lines().collect();
        assert_eq!(
            lines[..9],
            [
                "pr",
                "list",
                "--state",
                "open",
                "--json",
                FIELDS,
                "--limit=101",
                "--repo=github.com/octo/app",
                "files:",
            ]
        );
        let allowed = [
            "PATH", "HOME", "USER", "LOGNAME", "NO_COLOR", "PWD", "OLDPWD", "SHLVL", "_",
        ];
        for line in &lines[9..] {
            let name = line.split('=').next().unwrap();
            assert!(
                allowed.contains(&name) || name.starts_with("GH_") || name.starts_with("__CF"),
                "{line}"
            );
        }
        assert!(!asked.contains("GH_TOKEN"));

        list_with(&gh, &repo("octo", "app"), Which::Closed, &stop).unwrap();
        let asked = std::fs::read_to_string(&seen).unwrap();
        let lines: Vec<&str> = asked.lines().collect();
        assert_eq!((lines[3], lines[6]), ("closed", "--limit=31"));
    }

    /// The closed ones by their last update. A search that finds none may
    /// hide an error or a new name, so they are asked for again without it.
    #[test]
    fn asks_again_when_a_search_finds_none() {
        let dir = TempDir::new("cluediff-gh-").unwrap();
        let (gh, seen) = (dir.path().join("gh"), dir.path().join("seen"));
        let asked = |searched: &str, plain: &str, which| {
            let _ = std::fs::remove_file(&seen);
            write_script(
                &gh,
                &format!(
                    "#!/bin/sh\necho \"$@\" >> '{}'\ncase \"$*\" in\n*--search=sort:updated-desc*) {searched} ;;\n*) {plain} ;;\nesac\n",
                    seen.display()
                ),
            );
            let stop = AtomicBool::new(false);
            let answer = list_with(&gh, &repo("octo", "app"), which, &stop);
            (
                answer,
                std::fs::read_to_string(&seen).unwrap().lines().count(),
            )
        };
        let one = format!("echo '[{ONE}]'");
        let count = |answer: Result<PullRequests, String>| match answer.unwrap() {
            PullRequests::Listed { pulls, .. } => pulls.len(),
            other => panic!("not a list: {other:?}"),
        };

        let (found, times) = asked(&one, "exit 1", Which::Closed);
        assert_eq!((count(found), times), (1, 1));
        let (renamed, times) = asked("echo '[]'", &one, Which::Closed);
        assert_eq!((count(renamed), times), (1, 2));
        let unseen = "echo 'GraphQL: Could not resolve to a Repository' >&2; exit 1";
        let (hidden, times) = asked("echo '[]'", unseen, Which::Closed);
        assert!(hidden.unwrap_err().contains("no repository octo/app"));
        assert_eq!(times, 2);
        // The open ones are never searched for.
        let (open, times) = asked("exit 1", &one, Which::Open);
        assert_eq!((count(open), times), (1, 1));
    }

    /// The whole way, from this repository's remote to GitHub's answer:
    /// `cargo test --lib -- --ignored --nocapture asks_github`. With
    /// `CLUEDIFF_PULLS_OF=<folder>`, another repository's.
    #[test]
    #[ignore = "needs the network and a signed-in GitHub CLI"]
    fn asks_github_for_the_pull_requests() {
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let folder = std::env::var_os("CLUEDIFF_PULLS_OF")
            .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from);
        let folder = std::fs::canonicalize(folder).unwrap();
        for which in [Which::Open, Which::Closed] {
            let answer = Pulls::default().list(id.clone(), &folder, which, |_| true);
            let Ok(PullRequests::Listed {
                github,
                pulls,
                more,
            }) = &answer
            else {
                panic!("{answer:?}");
            };
            println!("{github}: {} {which:?}, more: {more}", pulls.len());
            for pull in pulls {
                println!(
                    "#{} {:?} {} ({} characters)",
                    pull.number,
                    pull.state,
                    pull.title,
                    pull.body.len()
                );
            }
        }
    }

    #[test]
    fn says_when_there_is_no_gh() {
        let dir = TempDir::new("cluediff-gh-").unwrap();
        assert_eq!(
            find_in(&[dir.path().join("gh")]),
            Err("GitHub CLI not found.".to_owned())
        );
        // The PATH's relative folders are never searched.
        let places = candidates(Some("bin:/somewhere".into()));
        assert_eq!(places.last(), Some(&PathBuf::from("/somewhere/gh")));
        assert_eq!(places.len(), PLACES.len() + 1);
    }

    /// The commits are those a list of that repository gave, never others the
    /// page names.
    #[test]
    fn takes_a_pull_requests_commits_from_the_list() {
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let other: RepoId = serde_json::from_value(serde_json::json!("repo-2")).unwrap();
        let listed = |json: &str| -> Vec<PullRequest> {
            vec![serde_json::from_str::<Listed>(json).unwrap().into()]
        };
        let pulls = Pulls::default();
        let github = repo("octo", "app");
        let first = Ends {
            base: "9876543210987654321098765432109876543210".to_owned(),
            head: "0123456789012345678901234567890123456789".to_owned(),
        };
        let of = |number: u32, ends: &Ends| ListedPull {
            number,
            ends: ends.clone(),
            version: 0,
        };
        assert!(pulls.listed_in(&id, "octo/app", &of(7, &first)).is_err());
        pulls
            .remember(id.clone(), github.clone(), &mut listed(ONE), |_| true)
            .unwrap();
        let from = pulls.listed_in(&id, "octo/app", &of(7, &first)).unwrap();
        assert_eq!(from, (github.clone(), PullText::new("Fix login", "Why.")));
        // New commits, and another branch to be merged into.
        let pushed = Ends {
            head: "a".repeat(40),
            ..first.clone()
        };
        let retargeted = Ends {
            base: "b".repeat(40),
            ..first.clone()
        };
        for (tab, label, number, ends) in [
            (&id, "octo/app", 8, &first),
            (&id, "octo/app", 7, &pushed),
            (&id, "octo/app", 7, &retargeted),
            (&id, "evil/app", 7, &first),
            (&other, "octo/app", 7, &first),
        ] {
            assert!(pulls.listed_in(tab, label, &of(number, ends)).is_err());
        }
        // A Refresh finds either while the page still shows the list before:
        // each list's own can be opened.
        for now in [&pushed, &retargeted] {
            let json = ONE
                .replace(&first.base, &now.base)
                .replace(&first.head, &now.head);
            pulls
                .remember(id.clone(), github.clone(), &mut listed(&json), |_| true)
                .unwrap();
        }
        for ends in [&first, &pushed, &retargeted] {
            assert!(pulls.listed_in(&id, "octo/app", &of(7, ends)).is_ok());
        }
        pulls.forget(&id);
        assert!(pulls.listed_in(&id, "octo/app", &of(7, &first)).is_err());
    }

    /// The description edited while the commits stay: each list's row opens
    /// with its own, whichever answer came last.
    #[test]
    fn a_listed_pull_request_keeps_its_own_text() {
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let pulls = Pulls::default();
        let github = repo("octo", "app");
        let list = |body: &str| -> ListedPull {
            let json = ONE.replace("Why.", body);
            let mut answer: [PullRequest; 1] =
                [serde_json::from_str::<Listed>(&json).unwrap().into()];
            pulls
                .remember(id.clone(), github.clone(), &mut answer, |_| true)
                .unwrap();
            // As the page sends it back.
            serde_json::from_value(serde_json::to_value(&answer[0]).unwrap()).unwrap()
        };
        let edited = list("Edited.");
        // Asked for before, answered after.
        let before = list("Why.");
        let said = |pull: &ListedPull| pulls.listed_in(&id, "octo/app", pull).unwrap().1;
        assert_eq!(said(&edited), PullText::new("Fix login", "Edited."));
        assert_eq!(said(&before), PullText::new("Fix login", "Why."));
        // The same again is no new version, and there are no others.
        assert_eq!(list("Edited."), edited);
        let unknown = ListedPull {
            version: 2,
            ..edited
        };
        assert!(pulls.listed_in(&id, "octo/app", &unknown).is_err());
    }

    /// A private repository, which git can read only with `gh`'s sign-in:
    /// `CLUEDIFF_PRIVATE=<owner>/<name> CLUEDIFF_BASE=<id> CLUEDIFF_HEAD=<id>
    /// cargo test --lib -- --ignored signs_in_through_gh`, with two commits
    /// of it.
    #[test]
    #[ignore = "needs the network and a private repository"]
    fn signs_in_through_gh() {
        let of = |name: &str| std::env::var(name).unwrap();
        let address = format!("https://github.com/{}", of("CLUEDIFF_PRIVATE"));
        let github = GitHubRepo::parse(&address).unwrap();
        let dir = TempDir::new("cluediff-private-").unwrap();
        let init = Command::new("git")
            .args(["init", "-q"])
            .arg(dir.path())
            .status();
        assert!(init.unwrap().success());
        let (base, head) = (of("CLUEDIFF_BASE"), of("CLUEDIFF_HEAD"));
        let open = |gh| {
            let remote = Remote::github(&github.owner, &github.name, gh);
            Pulled::open(&real(&dir), &remote, &base, &head, &AtomicBool::new(false))
        };
        // Without a sign-in: refused, and said so.
        let refused = open(PathBuf::from("/usr/bin/false")).err().unwrap();
        assert!(refused.contains("gh auth status"), "{refused}");
        let pulled = open(find().unwrap()).unwrap();
        println!("{} commits", pulled.total());
    }

    /// The whole way for one open pull request of a real repository:
    /// `CLUEDIFF_PULLS_OF=<folder> CLUEDIFF_PULL=<number> cargo test --lib --
    /// --ignored --nocapture opens_a_pull_request_from_github`.
    #[test]
    #[ignore = "needs the network, a signed-in GitHub CLI and an open pull request"]
    fn opens_a_pull_request_from_github() {
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let folder = std::fs::canonicalize(std::env::var_os("CLUEDIFF_PULLS_OF").unwrap()).unwrap();
        let number: u32 = std::env::var("CLUEDIFF_PULL").unwrap().parse().unwrap();
        let pulls = Pulls::default();
        let (mut github, mut listed) = (String::new(), Vec::new());
        for which in [Which::Open, Which::Closed] {
            let answer = pulls.list(id.clone(), &folder, which, |_| true);
            let Ok(PullRequests::Listed {
                github: of, pulls, ..
            }) = answer
            else {
                panic!("{answer:?}");
            };
            github = of;
            listed.extend(pulls);
        }
        let started = std::time::Instant::now();
        let pull = listed.iter().find(|p| p.number == number).unwrap();
        let pull: ListedPull = serde_json::from_value(serde_json::to_value(pull).unwrap()).unwrap();
        let open = || pulls.open_commits(&folder, id.clone(), &github, pull.clone(), |_| true);
        let opened = open().unwrap();
        println!("{} commits in {:?}", opened.total, started.elapsed());
        // Again: the same one, not downloaded a second time.
        assert_eq!(open().unwrap().pull, opened.pull);
        let opened = pulls.opened_as(&id, &opened.pull).unwrap();
        let whole = opened.compare(&folder, None).unwrap();
        println!("{} files", whole.files().len());
        for commit in opened.pulled.commits() {
            let files = opened.compare(&folder, Some(&commit.id)).unwrap();
            println!(
                "{} {}: {} files",
                commit.short_id,
                commit.summary,
                files.files().len()
            );
        }
    }

    fn git(folder: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(folder)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(["-c", "user.name=t", "-c", "user.email=t@t.test"])
            // No detached repack while the repository is in use (see
            // `plain_git` in `git/tests.rs`).
            .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// A repository with one commit, as a pull request that needs no
    /// download.
    fn pulled(folder: &Path) -> Arc<Pulled> {
        let git = |args: &[&str]| git(folder, args);
        if !folder.join(".git").exists() {
            git(&["init", "-q"]);
            git(&["commit", "-q", "--allow-empty", "-m", "One"]);
        }
        let id = git(&["rev-parse", "HEAD"]);
        let nowhere = Remote::github("octo", "app", PathBuf::from("/nowhere/gh"));
        Arc::new(Pulled::open(folder, &nowhere, &id, &id, &AtomicBool::new(false)).unwrap())
    }

    fn text(body: &str) -> PullText {
        PullText::new("Title", body)
    }

    /// An ask about a whole pull request sends the title and description it
    /// was opened with, also when it is opened again with edited ones; about
    /// one of its commits, that commit's message.
    #[test]
    fn an_ask_about_the_whole_sends_the_title_and_description() {
        let dir = TempDir::new("cluediff-pulls-").unwrap();
        let folder = &real(&dir);
        let git = |args: &[&str]| git(folder, args);
        git(&["init", "-q"]);
        std::fs::write(folder.join("a.txt"), "one\n").unwrap();
        git(&["add", "a.txt"]);
        git(&["commit", "-q", "-m", "One"]);
        let base = git(&["rev-parse", "HEAD"]);
        std::fs::write(folder.join("a.txt"), "two\n").unwrap();
        git(&["commit", "-q", "-a", "-m", "Two"]);
        let head = git(&["rev-parse", "HEAD"]);

        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let pulls = Pulls::default();
        let ends = Ends { base, head };
        let nowhere = Remote::github("octo", "app", PathBuf::from("/nowhere/gh"));
        let stop = AtomicBool::new(false);
        let pulled = Pulled::open(folder, &nowhere, &ends.base, &ends.head, &stop).unwrap();
        let keep = |pulled: Arc<Pulled>, said: &str| {
            let ticket = pulls.start();
            let kept = pulls.keep(ticket, id.clone(), ends.clone(), pulled, text(said), |_| {
                true
            });
            kept.unwrap().pull
        };
        let pull = keep(Arc::new(pulled), "Why.");
        let sent = |pull: &PullId, commit: Option<&str>| {
            let opened = pulls.opened_as(&id, pull).unwrap();
            let comparison = opened.compare(folder, commit).unwrap();
            let line = Selection {
                side: AskSide::B,
                first: 1,
                last: 1,
            };
            comparison.ask_context("a.txt", line).unwrap().commit
        };
        assert_eq!(sent(&pull, None), CommitNote::Pull(text("Why.")));
        assert_eq!(
            sent(&pull, Some(&ends.head)),
            CommitNote::Message("Two".to_owned())
        );
        // Edited on GitHub, with the same commits: another one, from the same
        // download.
        let before = |said: &str| pulls.opened_before(pulls.start(), &id, &ends, &text(said));
        assert!(before("Edited.").is_none());
        let edited = keep(pulls.downloaded(&id, &ends).unwrap(), "Edited.");
        assert_eq!(sent(&edited, None), CommitNote::Pull(text("Edited.")));
        assert_eq!(sent(&pull, None), CommitNote::Pull(text("Why.")));
        assert_eq!(before("Why.").unwrap().pull, pull);
        assert_eq!(before("Edited.").unwrap().pull, edited);
    }

    fn ends(head: &str) -> Ends {
        Ends {
            base: "b".to_owned(),
            head: head.to_owned(),
        }
    }

    /// The one asked for last stays, also when it was there first.
    #[test]
    fn keeps_the_pull_requests_asked_for_last() {
        let dir = TempDir::new("cluediff-pulls-").unwrap();
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let pulls = Pulls::default();
        let tickets: Vec<u64> = (0..4).map(|_| pulls.start()).collect();
        let keep = |n: usize| {
            let head = ends(&n.to_string());
            let pulled = pulled(&real(&dir));
            pulls.keep(tickets[n], id.clone(), head, pulled, text(""), |_| true)
        };
        let last = keep(3).unwrap().pull;
        let first = keep(0).unwrap().pull;
        for n in [1, 2] {
            keep(n).unwrap();
        }
        assert!(pulls.opened_as(&id, &last).is_ok());
        assert!(pulls.opened_as(&id, &first).is_err());
        // Asked for again, number 1 is the newest: number 2 goes first.
        let again = pulls
            .opened_before(pulls.start(), &id, &ends("1"), &text(""))
            .unwrap();
        let pulled = pulled(&real(&dir));
        let newer = pulls.keep(
            pulls.start(),
            id.clone(),
            ends("5"),
            pulled,
            text(""),
            |_| true,
        );
        assert!(newer.is_ok());
        assert!(pulls.opened_as(&id, &again.pull).is_ok());
        assert!(pulls.opened_before(9, &id, &ends("2"), &text("")).is_none());
        // Two requests for number 1 at once, and the older one ends last: it
        // still counts as the newest.
        let (older, newer) = (pulls.start(), pulls.start());
        for ticket in [newer, older] {
            let found = pulls.opened_before(ticket, &id, &ends("1"), &text(""));
            assert!(found.is_some());
        }
        assert_eq!(pulls.opened().kept.back().unwrap().ticket, newer);
    }

    /// A list that arrives after its tab was closed isn't kept: nothing
    /// would ever remove it.
    #[test]
    fn keeps_no_list_of_a_closed_tab() {
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let pulls = Pulls::default();
        let mut answer: [PullRequest; 1] = [serde_json::from_str::<Listed>(ONE).unwrap().into()];
        pulls.forget(&id);
        let kept = pulls.remember(id, repo("octo", "app"), &mut answer, |_| false);
        assert_eq!(kept.unwrap_err(), CLOSED);
        assert!(pulls.lock().is_empty());
    }

    /// Quitting stops what runs, and waits until its folder is gone.
    #[test]
    fn quitting_stops_a_request() {
        let dir = TempDir::new("cluediff-gh-").unwrap();
        let (gh, seen) = (dir.path().join("gh"), dir.path().join("started"));
        write_script(&gh, "#!/bin/sh\n: > \"${0%/*}/started\"\nexec sleep 30\n");
        let pulls = Pulls::default();
        let started = Instant::now();
        std::thread::scope(|scope| {
            let running = scope.spawn(|| {
                let _running = pulls.run().unwrap();
                list_with(&gh, &repo("octo", "app"), Which::Open, &pulls.quitting)
            });
            // running > 0 is seen before run() checks the quitting flag, so
            // quitting then can fail run(). Wait for gh itself to start.
            while !seen.exists()
                && !running.is_finished()
                && started.elapsed() < Duration::from_secs(10)
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            let gh_started = seen.exists();
            pulls.quit();
            if !gh_started {
                panic!("fake GitHub CLI did not start: {:?}", running.join());
            }
            assert_eq!(pulls.running.load(Ordering::SeqCst), 0);
            assert_eq!(
                running.join().unwrap().unwrap_err(),
                "GitHub CLI was stopped."
            );
        });
        assert!(started.elapsed() < Duration::from_secs(15));
    }

    /// A request that was waiting for its turn when the app quit starts
    /// nothing, and one that ends after keeps nothing.
    #[test]
    fn nothing_starts_or_stays_after_quitting() {
        let dir = TempDir::new("cluediff-pulls-").unwrap();
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let pulls = Pulls::default();
        let late = pulled(&real(&dir));
        pulls.quit();
        let quitting = Err(QUITTING.to_owned());
        assert_eq!(
            pulls.list(id.clone(), &real(&dir), Which::Open, |_| true),
            quitting
        );
        let listed = ListedPull {
            number: 7,
            ends: ends("1"),
            version: 0,
        };
        let opened = pulls.open_commits(&real(&dir), id.clone(), "octo/app", listed, |_| true);
        assert_eq!(opened.err(), quitting.err());
        assert_eq!(pulls.running.load(Ordering::SeqCst), 0);
        let kept = pulls.keep(pulls.start(), id, ends("1"), late, text(""), |_| true);
        assert_eq!(kept.err().as_deref(), Some(QUITTING));
        assert!(pulls.opened().kept.is_empty());
    }

    #[test]
    fn opens_only_a_pull_request_of_the_repository_listed() {
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let pulls = Pulls::default();
        assert!(pulls.address(&id, "octo/app", 7).is_err());
        // The remote changed between two requests, and the older answer came
        // last: each list still opens its own repository.
        pulls
            .remember(id.clone(), repo("new", "app"), &mut [], |_| true)
            .unwrap();
        pulls
            .remember(id.clone(), repo("octo", "app"), &mut [], |_| true)
            .unwrap();
        pulls
            .remember(id.clone(), repo("octo", "app"), &mut [], |_| true)
            .unwrap();
        for github in ["new/app", "octo/app"] {
            assert_eq!(
                pulls.address(&id, github, 7).unwrap(),
                format!("https://github.com/{github}/pull/7")
            );
        }
        for other in ["evil/app", "octo/app/pull/1?x=", ""] {
            assert!(pulls.address(&id, other, 7).is_err(), "{other}");
        }
        pulls.forget(&id);
        assert!(pulls.address(&id, "octo/app", 7).is_err());
    }
}
