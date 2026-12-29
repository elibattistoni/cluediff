// Windows is paused (10 Dec 2026): the Windows-only security work (T300) isn't
// finished, so a Windows build is refused rather than shipped half-hardened.
// The cfg(windows) code stays, unmaintained; see docs/platforms.md.
#[cfg(windows)]
compile_error!("ClueDiff doesn't support Windows yet: see docs/platforms.md.");

mod ask;
#[cfg(unix)]
mod codex_handler;
mod comparisons;
mod git;
mod guide;
#[cfg(unix)]
mod install;
mod menu;
mod open;
#[cfg(target_os = "macos")]
mod panel;
#[cfg(unix)]
mod plugin;
#[cfg(target_os = "linux")]
mod private_group;
mod process;
#[cfg(unix)]
mod program;
mod pulls;
mod repos;
mod settings;
#[cfg(all(test, unix))]
mod testing;
mod watch;

use ask::{AgentKind, Agents, Answer, Asks, Choice};
use comparisons::{ComparisonId, Comparisons, Shown, Ticket};
use git::{
    AskSide, Branch, BranchBase, ChangedFile, Commit, Comparison, FileContent, FileContents,
    FolderListing, GitInfo, IgnoredCutShort, LineCounts, MergedBranch, PerSide, Request, Selection,
    Side, Worktree,
};
use open::{Opened, Opens};
use repos::{Folder, FolderState, OpenRepos, PickedRepo, RepoId, Repos};
use serde::Serialize;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::ipc::Channel;
use watch::{Signal, Watching};

/// Default number of commits returned by `list_commits`.
const DEFAULT_COMMIT_LIMIT: u32 = 100;

/// Runs git work off the main thread.
///
/// Every command is async, with git in `spawn_blocking`: a command without
/// `async` runs on the main thread, so a stalled git would freeze the window.
/// Work on a repository also goes through [`git::detached`] (see
/// [`request`]): it has one time limit, and a disk that stops answering
/// can't hold the command past it.
async fn blocking<T, F>(work: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("git task failed: {e}"))?
}

/// [`blocking`] work on a repository, as one `kind` of request with its
/// time limit, given up at its deadline (see [`git::detached`]).
async fn request<T, F>(kind: Request, work: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    blocking(move || git::detached(kind, work)).await
}

/// [`request`] on the folder of the tab `repo`, given to `work` by its real
/// path. It fails, without reading the repository, if the tab's path no
/// longer leads to the folder the user opened (see [`Repos::folder`]).
async fn on_folder<T, F>(repos: &Repos, repo: &RepoId, kind: Request, work: F) -> Result<T, String>
where
    F: FnOnce(&Path) -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    let (repos, repo) = (repos.clone(), repo.clone());
    request(kind, move || work(repos.folder(&repo)?.real())).await
}

/// The git the app uses (where and which version), or why none can be
/// used (see `git/which.rs`).
#[tauri::command]
async fn git_info() -> Result<GitInfo, String> {
    blocking(|| Ok(git::git_info())).await
}

/// Asks the user to pick the git program with the system's file picker, and
/// uses it from now on if it can be used (else the error says why). `None`
/// when the user cancels, the window is gone or a picker is already open.
#[tauri::command]
async fn choose_git(window: tauri::WebviewWindow) -> Result<Option<GitInfo>, String> {
    if !git::CAN_CHOOSE_GIT {
        return Err(git::CANT_CHOOSE_GIT.to_owned());
    }
    if PICKER_OPEN.swap(true, Ordering::SeqCst) {
        return Ok(None);
    }
    let _open = PickerOpen;
    let start = blocking(|| Ok(git::git_folder())).await?;
    let Some(picker) = start_picker(window, Pick::Git(start)).await? else {
        return Ok(None);
    };
    let Some(file) = picker.await else {
        return Ok(None);
    };
    let path = file.path().to_owned();
    blocking(move || git::choose_git(path)).await.map(Some)
}

/// Stops using the git the user chose: ClueDiff looks for one again.
#[tauri::command]
async fn use_automatic_git() -> Result<GitInfo, String> {
    blocking(git::use_automatic_git).await
}

// Every git command takes a `RepoId` from `pick_repo`, never a path: see
// `repos.rs`. Worktree sides still carry a path, which `git.rs` accepts only
// if it is a checked worktree of that repository.

/// Local and remote-tracking branches of the picked repository.
#[tauri::command]
async fn list_branches(
    repos: tauri::State<'_, Repos>,
    repo: RepoId,
) -> Result<Vec<Branch>, String> {
    on_folder(&repos, &repo, Request::Listing, git::list_branches).await
}

/// Commits reachable from `rev`, newest first, after the `skip` newest
/// (none when left out). The History tab pages through a branch's history
/// by passing its first page's newest commit as `rev`.
#[tauri::command]
async fn list_commits(
    repos: tauri::State<'_, Repos>,
    repo: RepoId,
    rev: String,
    skip: Option<u32>,
    limit: Option<u32>,
) -> Result<Vec<Commit>, String> {
    let skip = skip.unwrap_or(0);
    let limit = limit.unwrap_or(DEFAULT_COMMIT_LIMIT);
    on_folder(&repos, &repo, Request::Listing, move |folder| {
        git::list_commits(folder, &rev, skip, limit)
    })
    .await
}

