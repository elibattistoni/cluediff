//! The PR tab (T320): the open pull requests of a repository on GitHub,
//! asked through the user's own GitHub CLI (`gh`), and opening one of them
//! in the browser.
//!
//! - **ClueDiff never handles the sign-in.** `gh` makes the request with the
//!   token it keeps itself: the token isn't read, passed on, logged or saved
//!   here, and the page never hears of it.
//! - **Only when the user asks.** The page calls [`Pulls::list`] when the tab
//!   is opened and on Refresh, never on its own while files change.
//! - **The repository is untrusted.** Its config names its remotes, so an
//!   agent can point them anywhere. Only a plain owner and name on
//!   github.com is taken from an address ([`GitHubRepo::parse`]), and `gh`
//!   gets nothing else from the repository: it runs in an empty private
//!   folder, with arguments ClueDiff writes. The tab names the repository
//!   the list is from. The worst a changed remote can do is to list another
//!   repository's pull requests, read-only.
//! - **Reading only.** The one command run is `gh pr list`.
//! - **The program is checked** like git and the agents: only a `gh` nobody
//!   else on the computer could replace, started by its real path (see
//!   [`crate::program::look`]), with a fixed environment, a time limit and
//!   an output cap.
//!
//! Titles, names and descriptions are other people's text: the page shows
//! them as text only.

use crate::git::{ASK_PREFIX, TempDir, private_dir};
use crate::process::{Finished, finish};
use crate::program::{Found, look};
use crate::repos::RepoId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

/// How long `gh` may take to answer.
const LIMIT: Duration = Duration::from_secs(30);
/// Most bytes read from `gh`: GitHub allows a description of 64 Ki
/// characters, and there are up to [`MOST`] of them.
const MAX_OUTPUT: usize = 32 * 1024 * 1024;
/// Most pull requests listed, the newest ones. One more is asked for, to
/// know whether there are more.
const MOST: usize = 100;
/// The `PATH` of `gh`: the system's, as for git and the agents.
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
/// Where `gh` may be, before the `PATH`: an app started from Finder doesn't
/// get the folders a shell profile adds.
const PLACES: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];
/// `gh`'s exit code when it isn't signed in (`gh help exit-codes`).
const NOT_SIGNED_IN: i32 = 4;
/// Most characters of a message of `gh` shown to the user.
const MAX_ERROR_CHARS: usize = 600;

/// What is asked of each pull request: the fields of [`Listed`].
const FIELDS: &str = "number,title,author,isDraft,baseRefName,headRefName,headRefOid,isCrossRepository,updatedAt,body";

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
        /// The open ones, newest first.
        pulls: Vec<PullRequest>,
        /// There are more than the [`MOST`] listed.
        more: bool,
    },
}

/// One pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    number: u32,
    title: String,
    /// The author's GitHub name; `null` for a deleted account.
    author: Option<String>,
    draft: bool,
    /// The branch it is to be merged into.
    base: String,
    /// The branch it comes from.
    head: String,
    /// Its newest commit.
    head_commit: String,
    /// It comes from a fork.
    from_fork: bool,
    /// When it last changed, ISO 8601.
    updated: String,
    /// The description, in Markdown.
    body: String,
}

/// One pull request as `gh pr list --json` writes it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    number: u32,
    title: String,
    author: Option<Author>,
    is_draft: bool,
    base_ref_name: String,
    head_ref_name: String,
    head_ref_oid: String,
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
            draft: listed.is_draft,
            base: listed.base_ref_name,
            head: listed.head_ref_name,
            head_commit: listed.head_ref_oid,
            from_fork: listed.is_cross_repository,
            updated: listed.updated_at,
            body: listed.body,
        }
    }
}

/// The GitHub repositories each open tab has listed. Usually one; another
/// when the remote changed since. "Open in GitHub" opens only these, and the
/// page says which of them its list is from: answers can come in any order,
/// so the last one here may not be the one on screen.
#[derive(Default)]
pub struct Pulls(Mutex<HashMap<RepoId, Vec<GitHubRepo>>>);

impl Pulls {
    /// The open pull requests of the repository in the folder `path`, the
    /// tab `repo`. Takes up to [`LIMIT`], on the network: run it on a
    /// blocking thread.
    pub fn list(&self, repo: RepoId, path: &Path) -> Result<PullRequests, String> {
        let remotes = crate::git::remotes(path)?;
        let Some(github) = GitHubRepo::of(&remotes) else {
            return Ok(PullRequests::NotOnGithub);
        };
        let gh = match find() {
            Ok(gh) => gh,
            Err(error) => return Ok(PullRequests::NoCli { error }),
        };
        let answer = list_with(&gh, &github)?;
        if matches!(answer, PullRequests::Listed { .. }) {
            self.remember(repo, github);
        }
        Ok(answer)
    }

    fn remember(&self, repo: RepoId, github: GitHubRepo) {
        let mut listed = self.lock();
        let listed = listed.entry(repo).or_default();
        if !listed.contains(&github) {
            listed.push(github);
        }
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
            .and_then(|listed| listed.iter().find(|known| known.label() == github))
            .map(|known| known.pull_request_address(number))
            .ok_or_else(|| "press Refresh to list the pull requests first".to_owned())
    }