/// Where the branch `rev` split off from its base (see `git::branch_base`):
/// from `base` (a branch's full ref) when given, else from the base ClueDiff
/// picks. `None` when there is none.
#[tauri::command]
async fn branch_base(
    repos: tauri::State<'_, Repos>,
    repo: RepoId,
    rev: String,
    base: Option<String>,
) -> Result<Option<BranchBase>, String> {
    on_folder(&repos, &repo, Request::Listing, move |folder| {
        git::branch_base(folder, &rev, base.as_deref())
    })
    .await
}

/// The branches merged into `main` or `master`, local or remote (see
/// `git::merged_branches`).
#[tauri::command]
async fn merged_branches(
    repos: tauri::State<'_, Repos>,
    repo: RepoId,
) -> Result<Vec<MergedBranch>, String> {
    on_folder(&repos, &repo, Request::Listing, git::merged_branches).await
}

/// Worktrees of the repository, main worktree first.
#[tauri::command]
async fn list_worktrees(
    repos: tauri::State<'_, Repos>,
    repo: RepoId,
) -> Result<Vec<Worktree>, String> {
    on_folder(&repos, &repo, Request::Listing, git::list_worktrees).await
}

/// Whether the tab's folder no longer exists, or leads elsewhere (see
/// [`FolderState`]): the page asks when the repository can't be read.
#[tauri::command]
async fn folder_state(repos: tauri::State<'_, Repos>, repo: RepoId) -> Result<FolderState, String> {
    let repos = repos.inner().clone();
    request(Request::Listing, move || repos.folder_state(&repo)).await
}

/// Accept only an exact match from a fresh, checked listing. Never look
/// up a path supplied by the page on disk. For the current worktree keep
/// the source tab's spelling (a symlink, another case, or a subfolder).
fn review_folder(folder: Folder, path: &str) -> Result<Folder, String> {
    git::list_worktrees(folder.real())?
        .into_iter()
        .find(|w| w.path == path)
        .and_then(|w| {
            if w.opened {
                Some(folder)
            } else {
                // The folder that was checked, not where its path leads by now.
                Some(Folder::found(w.path.into(), w.real?))
            }
        })
        .ok_or_else(|| "That worktree is no longer available. Choose another folder.".to_owned())
}

#[tauri::command]
async fn review_worktree(
    app: tauri::AppHandle,
    repo: RepoId,
    path: String,
) -> Result<PickedRepo, String> {
    use tauri::Manager;
    let (repos, source) = (app.state::<Repos>().inner().clone(), repo.clone());
    let checked = request(Request::Listing, move || {
        review_folder(repos.folder(&source)?, &path)
    })
    .await?;
    // Only after the request succeeds: a timeout must never add a tab.
    blocking(move || app.state::<Repos>().pick_from(Some(&repo), checked)).await
}

/// Temporary counts for the picker must never evict a tab's live comparison.
#[tauri::command]
async fn change_count(
    repos: tauri::State<'_, Repos>,
    repo: RepoId,
    a: Side,
    path: String,
) -> Result<usize, String> {
    on_folder(&repos, &repo, Request::Comparison, move |folder| {
        let b = Side::Worktree { path };
        Ok(git::compare_with(folder, &a, &b, git::Options::default())?
            .files()
            .len())
    })
    .await
}

/// What `changed_files` returns: the files that differ, the id of the
/// comparison to read their contents from, and what was left out.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChangedFiles {
    comparison: ComparisonId,
    files: Vec<ChangedFile>,
    nested: PerSide,
    linked: PerSide,
    /// Ignored files and folders of each worktree side, names only (see
    /// [`Comparison::take_ignored_files`]); empty unless the page asked for
    /// them, and then at most [`git::IgnoredLimits`] per side.
    ignored: PerSide,
    /// Whether and why a side's `ignored` was cut short: `"limit"` (the
    /// first names are kept) or `"walk"` (some folders weren't fully listed).
    ignored_cut_short: IgnoredCutShort,
}

/// What `changed_files` collects: ignored names only when the page asks
/// with `show_ignored` set to true. The option is off when left out, so a
/// page that doesn't know about it never gets them, and the comparison
/// doesn't even collect them.
fn compare_options(show_ignored: Option<bool>) -> git::Options {
    git::Options {
        ignored_names: show_ignored == Some(true),
        ..git::Options::default()
    }
}

/// Files that differ between A and B. The comparison is kept (see
/// `comparisons.rs`), so the previews show the same state as the list.
/// With `show_ignored` (`showIgnored` on the page; off when left out), the
/// reply also names each worktree side's ignored files, never their
/// content.
#[tauri::command]
async fn changed_files(
    repos: tauri::State<'_, Repos>,
    comparisons: tauri::State<'_, Comparisons<Comparison>>,
    repo: RepoId,
    a: Side,
    b: Side,
    show_ignored: Option<bool>,
) -> Result<ChangedFiles, String> {
    let ticket = comparisons.start();
    let options = compare_options(show_ignored);
    let comparison = on_folder(&repos, &repo, Request::Comparison, move |folder| {
        git::compare_with(folder, &a, &b, options)
    })
    .await?;
    keep_comparison(&repos, &comparisons, ticket, repo, Shown::Sides, comparison)
}

/// Keeps `comparison` for its previews (see `comparisons.rs`) and returns
/// what the page gets of it.
fn keep_comparison(
    repos: &Repos,
    comparisons: &Comparisons<Comparison>,
    ticket: Ticket,
    repo: RepoId,
    shown: Shown,
    mut comparison: Comparison,
) -> Result<ChangedFiles, String> {
    let files = comparison.files().to_vec();
    let nested = comparison.nested_folders();
    let linked = comparison.linked_files();
    // Taken out before the comparison is kept for its previews.
    let ignored = comparison.take_ignored_files();
    let ignored_cut_short = comparison.ignored_cut_short();
    // Kept only if the tab is still open (see `Comparisons::add`).
    let added = comparisons.add(ticket, repo, shown, comparison, |repo| repos.is_open(repo));
    // Dropping a comparison deletes its snapshot folder: off the async workers.
    let (id, dropped) = match added {
        Ok(added) => added,
        Err(closed) => {
            tauri::async_runtime::spawn_blocking(move || drop(closed));
            return Err(repos::CLOSED.to_owned());
        }
    };
    if let Some(dropped) = dropped {
        tauri::async_runtime::spawn_blocking(move || drop(dropped));
    }
    // Newer comparisons already took every place: the page has moved on.
    let id = id.ok_or("this comparison is out of date; press Refresh")?;
    Ok(ChangedFiles {
        comparison: id,
        files,
        nested,
        linked,
        ignored,
        ignored_cut_short,
    })
}

/// Old (A) and new (B) content of one file that `changed_files` listed for
/// `comparison`, named by its `id` from that list.
#[tauri::command]
async fn file_contents(
    comparisons: tauri::State<'_, Comparisons<Comparison>>,
    comparison: ComparisonId,
    file: String,
) -> Result<FileContents, String> {
    let comparison = comparisons.get(&comparison)?;
    request(Request::Preview, move || comparison.file_contents(&file)).await
}

/// Added and removed lines of the files `files` (ids from `changed_files`'s
/// list; at most `git::MAX_COUNTED_FILES`) of `comparison`, in the same
/// order. `null` for a binary or too large file, or one that can't be read.
/// The page asks for the rows it shows, after the list.
#[tauri::command]
async fn line_counts(
    comparisons: tauri::State<'_, Comparisons<Comparison>>,
    comparison: ComparisonId,
    files: Vec<String>,
) -> Result<Vec<Option<LineCounts>>, String> {
    let comparison = comparisons.get(&comparison)?;
    request(Request::Preview, move || comparison.line_counts(&files)).await
}

/// B's folders `folders` in `comparison` (each by its id, `""` for the
/// top): their folders and the files the comparison didn't list as
/// changed, as the comparison saw them. For the Files tab's "All".
#[tauri::command]
async fn folder_entries(
    comparisons: tauri::State<'_, Comparisons<Comparison>>,
    comparison: ComparisonId,
    folders: Vec<String>,
) -> Result<Vec<FolderListing>, String> {
    let comparison = comparisons.get(&comparison)?;
    request(Request::Listing, move || {
        comparison.folder_entries(&folders)
    })
    .await
}

/// The content of a file of B that `comparison` didn't list as changed
/// (so A has the same), named by its id from [`folder_entries`].
#[tauri::command]
async fn unchanged_file(
    comparisons: tauri::State<'_, Comparisons<Comparison>>,
    comparison: ComparisonId,
    file: String,
) -> Result<FileContent, String> {
    let comparison = comparisons.get(&comparison)?;
    request(Request::Preview, move || comparison.unchanged_file(&file)).await
}

/// The agents installed for "ask why" and the one to ask (see `ask.rs`).
/// Asked each time a card opens: an agent installed while the app runs
/// counts at once.
#[tauri::command]
async fn ask_agents(app: tauri::AppHandle) -> Result<Agents, String> {
    use tauri::Manager;
    // Looking for the programs reads the disk: off the main thread.
    blocking(move || Ok(app.state::<Choice>().agents())).await
}

/// Keeps `agent` as the one "ask why" asks when both are installed.
#[tauri::command]
async fn choose_ask_agent(app: tauri::AppHandle, agent: AgentKind) -> Result<(), String> {
    use tauri::Manager;
    // Saving writes the settings file: off the main thread.
    blocking(move || app.state::<Choice>().choose(agent)).await
}

/// Asks the user's `agent` (Claude Code or Codex) `question` about lines
/// `first_line` to `last_line` (from 1, both included) of `side` of the
/// changed file `file` of `comparison`, and returns its answer (see
/// `ask.rs`). The page sends only these names and numbers: what the agent
/// reads comes from the kept comparison. `ticket` is the page's number for
/// this ask, for `stop_ask`; an ask still running is stopped.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn ask_why(
    comparisons: tauri::State<'_, Comparisons<Comparison>>,
    asks: tauri::State<'_, Asks>,
    comparison: ComparisonId,
    file: String,
    side: AskSide,
    first_line: u32,
    last_line: u32,
    question: String,
    agent: AgentKind,
    ticket: u32,
) -> Result<Answer, String> {
    let comparison = comparisons.get(&comparison)?;
    let question = ask::checked_question(&question)?;
    let selection = Selection {
        side,
        first: first_line,
        last: last_line,
    };
    let stop = asks.start(ticket);
    let running = std::sync::Arc::clone(&stop);
    let answer = async {
        let context = request(Request::Preview, move || {
            comparison.ask_context(&file, selection)
        })
        .await?;
        // Not a request on the repository: the agent has its own time limit
        // and is killed at it (see `ask/agent.rs`).
        blocking(move || ask::ask(&context, &question, agent, &stop)).await
    }
    .await;
    asks.finish(&running);
    answer
}