    /// Forgets the tab `repo`, once it is closed.
    pub fn forget(&self, repo: &RepoId) {
        self.lock().remove(repo);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<RepoId, Vec<GitHubRepo>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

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

/// Asks `gh` for the open pull requests of `github`.
fn list_with(gh: &Path, github: &GitHubRepo) -> Result<PullRequests, String> {
    // Empty and private, deleted afterwards: no repository to read there.
    let folder = TempDir::new_in(&private_dir()?, ASK_PREFIX)
        .map_err(|e| format!("temporary folder: {e}"))?;
    let mut cmd = Command::new(gh);
    cmd.args(["pr", "list", "--state", "open", "--json", FIELDS])
        .arg(format!("--limit={}", MOST + 1))
        // With the host, or `gh` could take another one from its settings.
        .arg(format!("--repo=github.com/{}", github.label()))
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
    let finished = finish(&mut cmd, "GitHub CLI", LIMIT, MAX_OUTPUT)?;
    answer(&finished, github)
}

/// What `gh` answered. Its own messages are shown only when ClueDiff has no
/// better words; they never hold the token.
fn answer(finished: &Finished, github: &GitHubRepo) -> Result<PullRequests, String> {
    if finished.code == Some(0) {
        let mut pulls: Vec<PullRequest> = serde_json::from_slice::<Vec<Listed>>(&finished.stdout)
            .map_err(|_| {
                "Couldn't read GitHub CLI's answer. Update it, then press Refresh.".to_owned()
            })?
            .into_iter()
            .map(PullRequest::from)
            .collect();
        let more = pulls.len() > MOST;
        pulls.truncate(MOST);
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
        said => format!("GitHub CLI: {}", shortened(said)),
    })
}

fn shortened(text: &str) -> String {
    match text.char_indices().nth(MAX_ERROR_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    const ONE: &str = r#"{"author":{"is_bot":false,"login":"octo"},"baseRefName":"main","body":"Why.","headRefName":"fix/login","headRefOid":"0123456789012345678901234567890123456789","isCrossRepository":true,"isDraft":false,"number":7,"title":"Fix login","updatedAt":"2026-12-14T20:56:37Z"}"#;

    #[test]
    fn lists_what_gh_answers() {
        let github = repo("octo", "app");
        let ghost = ONE.replace(r#"{"is_bot":false,"login":"octo"}"#, r#"{"login":""}"#);
        let out = format!("[{ONE},{ghost}]");
        let PullRequests::Listed {
            github: label,
            pulls,
            more,
        } = answer(&finished(0, &out, "a hint\n"), &github).unwrap()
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
                "number": 7, "title": "Fix login", "author": "octo", "draft": false,
                "base": "main", "head": "fix/login",
                "headCommit": "0123456789012345678901234567890123456789",
                "fromFork": true, "updated": "2026-12-14T20:56:37Z", "body": "Why.",
            })
        );

        let many = format!("[{}]", vec![ONE; MOST + 1].join(","));
        let PullRequests::Listed { pulls, more, .. } =
            answer(&finished(0, &many, ""), &github).unwrap()
        else {
            panic!("not a list");
        };
        assert_eq!((pulls.len(), more), (MOST, true));
    }

    /// The messages as `gh` 2.106.1 writes them (tried on 15 Dec 2026).
    #[test]
    fn says_why_there_is_no_list() {
        let github = repo("octo", "app");
        let of = |code, said| answer(&finished(code, "", said), &github);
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
            answer(&finished(0, "not json", ""), &github)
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
        let listed = list_with(&gh, &repo("octo", "app")).unwrap();
        assert_eq!(
            listed,
            PullRequests::Listed {
                github: "octo/app".to_owned(),
                pulls: Vec::new(),
                more: false
            }
        );
        let seen = std::fs::read_to_string(seen).unwrap();
        let lines: Vec<&str> = seen.lines().collect();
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
        assert!(!seen.contains("GH_TOKEN"));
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
        let answer = Pulls::default().list(id, &folder);
        let Ok(PullRequests::Listed { github, pulls, .. }) = &answer else {
            panic!("{answer:?}");
        };
        println!("{github}: {} open", pulls.len());
        for pull in pulls {
            println!(
                "#{} {} ({} characters)",
                pull.number,
                pull.title,
                pull.body.len()
            );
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

    #[test]
    fn opens_only_a_pull_request_of_the_repository_listed() {
        let id: RepoId = serde_json::from_value(serde_json::json!("repo-1")).unwrap();
        let pulls = Pulls::default();
        assert!(pulls.address(&id, "octo/app", 7).is_err());
        // The remote changed between two requests, and the older answer came
        // last: each list still opens its own repository.
        pulls.remember(id.clone(), repo("new", "app"));
        pulls.remember(id.clone(), repo("octo", "app"));
        pulls.remember(id.clone(), repo("octo", "app"));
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