/// Whether `comparison` is still kept (see `comparisons.rs`): a diff can
/// stay on screen after its comparison was dropped, and "ask why" then
/// offers to load it again instead of failing.
#[tauri::command]
async fn comparison_kept(
    comparisons: tauri::State<'_, Comparisons<Comparison>>,
    comparison: ComparisonId,
) -> Result<bool, String> {
    Ok(comparisons.get(&comparison).is_ok())
}

/// Stops the ask the page numbered `ticket`, if it is still running: its
/// agent is killed and its `ask_why` fails.
#[tauri::command]
async fn stop_ask(asks: tauri::State<'_, Asks>, ticket: u32) -> Result<(), String> {
    asks.stop(ticket);
    Ok(())
}

/// Watches what the page compares (see `watch.rs`): the worktrees of the
/// worktree sides among `sides` (at most two) and the repository's git
/// folder. `on_change` hears `changed` about 1.5 s after the last change
/// (at least every 10 s while changes go on), and `trouble` once if the
/// system reports an error. Replaces the page's last watch; `order` grows
/// with each call the page makes, since the calls may not start in the order
/// it made them. An error means
/// this call watches nothing, also when a newer call or the tab's close came
/// first (a page still waiting for it then refreshes on a timer).
#[tauri::command]
async fn watch_sides(
    repos: tauri::State<'_, Repos>,
    watching: tauri::State<'_, Watching>,
    repo: RepoId,
    sides: Vec<Side>,
    order: u64,
    on_change: Channel<Signal>,
) -> Result<(), String> {
    let ticket = watching.start(order);
    // Checking the worktrees and, on Linux, adding a watch per folder touch
    // the disk: one request, with a listing's time limit.
    let started = on_folder(&repos, &repo, Request::Listing, move |folder| {
        let targets = git::watch_targets(folder, &sides)?;
        // The page may be gone (reloaded): then no one is listening.
        watch::start(targets, move |signal| drop(on_change.send(signal)))
    })
    .await;
    let (watch, result) = match started {
        Ok(watch) => (Some(watch), Ok(())),
        Err(e) => (None, Err(e)),
    };
    // A failed call still stops the last watch: it watched other sides.
    let (kept, dropped) = watching.keep(ticket, &repo, watch, || repos.is_open(&repo));
    // Stopping a watch waits for the system: off the async workers.
    if let Some(dropped) = dropped {
        tauri::async_runtime::spawn_blocking(move || drop(dropped));
    }
    watch_answer(kept, result)
}

/// What a `watch_sides` call answers. A watch that isn't kept is an error
/// even if it started: a page still waiting for it then refreshes on a timer.
fn watch_answer(kept: bool, result: Result<(), String>) -> Result<(), String> {
    if !kept {
        return result.and(Err("the folders aren't watched: try Refresh".to_owned()));
    }
    result
}

/// The picker's result, once the user closes it.
type Picker = Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>>;

/// What a picker asks for.
enum Pick {
    /// A repository folder.
    Repo,
    /// The git program, starting in the folder of the git in use.
    Git(Option<std::path::PathBuf>),
}

/// Asks the user to pick a repository folder with the system's folder
/// picker. `None` when the user cancels, the window is gone or a picker is
/// already open.
///
/// The page can't choose the dialog's options or starting folder. It gets
/// back an id for the picked folder (the only way to name it in later calls)
/// and its path, for display.
///
/// The folder opens as the tab shown (see `repos.rs`): a new one goes last,
/// one already open keeps its tab.
#[tauri::command]
async fn pick_repo(window: tauri::WebviewWindow) -> Result<Option<PickedRepo>, String> {
    // One picker at a time: a second click before the first picker appears
    // would otherwise open another one, and the last answer would win.
    if PICKER_OPEN.swap(true, Ordering::SeqCst) {
        return Ok(None);
    }
    let _open = PickerOpen;
    use tauri::Manager;
    let app = window.app_handle().clone();
    let Some(picker) = start_picker(window, Pick::Repo).await? else {
        return Ok(None);
    };
    let Some(folder) = picker.await else {
        return Ok(None);
    };
    let path = folder.path().to_owned();
    // Only after the request succeeds: a timeout must never add a tab.
    let folder = request(Request::Listing, move || Folder::find(path)).await?;
    // Saving the tabs writes the settings file: off the async workers.
    blocking(move || {
        let picked = app.state::<Repos>().pick(folder)?;
        if let Some(old) = &picked.replaces {
            forget(&app, old);
        }
        Ok(Some(picked))
    })
    .await
}

/// The open tabs, in order, and the one shown last: at first, those open
/// when the app last quit (see `repos.rs`).
#[tauri::command]
async fn open_repos(repos: tauri::State<'_, Repos>) -> Result<OpenRepos, String> {
    Ok(repos.open())
}

/// Closes the tab `repo`: its folder is no longer approved, its kept
/// comparisons are dropped (no preview reads it any more), and the next
/// start doesn't open it. An id that isn't open is ignored. The tab's watch
/// stops too, if it is the current one. An error says only that the tabs couldn't be saved:
/// the tab is closed all the same, but may open again at the next start.
#[tauri::command]
async fn close_repo(app: tauri::AppHandle, repo: RepoId) -> Result<(), String> {
    use tauri::Manager;
    // Off the async workers: saving the tabs writes the settings file, and
    // dropping comparisons and a watch waits for the disk and the system.
    blocking(move || {
        let saved = app.state::<Repos>().close(&repo);
        // After `close`: a watch kept from here on finds the tab closed.
        forget(&app, &repo);
        saved
    })
    .await
}

/// Drops what is kept for the tab `repo`: its pull requests, comparisons and
/// watch. For a tab closed, or replaced (see `PickedRepo::replaces`). Waits for the
/// disk and the system: off the async workers.
fn forget(app: &tauri::AppHandle, repo: &RepoId) {
    use tauri::Manager;
    app.state::<pulls::Pulls>().forget(repo);
    drop(app.state::<Comparisons<Comparison>>().drop_repo(repo));
    drop(app.state::<Watching>().forget(repo));
}

/// Remembers `repo` as the tab shown, for the next start. An id that isn't
/// open is ignored.
#[tauri::command]
async fn show_repo(app: tauri::AppHandle, repo: RepoId) -> Result<(), String> {
    use tauri::Manager;
    blocking(move || {
        app.state::<Repos>().show(&repo);
        Ok(())
    })
    .await
}

/// Tells the page, through `on_open`, of each folder or file another program
/// asks ClueDiff to open (see `open.rs`), from those that came before the
/// page was there. Replaces the page's last listener.
#[tauri::command]
async fn listen_opens(
    opens: tauri::State<'_, Opens>,
    on_open: Channel<Opened>,
) -> Result<(), String> {
    opens.listen(move |opened| on_open.send(opened).is_ok());
    Ok(())
}

/// Opens the user guide in the browser, at `section` if any: the page names
/// a section, never an address (see `guide.rs`).
#[tauri::command]
async fn open_guide(section: Option<guide::Section>) -> Result<(), String> {
    blocking(move || guide::open(section)).await
}

/// The open or the closed pull requests of the repository on GitHub, for the
/// PR tab, or why there is no list (see `pulls.rs`). On the network, through
/// the user's GitHub CLI: the page asks when the user shows that list and on
/// Refresh.
#[tauri::command]
async fn pull_requests(
    app: tauri::AppHandle,
    repo: RepoId,
    which: pulls::Which,
) -> Result<pulls::PullRequests, String> {
    use tauri::Manager;
    let folder = on_folder(&app.state::<Repos>(), &repo, Request::Listing, |folder| {
        Ok(folder.to_owned())
    })
    .await?;
    blocking(move || {
        app.state::<pulls::Pulls>()
            .list(repo, &folder, which, |repo| {
                app.state::<Repos>().is_open(repo)
            })
    })
    .await
}

/// Opens the pull request `pull` of `github` in the PR tab, as the list the
/// page shows gave it: its commits,
/// downloaded from GitHub when the repository doesn't have them (see
/// `git/pull.rs`). Only a pull request this tab has listed, with the commits
/// that list gave.
#[tauri::command]
async fn pull_commits(
    app: tauri::AppHandle,
    repo: RepoId,
    github: String,
    pull: pulls::ListedPull,
) -> Result<pulls::PullCommits, String> {
    use tauri::Manager;
    let (repos, tab) = (app.state::<Repos>().inner().clone(), repo.clone());
    on_folder(&repos, &tab, Request::Download, move |folder| {
        app.state::<pulls::Pulls>()
            .open_commits(folder, repo, &github, pull, |repo| {
                app.state::<Repos>().is_open(repo)
            })
    })
    .await
}

/// The files that the pull request `pull` (from `pull_commits`) changes, or
/// only its commit `commit`. Kept like `changed_files`' comparison, for the
/// same previews and line counts.
#[tauri::command]
async fn pull_files(
    app: tauri::AppHandle,
    repo: RepoId,
    pull: pulls::PullId,
    commit: Option<String>,
) -> Result<ChangedFiles, String> {
    use tauri::Manager;
    let repos = app.state::<Repos>();
    let comparisons = app.state::<Comparisons<Comparison>>();
    let pulled = app.state::<pulls::Pulls>().opened_as(&repo, &pull)?;
    let ticket = comparisons.start();
    let comparison = on_folder(&repos, &repo, Request::Comparison, move |folder| {
        pulled.compare(folder, commit.as_deref())
    })
    .await?;
    keep_comparison(&repos, &comparisons, ticket, repo, Shown::Pull, comparison)
}

/// Opens pull request `number` of `github`, the repository the page's list is
/// from, in the browser: never an address, and only a repository this tab
/// has listed.
#[tauri::command]
async fn open_pull_request(
    app: tauri::AppHandle,
    repo: RepoId,
    github: String,
    number: u32,
) -> Result<(), String> {
    use tauri::Manager;
    // Only for an open tab: a list that comes in after its tab was closed is
    // still remembered.
    if !app.state::<Repos>().is_open(&repo) {
        return Err(repos::CLOSED.to_owned());
    }
    blocking(move || app.state::<pulls::Pulls>().open(&repo, &github, number)).await
}

/// Hears the menu items the page handles (see `menu.rs`).
#[tauri::command]
async fn listen_menu(
    requests: tauri::State<'_, menu::Requests>,
    on_item: Channel<menu::Item>,
) -> Result<(), String> {
    requests.listen(move |item| on_item.send(item).is_ok());
    Ok(())
}

/// The "Use with Claude Code / Codex" panel: what is installed, and what installing
/// the plugin does (see `install.rs` and `plugin.rs`). Only what is read at
/// once: whether each plugin is installed comes from [`plugin_status`].
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UseWithAgents {
    /// Where the command goes.
    link: &'static str,
    command: CommandStatus,
    claude: PluginSetup,
    codex: PluginSetup,
    handler: Option<codex_handler::Status>,
    /// The plugin's id in Claude Code, for the command that turns it on.
    plugin_id: &'static str,
    /// The skill the plugin ships.
    skill: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandStatus {
    #[cfg(unix)]
    state: install::CommandState,
    /// Why it can't be installed from this copy of the app.
    problem: Option<String>,
    /// `problem` is only that the app must be moved first: not a failure.
    must_move: bool,
    /// The lines to paste into Terminal, when the user may not change the
    /// folder without a password (see `install.rs`).
    #[cfg(unix)]
    terminal: Option<install::Terminal>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum PluginStatus {
    Unavailable {
        error: String,
    },
    Installed,
    /// Installed at an older version than the one this app ships.
    Outdated {
        installed: String,
        shipped: String,
    },
    /// Installed for the user, but turned off.
    TurnedOff,
    Missing,
    /// The agent was found but couldn't list plugins.
    Unknown {
        error: String,
    },
}

/// The app's own script, if it may be installed from this copy.
#[cfg(unix)]
fn app_script(app: &tauri::AppHandle) -> (std::path::PathBuf, Result<std::path::PathBuf, String>) {
    use tauri::Manager;
    let resources = app.path().resource_dir().unwrap_or_default();
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let script = install::app_script(&resources, home.as_deref());
    (resources.join("cluediff"), script)
}

/// Ask why's advice on a missing agent ends "then ask again"; in the
/// "Use with" panel there is nothing to ask (CD-407).
#[cfg(unix)]
fn for_panel(message: String) -> String {
    match message.strip_suffix("then ask again.") {
        Some(start) => format!("{start}then come back to this panel."),
        None => message,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginSetup {
    commands: Vec<String>,
    /// Runs before them when another release's source is there.
    remove_source: String,
}

#[cfg(unix)]
fn setup(kind: AgentKind, version: &str) -> PluginSetup {
    let line = |words: &Vec<String>| format!("{} {}", kind.program(), words.join(" "));
    PluginSetup {
        commands: plugin::commands(kind, version).iter().map(line).collect(),
        remove_source: line(&plugin::remove_source(kind)),
    }
}

/// Whether one agent's plugin is installed. The agent answers this itself
/// and may be slow or hang, so each has its own call: the panel shows the
/// rest meanwhile (CD-421).
#[cfg(unix)]
#[tauri::command]
async fn plugin_status(agent: AgentKind) -> Result<PluginStatus, String> {
    blocking(move || Ok(status_of(agent))).await
}

#[cfg(unix)]
fn status_of(kind: AgentKind) -> PluginStatus {
    match ask::agent::Agent::find(kind) {
        Err(ask::agent::Missing::NotFound(_)) => PluginStatus::Unavailable {
            error: format!(
                "{name} not found. Install it (with Homebrew: brew install --cask {}) and sign \
                 in, then come back to this panel.",
                if kind == AgentKind::Claude {
                    "claude-code"
                } else {
                    "codex"
                },
                name = match kind {
                    AgentKind::Claude => "Claude Code",
                    AgentKind::Codex => "Codex CLI",
                },
            ),
        },
        Err(ask::agent::Missing::Refused(error)) => PluginStatus::Unavailable {
            error: for_panel(error),
        },
        Ok(agent) => match plugin::status(&agent) {
            Ok(plugin::Status::UpToDate) => PluginStatus::Installed,
            Ok(plugin::Status::Outdated(installed)) => PluginStatus::Outdated {
                installed,
                shipped: plugin::shipped_version(),
            },
            Ok(plugin::Status::Off) => PluginStatus::TurnedOff,
            Ok(plugin::Status::Missing) => PluginStatus::Missing,
            Err(error) => PluginStatus::Unknown { error },
        },
    }
}

#[cfg(unix)]
#[tauri::command]
async fn use_with_agents(app: tauri::AppHandle) -> Result<UseWithAgents, String> {
    let version = app.package_info().version.to_string();
    blocking(move || {
        let (bundled, script) = app_script(&app);
        let link = std::path::Path::new(install::LINK);
        let command = CommandStatus {
            state: install::state(link, &bundled),
            terminal: (!install::can_write(link)).then(|| install::terminal(link, &bundled)),
            problem: script.err(),
            must_move: bundled.parent().is_some_and(|resources| {
                let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
                !install::in_applications(resources, home.as_deref())
            }),
        };
        let handler = codex_handler::home().map(|home| {
            command
                .problem
                .as_ref()
                .map_or_else(
                    || codex_handler::status(&home, &bundled),
                    |problem| Err(problem.clone()),
                )
                .unwrap_or_else(|error| codex_handler::Status::Blocked { error })
        });
        Ok(UseWithAgents {
            link: install::LINK,
            command,
            claude: setup(AgentKind::Claude, &version),
            codex: setup(AgentKind::Codex, &version),
            handler,
            plugin_id: plugin::PLUGIN_ID,
            skill: plugin::SKILL,
        })
    })
    .await
}

/// Installs the `cluediff` command, where the user may write to its folder.
#[cfg(unix)]
#[tauri::command]
async fn install_command(app: tauri::AppHandle) -> Result<(), String> {
    blocking(move || {
        let script = app_script(&app).1?;
        install::install(std::path::Path::new(install::LINK), &script)
    })
    .await
}

/// Removes the `cluediff` command, only if it's ClueDiff's.
#[cfg(unix)]
#[tauri::command]
async fn remove_command(app: tauri::AppHandle) -> Result<(), String> {
    blocking(move || {
        let (bundled, _) = app_script(&app);
        install::remove(std::path::Path::new(install::LINK), &bundled)
    })
    .await
}

/// Installs an agent's plugin, or updates it to the one this app ships.
/// Each agent's skill needs the shared command.
#[cfg(unix)]
#[tauri::command]
async fn install_plugin(app: tauri::AppHandle, agent: AgentKind) -> Result<(), String> {
    let version = app.package_info().version.to_string();
    blocking(move || {
        let bundled = app_script(&app).1?;
        if install::state(std::path::Path::new(install::LINK), &bundled)
            != install::CommandState::Installed
        {
            return Err("Install the cluediff command first.".to_owned());
        }
        let agent = ask::agent::Agent::find(agent).map_err(|missing| for_panel(missing.into()))?;
        plugin::install(&agent, &version)
    })
    .await
}

/// The page supplies neither a config file nor a command. The handler
/// goes straight to the app launcher, independent of /usr/local/bin.
#[cfg(unix)]
#[tauri::command]
async fn enable_codex_handler(app: tauri::AppHandle) -> Result<(), String> {
    blocking(move || {
        let script = app_script(&app).1?;
        let home = codex_handler::home()
            .ok_or("Open Codex in the ChatGPT app first, then come back to this panel.")?;
        codex_handler::enable(&home, &script)
    })
    .await
}

/// Set while a picker is open (from the click until it closes).
static PICKER_OPEN: AtomicBool = AtomicBool::new(false);

/// Clears [`PICKER_OPEN`] however `pick_repo` or `choose_git` ends.
struct PickerOpen;

impl Drop for PickerOpen {
    fn drop(&mut self) {
        PICKER_OPEN.store(false, Ordering::SeqCst);
    }
}

/// Creates a picker on the main thread and returns it, to be awaited
/// anywhere. `None` when the window is no longer open; an error when macOS
/// can't create the picker (see `panel.rs`).
///
/// rfd reads the parent window as soon as the picker is created (on macOS it
/// asks the window's view for its `NSWindow`, and panics if there is none).
/// AppKit allows that only on the main thread, and commands run on Tauri's
/// worker threads. On the main thread the window can't close at the same
/// time, so checking that it is still visible first is reliable.
async fn start_picker(window: tauri::WebviewWindow, pick: Pick) -> Result<Option<Picker>, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let parent = window.clone();
    window
        .run_on_main_thread(move || {
            let create = || {
                if !matches!(parent.is_visible(), Ok(true)) {
                    return Ok(None);
                }
                #[cfg(target_os = "macos")]
                panel::check(objc2::MainThreadMarker::new().ok_or("not on the main thread")?)?;
                let dialog = rfd::AsyncFileDialog::new().set_parent(&parent);
                Ok(Some(match pick {
                    Pick::Repo => {
                        Box::pin(dialog.set_title("Open a git repository").pick_folder()) as Picker
                    }
                    Pick::Git(start) => {
                        let dialog = dialog.set_title("Choose the git program");
                        let dialog = match start {
                            Some(folder) => dialog.set_directory(folder),
                            None => dialog,
                        };
                        Box::pin(dialog.pick_file()) as Picker
                    }
                }))
            };
            // The receiver is waiting below; if it's gone, there is no one to tell.
            let _ = sender.send(create());
        })
        .map_err(|e| format!("couldn't open the picker: {e}"))?;
    // Waiting for the main thread is short, but blocking: off the async workers.
    tauri::async_runtime::spawn_blocking(move || receiver.recv())
        .await
        .map_err(|e| format!("couldn't open the picker: {e}"))?
        .map_err(|_| "the picker didn't start".to_owned())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // A macOS app may hold 256 files open by default, which overlapping
    // comparisons of a deep worktree can pass; if the system refuses more,
    // the app goes on with what it has.
    #[cfg(unix)]
    let _ = git::raise_open_files_limit();

    // Leftover temporary folders from a crash (they can hold copies of the
    // user's files); in the background so the window doesn't wait for it.
    std::thread::spawn(git::remove_stale_snapshots);

    let app = tauri::Builder::default()
        .manage(Repos::default())
        .manage(Opens::default())
        .manage(Comparisons::<Comparison>::default())
        .manage(Asks::default())
        .manage(pulls::Pulls::default())
        .manage(Choice::default())
        .manage(Watching::default())
        .manage(menu::Requests::default())
        // Tauri's default menu, but ⌘W is left to the page: it closes the
        // repo tab shown (see `menu.rs`).
        .menu(menu::build)
        .on_menu_event(menu::on_event)
        .invoke_handler(tauri::generate_handler![
            git_info,
            choose_git,
            use_automatic_git,
            list_branches,
            list_commits,
            branch_base,
            merged_branches,
            list_worktrees,
            folder_state,
            review_worktree,
            change_count,
            changed_files,
            file_contents,
            line_counts,
            folder_entries,
            unchanged_file,
            comparison_kept,
            ask_agents,
            choose_ask_agent,
            ask_why,
            stop_ask,
            pick_repo,
            open_repos,
            close_repo,
            show_repo,
            listen_opens,
            watch_sides,
            listen_menu,
            open_guide,
            use_with_agents,
            plugin_status,
            install_command,
            remove_command,
            install_plugin,
            enable_codex_handler,
            pull_requests,
            pull_commits,
            pull_files,
            open_pull_request,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    // The git the user chose, if any (see `git/which.rs`), and the tabs open
    // when the app last quit (see `repos.rs`). Not in `setup`: when a path
    // starts the app, macOS sends it (`Opened`) before that, and its tab
    // would be lost when the saved ones load.
    use tauri::Manager;
    if let Ok(folder) = app.path().app_config_dir() {
        git::load_settings(folder.join(settings::FILE_NAME));
        app.state::<Repos>().load(folder.join(settings::FILE_NAME));
        app.state::<Choice>().load(folder.join(settings::FILE_NAME));
    }

    app.run(|app, event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = &event {
            open::on_opened(app, urls);
        }
        // Dropping the kept comparisons deletes their snapshot folders.
        // Without this a normal quit left them behind until the next
        // start removed them.
        if let tauri::RunEvent::Exit = event {
            drop(app.state::<Comparisons<Comparison>>().clear());
            drop(app.state::<Watching>().clear());
            app.state::<pulls::Pulls>().quit();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel words Ask why's advice for itself; other messages pass as
    /// they are (CD-407).
    #[cfg(unix)]
    #[test]
    fn the_panel_says_to_come_back_not_to_ask_again() {
        assert_eq!(
            for_panel(
                "Install Codex with Homebrew (`brew install --cask codex`), then ask again."
                    .to_owned()
            ),
            "Install Codex with Homebrew (`brew install --cask codex`), then come back to this panel."
        );
        let other = "ClueDiff doesn't start the Codex at /x: someone else could replace it.";
        assert_eq!(for_panel(other.to_owned()), other);
    }

    /// A page loaded again after the clock went back numbers its watches below
    /// the one kept: it must hear that nothing watches, not that all is well.
    #[test]
    fn a_watch_refused_as_older_answers_with_an_error() {
        let watching = super::Watching::default();
        let tab: super::RepoId = serde_json::from_value("a".into()).unwrap();
        let answer = |order| {
            let ticket = watching.start(order);
            let (kept, _) = watching.keep(ticket, &tab, None, || true);
            super::watch_answer(kept, Ok(()))
        };
        assert!(answer(100).is_ok());
        assert!(answer(5).is_err());
    }

    /// Ignored names are collected only when the page turns the option
    /// on: off when left out.
    #[test]
    fn ignored_names_are_off_unless_asked_for() {
        for off in [None, Some(false)] {
            assert!(!compare_options(off).ignored_names, "{off:?}");
        }
        assert!(compare_options(Some(true)).ignored_names);
    }

    /// The window may call exactly these commands. Granting one more must
    /// be a deliberate change to this list.
    #[test]
    fn grants_only_the_commands_the_ui_uses() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(
            capability["permissions"],
            serde_json::json!([
                "allow-git-info",
                "allow-choose-git",
                "allow-use-automatic-git",
                "allow-list-branches",
                "allow-list-commits",
                "allow-branch-base",
                "allow-merged-branches",
                "allow-list-worktrees",
                "allow-folder-state",
                "allow-review-worktree",
                "allow-change-count",
                "allow-changed-files",
                "allow-file-contents",
                "allow-line-counts",
                "allow-folder-entries",
                "allow-unchanged-file",
                "allow-comparison-kept",
                "allow-ask-agents",
                "allow-choose-ask-agent",
                "allow-ask-why",
                "allow-stop-ask",
                "allow-pick-repo",
                "allow-open-repos",
                "allow-close-repo",
                "allow-show-repo",
                "allow-listen-opens",
                "allow-watch-sides",
                "allow-listen-menu",
                "allow-open-guide",
                "allow-use-with-agents",
                "allow-plugin-status",
                "allow-install-command",
                "allow-remove-command",
                "allow-install-plugin",
                "allow-enable-codex-handler",
                "allow-pull-requests",
                "allow-pull-commits",
                "allow-pull-files",
                "allow-open-pull-request",
                // ⌘W with no repo tab open closes the window (see `menu.rs`).
                "core:window:allow-close",
            ])
        );
        assert_eq!(capability["windows"], serde_json::json!(["main"]));
    }

    /// What Tauri granted the windows in this very build, as its build
    /// script resolved it (`build.rs`): only `default.json` now, as no
    /// feature is behind the switch (T291). One that is gets a capability
    /// file of its own, expected here only with the switch on. CI runs this
    /// with it on and off. What to expect comes from the environment, as for
    /// the build script, never from the build itself: a switch stuck on or
    /// off fails here.
    #[test]
    fn unfinished_commands_are_granted_only_in_builds_that_have_them() {
        let on = match std::env::var("CLUEDIFF_UNFINISHED").as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => cfg!(debug_assertions),
        };
        assert_eq!(cfg!(unfinished), on, "the switch isn't as asked");
        let granted: serde_json::Value =
            serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/capabilities.json")))
                .unwrap();
        let names: Vec<&String> = granted.as_object().unwrap().keys().collect();
        assert_eq!(names, ["default"]);
    }
}
