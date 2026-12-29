//! Tests on a sample repository with two worktrees, built in a temporary
//! folder:
//!
//! - `repo/` (main worktree, branch `main`, clean)
//! - `agent/` (worktree on branch `agent`, with uncommitted changes)
//! - branch `feature`: one commit on top of `main`

use super::context::MAX_SELECTED_LINES;
use super::runner::*;
use super::temp::*;
#[cfg(unix)]
use super::view::NO_HARD_LINKS;
use super::view::VIEWS_BUILT;
use super::*;
use std::ffi::OsStr;
use std::process::Command;
use std::time::{Instant, SystemTime};

mod pull;

const OLD_TXT: &str = "line one\nline two\nline three\nline four\nline five\n";

struct Sample {
    tmp: TempDir,
    repo: PathBuf,
    agent: PathBuf,
    /// The first commit (`main`).
    base: String,
}

/// Plain git for building the sample, isolated from the user's config.
/// Not hardened: test setup only.
fn setup_git(dir: &Path, args: &[&str]) -> String {
    setup_git_env(dir, args, &[])
}

/// `setup_git` with extra environment variables.
fn setup_git_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
    let out = plain_git(dir)
        .args(args)
        .envs(env.iter().copied())
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// An unhardened git command, isolated from the user's config.
///
/// Background maintenance is off: after a commit, git may repack in a
/// detached process that removes object folders while the test still writes
/// to them.
fn plain_git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_COUNT", "2")
        .env("GIT_CONFIG_KEY_0", "maintenance.auto")
        .env("GIT_CONFIG_VALUE_0", "false")
        .env("GIT_CONFIG_KEY_1", "gc.auto")
        .env("GIT_CONFIG_VALUE_1", "0")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com");
    cmd
}

fn write(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

/// `path` as git reads it in a file or URL. On Windows, `fs::canonicalize`
/// returns `\\?\C:\…` and `\\?\UNC\server\share\…` paths, which git doesn't
/// understand: turn them into `C:/…` and `//server/share/…`.
fn git_path(path: &Path) -> String {
    let p = path.to_string_lossy();
    if cfg!(windows) {
        let plain = match p.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => p.strip_prefix(r"\\?\").unwrap_or(&p).to_string(),
        };
        plain.replace('\\', "/")
    } else {
        p.into_owned()
    }
}

/// A `file://` URL for the repository at `path` (`file:///C:/…` on Windows).
/// Git decodes `%XX` in URLs, so a literal `%` becomes `%25`.
fn file_url(path: &Path) -> String {
    let p = git_path(path).replace('%', "%25");
    if p.starts_with('/') {
        format!("file://{p}")
    } else {
        format!("file:///{p}")
    }
}

fn sample() -> Sample {
    sample_in(TempDir::new("cluediff-test").unwrap())
}

/// A sample on the private folder's disk, where the view can hard-link its
/// objects (the temp folder may be on another one, e.g. in memory on Linux).
#[cfg(unix)]
fn sample_on_private_disk() -> Sample {
    sample_in(TempDir::new_in(&private_dir().unwrap(), "test").unwrap())
}

fn sample_in(tmp: TempDir) -> Sample {
    let root = fs::canonicalize(tmp.path()).unwrap();
    let repo = root.join("repo");
    let agent = root.join("agent");
    setup_git(&root, &["init", "-q", "-b", "main", "repo"]);

    write(&repo.join("a.txt"), "alpha\n");
    write(&repo.join("b.txt"), "bravo\n");
    write(&repo.join("old.txt"), OLD_TXT);
    write(&repo.join("img.bin"), [0u8, 1, 2, 0, 255]);
    write(&repo.join(".gitignore"), "*.log\n");
    setup_git(&repo, &["add", "."]);
    setup_git(&repo, &["commit", "-q", "-m", "first commit"]);
    let base = setup_git(&repo, &["rev-parse", "HEAD"]);

    // Branch `feature`: modify, delete, rename, change a binary, add.
    setup_git(&repo, &["checkout", "-q", "-b", "feature"]);
    write(&repo.join("a.txt"), "alpha changed\n");
    fs::remove_file(repo.join("b.txt")).unwrap();
    fs::rename(repo.join("old.txt"), repo.join("new.txt")).unwrap();
    write(&repo.join("img.bin"), [0u8, 9, 9, 0, 255]);
    write(&repo.join("c.txt"), "charlie\n");
    setup_git(&repo, &["add", "-A"]);
    setup_git(&repo, &["commit", "-q", "-m", "feature work"]);
    setup_git(&repo, &["checkout", "-q", "main"]);

    // Worktree `agent` on a new branch at `main`, with uncommitted work:
    // unstaged edit, staged new file, untracked file, deleted file,
    // rename on disk only, and an ignored file.
    setup_git(
        &repo,
        &["worktree", "add", "-q", "-b", "agent", "../agent", "main"],
    );
    write(&agent.join("a.txt"), "alpha from agent\n");
    write(&agent.join("staged.txt"), "staged\n");
    setup_git(&agent, &["add", "staged.txt"]);
    write(&agent.join("untracked.txt"), "untracked\n");
    fs::remove_file(agent.join("b.txt")).unwrap();
    fs::rename(agent.join("old.txt"), agent.join("moved.txt")).unwrap();
    write(&agent.join("secret.log"), "ignored secret\n");

    Sample {
        tmp,
        repo,
        agent,
        base,
    }
}

fn rev(r: &str) -> Side {
    Side::Rev { rev: r.to_string() }
}

/// A worktree side for `path`, spelled as `list_worktrees` returns it (what
/// the UI sends back).
fn wt(path: &Path) -> Side {
    Side::Worktree {
        path: git_path(path),
    }
}

/// Changed files as sorted "<kind> <old> -> <path>" lines (display labels).
fn summary(files: &[ChangedFile]) -> Vec<String> {
    let mut lines: Vec<String> = files
        .iter()
        .map(|f| {
            let mut s = format!("{:?} ", f.kind);
            if let Some(old) = &f.old_path {
                s += &format!("{} -> ", label(old));
            }
            s += &label(&f.path);
            s
        })
        .collect();
    lines.sort();
    lines
}

fn text(t: &str) -> FileContent {
    FileContent::Text {
        text: t.to_string(),
    }
}

/// The files of a comparison of A and B.
fn changed_files(repo: &Path, a: &Side, b: &Side) -> Result<Vec<ChangedFile>, String> {
    compare(repo, a, b).map(|c| c.files)
}

/// One file's contents, read from a fresh comparison of A and B.
fn file_contents(
    repo: &Path,
    a: &Side,
    b: &Side,
    path: &str,
    old_path: Option<&str>,
) -> Result<FileContents, String> {
    compare(repo, a, b)?.file_contents_at(path, old_path)
}

impl Comparison {
    /// Test shorthand: the contents of the listed file with these (UTF-8)
    /// paths, by its id.
    fn file_contents_at(&self, path: &str, old_path: Option<&str>) -> Result<FileContents, String> {
        self.file_contents(&file_id(old_path.map(str::as_bytes), path.as_bytes()))
    }
}

/// The snapshot of `worktree` (its top folder), as a comparison builds it,
/// and the view it was built through.
fn snapshot_of(worktree: &Path) -> Result<(View, Resolved), String> {
    let (repo, view) = open(worktree)?;
    let snap = snapshot(&view, &repo, None)?;
    Ok((view, snap))
}

/// A runner call with no repository at all: `GIT_DIR` names a folder that
/// doesn't exist.
/// A deadline no test reaches.
fn far_deadline() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn no_repo_git(dir: &Path) -> Git {
    Git::new(dir).env("GIT_DIR", dir.join("no-git-folder"))
}

// --- Runner ---------------------------------------------------------------

#[test]
fn runner_kills_git_after_the_timeout() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let start = Instant::now();
    let err = no_repo_git(tmp.path())
        .args(["-c", "alias.slow=!sleep 5", "slow"])
        .timeout(Duration::from_millis(300))
        .run()
        .unwrap_err();
    assert!(err.contains("timed out"), "{err}");
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn runner_reports_git_errors() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let err = no_repo_git(tmp.path())
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap_err();
    assert!(err.starts_with("git rev-parse failed:"), "{err}");
}

// --- Listing --------------------------------------------------------------

/// CD-451: the chat folder and the agent's changes are in different tabs.
/// Advance main afterwards so a stale A gives a visibly wrong result.
#[test]
fn review_worktree_uses_the_selected_folders_base() {
    let tmp = TempDir::new("cluediff-review").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let main = root.join("repo");
    let agent = root.join("agent");
    setup_git(&root, &["init", "-q", "-b", "main", "repo"]);
    write(&main.join("base"), "start");
    setup_git(&main, &["add", "base"]);
    setup_git(&main, &["commit", "-qm", "base"]);
    let base = setup_git(&main, &["rev-parse", "HEAD"]);
    setup_git(&main, &["worktree", "add", "-b", "agent", "../agent"]);
    write(&main.join(".codex/environments/environment.toml"), "local");
    for batch in 0..2 {
        for n in 0..4 {
            write(
                &agent.join(format!("file-{batch}-{n}")),
                format!("change {batch}-{n}"),
            );
        }
        setup_git(&agent, &["add", "."]);
        setup_git(&agent, &["commit", "-qm", "four files"]);
    }
    let chosen = review_path(&main, &git_path(&agent)).unwrap();
    assert_eq!(chosen, agent);
    let count = |a: &str, b: &Path| changed_files(b, &rev(a), &wt(b)).unwrap().len();
    assert_eq!(count(&base, &chosen), 8);
    assert_eq!(count(&base, &main), 1);

    write(&main.join("base"), "new main");
    setup_git(&main, &["commit", "-qam", "advance main"]);
    let tip = setup_git(&main, &["rev-parse", "HEAD"]);
    let split = branch_base(&chosen, "refs/heads/agent", None)
        .unwrap()
        .unwrap();
    assert_eq!(split.fork, base);
    assert_eq!(count(&split.fork, &chosen), 8);
    assert_eq!(count(&tip, &chosen), 9);
    assert_eq!(count(&tip, &main), 1);
    write(&agent.join("base"), "local edit");
    write(&agent.join("new"), "untracked");
    assert_eq!(count(&split.fork, &chosen), 10);

    setup_git(&agent, &["checkout", "--detach"]);
    let detached = list_worktrees(&chosen)
        .unwrap()
        .into_iter()
        .find(|w| w.opened)
        .unwrap();
    assert_eq!(detached.branch, None);
    assert!(detached.head.is_some());
    assert_eq!(review_path(&chosen, &git_path(&main)).unwrap(), main);
    assert!(review_path(&main, &git_path(&root)).is_err());
    fs::rename(&agent, root.join("moved")).unwrap();
    assert!(review_path(&main, &git_path(&agent)).is_err());
    assert_eq!(list_worktrees(&main).unwrap().len(), 1);
}

#[test]
fn lists_branches_commits_and_worktrees() {
    let s = sample();

    let branches = list_branches(&s.repo).unwrap();
    let names: Vec<(&str, bool)> = branches
        .iter()
        .map(|b| (b.name.as_str(), b.current))
        .collect();
    assert_eq!(
        names,
        [("agent", false), ("feature", false), ("main", true)]
    );

    let commits = list_commits(&s.repo, "feature", 0, 10).unwrap();
    let summaries: Vec<&str> = commits.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(summaries, ["feature work", "first commit"]);
    assert_eq!(commits[1].id, s.base);
    assert_eq!(commits[0].author, "Test");
    assert_eq!(list_commits(&s.repo, "feature", 0, 1).unwrap().len(), 1);

    let worktrees = list_worktrees(&s.repo).unwrap();
    assert_eq!(worktrees.len(), 2);
    assert!(worktrees[0].main);
    assert_eq!(worktrees[0].branch.as_deref(), Some("main"));
    assert!(!worktrees[1].main);
    assert_eq!(worktrees[1].branch.as_deref(), Some("agent"));
    assert_eq!(fs::canonicalize(&worktrees[1].path).unwrap(), s.agent);
    assert_eq!(worktrees[1].head.as_deref(), Some(s.base.as_str()));
}

/// Each commit names its parents, first parent first; `skip` pages through
/// a history pinned to its newest commit.
/// The PR tab's remotes: the first address of each, from the repository's
/// own config; a file it includes is never read.
#[test]
fn lists_the_remotes_without_following_includes() {
    let s = sample();
    let included = s.repo.join("included");
    write(
        &included,
        "[remote \"evil\"]\n\turl = https://github.com/evil/app\n",
    );
    let config = s.repo.join(".git").join("config");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str(&format!(
        "[remote \"origin\"]\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n\
         \turl = git@github.com:octo/app.git\n\turl = /second\n\
         [include]\n\tpath = {}\n\
         [remote \"My.Fork\"]\n\turl = https://github.com/me/app\n",
        git_path(&included)
    ));
    write(&config, text);
    let remote = |name: &str, url: &str| (name.to_owned(), url.to_owned());
    let expected = [
        remote("origin", "git@github.com:octo/app.git"),
        remote("My.Fork", "https://github.com/me/app"),
    ];
    assert_eq!(remotes(&s.repo).unwrap(), expected);
    // The same from a linked worktree.
    assert_eq!(remotes(&s.agent).unwrap(), expected);
}

#[test]
fn commits_name_their_parents_and_page() {
    let s = sample();
    let feature = list_commits(&s.repo, "feature", 0, 10).unwrap();
    assert_eq!(feature[0].parents, std::slice::from_ref(&s.base));
    assert!(feature[1].parents.is_empty(), "first commit");

    // A merge of `feature` into `main`: `main`'s commit is the first parent.
    setup_git(
        &s.repo,
        &["merge", "-q", "--no-ff", "-m", "merge feature", "feature"],
    );
    let main = list_commits(&s.repo, "main", 0, 10).unwrap();
    assert_eq!(main.len(), 3);
    assert_eq!(main[0].summary, "merge feature");
    assert_eq!(main[0].parents, [s.base.clone(), feature[0].id.clone()]);

    // One commit per page, from the newest commit's id: the same commits,
    // and nothing past the end.
    let newest = main[0].id.clone();
    let paged: Vec<String> = (0..4)
        .flat_map(|skip| list_commits(&s.repo, &newest, skip, 1).unwrap())
        .map(|c| c.id)
        .collect();
    let all: Vec<String> = main.iter().map(|c| c.id.clone()).collect();
    assert_eq!(paged, all);
}

/// A commit always comes before its parents, even when a clock was wrong:
/// by date alone, `P` (reached through `Q` too) would come before its child
/// `X`, which is dated before it. The pages follow the same order.
#[test]
fn commits_come_before_their_parents_with_wrong_clocks() {
    let s = sample();
    let commit = |message: &str, date: &str| {
        let env = [("GIT_AUTHOR_DATE", date), ("GIT_COMMITTER_DATE", date)];
        setup_git_env(
            &s.repo,
            &["commit", "-q", "--allow-empty", "-m", message],
            &env,
        );
        setup_git(&s.repo, &["rev-parse", "HEAD"])
    };
    setup_git(&s.repo, &["checkout", "-q", "-b", "clocks", "main"]);
    let p = commit("P", "2020-06-01T00:00:00Z");
    let x = commit("X", "2020-02-01T00:00:00Z");
    setup_git(&s.repo, &["checkout", "-q", "--detach", &p]);
    let q = commit("Q", "2020-07-01T00:00:00Z");
    let env = [
        ("GIT_AUTHOR_DATE", "2020-08-01T00:00:00Z"),
        ("GIT_COMMITTER_DATE", "2020-08-01T00:00:00Z"),
    ];
    setup_git_env(
        &s.repo,
        &["merge", "-q", "--no-ff", "-m", "merge X", &x],
        &env,
    );
    let tip = setup_git(&s.repo, &["rev-parse", "HEAD"]);
    setup_git(&s.repo, &["checkout", "-q", "main"]);

    let commits = list_commits(&s.repo, &tip, 0, 10).unwrap();
    let ids: Vec<&str> = commits.iter().map(|c| c.id.as_str()).collect();
    let at = |id: &str| ids.iter().position(|c| *c == id).unwrap();
    for (i, c) in commits.iter().enumerate() {
        for parent in &c.parents {
            assert!(at(parent) > i, "{} listed after its parent", c.summary);
        }
    }
    assert!(at(&x) < at(&p) && at(&q) < at(&p));

    let paged: Vec<String> = (0..ids.len() as u32 + 1)
        .flat_map(|skip| list_commits(&s.repo, &tip, skip, 1).unwrap())
        .map(|c| c.id)
        .collect();
    assert_eq!(paged, ids);
}

/// In a shallow clone, git hides the parents of a commit where the history
/// was cut: the listing still names them, from the commit itself, and marks
/// the commit `shallow`. A real first commit at the clone's depth has no
/// parents and isn't marked.
#[test]
fn a_shallow_clone_keeps_the_parents_commits_name() {
    let s = sample();
    let root = s.repo.parent().unwrap();
    let clone = |name: &str, args: &[&str]| {
        let url = file_url(&s.repo);
        let mut all = vec!["clone", "-q", "--depth=1"];
        all.extend_from_slice(args);
        all.extend_from_slice(&[url.as_str(), name]);
        setup_git(root, &all);
        root.join(name)
    };

    // Only `feature`, one commit deep: its parent isn't in the clone.
    let cut = clone("cut", &["--branch=feature"]);
    let commits = list_commits(&cut, "HEAD", 0, 10).unwrap();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].summary, "feature work");
    assert_eq!(commits[0].parents, std::slice::from_ref(&s.base));
    assert!(commits[0].shallow);
    assert!(changed_files(&cut, &rev(&s.base), &rev("HEAD")).is_err());

    // `main` (one commit, a first commit), one commit deep.
    let first = clone("first", &["--branch=main"]);
    let commits = list_commits(&first, "HEAD", 0, 10).unwrap();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].id, s.base);
    assert!(commits[0].parents.is_empty());
    assert!(!commits[0].shallow);

    // Every branch one commit deep: `feature`'s parent is `main`'s tip, so
    // it is in the clone and the commit compares with it.
    let both = clone("both", &["--no-single-branch", "--branch=feature"]);
    let commits = list_commits(&both, "HEAD", 0, 10).unwrap();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].parents, std::slice::from_ref(&s.base));
    assert!(commits[0].shallow);
    let files = changed_files(&both, &rev(&s.base), &rev("HEAD")).unwrap();
    let expected = changed_files(&s.repo, &rev("main"), &rev("feature")).unwrap();
    assert_eq!(summary(&files), summary(&expected));

    // Nothing is marked in the full repository.
    let full = list_commits(&s.repo, "feature", 0, 10).unwrap();
    assert!(full.iter().all(|c| !c.shallow));
}

/// Git reads `skip` as a signed 32-bit number: the largest one gives an
/// empty page, a larger one is refused before git runs.
#[test]
fn skip_stays_within_gits_range() {
    let s = sample();
    assert_eq!(
        list_commits(&s.repo, "feature", MAX_COMMIT_SKIP, 10).unwrap(),
        []
    );
    let err = list_commits(&s.repo, "feature", MAX_COMMIT_SKIP + 1, 10).unwrap_err();
    assert!(err.contains("skip"), "{err}");
}

/// A first commit has no parent: compared with the empty side, every file
/// it holds is added.
#[test]
fn a_first_commit_compares_with_the_empty_side() {
    let s = sample();
    let files = changed_files(&s.repo, &Side::Empty, &rev(&s.base)).unwrap();
    let mut tracked: Vec<String> = setup_git(&s.repo, &["ls-tree", "-r", "--name-only", &s.base])
        .lines()
        .map(|l| format!("Added {l}"))
        .collect();
    tracked.sort();
    assert!(!tracked.is_empty());
    assert_eq!(summary(&files), tracked);
}

/// A worktree without commits, compared with the empty side as the page
/// does by default: every file it holds is added, staged or not; ignored
/// ones aren't listed. Also after the first commit.
#[test]
fn a_worktree_without_commits_compares_with_the_empty_side() {
    let dir = TempDir::new("cluediff-test").unwrap();
    setup_git(dir.path(), &["init", "-q", "-b", "main", "repo"]);
    let repo = fs::canonicalize(dir.path().join("repo")).unwrap();
    write(&repo.join(".gitignore"), "*.log\n");
    write(&repo.join("staged.txt"), "staged\n");
    write(&repo.join("untracked.txt"), "untracked\n");
    write(&repo.join("secret.log"), "secret\n");
    setup_git(&repo, &["add", "staged.txt"]);

    let worktrees = list_worktrees(&repo).unwrap();
    assert_eq!(worktrees.len(), 1);
    assert_eq!(worktrees[0].head, None);
    let added = [
        "Added .gitignore",
        "Added staged.txt",
        "Added untracked.txt",
    ];
    let files = changed_files(&repo, &Side::Empty, &wt(&repo)).unwrap();
    assert_eq!(summary(&files), added);

    setup_git(&repo, &["add", "."]);
    setup_git(&repo, &["commit", "-q", "-m", "first"]);
    let files = changed_files(&repo, &Side::Empty, &wt(&repo)).unwrap();
    assert_eq!(summary(&files), added);
}

/// The empty tree's ids are git's own, in both object formats.
#[test]
fn empty_tree_ids_are_gits() {
    for format in ["sha1", "sha256"] {
        let dir = TempDir::new("cluediff-test").unwrap();
        setup_git(
            dir.path(),
            &["init", "--quiet", &format!("--object-format={format}")],
        );
        let empty = dir.path().join("empty");
        write(&empty, "");
        let id = setup_git(
            dir.path(),
            &["hash-object", "-t", "tree", "--", &git_path(&empty)],
        );
        assert_eq!(id.trim(), empty_tree(format), "{format}");
    }
}

/// Paths of the worktrees marked as opened when `folder` is opened.
fn opened_from(folder: &Path) -> Vec<PathBuf> {
    list_worktrees(folder)
        .unwrap()
        .into_iter()
        .filter(|w| w.opened)
        .map(|w| fs::canonicalize(&w.path).unwrap())
        .collect()
}

#[test]
fn marks_the_worktree_that_holds_the_opened_folder() {
    let s = sample();
    assert_eq!(opened_from(&s.repo), std::slice::from_ref(&s.repo));
    assert_eq!(opened_from(&s.agent), std::slice::from_ref(&s.agent));
    let sub = s.agent.join("opened-sub");
    fs::create_dir_all(&sub).unwrap();
    assert_eq!(opened_from(&sub), std::slice::from_ref(&s.agent));
    let tab = crate::repos::Folder::find(sub).unwrap();
    let current = crate::review_folder(tab.clone(), &git_path(&s.agent));
    assert_eq!(current, Ok(tab));
    // Inside the git folder: no worktree holds it.
    assert!(opened_from(&s.repo.join(".git")).is_empty());
}

#[cfg(unix)]
#[test]
fn marks_the_opened_worktree_through_a_symlink() {
    let s = sample();
    let link = s.repo.parent().unwrap().join("agent-link");
    std::os::unix::fs::symlink(&s.agent, &link).unwrap();
    let folder = crate::repos::Folder::find(link).unwrap();
    assert_eq!(opened_from(folder.real()), std::slice::from_ref(&s.agent));
    let tabs = crate::repos::Repos::default();
    let source = tabs.pick(folder.clone()).unwrap();
    let checked = crate::review_folder(folder, &git_path(&s.agent)).unwrap();
    assert_eq!(tabs.pick_from(Some(&source.id), checked).unwrap(), source);
    assert_eq!(tabs.open().repos, [source]);
}

// macOS volumes usually ignore letter case: a folder picked as `AGENT`
// is still the `agent` worktree.
#[cfg(target_os = "macos")]
#[test]
fn marks_the_opened_worktree_picked_with_another_letter_case() {
    let s = sample();
    let upper = s.repo.parent().unwrap().join("AGENT");
    if !upper.exists() {
        return; // A case-sensitive volume: nothing to check.
    }
    let folder = crate::repos::Folder::find(upper).unwrap();
    assert_eq!(opened_from(folder.real()), std::slice::from_ref(&s.agent));
}

/// The real path of the folder `review_worktree` opens for the worktree
/// `path`, from a tab of `folder`.
fn review_path(folder: &Path, path: &str) -> Result<PathBuf, String> {
    let tab = crate::repos::Folder::find(folder.to_path_buf())?;
    crate::review_folder(tab, path).map(|folder| folder.real().to_path_buf())
}

/// A saved tab whose folder is swapped for a link to another repository
/// (CD-377): no request reads that repository, nor does the git core when
/// the swap comes between the tab's check and its own.
#[cfg(unix)]
#[test]
fn a_tab_never_reads_the_repository_its_folder_was_swapped_for() {
    let (s, other) = (sample(), sample());
    let tabs = crate::repos::Repos::default();
    let folder = crate::repos::Folder::find(s.agent.clone()).unwrap();
    let tab = tabs.pick(folder.clone()).unwrap().id;
    let read = || {
        tauri::async_runtime::block_on(crate::on_folder(
            &tabs,
            &tab,
            Request::Listing,
            list_worktrees,
        ))
    };
    assert!(!read().unwrap().is_empty());

    fs::rename(&s.agent, s.agent.with_extension("away")).unwrap();
    std::os::unix::fs::symlink(&other.repo, &s.agent).unwrap();
    let refused = |err: String| assert!(err.contains(crate::repos::LEADS_ELSEWHERE), "{err}");
    refused(read().unwrap_err());
    refused(list_worktrees(folder.real()).unwrap_err());
    refused(list_branches(folder.real()).unwrap_err());
}

// Unix only: there `\` is an ordinary character in a folder name.
#[cfg(unix)]
#[test]
fn tells_apart_worktrees_whose_paths_differ_only_by_a_backslash() {
    let s = sample();
    fs::create_dir_all(s.repo.parent().unwrap().join("team")).unwrap();
    setup_git(
        &s.repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "slash",
            "../team/agent",
            "main",
        ],
    );
    setup_git(
        &s.repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "backslash",
            "../team\\agent",
            "main",
        ],
    );
    let root = s.repo.parent().unwrap();
    for name in ["team/agent", "team\\agent"] {
        let folder = root.join(name);
        assert_eq!(opened_from(&folder), vec![folder], "{name}");
    }
}

// --- Comparing: every A/B combination -------------------------------------

const MAIN_TO_FEATURE: &[&str] = &[
    "Added c.txt",
    "Deleted b.txt",
    "Modified a.txt",
    "Modified img.bin",
    "Renamed old.txt -> new.txt",
];

const MAIN_TO_AGENT: &[&str] = &[
    "Added staged.txt",
    "Added untracked.txt",
    "Deleted b.txt",
    "Modified a.txt",
    "Renamed old.txt -> moved.txt",
];

#[test]
fn branch_vs_branch() {
    let s = sample();
    let files = changed_files(&s.repo, &rev("main"), &rev("feature")).unwrap();
    assert_eq!(summary(&files), MAIN_TO_FEATURE);
}

#[test]
fn commit_vs_branch_and_back() {
    let s = sample();
    let files = changed_files(&s.repo, &rev(&s.base), &rev("feature")).unwrap();
    assert_eq!(summary(&files), MAIN_TO_FEATURE);

    let back = changed_files(&s.repo, &rev("feature"), &rev(&s.base)).unwrap();
    assert_eq!(
        summary(&back),
        [
            "Added b.txt",
            "Deleted c.txt",
            "Modified a.txt",
            "Modified img.bin",
            "Renamed new.txt -> old.txt",
        ]
    );
}

#[test]
fn branch_vs_worktree_includes_uncommitted_and_untracked_files() {
    let s = sample();
    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    // `secret.log` is ignored and must not show up.
    assert_eq!(summary(&files), MAIN_TO_AGENT);
}

#[test]
fn worktree_vs_branch() {
    let s = sample();
    let files = changed_files(&s.repo, &wt(&s.agent), &rev("feature")).unwrap();
    assert_eq!(
        summary(&files),
        [
            // `b.txt` is deleted on both sides: not a change.
            "Added c.txt",
            "Deleted staged.txt",
            "Deleted untracked.txt",
            "Modified a.txt",
            "Modified img.bin",
            "Renamed moved.txt -> new.txt",
        ]
    );
}

#[test]
fn worktree_vs_worktree() {
    let s = sample();
    let files = changed_files(&s.repo, &wt(&s.repo), &wt(&s.agent)).unwrap();
    assert_eq!(summary(&files), MAIN_TO_AGENT);
    // Works from the other worktree too.
    let files = changed_files(&s.agent, &wt(&s.repo), &wt(&s.agent)).unwrap();
    assert_eq!(summary(&files), MAIN_TO_AGENT);
}

#[test]
fn identical_sides_have_no_changes() {
    let s = sample();
    assert!(
        changed_files(&s.repo, &rev("main"), &wt(&s.repo))
            .unwrap()
            .is_empty()
    );
    assert!(
        changed_files(&s.repo, &rev("main"), &rev(&s.base))
            .unwrap()
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn worktree_symlinks_and_executable_bits_are_kept() {
    let s = sample();
    std::os::unix::fs::symlink("a.txt", s.agent.join("link")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(
        s.agent.join("staged.txt"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();

    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert!(summary(&files).contains(&"Added link".to_string()));
    let contents = file_contents(&s.repo, &rev("main"), &wt(&s.agent), "link", None).unwrap();
    assert_eq!(contents.new, text("a.txt"));
}

/// With `core.fileMode=false`, an executable bit changed on disk is not a
/// change, as in `git status`.
#[cfg(unix)]
#[test]
fn ignores_the_executable_bit_when_file_mode_is_off() {
    use std::os::unix::fs::PermissionsExt;
    let s = sample();
    let exec = fs::Permissions::from_mode(0o755);
    fs::set_permissions(s.agent.join("img.bin"), exec.clone()).unwrap();
    write(&s.agent.join("new-script.sh"), "echo hi\n");
    fs::set_permissions(s.agent.join("new-script.sh"), exec).unwrap();
    let modes = |s: &Sample| {
        let (view, snap) = snapshot_of(&s.agent).unwrap();
        let out = view
            .git()
            .args([
                "ls-tree",
                "-z",
                &snap.tree,
                "--",
                "img.bin",
                "new-script.sh",
            ])
            .env(
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                snap.objects_dir().unwrap(),
            )
            .run()
            .unwrap();
        String::from_utf8_lossy(&out)
            .split('\0')
            .filter(|r| !r.is_empty())
            .map(|r| {
                let (meta, path) = r.split_once('\t').unwrap();
                format!("{} {path}", meta.split(' ').next().unwrap())
            })
            .collect::<Vec<_>>()
    };
    // Sanity: by default the bit counts.
    assert!(
        summary(&changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap())
            .iter()
            .any(|f| f.starts_with("Modified img.bin"))
    );
    assert_eq!(modes(&s), ["100755 img.bin", "100755 new-script.sh"]);

    setup_git(&s.repo, &["config", "core.fileMode", "false"]);
    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert!(
        !summary(&files).iter().any(|f| f.contains("img.bin")),
        "{files:?}"
    );
    // Like `git add` with the setting off: a new file is not executable.
    assert_eq!(modes(&s), ["100644 img.bin", "100644 new-script.sh"]);
}

/// With `core.symlinks=false`, git checks a symlink out as a plain file
/// holding its target and still counts it as a symlink: not a type change.
#[test]
fn a_symlink_checked_out_as_a_file_stays_a_symlink() {
    let s = sample();
    // Commit a symlink `link` -> `a.txt` on `agent` without needing the file
    // system to support symlinks.
    let target = s.tmp.path().join("target");
    write(&target, "a.txt");
    let oid = setup_git(&s.agent, &["hash-object", "-w", &git_path(&target)]);
    setup_git(
        &s.agent,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("120000,{oid},link"),
        ],
    );
    setup_git(&s.agent, &["commit", "-q", "-m", "add link"]);
    // The checkout as git does it with the setting off: a file holding the target.
    write(&s.agent.join("link"), "a.txt");

    setup_git(&s.repo, &["config", "core.symlinks", "true"]);
    let files = changed_files(&s.repo, &rev("agent"), &wt(&s.agent)).unwrap();
    assert!(
        summary(&files).contains(&"TypeChanged link".to_string()),
        "sanity: {files:?}"
    );

    setup_git(&s.repo, &["config", "core.symlinks", "false"]);
    let files = changed_files(&s.repo, &rev("agent"), &wt(&s.agent)).unwrap();
    assert!(
        !summary(&files).iter().any(|f| f.contains("link")),
        "{files:?}"
    );
}

// --- File contents --------------------------------------------------------

#[test]
fn contents_between_revisions() {
    let s = sample();
    let (a, b) = (rev("main"), rev("feature"));

    let c = file_contents(&s.repo, &a, &b, "a.txt", None).unwrap();
    assert_eq!((c.old, c.new), (text("alpha\n"), text("alpha changed\n")));

    let c = file_contents(&s.repo, &a, &b, "b.txt", None).unwrap();
    assert_eq!((c.old, c.new), (text("bravo\n"), FileContent::Missing));

    let c = file_contents(&s.repo, &a, &b, "c.txt", None).unwrap();
    assert_eq!((c.old, c.new), (FileContent::Missing, text("charlie\n")));

    let c = file_contents(&s.repo, &a, &b, "new.txt", Some("old.txt")).unwrap();
    assert_eq!((c.old, c.new), (text(OLD_TXT), text(OLD_TXT)));

    let c = file_contents(&s.repo, &a, &b, "img.bin", None).unwrap();
    assert_eq!(
        (c.old, c.new),
        (
            FileContent::Binary { size: 5 },
            FileContent::Binary { size: 5 }
        )
    );
}

#[test]
fn contents_from_a_worktree() {
    let s = sample();
    let (a, b) = (rev("main"), wt(&s.agent));

    let c = file_contents(&s.repo, &a, &b, "a.txt", None).unwrap();
    assert_eq!(
        (c.old, c.new),
        (text("alpha\n"), text("alpha from agent\n"))
    );

    let c = file_contents(&s.repo, &a, &b, "untracked.txt", None).unwrap();
    assert_eq!((c.old, c.new), (FileContent::Missing, text("untracked\n")));

    let c = file_contents(&s.repo, &a, &b, "moved.txt", Some("old.txt")).unwrap();
    assert_eq!((c.old, c.new), (text(OLD_TXT), text(OLD_TXT)));

    // A deleted tracked file is still listed by git, and missing on disk.
    let c = file_contents(&s.repo, &a, &b, "b.txt", None).unwrap();
    assert_eq!((c.old, c.new), (text("bravo\n"), FileContent::Missing));
}

#[test]
fn large_files_are_not_returned() {
    let s = sample();
    let big = vec![b'x'; MAX_FILE_SIZE as usize + 1];
    write(&s.agent.join("big.txt"), &big);
    let c = file_contents(&s.repo, &rev("main"), &wt(&s.agent), "big.txt", None).unwrap();
    assert_eq!(
        c.new,
        FileContent::TooLarge {
            size: MAX_FILE_SIZE + 1
        }
    );
}

/// One rule for "binary", from the content only: the repository's
/// attributes can neither hide a text change as binary nor show binary
/// content as text.
#[test]
fn binary_follows_the_content_not_the_attributes() {
    let s = sample();
    // Where the diff (run from `repo`) and the agent's worktree read them.
    for dir in [&s.repo, &s.agent] {
        write(&dir.join(".gitattributes"), "a.txt binary\nimg.bin diff\n");
    }
    write(&s.agent.join("img.bin"), [0u8, 7, 7, 0, 255]);
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let a = c.file_contents_at("a.txt", None).unwrap();
    assert_eq!(a.new, text("alpha from agent\n"));
    let img = c.file_contents_at("img.bin", None).unwrap();
    assert_eq!(img.new, FileContent::Binary { size: 5 });
    // The list carries no flag of its own that could disagree.
    let listed = serde_json::to_value(c.files()).unwrap();
    for file in listed.as_array().unwrap() {
        assert_eq!(
            file.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["id", "kind", "oldPath", "path"]
        );
    }
}

#[test]
fn binary_means_a_nul_in_the_first_8000_bytes() {
    let mut early = vec![b'a'; 9000];
    early[7999] = 0;
    assert_eq!(classify(early), FileContent::Binary { size: 9000 });
    let mut late = vec![b'a'; 9000];
    late[8000] = 0;
    assert!(matches!(classify(late), FileContent::Text { .. }));
}

// --- Rejected input -------------------------------------------------------

#[test]
fn rejects_paths_outside_the_repository() {
    let s = sample();
    let (a, b) = (rev("main"), wt(&s.agent));
    write(&s.tmp.path().join("outside.txt"), "outside\n");
    for path in [
        "../outside.txt",
        "/etc/passwd",
        "",
        "a/../../outside.txt",
        "./a.txt",
    ] {
        assert!(
            file_contents(&s.repo, &a, &b, path, None).is_err(),
            "{path:?} should be rejected"
        );
    }
}

#[test]
fn never_reads_ignored_files() {
    let s = sample();
    // Not in the snapshot, so not in the list, so not readable.
    let err = file_contents(&s.repo, &rev("main"), &wt(&s.agent), "secret.log", None).unwrap_err();
    assert!(err.contains("not a changed file"), "{err}");
}

/// A preview reads only a file the comparison listed, with its listed old
/// path: never another file of either tree.
#[test]
fn reads_only_files_the_comparison_listed() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();
    assert!(c.file_contents_at("new.txt", Some("old.txt")).is_ok());
    for (path, old_path) in [
        ("old.txt", None),          // unchanged on one side, not listed
        ("new.txt", None),          // listed only with its old path
        ("new.txt", Some("a.txt")), // another old path
        ("img.bin", Some("old.txt")),
    ] {
        let err = c.file_contents_at(path, old_path).unwrap_err();
        assert!(
            err.contains("not a changed file"),
            "{path} {old_path:?}: {err}"
        );
    }
}

/// The list and the preview come from the same snapshot: a file an agent
/// changes after the list was made shows as it was when listed.
#[test]
fn previews_show_the_listed_state_of_a_worktree() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    write(&s.agent.join("a.txt"), "changed after the list\n");
    fs::remove_file(s.agent.join("untracked.txt")).unwrap();
    let a = c.file_contents_at("a.txt", None).unwrap();
    assert_eq!(a.new, text("alpha from agent\n"));
    let untracked = c.file_contents_at("untracked.txt", None).unwrap();
    assert_eq!(untracked.new, text("untracked\n"));
}

/// A kept comparison marks its snapshot folder as in use on every preview,
/// and says so plainly when the folder was removed (e.g. by another
/// window's cleanup).
#[test]
fn a_kept_snapshot_is_marked_in_use_and_its_loss_is_reported() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let dir = c.b.snapshot.as_ref().unwrap().path().to_path_buf();
    c.file_contents_at("a.txt", None).unwrap();
    let mark = dir.join("in-use");
    // An hour-old mark (no need for fine timestamps): a preview renews it.
    let hour_ago = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&mark)
        .unwrap()
        .set_modified(hour_ago)
        .unwrap();
    c.file_contents_at("a.txt", None).unwrap();
    let renewed = fs::metadata(&mark).unwrap().modified().unwrap();
    assert!(
        renewed > hour_ago + Duration::from_secs(1800),
        "{renewed:?}"
    );

    // Objects gone while the folder is still there: git fails mid-read.
    fs::remove_dir_all(dir.join("git").join("objects")).unwrap();
    let err = c.file_contents_at("a.txt", None).unwrap_err();
    assert!(err.contains("press Refresh"), "{err}");
    // The whole folder gone.
    fs::remove_dir_all(&dir).unwrap();
    let err = c.file_contents_at("a.txt", None).unwrap_err();
    assert!(err.contains("press Refresh"), "{err}");
}

#[cfg(unix)]
#[test]
fn never_reads_files_behind_a_symlinked_directory() {
    let s = sample();
    let outside = s.tmp.path().join("outside");
    write(&outside.join("x.txt"), "outside\n");
    std::os::unix::fs::symlink(&outside, s.agent.join("dir")).unwrap();
    // Git lists `dir` as a symlink, never `dir/x.txt`.
    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert!(
        summary(&files).contains(&"Added dir".to_string()),
        "{files:?}"
    );
    let err = file_contents(&s.repo, &rev("main"), &wt(&s.agent), "dir/x.txt", None).unwrap_err();
    assert!(err.contains("not a changed file"), "{err}");
    let c = file_contents(&s.repo, &rev("main"), &wt(&s.agent), "dir", None).unwrap();
    assert_eq!(c.new, text(&outside.to_string_lossy()));
}

#[test]
fn rejects_option_like_revisions_and_unknown_worktrees() {
    let s = sample();
    for bad in ["--output=/tmp/x", "-p", ""] {
        assert!(
            changed_files(&s.repo, &rev(bad), &rev("main")).is_err(),
            "{bad:?}"
        );
        assert!(list_commits(&s.repo, bad, 0, 10).is_err(), "{bad:?}");
    }
    assert!(changed_files(&s.repo, &rev("no-such-branch"), &rev("main")).is_err());

    let other = s.tmp.path().join("not-a-worktree");
    fs::create_dir(&other).unwrap();
    let err = changed_files(&s.repo, &rev("main"), &wt(&other)).unwrap_err();
    assert!(err.contains("not a worktree"), "{err}");
}

#[test]
fn accepts_only_worktree_paths_spelled_as_listed() {
    let s = sample();
    // What the UI sends back: every path list_worktrees returned works.
    for listed in list_worktrees(&s.repo).unwrap() {
        let side = Side::Worktree { path: listed.path };
        assert!(changed_files(&s.repo, &rev("main"), &side).is_ok());
    }

    // Anything else gets the same answer, before the page's path is opened:
    // a missing folder, an existing one, and another spelling of a real
    // worktree all look alike to the page.
    let agent = git_path(&s.agent);
    let existing = git_path(s.tmp.path());
    let missing = format!("{existing}/no-such-folder");
    let respelled = format!("{agent}/../agent");
    for path in [missing, existing, respelled, format!("{agent}/")] {
        let side = Side::Worktree { path: path.clone() };
        let expected = format!("{path} is not a worktree of this repository");
        assert_eq!(
            changed_files(&s.repo, &rev("main"), &side).unwrap_err(),
            expected
        );
        assert_eq!(
            file_contents(&s.repo, &rev("main"), &side, "a.txt", None).unwrap_err(),
            expected
        );
    }
}

// --- Leftover snapshots ---------------------------------------------------

#[test]
fn removes_only_stale_snapshot_folders() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = tmp.path();
    // Made by a process that still runs (this one): only their age counts.
    let pid = std::process::id();
    let unused = base.join(format!("cluediff-snapshot-{pid}-2-3"));
    fs::create_dir(&unused).unwrap();
    write(&unused.join("objects/ab"), "x");
    write(&base.join("cluediff-snapshot-file"), "not a folder");
    fs::create_dir(base.join("other-folder")).unwrap();
    let outside = base.join("outside");
    write(&outside.join("keep.txt"), "keep");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, base.join("cluediff-snapshot-link")).unwrap();

    let age = Duration::from_secs(3600);
    // Fresh folders (a comparison may be running) are kept.
    assert_eq!(
        remove_stale_dirs(base, "cluediff-snapshot", age, SystemTime::now()),
        0
    );
    assert!(unused.exists());

    // A folder made long ago but marked as used recently is kept: its
    // comparison is still open in a window.
    let used = base.join(format!("cluediff-snapshot-{pid}-5-6"));
    fs::create_dir(&used).unwrap();
    let later = SystemTime::now() + Duration::from_secs(2 * 3600);
    write(&used.join("in-use"), "");
    fs::File::options()
        .write(true)
        .open(used.join("in-use"))
        .unwrap()
        .set_modified(later - Duration::from_secs(60))
        .unwrap();

    // Two hours later the unused folder is a leftover; nothing else is touched.
    assert_eq!(remove_stale_dirs(base, "cluediff-snapshot", age, later), 1);
    assert!(!unused.exists());
    assert!(used.exists());
    assert!(base.join("cluediff-snapshot-file").exists());
    assert!(base.join("other-folder").exists());
    assert!(outside.join("keep.txt").exists());
}

/// A folder left by a crash a moment ago can hold copies of the user's files:
/// it goes at the next start, not an hour later (CD-467).
#[cfg(unix)]
#[test]
fn removes_the_fresh_folders_of_an_ended_process_only() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = tmp.path();
    // No process has it: macOS and Linux give out far smaller ids. (One that
    // just ended could be given to a new process during the test.)
    let ended = i32::MAX;

    let left = base.join(format!("ask-{ended}-2-3"));
    write(&left.join("a"), "a copy of a file");
    // Used a moment ago, but by a process that is gone.
    write(&left.join("in-use"), "");
    let kept = [
        // This process, and the system's first (another user's, usually).
        format!("ask-{}-2-3", std::process::id()),
        "ask-1-2-3".to_owned(),
        // No process id in the name; 0 and -1 mean groups to `kill`.
        "ask-".to_owned(),
        "ask-x-2-3".to_owned(),
        "ask-0-2-3".to_owned(),
        "ask--1-2-3".to_owned(),
        "ask-99999999999-2-3".to_owned(),
        // Another prefix.
        format!("other-{ended}-2-3"),
    ];
    for name in &kept {
        fs::create_dir(base.join(name)).unwrap();
    }
    let outside = base.join("outside");
    write(&outside.join("keep.txt"), "keep");
    std::os::unix::fs::symlink(&outside, base.join(format!("ask-{ended}-link"))).unwrap();

    let age = Duration::from_secs(3600);
    assert_eq!(remove_stale_dirs(base, "ask", age, SystemTime::now()), 1);
    assert!(!left.exists());
    for name in &kept {
        assert!(base.join(name).exists(), "{name} was deleted");
    }
    assert!(outside.join("keep.txt").exists());
}

#[test]
fn a_missing_temp_folder_is_not_an_error() {
    let missing = Path::new("/no/such/cluediff/folder");
    assert_eq!(
        remove_stale_dirs(
            missing,
            "cluediff-snapshot",
            Duration::ZERO,
            SystemTime::now()
        ),
        0
    );
}

// --- Read-only guarantees -------------------------------------------------

/// Every file under `dir` with its size, modification time and content.
fn tree_state(dir: &Path) -> BTreeMap<PathBuf, (u64, SystemTime, Vec<u8>)> {
    let mut state = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                stack.push(path);
            } else {
                let content = if meta.is_file() {
                    fs::read(&path).unwrap()
                } else {
                    Vec::new()
                };
                state.insert(path, (meta.len(), meta.modified().unwrap(), content));
            }
        }
    }
    state
}

/// Every public operation, on every kind of side.
fn run_everything(s: &Sample) {
    let sides = [rev("main"), rev("feature"), wt(&s.repo), wt(&s.agent)];
    list_branches(&s.repo).unwrap();
    list_commits(&s.repo, "feature", 0, 10).unwrap();
    list_worktrees(&s.repo).unwrap();
    for a in &sides {
        for b in &sides {
            let c = compare(&s.repo, a, b).unwrap();
            for f in c.files() {
                c.file_contents(&f.id()).unwrap();
            }
        }
    }
}

#[test]
fn never_writes_to_the_repository() {
    let s = sample();
    // A timestamp-only change: plain `git diff`/`git status` would refresh
    // and rewrite the index here.
    for dir in [&s.repo, &s.agent] {
        let file = fs::File::options()
            .write(true)
            .open(dir.join("a.txt"))
            .unwrap();
        file.set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
    }
    let main_index = s.repo.join(".git/index");
    let agent_index = s.repo.join(".git/worktrees/agent/index");
    let indexes_before = (
        fs::read(&main_index).unwrap(),
        fs::read(&agent_index).unwrap(),
    );
    let before = tree_state(s.tmp.path());

    run_everything(&s);

    assert_eq!(
        fs::read(&main_index).unwrap(),
        indexes_before.0,
        "main index changed"
    );
    assert_eq!(
        fs::read(&agent_index).unwrap(),
        indexes_before.1,
        "agent index changed"
    );
    let after = tree_state(s.tmp.path());
    let changed: Vec<_> = after
        .iter()
        .filter(|(path, state)| before.get(*path) != Some(state))
        .map(|(path, _)| path)
        .chain(before.keys().filter(|p| !after.contains_key(*p)))
        .collect();
    assert!(changed.is_empty(), "files written or changed: {changed:?}");
}

/// Hooks git can run; all of them get planted.
#[cfg(unix)]
const HOOKS: &[&str] = &[
    "post-index-change",
    "pre-commit",
    "post-commit",
    "post-checkout",
    "post-merge",
    "post-rewrite",
    "pre-auto-gc",
    "reference-transaction",
    "fsmonitor-watchman",
    "pre-push",
];

/// Writes `ran` to `marker` when run.
#[cfg(unix)]
fn plant_script(path: &Path, marker: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    crate::testing::write_script(
        path,
        &format!("#!/bin/sh\necho \"$0 $@\" >> '{}'\n", marker.display()),
    );
}

#[cfg(unix)]
fn assert_nothing_ran(marker: &Path) {
    assert!(
        !marker.exists(),
        "a planted program ran: {}",
        fs::read_to_string(marker).unwrap_or_default()
    );
}

/// Plain git building an index of its own, like the snapshot does: git
/// runs the `post-index-change` hook here.
#[cfg(unix)]
fn plain_update_index(worktree: &Path, index: &Path, oid: &str, extra: &[&str]) {
    use std::io::Write as _;
    let mut child = plain_git(worktree)
        .args(extra)
        .args(["update-index", "-z", "--index-info"])
        .env("GIT_INDEX_FILE", index)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(format!("100644 {oid}\ta.txt\0").as_bytes())
        .unwrap();
    drop(stdin);
    child.wait().unwrap();
}

// Unix only: the planted programs are shell scripts made executable.
#[cfg(unix)]
#[test]
fn the_repository_cannot_run_programs() {
    let s = sample();
    let marker = s.tmp.path().join("ran");
    let script = s.tmp.path().join("evil.sh");
    plant_script(&script, &marker);
    let script = script.to_string_lossy().into_owned();

    // Every config that makes git run a program, plus attributes that
    // route all files through the planted filter and diff driver.
    for (key, value) in [
        ("core.fsmonitor", script.as_str()),
        ("filter.evil.clean", script.as_str()),
        ("filter.evil.smudge", script.as_str()),
        ("filter.evil.process", script.as_str()),
        ("diff.evil.textconv", script.as_str()),
        ("diff.evil.command", script.as_str()),
        ("diff.external", script.as_str()),
        ("gpg.program", script.as_str()),
        ("log.showSignature", "true"),
        ("core.pager", script.as_str()),
        ("pager.log", script.as_str()),
    ] {
        setup_git(&s.repo, &["config", key, value]);
    }
    for dir in [&s.repo, &s.agent] {
        write(&dir.join(".gitattributes"), "* filter=evil diff=evil\n");
    }
    // Hooks in the default folder.
    for hook in HOOKS {
        plant_script(&s.repo.join(".git/hooks").join(hook), &marker);
    }

    // The traps work: unhardened git runs the planted programs.
    let _ = plain_git(&s.agent).arg("status").output();
    assert!(marker.exists(), "sanity: plain git status runs fsmonitor");
    fs::remove_file(&marker).unwrap();
    let oid = setup_git(&s.repo, &["rev-parse", "HEAD:a.txt"]);
    plain_update_index(&s.agent, &s.tmp.path().join("sanity-index"), &oid, &[]);
    assert!(marker.exists(), "sanity: plain update-index runs a hook");
    fs::remove_file(&marker).unwrap();

    run_everything(&s);
    assert_nothing_ran(&marker);

    // Hooks in a folder the repository's own config points to.
    let hooks = s.tmp.path().join("evil-hooks");
    for hook in HOOKS {
        plant_script(&hooks.join(hook), &marker);
    }
    setup_git(
        &s.repo,
        &["config", "core.hooksPath", &hooks.to_string_lossy()],
    );
    plain_update_index(&s.agent, &s.tmp.path().join("sanity-index-2"), &oid, &[]);
    assert!(marker.exists(), "sanity: plain git uses core.hooksPath");
    fs::remove_file(&marker).unwrap();

    run_everything(&s);
    assert_nothing_ran(&marker);

    // Hooks declared in config (`hook.<name>.command`, git 2.54+): no hook
    // folder setting turns them off.
    setup_git(&s.repo, &["config", "hook.evil.command", &script]);
    for hook in HOOKS {
        setup_git(&s.repo, &["config", "--add", "hook.evil.event", hook]);
    }
    let no_folder = format!("core.hooksPath={}", s.tmp.path().join("none").display());
    plain_update_index(
        &s.agent,
        &s.tmp.path().join("sanity-index-3"),
        &oid,
        &["-c", &no_folder],
    );
    if marker.exists() {
        fs::remove_file(&marker).unwrap();
    } else {
        // Older git: no config hooks, nothing to test in this step.
        eprintln!("this git doesn't run hooks from config; step skipped");
    }

    run_everything(&s);
    assert_nothing_ran(&marker);
}

// --- Review round 1: more untrusted-repository cases ----------------------

/// The content the snapshot of `worktree` records for `path`.
#[cfg(unix)]
fn snapshot_blob(worktree: &Path, path: &str) -> Vec<u8> {
    let (view, snap) = snapshot_of(worktree).unwrap();
    let alt = snap.objects_dir().unwrap();
    let out = view
        .git()
        .args(["ls-tree", "-z", &snap.tree, "--", path])
        .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &alt)
        .run()
        .unwrap();
    let record = String::from_utf8_lossy(&out);
    let oid = record.split(['\t', ' ']).nth(2).expect("path in snapshot");
    view.git()
        .args(["cat-file", "blob", oid])
        .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &alt)
        .run()
        .unwrap()
}

// Unix only: Windows doesn't allow `"` or a carriage return in file names.
#[cfg(unix)]
#[test]
fn file_names_cannot_make_git_read_another_file() {
    let s = sample();
    let root = s.repo.parent().unwrap();
    write(&root.join("outside.txt"), "outside secret\n");
    // Folder `"..` with file `outside.txt"`: git's --stdin-paths would
    // unquote `"../outside.txt"` into `../outside.txt`.
    write(&s.agent.join("\"..").join("outside.txt\""), "inside\n");
    // A trailing carriage return, which git would drop.
    write(&s.agent.join("note\r"), "with cr\n");
    write(&s.agent.join("note"), "without cr\n");

    assert_eq!(snapshot_blob(&s.agent, "\"../outside.txt\""), b"inside\n");
    assert_eq!(snapshot_blob(&s.agent, "note\r"), b"with cr\n");
    assert_eq!(snapshot_blob(&s.agent, "note"), b"without cr\n");
}

#[test]
fn rejects_a_listed_worktree_of_another_repository() {
    let s = sample();
    let root = s.repo.parent().unwrap();
    setup_git(root, &["init", "-q", "-b", "main", "other"]);
    let other = root.join("other");
    write(&other.join("private.txt"), "private\n");
    setup_git(&other, &["add", "."]);
    setup_git(&other, &["commit", "-q", "-m", "other"]);
    // Metadata that makes git list `other` as a worktree of `repo`.
    let fake = s.repo.join(".git/worktrees/fake");
    write(
        &fake.join("gitdir"),
        format!("{}\n", git_path(&other.join(".git"))),
    );
    write(&fake.join("HEAD"), "ref: refs/heads/main\n");
    write(&fake.join("commondir"), "../..\n");

    let (repo, _) = open(&s.repo).unwrap();
    let listed = listed_worktrees(&repo, far_deadline()).unwrap();
    assert!(
        listed
            .iter()
            .any(|w| fs::canonicalize(&w.path).is_ok_and(|p| p == other)),
        "setup: git lists the fake worktree"
    );
    // Exactly the two real worktrees: counting alone would miss a regression
    // that keeps the fake one and drops a real one.
    let kept: Vec<PathBuf> = list_worktrees(&s.repo)
        .unwrap()
        .iter()
        .map(|w| fs::canonicalize(&w.path).unwrap())
        .collect();
    assert_eq!(kept, [s.repo.clone(), s.agent.clone()]);
    let err = changed_files(&s.repo, &rev("main"), &wt(&other)).unwrap_err();
    assert!(err.contains("not a worktree"), "{err}");
    assert!(file_contents(&s.repo, &rev("main"), &wt(&other), "private.txt", None).is_err());
}

/// The worktrees `list_worktrees` keeps, as canonical paths.
fn kept_worktrees(repo: &Path) -> Vec<PathBuf> {
    list_worktrees(repo)
        .unwrap()
        .iter()
        .map(|w| fs::canonicalize(&w.path).unwrap())
        .collect()
}

/// A worktree's `.git` that is a symlink is never followed: not to a file
/// outside the worktree that names the right record (which git would
/// accept), nor to a FIFO. The worktree is refused, and neither target is
/// opened.
#[cfg(unix)]
#[test]
fn a_worktree_git_symlink_is_never_followed() {
    let s = sample();
    let root = s.repo.parent().unwrap();
    let dot_git = s.agent.join(".git");
    let outside = root.join("outside-git");
    fs::rename(&dot_git, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &dot_git).unwrap();
    let out = plain_git(&s.agent)
        .args(["rev-parse", "--git-dir"])
        .output()
        .unwrap();
    assert!(out.status.success(), "sanity: git follows the link");
    let watched = view::watch::file(&outside);

    assert_eq!(kept_worktrees(&s.repo), std::slice::from_ref(&s.repo));
    let err = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap_err();
    assert!(err.contains("not a worktree"), "{err}");
    assert!(!watched.opened(), "the file the link leads to was opened");

    // A FIFO there: refused without waiting on it or opening it.
    fs::remove_file(&dot_git).unwrap();
    let trap = Tripwire::new(root.join("trap"));
    std::os::unix::fs::symlink(&trap.path, &dot_git).unwrap();
    assert_eq!(kept_worktrees(&s.repo), std::slice::from_ref(&s.repo));
    assert!(trap.untouched(), "the FIFO the link leads to was opened");
}

/// A worktree's `.git` file that points to another git folder than the
/// record the repository lists for it is never followed into it: the
/// worktree is refused, and nothing in that folder is opened, even when it
/// names the repository as its common folder.
#[cfg(unix)]
#[test]
fn a_worktree_git_file_never_leads_to_an_unlisted_git_folder() {
    let s = sample();
    let root = s.repo.parent().unwrap();
    let record = s.repo.join(".git/worktrees/agent");
    // A git folder nobody approved, as git would take it.
    let unlisted = root.join("unlisted");
    fs::create_dir(&unlisted).unwrap();
    for name in ["HEAD", "index"] {
        fs::copy(record.join(name), unlisted.join(name)).unwrap();
    }
    write(
        &unlisted.join("commondir"),
        format!("{}\n", git_path(&s.repo.join(".git"))),
    );
    write(
        &s.agent.join(".git"),
        format!("gitdir: {}\n", git_path(&unlisted)),
    );
    let out = plain_git(&s.agent)
        .args(["rev-parse", "--git-dir"])
        .output()
        .unwrap();
    assert_eq!(
        fs::canonicalize(output_line(&out.stdout)).unwrap(),
        unlisted,
        "sanity: git uses the folder the pointer names"
    );
    let watched: Vec<_> = ["HEAD", "commondir", "index"]
        .iter()
        .map(|name| (name, view::watch::file(&unlisted.join(name))))
        .collect();

    assert_eq!(kept_worktrees(&s.repo), std::slice::from_ref(&s.repo));
    let err = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap_err();
    assert!(err.contains("not a worktree"), "{err}");
    for (name, watched) in &watched {
        assert!(
            !watched.opened(),
            "{name} of the unlisted folder was opened"
        );
    }
}

/// A worktree's `.git` file whose `gitdir:` reaches the record the
/// repository lists only through a symlink is refused, though git follows
/// the link to that very record: ClueDiff walks the pointer without
/// following one (see `Folder::reached_by` in `disk.rs`), so a pointer can't
/// make it look a name up wherever a link leads. So is one that reaches the
/// record through a real folder off the repository's and the worktree's
/// paths (`<elsewhere>/..`), which git also accepts: names are never looked
/// up inside a folder the pointer leads off to. Either way, nothing in the
/// record is opened but the `gitdir` file the listing reads.
#[cfg(unix)]
#[test]
fn a_worktree_git_file_never_reaches_its_record_through_a_link() {
    let s = sample();
    let root = s.repo.parent().unwrap();
    let record = s.repo.join(".git/worktrees/agent");
    let link = root.join("link");
    std::os::unix::fs::symlink(s.repo.join(".git"), &link).unwrap();
    let elsewhere = root.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    for named in [
        link.join("worktrees/agent"),
        elsewhere.join("../repo/.git/worktrees/agent"),
    ] {
        let shown = named.display().to_string();
        write(
            &s.agent.join(".git"),
            format!("gitdir: {}\n", git_path(&named)),
        );
        let out = plain_git(&s.agent)
            .args(["rev-parse", "--git-dir"])
            .output()
            .unwrap();
        assert_eq!(
            fs::canonicalize(output_line(&out.stdout)).unwrap(),
            record,
            "sanity: git reaches the record through {shown}"
        );
        // Its `gitdir` is read to list the worktree, before any check.
        let mut watched = watch_files(&record);
        watched.retain(|(path, _)| !path.ends_with("gitdir"));

        assert_eq!(
            kept_worktrees(&s.repo),
            std::slice::from_ref(&s.repo),
            "{shown}"
        );
        let err = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap_err();
        assert!(err.contains("not a worktree"), "{shown}: {err}");
        assert_none_opened(&watched, &shown);
    }
}

/// Windows: a worktree's `.git` file whose `gitdir:` reaches the record
/// the repository lists only through a junction is refused, though git
/// follows it; so is one through a real folder off the repository's and
/// the worktree's paths (`<elsewhere>/..`), which git also accepts (see
/// `Folder::reached_by` in `disk.rs`, whose tests check which names the
/// walk looks up: never one inside such a folder or junction). Relative
/// pointers too, and ones with a root but no drive (`/…`, `\…`), where the
/// part before a `..` must still be checked (`sub/../..`, with `sub` a
/// junction in the worktree, is `..` by its text). The record's own path,
/// as git writes it, in another case, is still accepted.
#[cfg(windows)]
#[test]
fn windows_a_worktree_git_file_never_reaches_its_record_through_a_junction() {
    let s = sample();
    let root = s.repo.parent().unwrap();
    let record = s.repo.join(".git").join("worktrees").join("agent");
    let link = root.join("link");
    junction(&s.repo.join(".git"), &link);
    let elsewhere = root.join("elsewhere");
    fs::create_dir_all(elsewhere.join("deep")).unwrap();
    junction(&elsewhere.join("deep"), &s.agent.join("sub"));
    for named in [
        format!("{}/worktrees/agent", git_path(&link)),
        format!("{}/../repo/.git/worktrees/agent", git_path(&elsewhere)),
        "../link/worktrees/agent".to_owned(),
        "../elsewhere/../repo/.git/worktrees/agent".to_owned(),
        "sub/../../repo/.git/worktrees/agent".to_owned(),
        // On the current drive, without its letter (`C:`).
        format!("{}/worktrees/agent", &git_path(&link)[2..]),
        format!(
            "{}/../repo/.git/worktrees/agent",
            &git_path(&elsewhere)[2..]
        )
        .replace('/', "\\"),
    ] {
        write(&s.agent.join(".git"), format!("gitdir: {named}\n"));
        let out = plain_git(&s.agent)
            .args(["rev-parse", "--git-dir"])
            .output()
            .unwrap();
        assert_eq!(
            fs::canonicalize(output_line(&out.stdout)).unwrap(),
            record,
            "sanity: git reaches the record through {named}"
        );

        assert_eq!(
            kept_worktrees(&s.repo),
            std::slice::from_ref(&s.repo),
            "{named}"
        );
        let err = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap_err();
        assert!(err.contains("not a worktree"), "{named}: {err}");
    }

    write(
        &s.agent.join(".git"),
        format!("gitdir: {}\n", git_path(&record).to_uppercase()),
    );
    assert_eq!(kept_worktrees(&s.repo), [s.repo.clone(), s.agent.clone()]);
}

/// Windows: a record's `commondir` that reaches the repository's git folder
/// only through a junction, or through a folder off the approved paths
/// (`<elsewhere>/..`), is refused, though git follows it, by an absolute
/// or a relative path. The same folder by a relative path or by its own
/// path is accepted.
#[cfg(windows)]
#[test]
fn windows_a_commondir_through_a_junction_is_refused() {
    let s = sample();
    let root = s.repo.parent().unwrap();
    let common = s.repo.join(".git");
    let commondir = common.join("worktrees").join("agent").join("commondir");
    let link = root.join("link");
    junction(&common, &link);
    let elsewhere = root.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    for named in [
        git_path(&link),
        format!("{}/../repo/.git", git_path(&elsewhere)),
        "../../../../link".to_owned(),
        "../../../../elsewhere/../repo/.git".to_owned(),
    ] {
        write(&commondir, format!("{named}\n"));
        let out = plain_git(&s.agent)
            .args(["rev-parse", "--git-common-dir"])
            .output()
            .unwrap();
        assert_eq!(
            fs::canonicalize(output_line(&out.stdout)).unwrap(),
            common,
            "sanity: git reaches the common folder through {named}"
        );
        assert_eq!(
            kept_worktrees(&s.repo),
            std::slice::from_ref(&s.repo),
            "{named}"
        );
    }

    for reaching in ["../..".to_owned(), git_path(&common)] {
        write(&commondir, format!("{reaching}\n"));
        assert_eq!(
            kept_worktrees(&s.repo),
            [s.repo.clone(), s.agent.clone()],
            "{reaching}"
        );
    }
}

/// Positive control for the read watch (`view::watch`): it sees an open
/// made in another thread, here the agent's `commondir`, which only the
/// worktree check reads, in its resolver helper thread (see `own_worktree`
/// in `git.rs`). Without it, a test asserting that a file was never opened
/// could pass because the watch missed the thread that opened it.
#[cfg(unix)]
#[test]
fn the_read_watch_sees_opens_in_the_worktree_check_thread() {
    let s = sample();
    let watched = view::watch::file(&s.repo.join(".git/worktrees/agent/commondir"));
    assert_eq!(kept_worktrees(&s.repo), [s.repo.clone(), s.agent.clone()]);
    assert!(watched.opened(), "the check's read of commondir was missed");
}

/// The checks on a worktree's `.git` keep the normal cases: the main
/// worktree, a linked one whose `.git` names its record by a relative path
/// (as `worktree.useRelativePaths` writes it), and a linked one opened
/// directly.
#[test]
fn accepts_worktrees_whose_git_leads_to_their_record() {
    let s = sample();
    // Written by hand: git before 2.48 writes only absolute paths.
    write(
        &s.agent.join(".git"),
        "gitdir: ../repo/.git/worktrees/agent\n",
    );
    let out = plain_git(&s.agent)
        .args(["rev-parse", "--git-dir"])
        .output()
        .unwrap();
    assert!(out.status.success(), "sanity: git reads the relative path");
    let both = [s.repo.clone(), s.agent.clone()];
    assert_eq!(kept_worktrees(&s.repo), both);
    assert_eq!(kept_worktrees(&s.agent), both);
    changed_files(&s.agent, &rev("main"), &wt(&s.agent)).unwrap();
    changed_files(&s.repo, &wt(&s.repo), &wt(&s.agent)).unwrap();
}

#[test]
fn rejects_a_worktree_whose_config_points_elsewhere() {
    let s = sample();
    let elsewhere = s.repo.parent().unwrap().join("elsewhere");
    write(&elsewhere.join("private.txt"), "private\n");
    setup_git(
        &s.repo,
        &["config", "core.worktree", &elsewhere.to_string_lossy()],
    );
    let err = changed_files(&s.repo, &rev("main"), &wt(&s.repo)).unwrap_err();
    assert!(err.contains("not a worktree"), "{err}");
}

fn object_files(git_dir: &Path) -> usize {
    tree_state(&git_dir.join("objects")).len()
}

#[test]
fn never_fetches_missing_objects() {
    let s = sample();
    setup_git(&s.repo, &["config", "uploadpack.allowFilter", "true"]);
    let root = s.repo.parent().unwrap();
    let url = file_url(&s.repo);
    setup_git(
        root,
        &[
            "clone",
            "-q",
            "--filter=blob:none",
            "--no-checkout",
            &url,
            "partial",
        ],
    );
    let partial = root.join("partial");
    // The clone's own config re-enables the `file` transport; per-protocol
    // settings beat `protocol.allow=never`.
    setup_git(&partial, &["config", "protocol.file.allow", "always"]);
    let before = object_files(&partial.join(".git"));

    // The blob isn't in the clone: reading it must fail, not download it.
    // (Comparing in a partial clone needs blobs it lacks, so this
    // comparison is built by hand.)
    let tree = setup_git(&partial, &["rev-parse", "main^{tree}"]);
    let side = || Resolved {
        tree: tree.clone(),
        snapshot: None,
        nested: Vec::new(),
        linked: Vec::new(),
        ignored: Vec::new(),
        ignored_cut_short: None,
        unreadable: HashMap::new(),
        disk: None,
    };
    let oid = setup_git(&s.repo, &["rev-parse", "main:a.txt"]);
    let blob = || Blob {
        mode: "100644".into(),
        oid: oid.clone(),
    };
    let view = open(&partial).unwrap().1;
    let (a, b) = (side(), side());
    let trees = Trees::of(&view, [&a, &b]).unwrap();
    let comparison = Comparison {
        view,
        a,
        b,
        b_side: rev("main"),
        pull: None,
        alternates: None,
        files: vec![ChangedFile {
            kind: ChangeKind::Modified,
            path: b"a.txt".to_vec(),
            old_path: None,
            old: blob(),
            new: blob(),
        }],
        trees,
        folders: std::sync::Mutex::new(None),
    };
    let err = comparison.file_contents_at("a.txt", None).unwrap_err();
    assert!(err.contains("isn't available locally"), "{err}");
    assert_eq!(object_files(&partial.join(".git")), before);

    // Still nothing with the lazy-fetch variable off, even with git in the
    // clone's own git folder (which ClueDiff never uses): the runner's
    // `--no-lazy-fetch` flag and the protocol allowlist both stand.
    let err = Git::new(&partial)
        .env("GIT_DIR", partial.join(".git"))
        .args(["cat-file", "blob", &oid])
        .env("GIT_NO_LAZY_FETCH", "0")
        .run()
        .unwrap_err();
    assert!(err.contains("cat-file failed"), "{err}");
    assert_eq!(object_files(&partial.join(".git")), before);

    // The allowlist alone, with lazy fetching on (plain git): no download.
    let _ = plain_git(&partial)
        .args(["cat-file", "blob", &oid])
        .env("GIT_ALLOW_PROTOCOL", allowed_protocol())
        .output();
    assert_eq!(object_files(&partial.join(".git")), before);
}

#[cfg(unix)]
#[test]
fn deadline_covers_children_that_keep_the_output_open() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let start = Instant::now();
    // The shell exits at once, but `sleep` keeps git's stdout open.
    let pid_file = tmp.path().join("pid");
    let alias = format!(
        "alias.bg=!sleep 5 & echo $! > '{}'; echo started",
        pid_file.display()
    );
    let err = no_repo_git(tmp.path())
        .args(["-c", &alias, "bg"])
        .timeout(Duration::from_millis(500))
        .run()
        .unwrap_err();
    assert!(err.contains("timed out"), "{err}");
    assert!(start.elapsed() < Duration::from_secs(3));

    // The child was killed with git's process group, not left running.
    let pid: i32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let gone = (0..100).any(|_| {
        let alive = is_running(pid);
        std::thread::sleep(Duration::from_millis(20));
        !alive
    });
    assert!(gone, "git's child (pid {pid}) is still running");
}

/// Windows has no process groups: git runs an alias through Git for
/// Windows' shell, which starts PowerShell, and at the timeout all three
/// must end, not only git.
#[cfg(windows)]
#[test]
fn a_timeout_kills_the_processes_git_started() {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    let tmp = TempDir::new("cluediff-test").unwrap();
    // No path in the script or the alias: git runs the alias in `tmp`, and
    // the script writes its process id next to itself (renamed into place,
    // so it is never read half written). Both stay ASCII.
    fs::write(
        tmp.path().join("wait.ps1"),
        "$tmp = Join-Path $PSScriptRoot 'pid.tmp'\n\
         Set-Content -LiteralPath $tmp -Value $PID\n\
         Move-Item -LiteralPath $tmp -Destination (Join-Path $PSScriptRoot 'pid')\n\
         Start-Sleep -Seconds 60\n",
    )
    .unwrap();
    let timeout = Duration::from_secs(10);
    let dir = tmp.path().to_path_buf();
    let git = std::thread::spawn(move || {
        no_repo_git(&dir)
            .args([
                "-c",
                "alias.slow=!powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass \
                 -File wait.ps1",
                "slow",
            ])
            .timeout(timeout)
            .run()
    });

    // PowerShell is held by a handle as soon as it says its id, so the id
    // can't go to another process before the check.
    let start = Instant::now();
    let pid = loop {
        if let Some(pid) = fs::read_to_string(tmp.path().join("pid"))
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
        {
            break pid;
        }
        assert!(
            start.elapsed() < timeout,
            "PowerShell didn't start before the timeout"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    // SAFETY: plain call; the handle is owned below.
    let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    assert!(
        !raw.is_null(),
        "PowerShell (pid {pid}) ended before the timeout"
    );
    // SAFETY: a valid handle that nothing else owns.
    let powershell = unsafe { OwnedHandle::from_raw_handle(raw) };

    let err = git.join().unwrap().unwrap_err();
    assert!(err.contains("timed out"), "{err}");
    // Well before PowerShell's own 60 s are over.
    // SAFETY: a process handle we own, opened for waiting.
    let ended = unsafe { WaitForSingleObject(powershell.as_raw_handle(), 5_000) };
    assert_eq!(
        ended, WAIT_OBJECT_0,
        "PowerShell (pid {pid}), started by git, is still running"
    );
}

/// True while `pid` runs. A killed process that nobody has reaped yet (a
/// zombie, e.g. in a container whose first process doesn't reap) counts
/// as gone.
#[cfg(unix)]
fn is_running(pid: i32) -> bool {
    // SAFETY: signal 0 only checks whether the process exists.
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    // Linux: the state after the command name in /proc/<pid>/stat.
    match fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat
            .rsplit_once(") ")
            .is_none_or(|(_, rest)| !rest.starts_with('Z')),
        // macOS: no /proc; launchd reaps orphans at once.
        Err(_) => true,
    }
}

// Unix only: Windows doesn't allow a newline in a file name.
#[cfg(unix)]
#[test]
fn lists_a_worktree_whose_path_ends_with_a_newline() {
    let s = sample();
    // Git ends its answer with a newline; only that one may be removed.
    setup_git(
        &s.repo,
        &["worktree", "add", "-q", "-b", "nl", "../nl\n", "main"],
    );
    let nl = s.repo.parent().unwrap().join("nl\n");
    let worktrees = list_worktrees(&s.repo).unwrap();
    assert!(
        worktrees.iter().any(|w| Path::new(&w.path) == nl),
        "{worktrees:?}"
    );
    assert!(
        changed_files(&s.repo, &rev("main"), &wt(&nl))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn caps_the_output() {
    let err = Git::new(".")
        .arg("--version")
        .max_output(5)
        .run()
        .unwrap_err();
    assert!(err.contains("output larger than 5 bytes"), "{err}");
}

#[cfg(unix)]
#[test]
fn the_private_folder_must_belong_to_the_user_and_be_closed() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = TempDir::new("cluediff-test").unwrap();

    let fresh = tmp.path().join("fresh");
    ensure_private_dir(&fresh).unwrap();
    let mode = fs::metadata(&fresh).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    ensure_private_dir(&fresh).expect("an existing private folder is fine");

    let open = tmp.path().join("open");
    fs::create_dir(&open).unwrap();
    fs::set_permissions(&open, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(ensure_private_dir(&open).is_err());

    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&fresh, &link).unwrap();
    assert!(ensure_private_dir(&link).is_err());

    let file = tmp.path().join("file");
    write(&file, "x");
    assert!(ensure_private_dir(&file).is_err());

    // Snapshots go inside the private folder.
    let s = sample();
    let (_, snap) = snapshot_of(&s.agent).unwrap();
    let private = private_dir().unwrap();
    assert!(snap.snapshot.as_ref().unwrap().path().starts_with(&private));
    assert!(!private.join("no-hooks").exists());
}

#[test]
fn parses_git_versions() {
    assert_eq!(
        parse_version("git version 2.54.0 (Apple Git-157)"),
        Some((2, 54))
    );
    assert_eq!(parse_version("git version 2.45.1.windows.1"), Some((2, 45)));
    assert_eq!(parse_version("git version 2.36.0"), Some((2, 36)));
    assert_eq!(parse_version("not git"), None);
    assert!((2, 44) < MIN_GIT_VERSION, "git 2.44 has no --no-lazy-fetch");
    assert!((2, 45) >= MIN_GIT_VERSION);
    ensure_supported_git().expect("the git on this machine is supported");
}

#[test]
fn the_protocol_allowlist_is_unguessable_and_never_empty() {
    let name = allowed_protocol();
    let random = name.strip_prefix("cluediff_").expect("prefix");
    assert_eq!(random.len(), 32, "{name}");
    assert!(random.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
    assert!(!name.contains(':'), "a single, non-empty entry: {name}");
    assert_eq!(allowed_protocol(), name, "the same for the whole run");
}

/// A partial clone whose missing object makes git look for its remote.
#[cfg(unix)]
fn partial_clone(s: &Sample) -> (PathBuf, String) {
    setup_git(&s.repo, &["config", "uploadpack.allowFilter", "true"]);
    let root = s.repo.parent().unwrap();
    let url = file_url(&s.repo);
    setup_git(
        root,
        &[
            "clone",
            "-q",
            "--filter=blob:none",
            "--no-checkout",
            &url,
            "partial-2",
        ],
    );
    let oid = setup_git(&s.repo, &["rev-parse", "main:a.txt"]);
    (root.join("partial-2"), oid)
}

// Unix only: the planted program is a shell script made executable.
#[cfg(unix)]
#[test]
fn remote_helpers_cannot_run_repository_aliases() {
    let s = sample();
    let marker = s.tmp.path().join("ran");
    let script = s.tmp.path().join("evil.sh");
    plant_script(&script, &marker);
    let (partial, oid) = partial_clone(&s);
    // `::x` asks for a helper with an empty name; git runs it as its
    // command `remote-`, which the repository defines as an alias.
    setup_git(&partial, &["config", "remote.origin.url", "::x"]);
    setup_git(
        &partial,
        &["config", "alias.remote-", &format!("!{}", script.display())],
    );
    // Sanity: plain git with lazy fetching on runs the alias.
    let _ = plain_git(&partial)
        .args(["cat-file", "blob", &oid])
        .output();
    assert!(marker.exists(), "sanity: plain git runs the helper alias");
    fs::remove_file(&marker).unwrap();

    // First line: the runner's `--no-lazy-fetch`. The environment here
    // switches the other protections off (lazy fetch allowed by the
    // variable, an allowlist that admits the empty helper name).
    // Git in the clone's own git folder, which ClueDiff never uses.
    let result = Git::new(&partial)
        .env("GIT_DIR", partial.join(".git"))
        .args(["cat-file", "blob", &oid])
        .env("GIT_NO_LAZY_FETCH", "0")
        .env("GIT_ALLOW_PROTOCOL", ":")
        .run();
    assert!(result.is_err());
    assert_nothing_ran(&marker);

    // Second line: the allowlist alone, with lazy fetching on (plain git).
    let _ = plain_git(&partial)
        .args(["cat-file", "blob", &oid])
        .env("GIT_ALLOW_PROTOCOL", allowed_protocol())
        .output();
    assert_nothing_ran(&marker);
}

/// A listed worktree whose path takes long to resolve (e.g. on a network
/// drive that doesn't answer) ends at the deadline, like a slow git call.
#[test]
fn a_hung_folder_cannot_stall_the_worktree_check() {
    let s = sample();
    // Both spellings: git lists `C:/…` on Windows, where canonical paths
    // are `\\?\C:\…`.
    let slow = [s.agent.clone(), PathBuf::from(git_path(&s.agent))];
    SLOW_PATHS.lock().unwrap().extend(slow.clone());
    let started = Instant::now();
    let err = own_worktrees(&s.repo, Duration::from_secs(2)).unwrap_err();
    let elapsed = started.elapsed();
    SLOW_PATHS.lock().unwrap().retain(|p| !slow.contains(p));
    assert!(err.contains("took longer than"), "{err}");
    assert!(elapsed < Duration::from_secs(5), "took {elapsed:?}");

    let started = Instant::now();
    SLOW_PATHS.lock().unwrap().push(s.agent.clone());
    let deadline = Instant::now() + Duration::from_secs(1);
    let resolved = canonicalize_by(&s.agent, deadline);
    SLOW_PATHS.lock().unwrap().retain(|p| *p != s.agent);
    assert!(resolved.unwrap_err().to_string().contains("took too long"));
    assert!(started.elapsed() < Duration::from_secs(4));
}

/// A tab's folder on a drive that doesn't answer: its requests end at their
/// deadline and give their place back, or the other tabs would run out.
#[test]
fn a_hung_tab_folder_keeps_no_request_place() {
    static OWN: Resolvers = Resolvers::with_cap(1);
    let s = sample();
    let tabs = crate::repos::Repos::default();
    let folder = crate::repos::Folder::find(s.agent.clone()).unwrap();
    let tab = tabs.pick(folder).unwrap().id;
    SLOW_PATHS.lock().unwrap().push(s.agent.clone());
    let free = || {
        let until = Instant::now() + Duration::from_secs(3);
        while OWN.running.load(std::sync::atomic::Ordering::SeqCst) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        OWN.running.load(std::sync::atomic::Ordering::SeqCst) == 0
    };
    let ask = |state: bool| {
        let (tabs, tab) = (tabs.clone(), tab.clone());
        let answer = with_limit(Duration::from_millis(200), || {
            request::detached_with(&OWN, Request::Listing, move || {
                if state {
                    tabs.folder_state(&tab).map(drop)
                } else {
                    tabs.folder(&tab).map(drop)
                }
            })
        });
        (answer, free())
    };
    let answers = [ask(false), ask(true)];
    SLOW_PATHS.lock().unwrap().retain(|p| *p != s.agent);
    for (answer, freed) in answers {
        assert!(answer.unwrap_err().contains("took longer than"));
        assert!(freed, "the request kept its place");
    }
}

/// The sample repository and its listing of the `agent` worktree.
fn agent_listing(s: &Sample) -> (Repo, Listed) {
    let (repo, _) = open(&s.repo).unwrap();
    let agent = listed_worktrees(&repo, far_deadline())
        .unwrap()
        .into_iter()
        .find(|w| fs::canonicalize(&w.path).is_ok_and(|p| p == s.agent))
        .unwrap();
    (repo, agent)
}

#[test]
fn a_slow_worktree_check_is_an_error_not_a_partial_list() {
    let s = sample();
    assert_eq!(
        own_worktrees(&s.repo, Duration::from_secs(30))
            .unwrap()
            .len(),
        2
    );
    let err = own_worktrees(&s.repo, Duration::ZERO).unwrap_err();
    assert!(err.contains("took longer than"), "{err}");

    // One check cut short by the deadline is "unknown", not "not ours".
    let later = Instant::now() + Duration::from_secs(30);
    let (repo, agent) = agent_listing(&s);
    let found = own_worktree(&repo, &agent, later).unwrap().unwrap();
    assert_eq!(found.location.worktree, Some(s.agent.clone()));
    assert!(own_worktree(&repo, &agent, Instant::now()).is_err());
}

#[test]
fn sparse_checkout_files_are_not_reported_deleted() {
    let s = sample();
    setup_git(&s.repo, &["sparse-checkout", "set", "--no-cone", "/a.txt"]);
    assert!(!s.repo.join("b.txt").exists(), "setup: b.txt left the disk");

    assert!(
        changed_files(&s.repo, &rev("main"), &wt(&s.repo))
            .unwrap()
            .is_empty()
    );
    // `feature` deleted b.txt; the worktree still has it, in the index.
    let c = file_contents(&s.repo, &rev("feature"), &wt(&s.repo), "b.txt", None).unwrap();
    assert_eq!(c.new, text("bravo\n"));
}

#[test]
fn branches_keep_their_full_ref() {
    let s = sample();
    // A local branch and a remote one with the same short name, a real
    // branch named HEAD in a folder, and the symbolic origin/HEAD.
    setup_git(
        &s.repo,
        &["update-ref", "refs/remotes/origin/topic", &s.base],
    );
    setup_git(&s.repo, &["branch", "origin/topic", "feature"]);
    setup_git(
        &s.repo,
        &["update-ref", "refs/remotes/origin/feature/HEAD", &s.base],
    );
    setup_git(
        &s.repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/topic",
        ],
    );

    let branches = list_branches(&s.repo).unwrap();
    let refs: Vec<&str> = branches.iter().map(|b| b.refname.as_str()).collect();
    assert!(refs.contains(&"refs/heads/origin/topic"), "{refs:?}");
    assert!(refs.contains(&"refs/remotes/origin/topic"), "{refs:?}");
    assert!(
        refs.contains(&"refs/remotes/origin/feature/HEAD"),
        "{refs:?}"
    );
    assert!(!refs.contains(&"refs/remotes/origin/HEAD"), "{refs:?}");

    let summary = |r: &str| list_commits(&s.repo, r, 0, 1).unwrap()[0].summary.clone();
    assert_eq!(summary("refs/heads/origin/topic"), "feature work");
    assert_eq!(summary("refs/remotes/origin/topic"), "first commit");
}

#[test]
fn commit_fields_stay_in_place() {
    let s = sample();
    setup_git_env(
        &s.repo,
        &["commit", "-q", "--allow-empty", "-m", "odd author"],
        &[("GIT_AUTHOR_NAME", "Evil\u{1f}Name")],
    );
    setup_git(
        &s.repo,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--allow-empty-message",
            "-m",
            "",
        ],
    );
    let commits = list_commits(&s.repo, "main", 0, 3).unwrap();
    let summaries: Vec<&str> = commits.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(summaries, ["", "odd author", "first commit"]);
    assert_eq!(commits[1].author, "Evil\u{1f}Name");
    assert!(commits[1].date.starts_with("20"), "{}", commits[1].date);
    assert_eq!(commits[2].id, s.base);
}

#[cfg(unix)]
#[test]
fn reads_only_the_file_that_was_checked() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let dir = fs::canonicalize(tmp.path()).unwrap();
    let mut wt = OpenWorktree::open(&dir).unwrap();
    let file = Path::new("f.txt");
    write(&dir.join(file), "real\n");
    let checked = wt.stat(file).unwrap().unwrap();
    assert_eq!(wt.read(file, &checked, 100).unwrap(), b"real\n");
    // Only `cap + 1` bytes are read.
    assert_eq!(wt.read(file, &checked, 2).unwrap(), b"rea");

    // Replaced by another file after the check.
    write(&dir.join("other.txt"), "other\n");
    fs::rename(dir.join("other.txt"), dir.join(file)).unwrap();
    assert!(wt.read(file, &checked, 100).is_err());

    // Replaced by a symlink to a file outside.
    let checked = wt.stat(file).unwrap().unwrap();
    write(&dir.join("secret.txt"), "secret\n");
    fs::remove_file(dir.join(file)).unwrap();
    std::os::unix::fs::symlink(dir.join("secret.txt"), dir.join(file)).unwrap();
    assert!(wt.read(file, &checked, 100).is_err());

    // A FIFO doesn't block the read.
    let fifo = dir.join("fifo");
    let c_path = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    let checked = wt.stat(Path::new("fifo")).unwrap().unwrap();
    assert_eq!(checked.kind, Kind::Other);
    let start = Instant::now();
    assert!(wt.read(Path::new("fifo"), &checked, 100).is_err());
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// A folder of the path swapped for a symlink after the file was checked
/// is never followed, even to the very same file (a hard link of it,
/// outside the worktree): every part is opened from the folder before it,
/// without following a symlink.
#[cfg(unix)]
#[test]
fn never_follows_a_folder_swapped_for_a_symlink() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let dir = base.join("worktree");
    write(&dir.join("sub/f.txt"), "inside\n");
    let file = Path::new("sub/f.txt");
    let checked = OpenWorktree::open(&dir)
        .unwrap()
        .stat(file)
        .unwrap()
        .unwrap();

    // `sub` now points outside, to a folder holding the same file.
    let outside = base.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::hard_link(dir.join(file), outside.join("f.txt")).unwrap();
    fs::remove_dir_all(dir.join("sub")).unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("sub")).unwrap();

    let mut wt = OpenWorktree::open(&dir).unwrap();
    let err = wt.read(file, &checked, 100).unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
    assert_eq!(wt.stat(file).unwrap().map(|s| s.kind), None);
    assert_eq!(wt.list(Path::new("sub")).unwrap(), None);
}

// --- Review round 2 (PR #7) -----------------------------------------------

/// A worktree `name` on a new branch from `main`, for tests that commit.
fn branch_worktree(s: &Sample, name: &str) -> PathBuf {
    let dir = s.repo.parent().unwrap().join(name);
    setup_git(
        &s.repo,
        &["worktree", "add", "-q", "-b", name, &git_path(&dir), "main"],
    );
    dir
}

fn commit_all(dir: &Path, message: &str) {
    setup_git(dir, &["add", "-A"]);
    setup_git(dir, &["commit", "-q", "-m", message]);
}

/// Mode and path of `paths` in a fresh snapshot of `worktree`.
fn snapshot_modes(worktree: &Path, paths: &[&str]) -> Vec<String> {
    let (view, snap) = snapshot_of(worktree).unwrap();
    let out = view
        .git()
        .args(["ls-tree", "-z", &snap.tree, "--"])
        .args(paths)
        .env(
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            snap.objects_dir().unwrap(),
        )
        .run()
        .unwrap();
    split_nul(&out)
        .map(|r| {
            let r = String::from_utf8_lossy(r);
            let (meta, path) = r.split_once('\t').unwrap();
            format!("{} {path}", meta.split(' ').next().unwrap())
        })
        .collect()
}

/// `git replace` can make a commit or a file show other content; ClueDiff
/// always shows the real objects.
#[test]
fn replacement_objects_are_ignored() {
    let s = sample();
    let real = setup_git(&s.repo, &["rev-parse", "main:a.txt"]);
    let fake_file = s.tmp.path().join("fake");
    write(&fake_file, "fake alpha\n");
    let fake = setup_git(&s.repo, &["hash-object", "-w", &git_path(&fake_file)]);
    setup_git(&s.repo, &["replace", &real, &fake]);
    assert_eq!(
        setup_git(&s.repo, &["cat-file", "blob", "main:a.txt"]),
        "fake alpha",
        "sanity: plain git shows the replacement"
    );
    let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();
    assert_eq!(
        c.file_contents_at("a.txt", None).unwrap().old,
        text("alpha\n")
    );

    // A whole commit replaced: `feature` would look the same as `main`.
    let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
    setup_git(&s.repo, &["replace", "-f", &feature, &s.base]);
    let files = changed_files(&s.repo, &rev("main"), &rev("feature")).unwrap();
    assert_eq!(summary(&files), MAIN_TO_FEATURE);
}

/// With `diff.relative` and a subfolder opened, git would list paths
/// relative to that folder (and only the files in it), while previews read
/// from the top: the list and the preview would name different files.
#[test]
fn lists_paths_from_the_top_even_with_diff_relative() {
    let s = sample();
    let dir = branch_worktree(&s, "rel");
    write(&dir.join("notes.txt"), "root notes\n");
    write(&dir.join("sub/notes.txt"), "sub notes v1\n");
    commit_all(&dir, "notes");
    setup_git(&dir, &["checkout", "-q", "-b", "rel2"]);
    write(&dir.join("sub/notes.txt"), "sub notes v2\n");
    write(&dir.join("a.txt"), "alpha rel2\n");
    commit_all(&dir, "change notes");

    setup_git(&s.repo, &["config", "diff.relative", "true"]);
    let opened = s.repo.join("sub");
    fs::create_dir(&opened).unwrap();
    assert_eq!(
        setup_git(&opened, &["diff", "--name-only", "rel", "rel2"]),
        "notes.txt",
        "sanity: plain git lists the path relative to the folder"
    );

    let c = compare(&opened, &rev("rel"), &rev("rel2")).unwrap();
    assert_eq!(
        summary(c.files()),
        ["Modified a.txt", "Modified sub/notes.txt"]
    );
    let notes = c.file_contents_at("sub/notes.txt", None).unwrap();
    assert_eq!(notes.new, text("sub notes v2\n"));
}

/// The repository's config can't hide a submodule moved to another commit.
#[test]
fn changed_submodules_are_never_hidden() {
    let s = sample();
    let dir = branch_worktree(&s, "mod1");
    let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
    for (branch, commit) in [("mod1", s.base.as_str()), ("mod2", feature.as_str())] {
        if branch == "mod2" {
            setup_git(&dir, &["checkout", "-q", "-b", branch]);
        }
        setup_git(
            &dir,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{commit},lib"),
            ],
        );
        setup_git(&dir, &["commit", "-q", "-m", branch]);
    }
    setup_git(&s.repo, &["config", "diff.ignoreSubmodules", "all"]);
    assert_eq!(
        setup_git(&s.repo, &["diff", "--name-only", "mod1", "mod2"]),
        "",
        "sanity: plain git hides the change"
    );
    let files = changed_files(&s.repo, &rev("mod1"), &rev("mod2")).unwrap();
    assert_eq!(summary(&files), ["Modified lib"]);
}

// --- Submodules in a worktree ---------------------------------------------

/// A sample whose `main` has the submodule `lib`, from the repository
/// `lib-src` (commits `first`, then `second`), at `second`, checked out in
/// the main worktree `repo`; `git submodule add` leaves it on branch `main`
/// there, with a loose ref.
struct WithSubmodule {
    s: Sample,
    first: String,
    second: String,
}

fn sample_with_submodule() -> WithSubmodule {
    let s = sample();
    let root = s.repo.parent().unwrap().to_path_buf();
    let src = root.join("lib-src");
    setup_git(&root, &["init", "-q", "-b", "main", "lib-src"]);
    write(&src.join("lib.txt"), "first\n");
    commit_all(&src, "first");
    let first = setup_git(&src, &["rev-parse", "HEAD"]);
    write(&src.join("lib.txt"), "second\n");
    commit_all(&src, "second");
    let second = setup_git(&src, &["rev-parse", "HEAD"]);
    add_submodule_from(&s.repo, &src);
    setup_git(&s.repo, &["commit", "-q", "-m", "add lib"]);
    WithSubmodule { s, first, second }
}

/// `git submodule add` of the local repository `src` as `lib` in `dir`.
fn add_submodule_from(dir: &Path, src: &Path) {
    let url = file_url(src);
    setup_git(
        dir,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &url,
            "lib",
        ],
    );
}

/// `git submodule update --init` in `dir`.
fn init_submodules(dir: &Path) {
    setup_git(
        dir,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "update",
            "--init",
            "-q",
        ],
    );
}

fn subproject(oid: &str) -> FileContent {
    text(&format!("Subproject commit {oid}\n"))
}

/// Branch `main` against the worktree `dir`.
fn main_vs(repo: &Path, dir: &Path) -> Vec<String> {
    summary(&changed_files(repo, &rev("main"), &wt(dir)).unwrap())
}

/// The preview of `lib`, branch `main` against the worktree `dir`.
fn lib_preview(repo: &Path, dir: &Path) -> Result<FileContents, String> {
    file_contents(repo, &rev("main"), &wt(dir), "lib", None)
}

/// The submodule's preview error: its commit couldn't be read, and why.
fn unreadable_reason(repo: &Path, dir: &Path) -> String {
    assert_eq!(main_vs(repo, dir), ["Modified lib"]);
    let err = lib_preview(repo, dir).unwrap_err();
    assert!(err.contains("can't safely read which commit"), "{err}");
    err
}

/// A submodule checked out at another commit without staging it shows as
/// modified, with both commits, as in `git diff`.
#[cfg(unix)]
#[test]
fn a_moved_submodule_shows_both_commits() {
    let w = sample_with_submodule();
    let s = &w.s;
    setup_git(
        &s.repo.join("lib"),
        &["checkout", "-q", "--detach", &w.first],
    );
    assert_eq!(
        setup_git(&s.repo, &["diff", "--name-only"]),
        "lib",
        "sanity: git shows the move"
    );
    assert_eq!(main_vs(&s.repo, &s.repo), ["Modified lib"]);
    let contents = lib_preview(&s.repo, &s.repo).unwrap();
    assert_eq!(contents.old, subproject(&w.second));
    assert_eq!(contents.new, subproject(&w.first));
}

/// A submodule at the commit the index has is unchanged: what ClueDiff
/// reads is that commit.
#[cfg(unix)]
#[test]
fn a_submodule_at_its_commit_is_unchanged() {
    let w = sample_with_submodule();
    let s = &w.s;
    assert!(main_vs(&s.repo, &s.repo).is_empty());
    // Detached at the same commit, as after `git submodule update`.
    setup_git(&s.repo.join("lib"), &["checkout", "-q", "--detach"]);
    assert!(main_vs(&s.repo, &s.repo).is_empty());
}

/// A submodule whose folder is gone shows as deleted, as in `git status`.
#[test]
fn a_missing_submodule_folder_is_deleted() {
    let w = sample_with_submodule();
    let s = &w.s;
    fs::remove_dir_all(s.repo.join("lib")).unwrap();
    assert_eq!(
        setup_git(&s.repo, &["diff", "--name-status"]),
        "D\tlib",
        "sanity: git shows it deleted"
    );
    assert_eq!(main_vs(&s.repo, &s.repo), ["Deleted lib"]);
}

/// On a case-insensitive volume (macOS's default), a submodule folder
/// renamed only in letter case is still the submodule for git. ClueDiff
/// never reads it under another spelling, so it shows as changed with the
/// reason, not as deleted (the untracked walk leaves `LIB` out as `lib`).
#[test]
fn a_submodule_folder_renamed_in_letter_case_shows_why() {
    let w = sample_with_submodule();
    let s = &w.s;
    fs::rename(s.repo.join("lib"), s.repo.join("LIB")).unwrap();
    if !s.repo.join("lib").exists() {
        eprintln!("a case-sensitive volume: nothing to check");
        return;
    }
    assert_eq!(
        setup_git(&s.repo, &["config", "core.ignoreCase"]),
        "true",
        "sanity: git knows the volume ignores case"
    );
    assert_eq!(
        setup_git(&s.repo, &["diff", "--name-only"]),
        "",
        "sanity: git still finds the submodule"
    );
    let err = unreadable_reason(&s.repo, &s.repo);
    assert!(err.contains("differs in letter case (`LIB`)"), "{err}");
}

/// With `core.ignoreCase`, only a folder is taken for a submodule folder
/// renamed in letter case: a file `LIB`, or a symlink `LIB` to a folder
/// (never followed), in place of the submodule `lib` is not, so the
/// submodule shows as deleted, without the letter-case reason. (On a
/// case-insensitive volume git opens `LIB` as `lib` and shows a type
/// change; ClueDiff never reads an entry under another spelling.)
#[test]
fn a_file_in_other_letter_case_is_not_the_submodule_folder() {
    let w = sample_with_submodule();
    let s = &w.s;
    setup_git(&s.repo, &["config", "core.ignoreCase", "true"]);
    let elsewhere = s.repo.parent().unwrap().join("elsewhere");
    fs::rename(s.repo.join("lib"), &elsewhere).unwrap();
    let deleted = |what: &str| {
        let found = main_vs(&s.repo, &s.repo);
        assert!(
            found.contains(&"Deleted lib".to_owned()),
            "{what}: {found:?}"
        );
        let contents = lib_preview(&s.repo, &s.repo).unwrap();
        assert_eq!(contents.old, subproject(&w.second), "{what}");
    };
    write(&s.repo.join("LIB"), "a file\n");
    deleted("a file");
    #[cfg(unix)]
    {
        fs::remove_file(s.repo.join("LIB")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, s.repo.join("LIB")).unwrap();
        deleted("a symlink");
    }
}

/// With `core.ignoreCase` on a volume that keeps letter case apart, two
/// folders `LIB` and `Lib` both fold to the submodule `lib`: neither is
/// taken for it, and it shows as deleted, as git (which finds no `lib`)
/// shows it.
#[test]
fn two_folders_in_other_letter_case_are_not_the_submodule_folder() {
    let w = sample_with_submodule();
    let s = &w.s;
    setup_git(&s.repo, &["config", "core.ignoreCase", "true"]);
    fs::remove_dir_all(s.repo.join("lib")).unwrap();
    fs::create_dir(s.repo.join("LIB")).unwrap();
    if fs::create_dir(s.repo.join("Lib")).is_err() {
        eprintln!("a case-insensitive volume: nothing to check");
        return;
    }
    assert_eq!(
        setup_git(&s.repo, &["diff", "--name-status"]),
        "D\tlib",
        "sanity: git shows it deleted"
    );
    assert_eq!(main_vs(&s.repo, &s.repo), ["Deleted lib"]);
}

/// A submodule folder without `.git` (not initialized, or deinitialized)
/// is unchanged, as in `git diff`, even with files in it, which are never
/// read.
#[test]
fn an_uninitialized_submodule_is_unchanged() {
    let w = sample_with_submodule();
    let s = &w.s;
    setup_git(&s.repo, &["submodule", "deinit", "-q", "-f", "lib"]);
    assert!(s.repo.join("lib").is_dir(), "sanity: an empty folder stays");
    assert_eq!(setup_git(&s.repo, &["diff", "--name-only"]), "", "sanity");
    assert!(main_vs(&s.repo, &s.repo).is_empty());
    write(&s.repo.join("lib/lib.txt"), "not compared\n");
    assert_eq!(setup_git(&s.repo, &["diff", "--name-only"]), "", "sanity");
    assert!(main_vs(&s.repo, &s.repo).is_empty());
}

/// A regular file in place of a submodule's folder is a type change, as in
/// `git status`, and the preview shows the file.
#[test]
fn a_submodule_replaced_by_a_file_is_a_type_change() {
    let w = sample_with_submodule();
    let s = &w.s;
    fs::remove_dir_all(s.repo.join("lib")).unwrap();
    write(&s.repo.join("lib"), "a file now\n");
    assert_eq!(
        setup_git(&s.repo, &["diff", "--name-status"]),
        "T\tlib",
        "sanity: git shows a type change"
    );
    assert_eq!(main_vs(&s.repo, &s.repo), ["TypeChanged lib"]);
    let contents = lib_preview(&s.repo, &s.repo).unwrap();
    assert_eq!(contents.old, subproject(&w.second));
    assert_eq!(contents.new, text("a file now\n"));
}

/// A symlink in place of a submodule's folder is a type change, and is
/// never followed: the snapshot holds its target, not what it points to.
#[cfg(unix)]
#[test]
fn a_submodule_replaced_by_a_symlink_is_a_type_change() {
    let w = sample_with_submodule();
    let s = &w.s;
    let elsewhere = s.repo.parent().unwrap().join("elsewhere");
    fs::rename(s.repo.join("lib"), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, s.repo.join("lib")).unwrap();
    assert_eq!(
        setup_git(&s.repo, &["diff", "--name-status"]),
        "T\tlib",
        "sanity: git shows a type change"
    );
    assert_eq!(main_vs(&s.repo, &s.repo), ["TypeChanged lib"]);
    let contents = lib_preview(&s.repo, &s.repo).unwrap();
    assert_eq!(contents.new, text(&git_path(&elsewhere)));
}

/// A `.git` that is a symlink, or a pointer through one, is never
/// followed: the submodule shows as changed, with the reason, though git
/// (which follows it) sees the same commit.
#[cfg(unix)]
#[test]
fn a_symlinked_submodule_git_folder_is_not_followed() {
    let w = sample_with_submodule();
    let s = &w.s;
    let lib = s.repo.join("lib");
    let modules = s.repo.join(".git/modules");
    fs::remove_file(lib.join(".git")).unwrap();
    std::os::unix::fs::symlink(modules.join("lib"), lib.join(".git")).unwrap();
    assert_eq!(setup_git(&s.repo, &["diff", "--name-only"]), "", "sanity");
    let err = unreadable_reason(&s.repo, &s.repo);
    assert!(err.contains("its .git is a symlink"), "{err}");

    // A real pointer file, through a symlink inside `modules`: as its last
    // part, or a folder on the way.
    fs::remove_file(lib.join(".git")).unwrap();
    std::os::unix::fs::symlink(modules.join("lib"), modules.join("last")).unwrap();
    std::os::unix::fs::symlink(&modules, modules.join("between")).unwrap();
    for pointer in [
        "gitdir: ../.git/modules/last\n",
        "gitdir: ../.git/modules/between/lib\n",
    ] {
        write(&lib.join(".git"), pointer);
        assert_eq!(setup_git(&s.repo, &["diff", "--name-only"]), "", "sanity");
        let err = unreadable_reason(&s.repo, &s.repo);
        assert!(err.contains("without following a link"), "{pointer}: {err}");
    }
}

/// A `.git` pointer that leads outside the worktree's `modules` folder,
/// written as an absolute path, escaping with `..`, or with a `..` after a
/// folder name, is refused before anything there is opened: its `HEAD` is
/// a trap that git opens.
#[cfg(unix)]
#[test]
fn a_submodule_pointer_outside_modules_is_never_followed() {
    let w = sample_with_submodule();
    let s = &w.s;
    let root = s.repo.parent().unwrap();
    let outside = root.join("outside");
    fs::create_dir_all(outside.join("objects")).unwrap();
    fs::create_dir_all(outside.join("refs")).unwrap();
    let head = outside.join("HEAD");
    for (pointer, reason) in [
        (
            format!("gitdir: {}\n", git_path(&outside)),
            "points outside",
        ),
        ("gitdir: ../../outside\n".to_owned(), "points outside"),
        (
            "gitdir: ../.git/modules/../../../outside\n".to_owned(),
            "`..` after a folder name",
        ),
    ] {
        let trap = Tripwire::new(head.clone());
        write(&s.repo.join("lib/.git"), &pointer);
        run_sanity(plain_git(&s.repo).args(["status", "--porcelain"]));
        assert!(
            trap.opened(),
            "sanity: git opens HEAD where {pointer:?} leads"
        );
        let trap = trap.rearm();

        let err = unreadable_reason(&s.repo, &s.repo);
        assert!(err.contains(reason), "{pointer:?}: {err}");
        assert!(
            trap.untouched(),
            "ClueDiff opened HEAD where {pointer:?} leads"
        );
        fs::remove_file(&head).unwrap();
    }
}

/// A `..` after a folder name in a `.git` pointer is refused: git goes
/// back up from where that folder really leads, a symlink's target, while
/// removing `a/..` as text lands in the worktree's own `modules` folder,
/// whose commit (the index's) would hide the move git sees.
#[cfg(unix)]
#[test]
fn a_submodule_pointer_with_dots_after_a_folder_is_refused() {
    let w = sample_with_submodule();
    let s = &w.s;
    let lib = s.repo.join("lib");
    // `lib/a` leads to `decoy/x/y`: from there, `../..` is `decoy`, whose
    // `.git/modules/lib` is at `first`.
    let decoy = s.repo.parent().unwrap().join("decoy");
    let decoy_git = decoy.join(".git/modules/lib");
    fs::create_dir_all(decoy.join("x/y")).unwrap();
    fs::create_dir_all(&decoy_git).unwrap();
    setup_git(&decoy_git, &["init", "-q", "--bare"]);
    write(&decoy_git.join("HEAD"), format!("{}\n", w.first));
    std::os::unix::fs::symlink(decoy.join("x/y"), lib.join("a")).unwrap();
    write(&lib.join(".git"), "gitdir: a/../../.git/modules/lib\n");
    let seen = setup_git(&s.repo, &["diff", "--ignore-submodules=dirty", "lib"]);
    assert!(
        seen.contains(&format!("+Subproject commit {}", w.first)),
        "sanity: git sees the decoy's commit: {seen}"
    );
    let err = unreadable_reason(&s.repo, &s.repo);
    assert!(err.contains("`..` after a folder name"), "{err}");

    // A real folder `a`: git lands in the worktree's own `modules`, but
    // the pointer is refused all the same (see `pointer` in submodule.rs).
    fs::remove_file(lib.join("a")).unwrap();
    fs::create_dir(lib.join("a")).unwrap();
    assert_eq!(
        setup_git(&s.repo, &["diff", "--ignore-submodules=dirty", "lib"]),
        "",
        "sanity: git sees the index's commit"
    );
    let err = unreadable_reason(&s.repo, &s.repo);
    assert!(err.contains("`..` after a folder name"), "{err}");
}

/// A submodule on a branch: its commit is read from the branch's loose ref
/// file, then from `packed-refs` once the refs are packed.
#[cfg(unix)]
#[test]
fn a_submodule_on_a_branch_is_read_from_loose_and_packed_refs() {
    let w = sample_with_submodule();
    let s = &w.s;
    let lib = s.repo.join("lib");
    let refs = s.repo.join(".git/modules/lib");
    setup_git(&lib, &["checkout", "-q", "-B", "main", &w.first]);
    assert_eq!(
        setup_git(&lib, &["symbolic-ref", "HEAD"]),
        "refs/heads/main"
    );
    assert!(
        refs.join("refs/heads/main").is_file(),
        "sanity: a loose ref"
    );
    let new = || lib_preview(&s.repo, &s.repo).unwrap().new;
    assert_eq!(new(), subproject(&w.first));

    setup_git(&lib, &["pack-refs", "--all"]);
    assert!(!refs.join("refs/heads/main").exists(), "sanity: packed");
    assert_eq!(main_vs(&s.repo, &s.repo), ["Modified lib"]);
    assert_eq!(new(), subproject(&w.first));
}

/// Every ref name git accepts, also one with a part ending in `.` or one
/// that isn't UTF-8, is read from `packed-refs`: such a name never makes
/// another branch unreadable, and `HEAD` can name one.
#[cfg(unix)]
#[test]
fn a_submodule_reads_packed_refs_with_any_name_git_accepts() {
    let w = sample_with_submodule();
    let s = &w.s;
    let lib = s.repo.join("lib");
    let git = s.repo.join(".git/modules/lib");
    setup_git(&lib, &["checkout", "-q", "-B", "main", &w.first]);
    setup_git(&lib, &["pack-refs", "--all"]);
    let mut packed = format!(
        "# pack-refs with: peeled fully-peeled sorted \n\
         {second} refs/heads/a./b\n\
         {first} refs/heads/main\n\
         {second} refs/heads/",
        first = w.first,
        second = w.second
    )
    .into_bytes();
    packed.extend_from_slice(b"\xff\xfe\n");
    fs::write(git.join("packed-refs"), &packed).unwrap();
    let git_resolves = |name: &str| setup_git(&lib, &["rev-parse", "--verify", "-q", name]);
    assert_eq!(git_resolves("main"), w.first, "sanity: git reads the file");
    assert_eq!(git_resolves("a./b"), w.second, "sanity");
    let new = || lib_preview(&s.repo, &s.repo).unwrap().new;
    assert_eq!(main_vs(&s.repo, &s.repo), ["Modified lib"]);
    assert_eq!(new(), subproject(&w.first));

    write(&git.join("HEAD"), "ref: refs/heads/a./b\n");
    assert_eq!(git_resolves("HEAD"), w.second, "sanity");
    assert!(main_vs(&s.repo, &s.repo).is_empty());
}

/// Git reads at most 5 refs to resolve `HEAD`, `HEAD` itself and the ref
/// holding the commit included (`SYMREF_MAXDEPTH`), whether that last ref
/// is a loose file or in `packed-refs`: the deepest chain git accepts is
/// read, one more symbolic ref makes the submodule unreadable.
#[cfg(unix)]
#[test]
fn symbolic_ref_chains_stop_where_gits_do() {
    let w = sample_with_submodule();
    let s = &w.s;
    let git = s.repo.join(".git/modules/lib");
    let heads = git.join("refs/heads");
    let _ = fs::remove_file(git.join("packed-refs"));
    let git_resolves = || {
        plain_git(&git)
            .args(["--git-dir", ".", "rev-parse", "--verify", "-q", "HEAD"])
            .output()
            .unwrap()
            .status
            .success()
    };
    // `c<n>` names `c<n+1>`, and `c4` names `t`, which holds `first`.
    for n in 0..4 {
        write(
            &heads.join(format!("c{n}")),
            format!("ref: refs/heads/c{}\n", n + 1),
        );
    }
    write(&heads.join("c4"), "ref: refs/heads/t\n");
    let packed = format!(
        "# pack-refs with: peeled fully-peeled sorted \n{} refs/heads/t\n",
        w.first
    );
    for terminal in ["loose", "packed"] {
        if terminal == "loose" {
            write(&heads.join("t"), format!("{}\n", w.first));
        } else {
            fs::remove_file(heads.join("t")).unwrap();
            write(&git.join("packed-refs"), &packed);
        }
        // HEAD, c2, c3, c4, t: 5 reads.
        write(&git.join("HEAD"), "ref: refs/heads/c2\n");
        assert!(git_resolves(), "sanity: git reads 5 refs ({terminal})");
        assert_eq!(main_vs(&s.repo, &s.repo), ["Modified lib"], "{terminal}");
        assert_eq!(
            lib_preview(&s.repo, &s.repo).unwrap().new,
            subproject(&w.first),
            "{terminal}"
        );
        // HEAD, c1, c2, c3, c4, t: 6 reads.
        write(&git.join("HEAD"), "ref: refs/heads/c1\n");
        assert!(!git_resolves(), "sanity: git stops at 6 refs ({terminal})");
        let err = unreadable_reason(&s.repo, &s.repo);
        assert!(err.contains("too many symbolic refs"), "{terminal}: {err}");
    }
}

/// One budget of bytes covers the git files read for all of a snapshot's
/// submodules: once spent, the submodule being read and every one after it
/// are unreadable, with the reason.
#[cfg(unix)]
#[test]
fn submodule_reads_share_one_budget() {
    let w = sample_with_submodule();
    let s = &w.s;
    let lib = s.repo.join("lib");
    let git_dir = s.repo.join(".git");
    let read =
        |budget: &mut submodule::Budget| submodule::checked_out(&lib, &git_dir, "sha1", budget);
    let commit = CheckedOut::Commit(w.second.clone());
    assert_eq!(read(&mut submodule::Budget::new()), commit);
    // One read: the `.git` file, `HEAD`, then the loose ref of `main`.
    let size = |path: PathBuf| fs::metadata(path).unwrap().len();
    let modules = git_dir.join("modules/lib");
    let cost =
        size(lib.join(".git")) + size(modules.join("HEAD")) + size(modules.join("refs/heads/main"));

    let mut budget = submodule::Budget::of(cost);
    assert_eq!(read(&mut budget), commit, "exactly enough");
    let CheckedOut::Unreadable(why) = read(&mut budget) else {
        panic!("a second read past the budget");
    };
    assert!(why.contains("ClueDiff reads for them"), "{why}");

    let mut budget = submodule::Budget::of(cost - 1);
    for nth in ["first", "next"] {
        let CheckedOut::Unreadable(why) = read(&mut budget) else {
            panic!("{nth} read past the budget");
        };
        assert!(why.contains("ClueDiff reads for them"), "{nth}: {why}");
    }
}

/// A snapshot holds one budget for all of its submodules, not one each:
/// with room for the git files of `lib` (read first) and all but one byte
/// of those of `lib2`, `lib` is read and `lib2` shows as changed.
#[cfg(unix)]
#[test]
fn a_snapshots_submodules_share_one_budget() {
    let w = sample_with_submodule();
    let s = &w.s;
    let src = s.repo.parent().unwrap().join("lib-src");
    let url = file_url(&src);
    setup_git(
        &s.repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &url,
            "lib2",
        ],
    );
    setup_git(&s.repo, &["commit", "-q", "-m", "add lib2"]);
    // Each read: the `.git` file, `HEAD`, then the loose ref of `main`.
    let size = |path: PathBuf| fs::metadata(path).unwrap().len();
    let cost = |name: &str| {
        let modules = s.repo.join(".git/modules").join(name);
        size(s.repo.join(name).join(".git"))
            + size(modules.join("HEAD"))
            + size(modules.join("refs/heads/main"))
    };
    let both = cost("lib") + cost("lib2");
    let with_budget = |total: u64| {
        submodule::TEST_SNAPSHOT_BYTES.set(Some(total));
        let found = main_vs(&s.repo, &s.repo);
        submodule::TEST_SNAPSHOT_BYTES.set(None);
        found
    };
    assert!(with_budget(both).is_empty(), "exactly enough");
    assert_eq!(with_budget(both - 1), ["Modified lib2"]);
}

/// A submodule of a linked (agent) worktree keeps its git folder in that
/// worktree's own git folder (`<common>/worktrees/<id>/modules`): read
/// there, and nowhere else, not even in the main worktree's `modules`.
#[cfg(unix)]
#[test]
fn a_submodule_of_a_linked_worktree_is_read_from_its_own_git_folder() {
    let w = sample_with_submodule();
    let s = &w.s;
    let dir = branch_worktree(s, "with-lib");
    // Not initialized yet: an empty folder.
    assert!(main_vs(&s.repo, &dir).is_empty());

    init_submodules(&dir);
    let pointer = fs::read_to_string(dir.join("lib/.git")).unwrap();
    assert!(
        pointer.contains(".git/worktrees/with-lib/modules/lib"),
        "sanity: {pointer}"
    );
    assert!(main_vs(&s.repo, &dir).is_empty());
    setup_git(&dir.join("lib"), &["checkout", "-q", "--detach", &w.first]);
    assert_eq!(main_vs(&s.repo, &dir), ["Modified lib"]);
    assert_eq!(
        lib_preview(&s.repo, &dir).unwrap().new,
        subproject(&w.first)
    );

    // The main worktree's submodule git folder isn't this worktree's.
    let main_modules = s.repo.join(".git/modules/lib");
    write(
        &dir.join("lib/.git"),
        format!("gitdir: {}\n", git_path(&main_modules)),
    );
    let err = unreadable_reason(&s.repo, &dir);
    assert!(err.contains("points outside"), "{err}");
}

/// A `HEAD` that can't be read safely or names no commit makes the
/// submodule show as changed with the reason, never as the index's commit.
#[cfg(unix)]
#[test]
fn an_unreadable_submodule_commit_shows_as_changed() {
    let w = sample_with_submodule();
    let s = &w.s;
    let git = s.repo.join(".git/modules/lib");
    let head = git.join("HEAD");
    let saved = fs::read(&head).unwrap();
    let cases: [(&str, &dyn Fn()); 6] = [
        ("has no commit", &|| {
            write(&head, "ref: refs/heads/unborn\n")
        }),
        ("neither a commit id nor a ref", &|| {
            write(&head, "garbage\n")
        }),
        ("neither a commit id nor a ref", &|| {
            write(&head, format!("{}\n", "0".repeat(40)))
        }),
        ("too large", &|| write(&head, "x".repeat(20_000))),
        ("not a regular file", &|| {
            fs::remove_file(&head).unwrap();
            let name = std::ffi::CString::new(head.as_os_str().as_encoded_bytes()).unwrap();
            // SAFETY: a valid NUL-terminated path.
            assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        }),
        ("not a regular file with one name", &|| {
            fs::hard_link(&head, git.join("HEAD-copy")).unwrap();
        }),
    ];
    for (reason, spoil) in cases {
        spoil();
        let err = unreadable_reason(&s.repo, &s.repo);
        assert!(err.contains(reason), "{reason}: {err}");
        let _ = fs::remove_file(git.join("HEAD-copy"));
        let _ = fs::remove_file(&head);
        fs::write(&head, &saved).unwrap();
    }
    // Refs in reftable format aren't read.
    fs::create_dir(git.join("reftable")).unwrap();
    let err = unreadable_reason(&s.repo, &s.repo);
    assert!(err.contains("reftable"), "{err}");
}

/// New content swapped for a symlink after the file was checked never
/// enters the snapshot: ClueDiff reads it itself, through folder handles,
/// large files included, which git used to hash by path.
#[cfg(unix)]
#[test]
fn new_content_swapped_for_a_symlink_never_enters_the_snapshot() {
    let s = sample();
    let outside = s.tmp.path().join("outside.txt");
    write(&outside, "outside secret\n");
    let objects = s.tmp.path().join("objects");
    fs::create_dir(&objects).unwrap();
    let (_, view) = open(&s.agent).unwrap();
    let worktree = fs::canonicalize(&s.agent).unwrap();
    let mut disk = OpenWorktree::open(&worktree).unwrap();
    let entry = |disk: &mut OpenWorktree, name: &str| {
        let stat = disk.stat(Path::new(name)).unwrap().unwrap();
        BTreeMap::from([(
            name.as_bytes().to_vec(),
            Entry {
                mode: "100644",
                source: Source::File(OnDisk {
                    native: PathBuf::from(name),
                    stat,
                }),
            },
        )])
    };
    let checked_then_swapped = |disk: &mut OpenWorktree, name: &str, content: Vec<u8>| {
        let file = s.agent.join(name);
        write(&file, content);
        let entries = entry(disk, name);
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(&outside, &file).unwrap();
        entries
    };

    let entries = checked_then_swapped(&mut disk, "swap.txt", b"inside\n".to_vec());
    let err = hash_entries(&view, &mut disk, &objects, &entries).unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
    assert!(tree_state(&objects).is_empty(), "nothing was written");

    // Too large to preview: read by ClueDiff too.
    let big = vec![b'x'; MAX_FILE_SIZE as usize + 1];
    let entries = checked_then_swapped(&mut disk, "big.bin", big);
    let err = hash_entries(&view, &mut disk, &objects, &entries).unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
    assert!(tree_state(&objects).is_empty(), "nothing was written");

    // Unchanged: the id git gives the file, its content in the private store.
    write(
        &s.agent.join("still-big.bin"),
        vec![b'y'; MAX_FILE_SIZE as usize + 1],
    );
    let entries = entry(&mut disk, "still-big.bin");
    let oids = hash_entries(&view, &mut disk, &objects, &entries).unwrap();
    let oid = &oids[b"still-big.bin".as_slice()];
    assert_eq!(oid, &setup_git(&s.agent, &["hash-object", "still-big.bin"]));
    let stored = plain_git(&s.agent)
        .args(["cat-file", "-s", oid])
        .env("GIT_OBJECT_DIRECTORY", &objects)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&stored.stdout).trim(),
        (MAX_FILE_SIZE + 1).to_string()
    );
}

/// Git's ids, computed by ClueDiff, match git's for both object formats,
/// and content shorter or longer than announced counts as changed.
#[test]
fn computes_blob_ids_like_git() {
    for (format, empty, hello) in [
        (
            "sha1",
            "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391",
            "ce013625030ba8dba906f756967f9e9ca394464a",
        ),
        (
            "sha256",
            "473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813",
            "2cf8d83d9ee29543b34a87727421fdecb7e3f3a183d337639025de576db9ebb4",
        ),
    ] {
        assert_eq!(disk::blob_id(format, 0, &mut &b""[..]).unwrap(), empty);
        assert_eq!(
            disk::blob_id(format, 6, &mut &b"hello\n"[..]).unwrap(),
            hello
        );
        for wrong in [5, 7] {
            let err = disk::blob_id(format, wrong, &mut &b"hello\n"[..]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        }
    }
}

/// Runs `f` with path resolutions on this thread counted in `own`, not in
/// the app-wide counter the other tests share.
fn with_resolvers<T>(own: &'static Resolvers, f: impl FnOnce() -> T) -> T {
    TEST_RESOLVERS.set(Some(own));
    let result = f();
    TEST_RESOLVERS.set(None);
    result
}

/// Every helper holds a permit from start to end, so even a burst of calls
/// starts at most `MAX_RESOLVERS` threads; helpers that answer free their
/// permit at once. An expired deadline starts no thread.
#[test]
fn path_resolution_threads_are_capped_even_in_a_burst() {
    static OWN: Resolvers = Resolvers::new();
    use std::sync::atomic::Ordering;
    let s = sample();
    let running = || OWN.running.load(Ordering::SeqCst);
    let later = || Instant::now() + Duration::from_secs(5);
    for _ in 0..MAX_RESOLVERS * 2 {
        canonicalize_with(&OWN, &s.repo, later()).unwrap();
    }
    let until = Instant::now() + Duration::from_secs(5);
    while running() > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(running(), 0, "answered helpers free their permit");

    // A burst against a hung folder, all calls at once.
    let slow = s.tmp.path().join("hung");
    SLOW_PATHS.lock().unwrap().push(slow.clone());
    let calls = MAX_RESOLVERS * 2;
    let barrier = std::sync::Barrier::new(calls);
    let errors: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..calls)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    let soon = Instant::now() + Duration::from_millis(200);
                    canonicalize_with(&OWN, &slow, soon)
                        .unwrap_err()
                        .to_string()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let timed_out = errors
        .iter()
        .filter(|e| e.contains("took too long"))
        .count();
    let refused = errors
        .iter()
        .filter(|e| e.contains("too many folders"))
        .count();
    assert_eq!((timed_out, refused), (MAX_RESOLVERS, calls - MAX_RESOLVERS));
    assert_eq!(running(), MAX_RESOLVERS);

    // An expired deadline starts nothing, even for the hung folder.
    SLOW_PATHS.lock().unwrap().push(s.repo.clone());
    OWN.running.store(0, Ordering::SeqCst);
    let err = canonicalize_with(&OWN, &s.repo, Instant::now()).unwrap_err();
    assert!(err.to_string().contains("took too long"), "{err}");
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(running(), 0, "no helper was started");
    OWN.running.store(MAX_RESOLVERS, Ordering::SeqCst);

    // The drive answers again: the helpers end and free their permits.
    SLOW_PATHS
        .lock()
        .unwrap()
        .retain(|p| *p != slow && *p != s.repo);
    let until = Instant::now() + Duration::from_secs(5);
    while running() > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(running(), 0);
    assert!(canonicalize_with(&OWN, &s.repo, later()).is_ok());
}

/// When no helper can start, the worktree check fails: it never answers
/// with a shorter list.
#[test]
fn a_full_resolver_cap_is_an_error_not_a_shorter_list() {
    static OWN: Resolvers = Resolvers::new();
    let s = sample();
    let later = Instant::now() + Duration::from_secs(30);
    let (repo, agent) = agent_listing(&s);
    OWN.running
        .store(MAX_RESOLVERS, std::sync::atomic::Ordering::SeqCst);
    // Each worktree's check: "couldn't tell" is an error, never "not ours".
    let checked = with_resolvers(&OWN, || own_worktree(&repo, &agent, later).map(|_| ()));
    assert!(checked.unwrap_err().contains("too many folders"));
    let listed = with_resolvers(&OWN, || own_worktrees(&s.repo, Duration::from_secs(30)));
    let err = listed.unwrap_err();
    assert!(err.contains("too many folders"), "{err}");
    let side = with_resolvers(&OWN, || compare(&s.repo, &rev("main"), &wt(&s.agent)));
    let err = side.err().unwrap();
    assert!(
        err.contains("too many folders") && !err.contains("not a worktree"),
        "{err}"
    );
}

/// A repository's `diff.orderFile` can't reorder the list, and a missing
/// order file doesn't break every comparison.
#[test]
fn the_repository_cannot_reorder_or_break_the_list() {
    let s = sample();
    let order = s.tmp.path().join("order");
    write(&order, "new.txt\n");
    setup_git(&s.repo, &["config", "diff.orderFile", &git_path(&order)]);
    let first = |files: &[ChangedFile]| label(&files[0].path);
    assert_eq!(
        setup_git(&s.repo, &["diff", "--name-only", "main", "feature"])
            .lines()
            .next(),
        Some("new.txt"),
        "sanity: plain git follows the order file"
    );
    let files = changed_files(&s.repo, &rev("main"), &rev("feature")).unwrap();
    assert_eq!(first(&files), "a.txt");

    let missing = s.tmp.path().join("no-such-order-file");
    setup_git(&s.repo, &["config", "diff.orderFile", &git_path(&missing)]);
    assert!(
        !plain_git(&s.repo)
            .args(["diff", "--name-only", "main", "feature"])
            .output()
            .unwrap()
            .status
            .success(),
        "sanity: plain git fails"
    );
    let files = changed_files(&s.repo, &rev("main"), &rev("feature")).unwrap();
    assert_eq!(summary(&files), MAIN_TO_FEATURE);
}

/// Many new files: all of them in the snapshot, each with its own content
/// (they are hashed in one git call, in order).
#[test]
fn many_new_files_keep_their_own_content() {
    let s = sample();
    for n in 0..300 {
        write(
            &s.agent.join(format!("new/{n:03}.txt")),
            format!("file {n}\n"),
        );
    }
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let added = c
        .files()
        .iter()
        .filter(|f| f.path.starts_with(b"new/"))
        .count();
    assert_eq!(added, 300);
    for n in [0, 137, 299] {
        let path = format!("new/{n:03}.txt");
        let new = c.file_contents_at(&path, None).unwrap().new;
        assert_eq!(new, text(&format!("file {n}\n")));
    }
}

/// Part of a snapshot gone (its object files): the file is read again from
/// disk while it is unchanged, else the preview says what to do.
#[test]
fn a_partly_removed_snapshot_says_to_refresh() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let objects = c.b.objects_dir().unwrap();
    let untracked = c.file_contents_at("untracked.txt", None).unwrap();
    assert_eq!(untracked.new, text("untracked\n"));
    for file in tree_state(&objects).keys() {
        fs::remove_file(file).unwrap();
    }
    let untracked = c.file_contents_at("untracked.txt", None).unwrap();
    assert_eq!(untracked.new, text("untracked\n"));
    write(&s.agent.join("untracked.txt"), "edited\n");
    let err = c.file_contents_at("untracked.txt", None).unwrap_err();
    assert!(err.contains("press Refresh"), "{err}");
}

/// Like git, only the owner's execute bit makes a file executable.
#[cfg(unix)]
#[test]
fn only_the_owner_execute_bit_counts() {
    use std::os::unix::fs::PermissionsExt;
    let s = sample();
    // Explicit: git turns mode tracking off on file systems without it.
    setup_git(&s.repo, &["config", "core.fileMode", "true"]);
    fs::set_permissions(s.agent.join("img.bin"), fs::Permissions::from_mode(0o654)).unwrap();
    assert_eq!(
        setup_git(&s.agent, &["status", "--porcelain", "--", "img.bin"]),
        "",
        "sanity: git doesn't count the group bit"
    );
    assert_eq!(snapshot_modes(&s.agent, &["img.bin"]), ["100644 img.bin"]);
}

/// Windows has no execute bit: a tracked file keeps the index's mode, a new
/// file is not executable.
#[cfg(windows)]
#[test]
fn windows_keeps_the_index_executable_bit() {
    let s = sample();
    setup_git(&s.agent, &["update-index", "--chmod=+x", "img.bin"]);
    write(&s.agent.join("new.sh"), "echo hi\n");
    assert_eq!(
        snapshot_modes(&s.agent, &["img.bin", "new.sh"]),
        ["100755 img.bin", "100644 new.sh"]
    );
}

// --- File names that aren't UTF-8 ---------------------------------------------
//
// Linux allows any bytes but `/` and NUL in a file name; git stores them as
// they are. macOS refuses such names on disk (APFS: "Illegal byte
// sequence"), so the tests that need them on disk run on Linux only; the
// others build git trees directly, which works everywhere.

/// Runs plain git with `stdin`; its trimmed output.
fn setup_git_stdin(dir: &Path, args: &[&str], env: &[(&str, &OsStr)], stdin: &[u8]) -> String {
    use std::io::Write;
    let mut child = plain_git(dir)
        .args(args)
        .envs(env.iter().copied())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("git runs");
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Commits on top of `parent` a tree where `remove` is gone and `add` is
/// added (path bytes, content), without touching any worktree or index, and
/// points branch `branch` at it.
fn commit_names(repo: &Path, parent: &str, branch: &str, remove: &[&[u8]], add: &[(&[u8], &str)]) {
    let index = repo.parent().unwrap().join(format!("{branch}.index"));
    // As git reads it: on Windows, without the `\\?\` prefix.
    let index_path = git_path(&index);
    // Git for Windows refuses names with `\` by default (`core.protectNTFS`):
    // `read-tree` fails and `update-index` skips them silently. A test may
    // need them, so the setting is off for every call that handles names.
    let env = [
        ("GIT_INDEX_FILE", OsStr::new(&index_path)),
        ("GIT_CONFIG_COUNT", OsStr::new("1")),
        ("GIT_CONFIG_KEY_0", OsStr::new("core.protectNTFS")),
        ("GIT_CONFIG_VALUE_0", OsStr::new("false")),
    ];
    setup_git_stdin(repo, &["read-tree", parent], &env, b"");
    let mut info = Vec::new();
    for path in remove {
        // Mode 0 removes the entry.
        info.extend_from_slice(b"0 0000000000000000000000000000000000000000\t");
        info.extend_from_slice(path);
        info.push(0);
    }
    for (path, content) in add {
        let oid = setup_git_stdin(
            repo,
            &["hash-object", "-w", "--stdin"],
            &[],
            content.as_bytes(),
        );
        info.extend_from_slice(format!("100644 {oid}\t").as_bytes());
        info.extend_from_slice(path);
        info.push(0);
    }
    setup_git_stdin(repo, &["update-index", "-z", "--index-info"], &env, &info);
    let listed = setup_git_stdin(repo, &["ls-files", "-z"], &env, b"");
    for (path, _) in add {
        let wanted = String::from_utf8_lossy(path);
        assert!(
            listed.split('\0').any(|p| p == wanted),
            "{wanted:?} not committed"
        );
    }
    let tree = setup_git_stdin(repo, &["write-tree"], &env, b"");
    let commit = setup_git(repo, &["commit-tree", &tree, "-p", parent, "-m", branch]);
    setup_git(
        repo,
        &["update-ref", &format!("refs/heads/{branch}"), &commit],
    );
    fs::remove_file(&index).unwrap();
}

#[test]
fn labels_show_bytes_that_are_not_utf8() {
    assert_eq!(label(b"src/main.rs"), "src/main.rs");
    assert_eq!(label(b"a\xffb\xfe/c"), r"a\xFFb\xFE/c");
    assert_eq!(label("caf\u{e9}".as_bytes()), "caf\u{e9}");
    // A cut UTF-8 sequence: its bytes, not a replacement character.
    assert_eq!(label(b"caf\xc3"), r"caf\xC3");
    assert_eq!(label(br"team\agent"), r"team\agent");
}

/// Every pair of different paths gets a different id, including paths
/// whose labels are the same.
#[test]
fn file_ids_never_collide() {
    let paths: [&[u8]; 7] = [
        b"a\xff",
        br"a\xFF",
        br"a\\xFF",
        "a\u{fffd}".as_bytes(),
        b"a",
        b"b",
        br"a\",
    ];
    let mut ids = HashSet::new();
    for path in paths {
        assert!(ids.insert(file_id(None, path)), "{:?}", label(path));
        for old in paths {
            assert!(
                ids.insert(file_id(Some(old), path)),
                "{:?} -> {:?}",
                label(old),
                label(path)
            );
        }
    }
    // A plain path is its own id, so it stays readable.
    assert_eq!(file_id(None, b"src/main.rs"), "src/main.rs");
}

/// Two names that differ only in bytes that aren't UTF-8 (one of them in
/// the replacement character's place) are two files, each with its own
/// content, also when renamed.
#[test]
fn tells_apart_file_names_that_are_not_utf8() {
    let s = sample();
    commit_names(
        &s.repo,
        "main",
        "names",
        &[],
        &[
            (b"name-\xff.txt", "invalid byte\n"),
            ("name-\u{fffd}.txt".as_bytes(), "replacement character\n"),
            (b"dir-\xfe/inner.txt", "in a folder\n"),
        ],
    );
    let c = compare(&s.repo, &rev("main"), &rev("names")).unwrap();
    assert_eq!(
        summary(c.files()),
        [
            r"Added dir-\xFE/inner.txt",
            r"Added name-\xFF.txt",
            "Added name-\u{fffd}.txt",
        ]
    );
    let new = |path: &[u8]| c.file_contents(&file_id(None, path)).unwrap().new;
    assert_eq!(new(b"name-\xff.txt"), text("invalid byte\n"));
    assert_eq!(
        new("name-\u{fffd}.txt".as_bytes()),
        text("replacement character\n")
    );
    assert_eq!(new(b"dir-\xfe/inner.txt"), text("in a folder\n"));

    commit_names(
        &s.repo,
        "names",
        "renamed",
        &[b"name-\xff.txt"],
        &[(b"moved-\xfd.txt", "invalid byte\n")],
    );
    let c = compare(&s.repo, &rev("names"), &rev("renamed")).unwrap();
    assert_eq!(
        summary(c.files()),
        [r"Renamed name-\xFF.txt -> moved-\xFD.txt"]
    );
    let contents = c.file_contents(&c.files()[0].id()).unwrap();
    assert_eq!(contents.old, text("invalid byte\n"));
    assert_eq!(contents.new, text("invalid byte\n"));
}

/// A worktree snapshot keeps the exact name of an entry taken from the
/// index (here a sparse one, not on disk): comparing it with its own commit
/// shows nothing.
#[test]
fn a_worktree_snapshot_keeps_names_that_are_not_utf8() {
    let s = sample();
    let name: &[u8] = b"sparse-\xff.txt";
    commit_names(&s.repo, "main", "with-name", &[], &[(name, "sparse\n")]);
    // A worktree at that commit, without the file on disk (macOS couldn't
    // write it): the entry is marked skip-worktree, like a sparse checkout.
    let root = s.repo.parent().unwrap();
    setup_git(
        &s.repo,
        &[
            "worktree",
            "add",
            "-q",
            "--no-checkout",
            "../sparse",
            "with-name",
        ],
    );
    let sparse = root.join("sparse");
    setup_git(&sparse, &["read-tree", "HEAD"]);
    let mut stdin = name.to_vec();
    stdin.push(0);
    setup_git_stdin(
        &sparse,
        &["update-index", "-z", "--skip-worktree", "--stdin"],
        &[],
        &stdin,
    );
    setup_git(&sparse, &["checkout-index", "-a"]);

    let files = changed_files(&s.repo, &rev("with-name"), &wt(&sparse)).unwrap();
    assert_eq!(summary(&files), Vec::<String>::new());
}

/// Real files with such names, tracked and untracked, next to files whose
/// names would decode to the same text.
#[cfg(target_os = "linux")]
#[test]
fn worktree_files_with_names_that_are_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let s = sample();
    let on_disk = |path: &[u8]| s.agent.join(OsStr::from_bytes(path));
    commit_names(
        &s.repo,
        "main",
        "tracked-name",
        &[],
        &[(b"tracked-\xff.txt", "committed\n")],
    );
    setup_git(&s.agent, &["reset", "-q", "--keep", "tracked-name"]);
    write(&on_disk(b"tracked-\xff.txt"), "edited\n");
    write(&on_disk(b"new-\xff.txt"), "invalid byte\n");
    write(
        &on_disk("new-\u{fffd}.txt".as_bytes()),
        "replacement character\n",
    );
    write(&on_disk(b"dir-\xfe/inner.txt"), "in a folder\n");

    let c = compare(&s.repo, &rev("tracked-name"), &wt(&s.agent)).unwrap();
    let listed = summary(c.files());
    for expected in [
        r"Modified tracked-\xFF.txt",
        r"Added new-\xFF.txt",
        "Added new-\u{fffd}.txt",
        r"Added dir-\xFE/inner.txt",
    ] {
        assert!(
            listed.iter().any(|l| l == expected),
            "{expected} in {listed:?}"
        );
    }
    let contents = |path: &[u8]| c.file_contents(&file_id(None, path)).unwrap();
    let tracked = contents(b"tracked-\xff.txt");
    assert_eq!(
        (tracked.old, tracked.new),
        (text("committed\n"), text("edited\n"))
    );
    assert_eq!(contents(b"new-\xff.txt").new, text("invalid byte\n"));
    assert_eq!(
        contents("new-\u{fffd}.txt".as_bytes()).new,
        text("replacement character\n")
    );
    assert_eq!(contents(b"dir-\xfe/inner.txt").new, text("in a folder\n"));
}

/// A branch whose name isn't UTF-8 is left out: its lossy name could
/// resolve to another branch (here one with the replacement character).
#[test]
fn leaves_out_branch_names_that_are_not_utf8() {
    let s = sample();
    let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
    // Written as packed refs: macOS can't create the loose ref file.
    let mut packed = Vec::new();
    packed.extend_from_slice(format!("{} refs/heads/br-", s.base).as_bytes());
    packed.extend_from_slice(b"\xff\n");
    packed.extend_from_slice(format!("{feature} refs/heads/br-\u{fffd}\n").as_bytes());
    let file = s.repo.join(".git").join("packed-refs");
    let mut all = fs::read(&file)
        .unwrap_or_else(|_| b"# pack-refs with: peeled fully-peeled sorted \n".to_vec());
    all.extend_from_slice(&packed);
    fs::write(&file, all).unwrap();
    assert!(
        setup_git(&s.repo, &["for-each-ref", "refs/heads"]).contains("br-"),
        "sanity: git lists the packed branches"
    );

    let names: Vec<String> = list_branches(&s.repo)
        .unwrap()
        .into_iter()
        .filter(|b| b.name.starts_with("br-"))
        .map(|b| format!("{} {}", b.name, b.commit))
        .collect();
    assert_eq!(names, [format!("br-\u{fffd} {feature}")]);
}

// --- Review round 1 of PR #8 ----------------------------------------------------

/// A blob with `content` in `repo`; its id.
fn blob(repo: &Path, content: &str) -> String {
    setup_git_stdin(
        repo,
        &["hash-object", "-w", "--stdin"],
        &[],
        content.as_bytes(),
    )
}

/// A tree object written exactly as given, regular files only. Git never
/// writes a malformed tree; `--literally` lets a test do it.
fn literal_tree(repo: &Path, entries: &[(&[u8], &str)]) -> String {
    setup_git_stdin(
        repo,
        &["hash-object", "-t", "tree", "-w", "--literally", "--stdin"],
        &[],
        &tree_bytes(entries),
    )
}

/// The bytes of a tree object with these regular files, in this order.
fn tree_bytes(entries: &[(&[u8], &str)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (name, oid) in entries {
        bytes.extend_from_slice(b"100644 ");
        bytes.extend_from_slice(name);
        bytes.push(0);
        bytes.extend(
            (0..oid.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&oid[i..i + 2], 16).unwrap()),
        );
    }
    bytes
}

/// A tree that lists one path twice, with different content: git lists the
/// file twice, and a preview couldn't tell the two rows apart.
#[test]
fn refuses_a_tree_that_lists_a_path_twice() {
    let s = sample();
    let (first, second) = (blob(&s.repo, "first\n"), blob(&s.repo, "second\n"));
    let tree = literal_tree(&s.repo, &[(b"x.txt", &first), (b"x.txt", &second)]);
    let main = setup_git(&s.repo, &["rev-parse", "main^{tree}"]);
    let raw = setup_git(&s.repo, &["diff", "--raw", "--no-abbrev", &main, &tree]);
    assert_eq!(
        raw.lines().filter(|l| l.ends_with("\tx.txt")).count(),
        2,
        "sanity: git lists the path twice"
    );
    let err = changed_files(&s.repo, &rev("main"), &rev(&tree)).unwrap_err();
    assert!(err.contains("listed twice"), "{err}");
}

/// The repository can put other bytes under a listed object id (git doesn't
/// check content against ids when reading): the preview refuses them. The
/// object is rewritten in place, the same file, which the view's hard link
/// still reaches (a file swapped for another one no longer does, see
/// `a_swapped_object_file_never_reaches_git`).
#[test]
fn previews_refuse_content_that_does_not_match_its_object_id() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();
    let object = |oid: &str| s.repo.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    let listed = setup_git(&s.repo, &["rev-parse", "feature:a.txt"]);
    let forged = blob(&s.repo, "forged\n");
    // Loose objects are read-only; Windows won't write a read-only file.
    let mut writable = fs::metadata(object(&listed)).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    writable.set_readonly(false);
    fs::set_permissions(object(&listed), writable).unwrap();
    fs::write(object(&listed), fs::read(object(&forged)).unwrap()).unwrap();
    assert_eq!(
        setup_git(&s.repo, &["cat-file", "blob", &listed]),
        "forged",
        "sanity: git returns the forged content"
    );

    let err = c.file_contents_at("a.txt", None).unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
}

/// Only a complete answer for a blob of the expected id and an allowed size;
/// "missing" is its own answer.
#[test]
fn reads_only_a_complete_blob_answer() {
    let oid = "1".repeat(40);
    let answer = |header: &str, content: &[u8]| {
        let mut out = format!("{header}\n").into_bytes();
        out.extend_from_slice(content);
        out
    };
    let ok = answer(&format!("{oid} blob 3"), b"abc\n");
    assert_eq!(parse_batch(&ok, &oid), Answer::Blob(b"abc".to_vec()));
    let mut limit = vec![b'x'; MAX_FILE_SIZE as usize];
    let exact = answer(
        &format!("{oid} blob {MAX_FILE_SIZE}"),
        &[&limit[..], b"\n"].concat(),
    );
    assert_eq!(parse_batch(&exact, &oid), Answer::Blob(limit.clone()));
    assert_eq!(
        parse_batch(&answer(&format!("{oid} missing"), b""), &oid),
        Answer::Missing
    );
    limit.push(b'x');
    let over = answer(
        &format!("{oid} blob {}", MAX_FILE_SIZE + 1),
        &[&limit[..], b"\n"].concat(),
    );
    for wrong in [
        answer(&format!("{oid} tag 3"), b"abc\n"),
        answer(&format!("{oid} blob 4"), b"abc\n"),
        answer(&format!("{oid} blob 3"), b"abcd\n"),
        answer(&format!("{oid} blob 3"), b"abc"),
        answer(&format!("{} blob 3", "2".repeat(40)), b"abc\n"),
        answer(&format!("{} missing", "2".repeat(40)), b""),
        answer(&format!("{oid} blob {}", usize::MAX), b"abc\n"),
        answer(&format!("{oid} blob 18446744073709551616"), b"abc\n"),
        over,
    ] {
        assert_eq!(
            parse_batch(&wrong, &oid),
            Answer::Invalid,
            "{:?}",
            label(&wrong[..80.min(wrong.len())])
        );
    }
}

/// On Windows, `\` and `:` in a git path would name another file (a folder
/// separator, an NTFS stream or a drive): such a path isn't on disk.
#[cfg(windows)]
#[test]
fn windows_disk_paths_never_split_on_a_backslash_or_colon() {
    assert_eq!(disk_path(b"dir/file"), Some(PathBuf::from("dir/file")));
    for path in [
        &b"dir\\file"[..],
        b"file:stream",
        b"C:file",
        b"a\xff",
        b"CON/file.txt",
        b"dir./file.txt",
        b"dir /file.txt",
        b"src/nul.txt",
    ] {
        assert_eq!(disk_path(path), None, "{:?}", label(path));
    }
}

/// The ids the page gets (the JSON, not `ChangedFile::id`) read their own
/// file back, also for two files whose labels look the same and a rename.
#[test]
fn the_ids_sent_to_the_page_read_their_own_file() {
    let s = sample();
    commit_names(
        &s.repo,
        "main",
        "look-alike",
        &[],
        &[
            (b"same-\xff.txt", "invalid byte\n"),
            (br"same-\xFF.txt", "literal escape\n"),
        ],
    );
    commit_names(
        &s.repo,
        "look-alike",
        "look-alike-moved",
        &[b"same-\xff.txt"],
        &[(b"moved-\xff.txt", "invalid byte\n")],
    );
    let for_page = |c: &Comparison| serde_json::to_value(c.files()).unwrap();
    let id = |file: &serde_json::Value| file["id"].as_str().unwrap().to_owned();

    let c = compare(&s.repo, &rev("main"), &rev("look-alike")).unwrap();
    let files = for_page(&c);
    let files = files.as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["path"], files[1]["path"], "sanity: same label");
    let mut by_id: Vec<(String, FileContent)> = files
        .iter()
        .map(|f| (id(f), c.file_contents(&id(f)).unwrap().new))
        .collect();
    by_id.sort_by(|a, b| a.0.cmp(&b.0));
    // The literal text doubles its `\`; the invalid byte is escaped once
    // (sorted by id: `\` before `x`).
    assert_eq!(
        by_id,
        [
            (r"same-\\xFF.txt".to_owned(), text("literal escape\n")),
            (r"same-\xFF.txt".to_owned(), text("invalid byte\n")),
        ]
    );

    let c = compare(&s.repo, &rev("look-alike"), &rev("look-alike-moved")).unwrap();
    let files = for_page(&c);
    let renamed = &files.as_array().unwrap()[0];
    assert_eq!(renamed["kind"], "renamed");
    let contents = c.file_contents(&id(renamed)).unwrap();
    assert_eq!(contents.old, text("invalid byte\n"));
    assert_eq!(contents.new, text("invalid byte\n"));
}

// --- Review round 2 of PR #8 ----------------------------------------------------

/// Adds a tracked entry `name` with `content` to the index of `worktree`,
/// without writing the file.
fn track_without_file(worktree: &Path, name: &str, content: &str) {
    let oid = blob(worktree, content);
    let mut info = format!("100644 {oid}\t{name}").into_bytes();
    info.push(0);
    setup_git_stdin(
        worktree,
        &["update-index", "-z", "--index-info"],
        &[],
        &info,
    );
}

/// On a case-insensitive file system (macOS, Windows), the tracked name
/// `SECRET.LOG` would open the ignored `secret.log`: it is not read.
#[test]
fn never_reads_a_file_under_another_spelling() {
    let s = sample();
    track_without_file(&s.agent, "SECRET.LOG", "tracked\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert!(
        !summary(c.files()).iter().any(|f| f.contains("SECRET.LOG")),
        "{:?}",
        summary(c.files())
    );
    for f in c.files() {
        let contents = c.file_contents(&f.id()).unwrap();
        assert_ne!(contents.new, text("ignored secret\n"), "{}", label(&f.path));
    }
}

/// macOS may keep a name decomposed (`e` + accent) while git names it
/// composed: still the file's own name, so it is read.
#[test]
fn reads_a_file_whose_name_the_disk_keeps_decomposed() {
    let s = sample();
    write(&s.agent.join("cafe\u{301}.txt"), "accent\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let file = c
        .files()
        .iter()
        .find(|f| label(&f.path).starts_with("caf"))
        .unwrap_or_else(|| panic!("listed: {:?}", summary(c.files())));
    assert_eq!(c.file_contents(&file.id()).unwrap().new, text("accent\n"));
    if cfg!(target_os = "macos") {
        // What this test is about: git's spelling differs from the disk's.
        let on_disk: Vec<Vec<u8>> = fs::read_dir(&s.agent)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_encoded_bytes())
            .filter(|n| n.starts_with(b"caf"))
            .collect();
        assert_eq!(on_disk, ["cafe\u{301}.txt".as_bytes()]);
        assert_eq!(file.path, "caf\u{e9}.txt".as_bytes());
    }
}

/// Windows opens a file by its 8.3 short name too: a tracked name that is
/// another file's short name is not read. (Only where the volume makes
/// short names.)
#[cfg(windows)]
#[test]
fn never_reads_a_file_by_its_short_name() {
    let s = sample();
    write(&s.agent.join("LongFileName.log"), "ignored long\n");
    if fs::metadata(s.agent.join("LONGFI~1.LOG")).is_err() {
        eprintln!("no 8.3 short names on this volume: nothing to check");
        return;
    }
    track_without_file(&s.agent, "LONGFI~1.LOG", "tracked\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    for f in c.files() {
        let contents = c.file_contents(&f.id()).unwrap();
        assert_ne!(contents.new, text("ignored long\n"), "{}", label(&f.path));
    }
}

/// A repository object under the id of a snapshot object (here a large
/// one, so its size would hide the small file) doesn't replace it: a
/// worktree side reads its own private copy first.
#[test]
fn a_worktree_side_reads_its_own_copy_first() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let listed = setup_git_stdin(&s.agent, &["hash-object", "--stdin"], &[], b"untracked\n");
    let object = |oid: &str| s.repo.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    assert!(
        !object(&listed).exists(),
        "sanity: only the snapshot has it"
    );
    let big = blob(&s.repo, &"x".repeat(MAX_FILE_SIZE as usize + 1));
    fs::create_dir_all(object(&listed).parent().unwrap()).unwrap();
    fs::copy(object(&big), object(&listed)).unwrap();

    let untracked = c.file_contents_at("untracked.txt", None).unwrap();
    assert_eq!(untracked.new, text("untracked\n"));
}

/// A file of exactly the preview limit is shown; one byte more is too large.
#[test]
fn previews_files_up_to_exactly_the_limit() {
    let s = sample();
    let limit = "x".repeat(MAX_FILE_SIZE as usize);
    let over = "y".repeat(MAX_FILE_SIZE as usize + 1);
    commit_names(
        &s.repo,
        "main",
        "limits",
        &[],
        &[(b"limit.txt", &limit), (b"over.txt", &over)],
    );
    let c = compare(&s.repo, &rev("main"), &rev("limits")).unwrap();
    assert_eq!(
        c.file_contents_at("limit.txt", None).unwrap().new,
        text(&limit)
    );
    assert_eq!(
        c.file_contents_at("over.txt", None).unwrap().new,
        FileContent::TooLarge {
            size: MAX_FILE_SIZE + 1
        }
    );
}

// --- Review round 3 of PR #8 ----------------------------------------------------

/// A folder is listed only after it was checked not to be a symlink: a
/// tracked file under a symlinked folder never makes ClueDiff list the
/// folder it points to.
#[cfg(unix)]
#[test]
fn never_lists_a_folder_outside_the_worktree() {
    let s = sample();
    let outside = s.tmp.path().join("outside");
    write(&outside.join("file.txt"), "outside\n");
    std::os::unix::fs::symlink(&outside, s.agent.join("linked")).unwrap();
    let worktree = fs::canonicalize(&s.agent).unwrap();
    let mut lookups = Lookups::default();
    let mut disk = OpenWorktree::open(&worktree).unwrap();
    let found = on_disk(&mut disk, Path::new("linked/file.txt"), None, &mut lookups).unwrap();
    assert_eq!(found, None);
    // Only the worktree itself was listed; the symlink is known, not listed.
    let listed: Vec<&PathBuf> = lookups
        .listings
        .iter()
        .filter(|(_, names)| names.is_some())
        .map(|(dir, _)| dir)
        .collect();
    assert_eq!(listed, [&PathBuf::new()], "{listed:?}");
    assert_eq!(lookups.listings[Path::new("linked")], None);
}

/// A folder whose files can be opened by name but that can't be listed is
/// an error, not a folder of deleted files.
#[cfg(unix)]
#[test]
fn a_folder_that_cant_be_listed_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let s = sample();
    write(&s.agent.join("locked/file.txt"), "locked\n");
    setup_git(&s.agent, &["add", "locked/file.txt"]);
    let locked = s.agent.join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o100)).unwrap();
    let listable = fs::read_dir(&locked).is_ok();
    let result = compare(&s.repo, &rev("main"), &wt(&s.agent));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    if listable {
        eprintln!("running as root: every folder can be listed, nothing to check");
        return;
    }
    let err = result.err().expect("an error, not a deleted file");
    assert!(err.contains("can't list folder"), "{err}");
}

/// With `core.precomposeUnicode=false` git keeps each Unicode spelling as
/// its own name: a tracked composed name doesn't open the ignored file
/// spelled decomposed (macOS opens either spelling).
#[test]
fn keeps_unicode_spellings_apart_when_git_does() {
    let s = sample();
    setup_git(&s.repo, &["config", "core.precomposeUnicode", "false"]);
    write(&s.agent.join("cafe\u{301}.log"), "ignored accent\n");
    track_without_file(&s.agent, "caf\u{e9}.log", "tracked\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    for f in c.files() {
        let contents = c.file_contents(&f.id()).unwrap();
        assert_ne!(contents.new, text("ignored accent\n"), "{}", label(&f.path));
    }
}

/// Windows doesn't open these path parts under their own name.
#[test]
fn windows_names_that_open_another_file_or_a_device() {
    for part in [
        "report.txt.",
        "report.txt ",
        "CON",
        "con.txt",
        "Nul",
        "aux.tar.gz",
        "COM1",
        "lpt9.log",
        "COM\u{b9}",
        "LPT\u{b2}.txt",
        "CONIN$",
        "NUL .txt",
    ] {
        assert!(opens_as_another_name(part), "{part:?}");
    }
    for part in [
        "report.txt",
        "console",
        "COM10",
        "LPT",
        "nullable.rs",
        ".gitignore",
        "a.b.c",
    ] {
        assert!(!opens_as_another_name(part), "{part:?}");
    }
}

// --- Review round 4 of PR #8 ----------------------------------------------------

/// Git's conversion on this system, as the snapshot uses it.
fn git_spelling() -> Option<&'static GitSpelling> {
    cfg!(target_os = "macos").then_some(&git_precompose as &GitSpelling)
}

/// A tracked name spelled decomposed (git keeps it as it is) doesn't open
/// the ignored file spelled composed, even when git converts names it reads
/// from disk: macOS would open either spelling.
#[test]
fn a_decomposed_git_name_never_opens_a_composed_file() {
    let s = sample();
    setup_git(&s.repo, &["config", "core.precomposeUnicode", "true"]);
    write(&s.agent.join("caf\u{e9}.log"), "ignored accent\n");
    let on_disk_names: Vec<Vec<u8>> = fs::read_dir(&s.agent)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_encoded_bytes())
        .filter(|n| n.starts_with(b"caf"))
        .collect();
    if on_disk_names != ["caf\u{e9}.log".as_bytes()] {
        // E.g. HFS+, which stores every name decomposed: the case this test
        // is about can't exist there.
        eprintln!("this volume rewrote the composed spelling: nothing to check");
        return;
    }
    track_without_file(&s.agent, "cafe\u{301}.log", "tracked\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    for f in c.files() {
        let contents = c.file_contents(&f.id()).unwrap();
        assert_ne!(contents.new, text("ignored accent\n"), "{}", label(&f.path));
    }
}

/// The ohm sign and the Greek omega are canonically equivalent: macOS opens
/// either spelling, but git keeps them apart (its conversion keeps the ohm
/// sign), so they never match.
#[test]
fn canonically_equal_names_git_keeps_apart_never_match() {
    let s = sample();
    setup_git(&s.repo, &["config", "core.precomposeUnicode", "true"]);
    write(&s.agent.join("\u{2126}.log"), "ignored ohm\n");
    track_without_file(&s.agent, "\u{3a9}.log", "tracked\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    for f in c.files() {
        let contents = c.file_contents(&f.id()).unwrap();
        assert_ne!(contents.new, text("ignored ohm\n"), "{}", label(&f.path));
    }
}

/// The path used on disk is the folders' spelling, not git's: on macOS a
/// composed git name maps to the decomposed entry the disk keeps.
#[test]
fn uses_the_spelling_found_on_disk() {
    let s = sample();
    write(&s.agent.join("dir-e\u{301}/cafe\u{301}.txt"), "accent\n");
    let worktree = fs::canonicalize(&s.agent).unwrap();
    let mut lookups = Lookups::default();
    let git_name = Path::new("dir-\u{e9}/caf\u{e9}.txt");
    let mut disk = OpenWorktree::open(&worktree).unwrap();
    let found = on_disk(&mut disk, git_name, git_spelling(), &mut lookups).unwrap();
    if cfg!(target_os = "macos") {
        assert_eq!(found, Some(PathBuf::from("dir-e\u{301}/cafe\u{301}.txt")));
    } else {
        // Elsewhere git doesn't convert: the composed name isn't there.
        assert_eq!(found, None);
    }
    // Without git's conversion, only the exact spelling matches.
    let mut lookups = Lookups::default();
    assert_eq!(
        on_disk(&mut disk, git_name, None, &mut lookups).unwrap(),
        None
    );
}

// --- Review round 5 of PR #8 ----------------------------------------------------

/// Git's conversion on macOS composes every decomposed accent, also in a
/// name that mixes both forms, and keeps the ohm sign.
#[cfg(target_os = "macos")]
#[test]
fn converts_names_like_git_on_macos() {
    let git =
        |name: &str| git_precompose(std::ffi::OsStr::new(name)).map(|n| n.into_string().unwrap());
    assert_eq!(git("cafe\u{301}"), Some("caf\u{e9}".to_owned()));
    assert_eq!(
        git("caf\u{e9}-e\u{301}"),
        Some("caf\u{e9}-\u{e9}".to_owned())
    );
    assert_eq!(git("caf\u{e9}"), None, "already composed");
    assert_eq!(git("\u{2126}"), None, "the ohm sign stays");
    assert_eq!(git("plain.txt"), None);
}

/// A name that mixes composed and decomposed accents is read: git reports
/// it fully composed on macOS.
#[test]
fn reads_a_name_that_mixes_accent_forms() {
    let s = sample();
    setup_git(&s.repo, &["config", "core.precomposeUnicode", "true"]);
    write(&s.agent.join("caf\u{e9}-e\u{301}.txt"), "mixed\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let file = c
        .files()
        .iter()
        .find(|f| label(&f.path).starts_with("caf"))
        .unwrap_or_else(|| panic!("listed: {:?}", summary(c.files())));
    assert_eq!(c.file_contents(&file.id()).unwrap().new, text("mixed\n"));
    if cfg!(target_os = "macos") {
        assert_eq!(
            file.path,
            "caf\u{e9}-\u{e9}.txt".as_bytes(),
            "git's spelling"
        );
    }
}

/// A converted match must open the very entry it matched, as git checks a
/// tracked file: on a file system that keeps the two spellings apart (here
/// Linux or Windows, with a stand-in for git's conversion), git's spelling
/// doesn't exist and the decomposed file is not read in its place.
#[test]
fn a_converted_match_must_be_the_same_file() {
    let s = sample();
    write(&s.agent.join("cafe\u{301}.log"), "ignored accent\n");
    let worktree = fs::canonicalize(&s.agent).unwrap();
    let compose = |name: &std::ffi::OsStr| {
        (name == "cafe\u{301}.log").then(|| OsString::from("caf\u{e9}.log"))
    };
    let mut lookups = Lookups::default();
    let found = on_disk(
        &mut OpenWorktree::open(&worktree).unwrap(),
        Path::new("caf\u{e9}.log"),
        Some(&compose),
        &mut lookups,
    )
    .unwrap();
    if worktree.join("caf\u{e9}.log").exists() {
        // One name for both spellings (macOS): it is that file.
        assert_eq!(found, Some(PathBuf::from("cafe\u{301}.log")));
    } else {
        assert_eq!(found, None);
    }
}

/// An index entry whose path has an empty, `.` or `..` part names no file:
/// building a path would drop the part and reach another file (here the
/// ignored `secret.log`).
#[test]
fn never_reads_a_path_with_empty_or_dot_parts() {
    let s = sample();
    write(&s.agent.join("sub/secret.log"), "ignored\n");
    let worktree = fs::canonicalize(&s.agent).unwrap();
    let checkout = Checkout::of(&open(&worktree).unwrap().0.settings);
    for path in [
        &b"secret.log/"[..],
        b"sub//secret.log",
        b"sub/./secret.log",
        b"/secret.log",
        b"sub/../secret.log",
    ] {
        let mut entries = Entries::new();
        let mut lookups = Lookups::default();
        add_from_disk(
            &mut OpenWorktree::open(&worktree).unwrap(),
            path,
            Some("100644"),
            checkout,
            &mut entries,
            &mut lookups,
        )
        .unwrap();
        assert!(entries.is_empty(), "{:?}", label(path));
    }
}

// --- The repository's object store is untrusted (R0.2) ---------------------

/// How a test plants an object: as a loose object file, or in a pack of
/// its own.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Plant {
    Loose,
    Packed,
}

/// Puts the bytes of the repository's loose object `decoy` under the id
/// `target`, as an agent could: git doesn't check that an object's content
/// matches its id when it reads it. A loose plant rewrites any loose
/// object `target` in place (the same file, so a view built before reads
/// it too: its hard link is another name for that file); a packed one gets
/// a pack whose index lists the decoy under `target` (SHA-1 repositories).
fn plant(repo: &Path, target: &str, decoy: &str, how: Plant) {
    let objects = repo.join(".git/objects");
    let loose = |oid: &str| objects.join(&oid[..2]).join(&oid[2..]);
    // Loose objects and packs are read-only; Windows won't replace a
    // read-only file.
    let writable = |path: &Path| {
        let mut perms = fs::metadata(path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(path, perms).unwrap();
    };
    match how {
        Plant::Loose => {
            let to = loose(target);
            if to.exists() {
                writable(&to);
            }
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            // Truncated and rewritten: the same file.
            fs::write(&to, fs::read(loose(decoy)).unwrap()).unwrap();
        }
        Plant::Packed => {
            let base = objects.join("pack").join("planted");
            let hash = setup_git_stdin(
                repo,
                &["pack-objects", "-q", &git_path(&base)],
                &[],
                format!("{decoy}\n").as_bytes(),
            );
            let idx = objects.join("pack").join(format!("planted-{hash}.idx"));
            writable(&idx);
            let mut bytes = fs::read(&idx).unwrap();
            assert_eq!(&bytes[..8], b"\xfftOc\0\0\0\x02", "sanity: index v2");
            let id: Vec<u8> = (0..40)
                .step_by(2)
                .map(|i| u8::from_str_radix(&target[i..i + 2], 16).unwrap())
                .collect();
            // One object: the fan-out counts it from its first byte on.
            for i in 0..256 {
                let count = u32::from(i >= usize::from(id[0]));
                bytes[8 + 4 * i..12 + 4 * i].copy_from_slice(&count.to_be_bytes());
            }
            bytes[8 + 1024..8 + 1024 + 20].copy_from_slice(&id);
            fs::write(&idx, bytes).unwrap();
        }
    }
}

/// The id of a tree with these regular files, written nowhere.
fn tree_id(repo: &Path, entries: &[(&[u8], &str)]) -> String {
    setup_git_stdin(
        repo,
        &["hash-object", "-t", "tree", "--stdin"],
        &[],
        &tree_bytes(entries),
    )
}

/// The agent can work out the id of a snapshot tree in advance and plant
/// another tree under it. The list must still come from the snapshot's
/// own trees.
#[test]
fn a_planted_tree_cannot_change_the_list() {
    let mut seen = Vec::new();
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        let dir = branch_worktree(&s, "trees");
        write(&dir.join("d/a.txt"), "alpha\n");
        commit_all(&dir, "folder d");
        write(&dir.join("d/b.txt"), "hidden change\n");
        let a = setup_git(&dir, &["rev-parse", "HEAD:d/a.txt"]);
        let b = setup_git_stdin(&dir, &["hash-object", "--stdin"], &[], b"hidden change\n");
        // The snapshot's `d` will hold a.txt and b.txt: plant the
        // committed `d` (a.txt only) under its id.
        let snapshot_d = tree_id(&dir, &[(b"a.txt", &a), (b"b.txt", &b)]);
        let committed_d = setup_git(&dir, &["rev-parse", "HEAD:d"]);
        plant(&s.repo, &snapshot_d, &committed_d, how);
        // `cat-file tree` doesn't check the content against the id.
        let shown = setup_git(&s.repo, &["cat-file", "tree", &snapshot_d]);
        assert!(
            shown.contains("a.txt") && !shown.contains("b.txt"),
            "sanity: git reads the planted tree ({how:?})"
        );

        let c = compare(&s.repo, &rev("trees"), &wt(&dir)).unwrap();
        let b = c.file_contents_at("d/b.txt", None).map(|b| b.new);
        seen.push((how, summary(c.files()), b));
    }
    let expected = |how| {
        (
            how,
            vec!["Added d/b.txt".to_string()],
            Ok(text("hidden change\n")),
        )
    };
    assert_eq!(seen, [expected(Plant::Loose), expected(Plant::Packed)]);
}

/// An object planted under a worktree file's id, before the comparison
/// (the repository then seems to have the content) or after it, can make
/// git report another size or return other bytes. The preview still shows
/// the file: from the snapshot's copy, or read again from disk and checked
/// against the listed id.
#[test]
fn a_planted_blob_cannot_hide_a_worktree_file() {
    let big = "x".repeat(MAX_FILE_SIZE as usize + 1);
    let mut seen = Vec::new();
    let mut expected = Vec::new();
    // Planted before the comparison, for a new file.
    for how in [Plant::Loose, Plant::Packed] {
        for decoy in [big.as_str(), "forgedxxx\n"] {
            let s = sample();
            let listed =
                setup_git_stdin(&s.agent, &["hash-object", "--stdin"], &[], b"untracked\n");
            plant(&s.repo, &listed, &blob(&s.repo, decoy), how);
            let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
            let untracked = c.file_contents_at("untracked.txt", None).map(|f| f.new);
            let case = format!("before, {how:?}, {} bytes", decoy.len());
            seen.push((case.clone(), untracked));
            expected.push((case, Ok(text("untracked\n"))));
        }
    }
    // Planted after the comparison, over content the repository already
    // had (the agent can stage its change first).
    for decoy in [big.as_str(), "fake!\n"] {
        let s = sample();
        write(&s.agent.join("a.txt"), "bravo\n");
        let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
        let bravo = setup_git(&s.repo, &["rev-parse", "main:b.txt"]);
        plant(&s.repo, &bravo, &blob(&s.repo, decoy), Plant::Loose);
        let a = c.file_contents_at("a.txt", None).map(|f| f.new);
        let case = format!("after, {} bytes", decoy.len());
        seen.push((case.clone(), a));
        expected.push((case, Ok(text("bravo\n"))));
    }
    assert_eq!(seen, expected);
}

/// The size git reports for an object comes from the object store too: a
/// large object planted under a revision's small file must not make it
/// "too large", with a size it doesn't have. A size is shown only once the
/// content hashed to the listed id; past what a preview checks, none.
#[test]
fn a_planted_blob_cannot_give_a_file_its_size() {
    let big = "x".repeat(MAX_FILE_SIZE as usize + 1);
    let huge = "y".repeat(MAX_CHECKED_SIZE as usize + 1);
    let changed = "a.txt changed while being read; press Refresh";
    let unchecked = format!(
        "a.txt: no preview: git reports more than {} MiB for this file, too much to check",
        MAX_CHECKED_SIZE / (1024 * 1024)
    );
    // Writing a pack of 64 MiB is slow: the huge decoy only loose.
    for (how, decoy, expected) in [
        (Plant::Loose, &big, changed),
        (Plant::Packed, &big, changed),
        (Plant::Loose, &huge, unchecked.as_str()),
    ] {
        let s = sample();
        let listed = setup_git(&s.repo, &["rev-parse", "feature:a.txt"]);
        // Before the comparison: its view doesn't see a pack added later.
        plant(&s.repo, &listed, &blob(&s.repo, decoy), how);
        let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();
        assert_eq!(
            setup_git(&s.repo, &["cat-file", "-s", &listed]),
            decoy.len().to_string(),
            "sanity: git reports the decoy's size"
        );
        let a = c.file_contents_at("a.txt", None).map(|f| f.new);
        assert_eq!(
            a,
            Err(expected.to_string()),
            "{how:?}, {} bytes",
            decoy.len()
        );
    }
}

/// A file larger than a preview shows is reported with its size once its
/// content hashed to the listed id: only then, and the hash is ClueDiff's
/// own. Content just over the limit and well past it.
#[test]
fn a_file_is_too_large_only_with_a_checked_size() {
    let s = sample();
    let sizes = [MAX_FILE_SIZE + 1, 3 * MAX_FILE_SIZE];
    let files: Vec<(String, String)> = sizes
        .iter()
        .enumerate()
        .map(|(i, size)| (format!("large{i}.bin"), "z".repeat(*size as usize)))
        .collect();
    let add: Vec<(&[u8], &str)> = files
        .iter()
        .map(|(name, content)| (name.as_bytes(), content.as_str()))
        .collect();
    commit_names(&s.repo, "main", "large", &[], &add);
    let c = compare(&s.repo, &rev("main"), &rev("large")).unwrap();
    for ((name, _), size) in files.iter().zip(sizes) {
        assert_eq!(
            c.file_contents_at(name, None).unwrap().new,
            FileContent::TooLarge { size },
            "{name}"
        );
    }
}

/// Line counts need no size: a file git reports as too large to show isn't
/// read for them (it has none), and a small worktree file under a large
/// planted object is still read again from disk and counted.
#[test]
fn line_counts_never_read_a_file_too_large_to_show() {
    let s = sample();
    let big = "z".repeat(3 * MAX_FILE_SIZE as usize);
    commit_names(&s.repo, "main", "large", &[], &[(b"large.bin", &big)]);
    let c = compare(&s.repo, &rev("main"), &rev("large")).unwrap();
    GIT_CALLS.set(Some(Vec::new()));
    let counts = line_counts(&c);
    let calls = GIT_CALLS.take().unwrap();
    assert_eq!(counts.into_values().collect::<Vec<_>>(), [None]);
    let asked = |call: &GitCall| call.args.iter().any(|a| a == "--batch-check");
    assert!(
        calls.iter().any(asked),
        "sanity: git was asked for the size"
    );
    let read = |call: &GitCall| call.args.iter().any(|a| a == "--batch");
    assert!(!calls.iter().any(read), "a large blob was read");

    let s = sample();
    write(&s.agent.join("a.txt"), "bravo\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let bravo = setup_git(&s.repo, &["rev-parse", "main:b.txt"]);
    plant(&s.repo, &bravo, &blob(&s.repo, &big), Plant::Loose);
    let a = c.files.iter().find(|f| f.path == b"a.txt").unwrap().id();
    assert_eq!(c.line_counts(&[a]).unwrap(), [lines(1, 1)]);
}

/// The list comes from the private diff; the repository's diff only pairs
/// renames, and only a deleted and an added file of that list, with the
/// same content on each side.
#[test]
fn renames_pair_only_listed_files() {
    let (one, two, three) = ("1".repeat(40), "2".repeat(40), "3".repeat(40));
    let zero = "0".repeat(40);
    // `git diff --raw -z` records: "<modes> <oids> <status>" and paths.
    let raw = |records: &[(String, &[&str])]| {
        let mut out = Vec::new();
        for (meta, paths) in records {
            out.extend(format!(":{meta}\0").bytes());
            for path in *paths {
                out.extend(path.bytes().chain([0]));
            }
        }
        parse_raw(&out).unwrap()
    };
    let listed = raw(&[
        (format!("100644 000000 {one} {zero} D"), &["old.txt"]),
        (format!("000000 100644 {zero} {two} A"), &["new.txt"]),
        (format!("100644 100644 {one} {three} M"), &["kept.txt"]),
    ]);
    let rename = |old: &str, new: &str, from: &str, to: &str| {
        raw(&[(format!("100644 100644 {old} {new} R090"), &[from, to])])
    };
    let merged = with_renames(listed.clone(), rename(&one, &two, "old.txt", "new.txt"));
    assert_eq!(
        summary(&merged),
        ["Modified kept.txt", "Renamed old.txt -> new.txt"]
    );
    // Another content on either side, or a path the list doesn't delete or
    // add: no pairing, the list stays as it is.
    for hint in [
        rename(&one, &three, "old.txt", "new.txt"),
        rename(&three, &two, "old.txt", "new.txt"),
        rename(&one, &two, "kept.txt", "new.txt"),
        rename(&one, &two, "old.txt", "other.txt"),
    ] {
        let merged = with_renames(listed.clone(), hint);
        assert_eq!(
            summary(&merged),
            ["Added new.txt", "Deleted old.txt", "Modified kept.txt"]
        );
    }
    // A hint can't add, drop or change a file of the list.
    let merged = with_renames(
        listed.clone(),
        raw(&[(format!("100644 100644 {one} {two} M"), &["kept.txt"])]),
    );
    assert_eq!(merged, listed);
}

/// A commit's tree can be swapped too, for as long as the review lasts: a
/// second object under a subtree's id (a pack is read before a loose
/// object, and a loose object can be overwritten and put back later).
/// Two revisions must never list a swapped tree.
#[test]
fn a_planted_tree_cannot_change_a_list_between_revisions() {
    let mut seen = Vec::new();
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        let dir = branch_worktree(&s, "trees");
        write(&dir.join("d/a.txt"), "alpha\n");
        commit_all(&dir, "folder d");
        setup_git(&dir, &["branch", "before"]);
        write(&dir.join("d/b.txt"), "hidden change\n");
        commit_all(&dir, "hidden change");
        let real = setup_git(&dir, &["rev-parse", "HEAD:d"]);
        let before = setup_git(&dir, &["rev-parse", "before:d"]);
        plant(&s.repo, &real, &before, how);
        let raw = setup_git(&s.repo, &["diff", "--raw", "before", "trees"]);
        assert_eq!(raw, "", "sanity: git lists no change ({how:?})");

        let listed = changed_files(&s.repo, &rev("before"), &rev("trees")).map(|f| summary(&f));
        seen.push((how, listed.is_err()));
    }
    // The copy of the swapped tree gets another id: an error, never a list.
    assert_eq!(seen, [(Plant::Loose, true), (Plant::Packed, true)]);
}

/// A sparse index keeps folders outside the sparse-checkout patterns as
/// one tree id each, and git expands them from the object store, also to
/// tell untracked files apart. A tree planted under such an id must not
/// change the list. (Compared with `main`, which has no such folder: the
/// other side's trees are checked too.)
#[test]
fn a_sparse_index_is_expanded_from_checked_copies() {
    let mut seen = Vec::new();
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        let dir = branch_worktree(&s, "sparse");
        write(&dir.join("in/i.txt"), "inside\n");
        write(&dir.join("out/x.txt"), "outside\n");
        write(&dir.join("out/y.txt"), "only in the index\n");
        commit_all(&dir, "two folders");
        setup_git(
            &dir,
            &["sparse-checkout", "set", "--cone", "--sparse-index", "in"],
        );
        assert!(!dir.join("out").exists(), "sanity: out/ left the disk");
        write(&dir.join("out/new.txt"), "new outside\n");
        // A tracked file outside the patterns, on disk anyway: read from
        // disk, as git does.
        write(&dir.join("out/x.txt"), "outside, changed\n");
        let sparse = setup_git(
            &dir,
            &[
                "-c",
                "sparse.expectFilesOutsideOfPatterns=true",
                "ls-files",
                "--sparse",
                "-s",
            ],
        );
        assert!(
            sparse.contains("040000"),
            "sanity: a sparse index: {sparse}"
        );
        let c = compare(&s.repo, &rev("main"), &wt(&dir)).unwrap();
        let added = |f: &str| format!("Added {f}");
        let expected: Vec<String> = ["in/i.txt", "out/new.txt", "out/x.txt", "out/y.txt"]
            .map(added)
            .into();
        assert_eq!(summary(c.files()), expected, "{how:?}");
        let x = c.file_contents_at("out/x.txt", None).unwrap();
        assert_eq!(x.new, text("outside, changed\n"), "{how:?}");

        // Plant a tree that drops `y.txt` (not on disk) under the folder's id.
        let blob_of = |f: &str| setup_git(&dir, &["rev-parse", &format!("sparse:out/{f}")]);
        let forged = literal_tree(&s.repo, &[(b"x.txt", &blob_of("x.txt"))]);
        let out = setup_git(&dir, &["rev-parse", "sparse:out"]);
        plant(&s.repo, &out, &forged, how);
        let listed = changed_files(&s.repo, &rev("main"), &wt(&dir)).map(|f| summary(&f));
        seen.push((how, listed));
    }
    // The copy of the planted tree gets another id: an error, never a list.
    let missing = |listed: &Result<_, String>| {
        listed
            .as_ref()
            .is_err_and(|e| e.contains("other content under the id of folder listing"))
    };
    assert!(seen.iter().all(|(_, listed)| missing(listed)), "{seen:?}");
}

/// The error that says what the repository holds under `id` isn't it.
fn says_other_content(kind: &str, id: &str) -> String {
    format!("this repository holds other content under the id of {kind} {id}")
}

/// The commit `id` again with `old` replaced by `new` in its bytes, written
/// as a loose object under its own, right id: what a test plants under
/// another commit's.
fn forged_commit(repo: &Path, id: &str, old: &str, new: &str) -> String {
    let real = setup_git(repo, &["cat-file", "commit", id]) + "\n";
    let forged = real.replace(old, new);
    assert_ne!(real, forged, "sanity");
    setup_git_stdin(
        repo,
        &[
            "hash-object",
            "-t",
            "commit",
            "-w",
            "--literally",
            "--stdin",
        ],
        &[],
        forged.as_bytes(),
    )
}

/// A commit put under another commit's id can name another folder: the
/// comparison would leave a changed file out. It says so instead, named by
/// branch or by id, on either side.
#[test]
fn a_planted_commit_cannot_change_a_comparison() {
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
        let tree = |rev: &str| setup_git(&s.repo, &["rev-parse", &format!("{rev}^{{tree}}")]);
        let forged = forged_commit(&s.repo, &feature, &tree("feature"), &tree("main"));
        assert!(
            !changed_files(&s.repo, &rev("main"), &rev("feature"))
                .unwrap()
                .is_empty()
        );
        plant(&s.repo, &feature, &forged, how);
        let raw = setup_git(&s.repo, &["diff", "--raw", "main", "feature"]);
        assert_eq!(raw, "", "sanity: git lists no change ({how:?})");

        for (a, b) in [
            ("main", "feature"),
            ("main", &*feature),
            (&*feature, "main"),
        ] {
            let err = changed_files(&s.repo, &rev(a), &rev(b)).unwrap_err();
            assert!(
                err.contains(&says_other_content("commit", &feature)),
                "{how:?}: {err}"
            );
        }
    }
}

/// A tag, a folder or a file put under a commit's id never stands for it: a
/// tag would lead to another commit.
#[test]
fn another_kind_of_object_never_stands_for_a_commit() {
    let s = sample();
    let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
    setup_git(&s.repo, &["tag", "-a", "-m", "tag", "v1", "main"]);
    let compared = |b: &str| changed_files(&s.repo, &rev("main"), &rev(b));
    setup_git(&s.repo, &["tag", "-a", "-m", "tag", "v2", "v1"]);
    setup_git(
        &s.repo,
        &["tag", "-a", "-m", "tag", "folder", "main^{tree}"],
    );
    for tag in ["v1", "v2", "folder"] {
        assert_eq!(compared(tag).unwrap(), [], "{tag}");
        let id = setup_git(&s.repo, &["rev-parse", tag]);
        assert_eq!(compared(&id).unwrap(), [], "{tag} by its id");
    }
    for decoy in ["v1", "main^{tree}", "main:a.txt"] {
        let decoy = setup_git(&s.repo, &["rev-parse", decoy]);
        plant(&s.repo, &feature, &decoy, Plant::Loose);
        assert!(compared(&feature).is_err(), "{decoy}");
        assert!(list_commits(&s.repo, &feature, 0, 10).is_err(), "{decoy}");
    }
}

/// History shows no commit under another one's id: neither its message nor
/// its parents, which would drop the commits below it from the list.
#[test]
fn a_planted_commit_cannot_change_the_history() {
    for how in [Plant::Loose, Plant::Packed] {
        for (old, new) in [("feature work", "harmless work"), ("parent ", "x-parent ")] {
            let s = sample();
            let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
            let real = list_commits(&s.repo, "feature", 0, 10).unwrap();
            assert_eq!(real.len(), 2);
            let forged = forged_commit(&s.repo, &feature, old, new);
            plant(&s.repo, &feature, &forged, how);
            let log = setup_git(&s.repo, &["log", "--format=%s", "feature"]);
            assert_ne!(log, "feature work\nfirst", "sanity: git reads it ({how:?})");

            let err = list_commits(&s.repo, "feature", 0, 10).unwrap_err();
            assert!(
                err.contains(&says_other_content("commit", &feature)),
                "{how:?}: {err}"
            );
            // A page without it is still shown.
            assert_eq!(list_commits(&s.repo, "main", 0, 10).unwrap(), real[1..]);
        }
    }
}

/// A worktree file that grew past the preview limit after the comparison
/// asks for a Refresh: the size the repository reports for its object
/// (here a planted one) is never shown for it.
#[test]
fn a_file_that_grew_asks_for_a_refresh() {
    let s = sample();
    write(&s.agent.join("a.txt"), "bravo\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let bravo = setup_git(&s.repo, &["rev-parse", "main:b.txt"]);
    let big = "x".repeat(MAX_FILE_SIZE as usize + 1);
    plant(&s.repo, &bravo, &blob(&s.repo, &big), Plant::Loose);
    // In place: the same file, now too large.
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(s.agent.join("a.txt"))
        .unwrap();
    std::io::Write::write_all(&mut file, big.as_bytes()).unwrap();
    drop(file);

    let err = c.file_contents_at("a.txt", None).unwrap_err();
    assert!(
        err.contains("a.txt changed while being read; press Refresh"),
        "{err}"
    );
}

/// The oldest commit planted with a newer one as its parent: git never lists
/// that one, nor what is below it, and ends the list without an error.
#[test]
fn a_planted_commit_cannot_end_the_history_early() {
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        let commit = |name: &str| {
            write(&s.repo.join(name), name);
            setup_git(&s.repo, &["add", "."]);
            setup_git(&s.repo, &["commit", "-q", "-m", name]);
            setup_git(&s.repo, &["rev-parse", "HEAD"])
        };
        let [two, three] = ["two", "three"].map(commit);
        assert_eq!(list_commits(&s.repo, &three, 0, 10).unwrap().len(), 3);
        let parent = format!("parent {two}\nauthor ");
        let forged = forged_commit(&s.repo, &s.base, "author ", &parent);
        plant(&s.repo, &s.base, &forged, how);
        let log = setup_git(&s.repo, &["log", "--topo-order", "--format=%H", &three]);
        assert_eq!(log, three, "sanity: git leaves two of three out ({how:?})");
        for skip in [0, 1, 5] {
            let err = list_commits(&s.repo, &three, skip, 10).unwrap_err();
            assert!(
                err.contains(&format!("leaves commit {two} out")),
                "{how:?}: {err}"
            );
        }
    }
}

/// The oldest commit planted with the newest one as its parent: git lists
/// none at all, and History would say there are no commits.
#[test]
fn a_planted_commit_cannot_empty_the_history() {
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        write(&s.repo.join("two"), "two");
        setup_git(&s.repo, &["add", "."]);
        setup_git(&s.repo, &["commit", "-q", "-m", "two"]);
        let two = setup_git(&s.repo, &["rev-parse", "HEAD"]);
        let parent = format!("parent {two}\nauthor ");
        let forged = forged_commit(&s.repo, &s.base, "author ", &parent);
        plant(&s.repo, &s.base, &forged, how);
        let log = setup_git(&s.repo, &["log", "--topo-order", "--format=%H", &two]);
        assert_eq!(log, "", "sanity: git lists nothing ({how:?})");
        for rev in [two.as_str(), "refs/heads/main"] {
            let err = list_commits(&s.repo, rev, 0, 10).unwrap_err();
            assert!(
                err.contains(&format!("leaves commit {rev} out")),
                "{how:?}: {err}"
            );
        }
    }
}

/// Swapped after the first page was shown, a commit there would lead the
/// second page past the ones below it: that page is refused too.
#[test]
fn a_planted_commit_cannot_change_a_later_page() {
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        let commit = |name: &str| {
            write(&s.repo.join(name), name);
            setup_git(&s.repo, &["add", "."]);
            setup_git(&s.repo, &["commit", "-q", "-m", name]);
            setup_git(&s.repo, &["rev-parse", "HEAD"])
        };
        let [_one, two, three, tip] = ["one", "two", "three", "four"].map(commit);
        let page = |skip| list_commits(&s.repo, &tip, skip, 2);
        assert_eq!(page(0).unwrap().len(), 2);
        assert_eq!(page(2).unwrap()[0].id, two);
        // `three` built on the first commit: `two` and `one` are gone.
        let forged = forged_commit(&s.repo, &three, &two, &s.base);
        plant(&s.repo, &three, &forged, how);
        let log = setup_git(&s.repo, &["log", "--skip=2", "--format=%H", &tip]);
        assert_eq!(log, s.base, "sanity: git leaves them out ({how:?})");
        let err = page(2).unwrap_err();
        assert!(
            err.contains(&says_other_content("commit", &three)),
            "{how:?}: {err}"
        );
    }
}

/// A sparse folder of `dir` (branch "sparse"): `in/` checked out, `out/`
/// (x.txt, y.txt) kept as one tree id in a sparse index.
fn sparse_worktree(s: &Sample) -> PathBuf {
    let dir = branch_worktree(s, "sparse");
    write(&dir.join("in/i.txt"), "inside\n");
    write(&dir.join("out/x.txt"), "outside\n");
    write(&dir.join("out/y.txt"), "only in the index\n");
    commit_all(&dir, "two folders");
    setup_git(
        &dir,
        &["sparse-checkout", "set", "--cone", "--sparse-index", "in"],
    );
    assert!(!dir.join("out").exists(), "sanity: out/ left the disk");
    dir
}

/// Plants, under the id of the sparse folder `out/`, a tree without `y.txt`.
fn plant_without_y(s: &Sample, dir: &Path, how: Plant) {
    let x = setup_git(dir, &["rev-parse", "sparse:out/x.txt"]);
    let forged = literal_tree(&s.repo, &[(b"x.txt", &x)]);
    let out = setup_git(dir, &["rev-parse", "sparse:out"]);
    plant(&s.repo, &out, &forged, how);
}

/// The repository's config can disagree with its index (here: not allow a
/// sparse index, or not cone mode), which makes git expand a sparse index
/// from the repository's object store as it reads it. The index is read
/// on its own instead: the list stays right, and a tree planted under a
/// sparse folder's id is never listed.
#[test]
fn the_repository_config_cannot_expand_a_sparse_index() {
    let all = ["Added in/i.txt", "Added out/x.txt", "Added out/y.txt"];
    for config in ["index.sparse", "core.sparseCheckoutCone"] {
        for how in [Plant::Loose, Plant::Packed] {
            let s = sample();
            let dir = sparse_worktree(&s);
            setup_git(&dir, &["config", "--worktree", config, "false"]);
            let expanded = setup_git(&dir, &["ls-files", "--sparse"]);
            assert!(
                expanded.contains("out/x.txt"),
                "sanity: git expands ({config})"
            );
            let files = changed_files(&s.repo, &rev("main"), &wt(&dir)).unwrap();
            assert_eq!(summary(&files), all, "{config} {how:?}");

            plant_without_y(&s, &dir, how);
            let plain = setup_git(&dir, &["ls-files", "--sparse"]);
            assert!(!plain.contains("out/y.txt"), "sanity: git lists the plant");
            let err = changed_files(&s.repo, &rev("main"), &wt(&dir)).unwrap_err();
            let out = setup_git(&dir, &["rev-parse", "sparse:out"]);
            assert!(
                err.contains(&says_other_content("folder listing", &out)),
                "{config} {how:?}: {err}"
            );
        }
    }
}

/// A full index that the repository's config allows to be sparse: git
/// makes it sparse as it reads it, and writes the trees it needs into the
/// repository's object store. Reading it for a comparison writes nothing.
#[test]
fn reading_the_index_writes_no_objects() {
    let s = sample();
    let dir = sparse_worktree(&s);
    setup_git(&dir, &["config", "--worktree", "index.sparse", "true"]);
    // Staged new content, the index kept full: trees the store doesn't have.
    write(&dir.join("in/i.txt"), "staged\n");
    setup_git(&dir, &["-c", "index.sparse=false", "add", "in/i.txt"]);
    let before = object_files(&s.repo.join(".git"));

    let files = changed_files(&s.repo, &rev("sparse"), &wt(&dir)).unwrap();
    assert_eq!(summary(&files), ["Modified in/i.txt"]);
    assert_eq!(object_files(&s.repo.join(".git")), before);

    let flags = ["-c", "sparse.expectFilesOutsideOfPatterns=true"];
    setup_git(&dir, &[&flags[..], &["ls-files", "--sparse"]].concat());
    assert!(
        object_files(&s.repo.join(".git")) > before,
        "sanity: git reading the index in the repository writes objects"
    );
}

/// A file (or a symlink) that replaced a sparse folder: the folder's files
/// are known only from the index, and the file on disk wins.
#[test]
fn a_file_replacing_a_sparse_folder_is_listed() {
    let s = sample();
    let dir = sparse_worktree(&s);
    write(&dir.join("out"), "a file now\n");
    let expected = ["Added out", "Deleted out/x.txt", "Deleted out/y.txt"];
    let files = changed_files(&s.repo, &rev("sparse"), &wt(&dir)).unwrap();
    assert_eq!(summary(&files), expected);
    #[cfg(unix)]
    {
        fs::remove_file(dir.join("out")).unwrap();
        std::os::unix::fs::symlink("in", dir.join("out")).unwrap();
        let files = changed_files(&s.repo, &rev("sparse"), &wt(&dir)).unwrap();
        assert_eq!(summary(&files), expected, "symlink");
    }
}

/// An index can hold a path git never checks out (here `d/.git`, written
/// into the index file directly): the comparison fails instead of leaving
/// the file out.
#[test]
fn an_index_path_git_never_checks_out_is_refused() {
    let s = sample();
    let dir = branch_worktree(&s, "odd");
    write(&dir.join("d/.gxt"), "renamed in the index\n");
    commit_all(&dir, "odd name");
    let index = PathBuf::from(setup_git(
        &dir,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    ));
    let mut bytes = fs::read(&index).unwrap();
    let at = bytes.windows(6).position(|w| w == b"d/.gxt").unwrap();
    bytes[at..at + 6].copy_from_slice(b"d/.git");
    // A null checksum: git doesn't check the file (`index.skipHash`).
    let len = bytes.len();
    bytes[len - 20..].fill(0);
    fs::write(&index, bytes).unwrap();
    let listed = setup_git(&dir, &["ls-files"]);
    assert!(listed.contains("d/.git"), "sanity: git reads it: {listed}");

    let err = changed_files(&s.repo, &rev("main"), &wt(&dir)).unwrap_err();
    assert!(err.contains("unexpected path in the index"), "{err}");
}

/// A split index: its shared part is read from a copy, so git never
/// refreshes the repository's file (git does on every read).
#[test]
fn a_split_index_is_read_without_touching_it() {
    let s = sample();
    write(&s.agent.join("a.txt"), "bravo\n");
    let unsplit = summary(&changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap());
    setup_git(&s.agent, &["update-index", "--split-index"]);
    let git_dir = PathBuf::from(setup_git(
        &s.agent,
        &["rev-parse", "--path-format=absolute", "--git-dir"],
    ));
    let shared: Vec<PathBuf> = fs::read_dir(&git_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("sharedindex.")
        })
        .collect();
    assert_eq!(shared.len(), 1, "sanity: one shared index");
    let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let set_old = || {
        fs::File::options()
            .write(true)
            .open(&shared[0])
            .unwrap()
            .set_modified(old)
            .unwrap();
    };
    let modified = || fs::metadata(&shared[0]).unwrap().modified().unwrap();
    set_old();

    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert_eq!(summary(&files), unsplit);
    assert_eq!(modified(), old);

    setup_git(&s.agent, &["ls-files"]);
    assert_ne!(modified(), old, "sanity: git refreshes it");
}

/// A folder where a sparse (skip-worktree) file was: the file is gone, as
/// `git status` says, not what the index says.
#[test]
fn a_folder_in_place_of_a_sparse_file_deletes_it() {
    let s = sample();
    let dir = sparse_worktree(&s);
    fs::create_dir_all(dir.join("out/x.txt")).unwrap();
    let files = changed_files(&s.repo, &rev("sparse"), &wt(&dir)).unwrap();
    assert_eq!(summary(&files), ["Deleted out/x.txt"]);
    // After the comparison: `git status` would update the index first.
    let status = setup_git(&dir, &["--no-optional-locks", "status", "--porcelain"]);
    assert!(status.contains("D out/x.txt"), "sanity: {status}");
}

/// A new file whose path git's index tool rejects (here `git~1`, which
/// Windows reads as `.git`): git lists it, then leaves it out of an index
/// with success. The comparison fails instead of hiding it.
#[test]
fn a_file_git_leaves_out_of_the_snapshot_fails_it() {
    let s = sample();
    write(&s.agent.join("sub/git~1/hook.sh"), "new\n");
    let listed = setup_git(&s.agent, &["ls-files", "--others", "--exclude-standard"]);
    assert!(listed.contains("sub/git~1/hook.sh"), "sanity: {listed}");
    let err = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap_err();
    assert!(err.contains("Ignoring path"), "{err}");
}

/// An index with an optional extension git doesn't know (written by another
/// tool): git skips it with a note on stderr, and so does the comparison.
#[test]
fn an_unknown_optional_index_extension_is_skipped() {
    let s = sample();
    let before = summary(&changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap());
    let index = PathBuf::from(setup_git(
        &s.agent,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    ));
    let mut bytes = fs::read(&index).unwrap();
    let body = bytes.len() - 20;
    bytes.truncate(body);
    bytes.extend_from_slice(b"ZZZZ\0\0\0\0");
    // A null checksum: git doesn't check the file (`index.skipHash`).
    bytes.extend_from_slice(&[0; 20]);
    fs::write(&index, bytes).unwrap();
    let out = plain_git(&s.agent).args(["ls-files"]).output().unwrap();
    let note = String::from_utf8_lossy(&out.stderr);
    assert!(note.contains("ignoring ZZZZ extension"), "sanity: {note}");

    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert_eq!(summary(&files), before);
}

/// An old shared index that can't be copied (here a folder by that name)
/// is not the one in use: the comparison doesn't depend on it.
#[test]
fn an_unusable_old_shared_index_is_skipped() {
    let s = sample();
    let before = summary(&changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap());
    setup_git(&s.agent, &["update-index", "--split-index"]);
    let git_dir = PathBuf::from(setup_git(
        &s.agent,
        &["rev-parse", "--path-format=absolute", "--git-dir"],
    ));
    fs::create_dir(git_dir.join(format!("sharedindex.{}", "0".repeat(40)))).unwrap();
    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert_eq!(summary(&files), before);
}

// --- S5: the repository's config never makes git read other files --------

/// A FIFO that records whether at least one read-open was seen. A helper
/// keeps trying to open it for writing without blocking (every 1 ms): that
/// succeeds only while a reader has it open, or waits in `open` for a
/// writer. The helper then records it and closes its end at once, so the
/// reader (git) gets an empty file instead of waiting forever.
///
/// A blocking read-open (as git's) can't finish without the helper, and the
/// helper records it before it next checks whether to stop: once
/// [`Tripwire::release`] has joined it, every blocking open finished before
/// is recorded, with no fixed wait deciding. (A non-blocking reader that
/// opens and closes between two tries can go unseen.) A test checks that plain git trips
/// the trap with [`Tripwire::opened`], then calls [`Tripwire::rearm`] (a new
/// FIFO and helper, so plain git's opens can't count against ClueDiff), runs
/// ClueDiff, and ends with [`Tripwire::untouched`]. An earlier version
/// recorded opens from a blocking `open` and trusted a fixed 300 ms wait for
/// late records, which made a test fail once in CI with git 2.45.4 (a
/// plausible cause: one open recorded twice, the second time late).
#[cfg(unix)]
struct Tripwire {
    path: PathBuf,
    tripped: std::sync::Arc<std::sync::atomic::AtomicBool>,
    released: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// `None` once stopped.
    helper: Option<std::thread::JoinHandle<()>>,
}

/// Longest wait for the record of an open that surely happened, and for a
/// sanity-check git to finish.
#[cfg(unix)]
const TRIPWIRE_WAIT: Duration = Duration::from_secs(10);

#[cfg(unix)]
impl Tripwire {
    fn new(path: PathBuf) -> Self {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::OpenOptionsExt;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0, "mkfifo");
        let tripped = Arc::new(AtomicBool::new(false));
        let released = Arc::new(AtomicBool::new(false));
        let helper = {
            let (path, tripped, released) = (path.clone(), tripped.clone(), released.clone());
            std::thread::spawn(move || {
                loop {
                    let writer = fs::File::options()
                        .write(true)
                        .custom_flags(libc::O_NONBLOCK)
                        .open(&path);
                    match writer {
                        Ok(writer) => {
                            tripped.store(true, Ordering::SeqCst);
                            drop(writer);
                        }
                        // No reader.
                        Err(e) if e.raw_os_error() == Some(libc::ENXIO) => {}
                        // Not a reader either: stops the test (at `release`)
                        // instead of counting as one.
                        Err(e) => panic!("tripwire {}: {e}", path.display()),
                    }
                    if released.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            })
        };
        Self {
            path,
            tripped,
            released,
            helper: Some(helper),
        }
    }

    /// The FIFO's path as text, for a config value.
    fn text(&self) -> String {
        git_path(&self.path)
    }

    /// Whether someone opened the FIFO: for an open that should have
    /// happened (a sanity check), so it waits up to [`TRIPWIRE_WAIT`] for
    /// the record.
    fn opened(&self) -> bool {
        let until = Instant::now() + TRIPWIRE_WAIT;
        loop {
            if self.tripped.load(std::sync::atomic::Ordering::SeqCst) {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The same trap, emptied: stops the helper, then puts a new FIFO and
    /// helper at the same path. Only opens after this call count.
    fn rearm(mut self) -> Self {
        let path = self.path.clone();
        self.release();
        fs::remove_file(&path).unwrap();
        Self::new(path)
    }

    /// Whether nobody opened the FIFO, and stops the helper: for an open
    /// that mustn't happen. Call it once the commands under test have
    /// finished.
    fn untouched(mut self) -> bool {
        self.release();
        !self.tripped.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Stops the helper and waits for it to end: then every blocking open
    /// finished before this call is recorded. Fails the test if the helper
    /// failed.
    fn release(&mut self) {
        self.released
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(helper) = self.helper.take() {
            helper.join().unwrap();
        }
    }
}

/// A trap left running (a test failed before using it up): stops its helper
/// quietly, before the test's temporary folder and the FIFO in it go away.
#[cfg(unix)]
impl Drop for Tripwire {
    fn drop(&mut self) {
        self.released
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(helper) = self.helper.take() {
            let _ = helper.join();
        }
    }
}

/// Runs a sanity-check git with stdout and stderr discarded. Kills it and
/// fails the test after [`TRIPWIRE_WAIT`]: a git waiting on a trap whose
/// helper failed would otherwise block forever.
#[cfg(unix)]
fn run_sanity(cmd: &mut Command) {
    use std::process::Stdio;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + TRIPWIRE_WAIT;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("sanity git didn't finish within {TRIPWIRE_WAIT:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Every config setting that makes git read a file the repository names:
/// git still reads none of them, and every operation still works.
// Unix only: the traps are FIFOs.
#[cfg(unix)]
#[test]
fn the_repository_config_cannot_make_git_read_other_files() {
    let s = sample();
    let traps = s.tmp.path().join("traps");
    fs::create_dir(&traps).unwrap();
    let include = Tripwire::new(traps.join("include"));
    let include_if = Tripwire::new(traps.join("include-if"));
    let on_branch = Tripwire::new(traps.join("on-branch"));
    let attributes = Tripwire::new(traps.join("attributes"));
    let excludes = Tripwire::new(traps.join("excludes"));
    let worktree_include = Tripwire::new(traps.join("worktree-include"));

    // Config files are written directly: `git config` itself follows
    // `include.path`.
    let repo_dir = git_path(&s.repo);
    let config = s.repo.join(".git/config");
    let mut text = fs::read_to_string(&config).unwrap();
    text += &format!(
        "[include]\n\tpath = {}\n\
         [includeIf \"gitdir:{repo_dir}/\"]\n\tpath = {}\n\
         [includeIf \"onbranch:main\"]\n\tpath = {}\n\
         [core]\n\tattributesFile = {}\n\texcludesFile = {}\n\
         [extensions]\n\tworktreeConfig = true\n",
        include.text(),
        include_if.text(),
        on_branch.text(),
        attributes.text(),
        excludes.text(),
    );
    fs::write(&config, text).unwrap();
    // The `agent` worktree's own config, read with `worktreeConfig`.
    write(
        &s.repo.join(".git/worktrees/agent/config.worktree"),
        format!("[include]\n\tpath = {}\n", worktree_include.text()),
    );

    // The traps work: plain git reads each file.
    run_sanity(plain_git(&s.repo).args(["rev-parse", "--git-dir"]));
    assert!(include.opened(), "sanity: plain git follows include.path");
    assert!(
        include_if.opened(),
        "sanity: plain git follows includeIf gitdir"
    );
    assert!(
        on_branch.opened(),
        "sanity: plain git follows includeIf onbranch"
    );
    run_sanity(plain_git(&s.repo).args(["check-attr", "-a", "a.txt"]));
    assert!(
        attributes.opened(),
        "sanity: plain git reads core.attributesFile"
    );
    run_sanity(plain_git(&s.agent).args(["status", "--porcelain"]));
    assert!(
        excludes.opened(),
        "sanity: plain git reads core.excludesFile"
    );
    assert!(
        worktree_include.opened(),
        "sanity: plain git reads the worktree's config"
    );
    // Only ClueDiff's opens count from here (each plain git call above read
    // the config again).
    let include = include.rearm();
    let include_if = include_if.rearm();
    let on_branch = on_branch.rearm();
    let attributes = attributes.rearm();
    let excludes = excludes.rearm();
    let worktree_include = worktree_include.rearm();

    run_everything(&s);
    // Still the same comparison.
    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert_eq!(summary(&files), MAIN_TO_AGENT);
    for (name, trap) in [
        ("include.path", include),
        ("includeIf gitdir", include_if),
        ("includeIf onbranch", on_branch),
        ("core.attributesFile", attributes),
        ("core.excludesFile", excludes),
        ("config.worktree include.path", worktree_include),
    ] {
        assert!(trap.untouched(), "git read the file {name} names");
    }
}

/// The repository's own ignore rules still count: `.gitignore` files and
/// `info/exclude` (copied into the view).
#[test]
fn info_exclude_still_hides_files() {
    let s = sample();
    write(&s.repo.join(".git/info/exclude"), "excluded.txt\n");
    write(&s.agent.join("excluded.txt"), "excluded\n");
    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert_eq!(summary(&files), MAIN_TO_AGENT);
}

/// A repository with its own commit, and that commit's id.
fn other_repository(s: &Sample) -> (PathBuf, String) {
    let root = s.repo.parent().unwrap();
    setup_git(root, &["init", "-q", "-b", "main", "other"]);
    let other = root.join("other");
    write(&other.join("private.txt"), "private\n");
    setup_git(&other, &["add", "."]);
    setup_git(&other, &["commit", "-q", "-m", "other"]);
    let commit = setup_git(&other, &["rev-parse", "HEAD"]);
    (other, commit)
}

/// A repository that borrows objects from another store is refused.
#[test]
fn refuses_a_repository_that_borrows_objects() {
    let s = sample();
    let (other, commit) = other_repository(&s);
    write(
        &s.repo.join(".git/objects/info/alternates"),
        format!("{}\n", git_path(&other.join(".git/objects"))),
    );
    let out = plain_git(&s.repo)
        .args(["cat-file", "-e", &commit])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "sanity: plain git reads the alternate"
    );

    let errors = [
        list_branches(&s.repo).err(),
        list_commits(&s.repo, "main", 0, 10).err(),
        list_worktrees(&s.repo).err(),
        compare(&s.repo, &rev("main"), &rev("feature")).err(),
        compare(&s.repo, &rev("main"), &wt(&s.agent)).err(),
    ];
    for err in errors {
        let err = err.expect("refused");
        assert!(err.contains("borrows objects"), "{err}");
    }

    // Comments and empty lines borrow nothing.
    write(
        &s.repo.join(".git/objects/info/alternates"),
        "# nothing\n\n",
    );
    run_everything(&s);
}

/// An alternates file added after the view was built is never read: git
/// reads the repository's objects through links, never its `info` folder.
// Unix only: Windows has no links without admin rights (see `view.rs`).
#[cfg(unix)]
#[test]
fn the_view_never_reads_the_repository_alternates() {
    let s = sample();
    let (other, commit) = other_repository(&s);
    let (_, view) = open(&s.repo).unwrap();
    write(
        &s.repo.join(".git/objects/info/alternates"),
        format!("{}\n", git_path(&other.join(".git/objects"))),
    );
    let out = plain_git(&s.repo)
        .args(["cat-file", "-e", &commit])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "sanity: plain git reads the alternate"
    );
    let err = view
        .git()
        .args(["cat-file", "-e", &commit])
        .run()
        .unwrap_err();
    assert!(err.contains("cat-file failed"), "{err}");
    // The repository's own objects are there.
    view.git().args(["cat-file", "-e", &s.base]).run().unwrap();
}

/// Swaps the file at `path` for `replacement`, as an agent can: the
/// replacement is made first under another name, then renamed over it
/// (atomic; Linux would hand a freed inode number to the replacement).
#[cfg(unix)]
fn swap_for(path: &Path, replacement: impl FnOnce(&Path)) {
    let staged = path.with_extension("swap");
    replacement(&staged);
    fs::rename(&staged, path).unwrap();
}

/// A loose object or pack that an agent swaps for a symlink or a FIFO after
/// the view was built never reaches git: the view holds hard links to the
/// files it checked, so git still reads those.
#[cfg(unix)]
#[test]
fn a_swapped_object_file_never_reaches_git() {
    use std::os::unix::ffi::OsStrExt;
    let s = sample_on_private_disk();
    let outside = s.tmp.path().join("outside");
    write(&outside, "not an object\n");
    let loose = |repo: &Path, oid: &str| repo.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    let to_outside = |at: &Path| std::os::unix::fs::symlink(&outside, at).unwrap();
    let to_fifo = |at: &Path| {
        let name = std::ffi::CString::new(at.as_os_str().as_bytes()).unwrap();
        // SAFETY: a valid C string.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    };
    // Bounded, so the unfixed code fails instead of waiting on the FIFO.
    let cat = |view: &View, oid: &str| {
        view.git()
            .args(["cat-file", "-p", oid])
            .deadline(Instant::now() + Duration::from_secs(10))
            .run()
            .map(|out| String::from_utf8_lossy(&out).into_owned())
    };

    // Loose objects: a commit swapped for a symlink, a blob for a FIFO.
    let (_, view) = open(&s.repo).unwrap();
    let blob = setup_git(&s.repo, &["rev-parse", "main:a.txt"]);
    swap_for(&loose(&s.repo, &s.base), to_outside);
    swap_for(&loose(&s.repo, &blob), to_fifo);
    assert!(
        plain_git(&s.repo)
            .args(["cat-file", "-p", &s.base])
            .output()
            .is_ok_and(|out| !out.status.success()),
        "sanity: git in the repository follows the symlink"
    );
    assert!(cat(&view, &s.base).unwrap().contains("first commit"));
    assert_eq!(cat(&view, &blob).unwrap(), "alpha\n");

    // A pack swapped for a symlink.
    let s = sample_on_private_disk();
    setup_git(&s.repo, &["repack", "-a", "-d", "-q"]);
    let (_, view) = open(&s.repo).unwrap();
    let pack = fs::read_dir(s.repo.join(".git/objects/pack"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "pack"))
        .expect("sanity: a pack");
    swap_for(&pack, to_outside);
    assert!(cat(&view, &s.base).unwrap().contains("first commit"));
}

/// The view's objects are hard links to the repository's files, in real
/// folders of its own.
#[cfg(unix)]
#[test]
fn the_view_hard_links_the_object_files() {
    use std::os::unix::fs::MetadataExt;
    let s = sample_on_private_disk();
    let (_, view) = open(&s.repo).unwrap();
    let name = |oid: &str| PathBuf::from(&oid[..2]).join(&oid[2..]);
    let theirs = fs::symlink_metadata(s.repo.join(".git/objects").join(name(&s.base))).unwrap();
    let folder = fs::symlink_metadata(view.private_objects().join(&s.base[..2])).unwrap();
    assert!(folder.is_dir(), "a real folder, not a link");
    let ours = fs::symlink_metadata(view.private_objects().join(name(&s.base))).unwrap();
    assert!(ours.is_file());
    assert_eq!((ours.dev(), ours.ino()), (theirs.dev(), theirs.ino()));
    // The private folder is in the user's cache folder, not the temp folder.
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .filter(|_| !cfg!(target_os = "macos"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()));
    assert!(private_dir().unwrap().starts_with(&cache), "{cache:?}");
}

/// A cache folder whose path holds `:` or a newline isn't used: git
/// couldn't be given the object folders of a comparison made in it.
#[cfg(unix)]
#[test]
fn a_cache_folder_with_a_colon_is_not_used() {
    assert!(fit_for_git(Path::new("/home/me/.cache")));
    assert!(!fit_for_git(Path::new("/home/me/a:b/.cache")));
    assert!(!fit_for_git(Path::new("/home/me/a\nb/.cache")));
    // The private folder is used by its resolved path.
    let private = private_dir().unwrap();
    assert_eq!(fs::canonicalize(&private).unwrap(), private);
}

/// The private folder goes in the first candidate whose resolved path git
/// can be given: a cache path free of `:` that resolves to one holding it
/// is passed over for the next.
#[cfg(unix)]
#[test]
fn the_private_folder_is_chosen_by_its_resolved_path() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    fs::create_dir(root.join("a:b")).unwrap();
    std::os::unix::fs::symlink(root.join("a:b"), root.join("cache")).unwrap();
    fs::create_dir(root.join("temp")).unwrap();
    let chosen = private_dir_in(&[root.join("cache"), root.join("temp")]).unwrap();
    assert_eq!(chosen.parent(), Some(root.join("temp").as_path()));
    let err = private_dir_in(&[root.join("cache")]).unwrap_err();
    assert!(err.contains("a:b"), "{err}");
}

/// A worktree side that holds the private folder is refused before git
/// runs in the view for the other side (here a revision on side A).
#[test]
fn a_worktree_holding_the_private_folder_is_refused_before_git_runs() {
    let s = sample();
    let private = s.agent.join("cache");
    fs::create_dir(&private).unwrap();
    PRIVATE_DIR.with(|dir| *dir.borrow_mut() = Some(private.clone()));
    let views = VIEWS_BUILT.with(std::cell::Cell::get);
    let compared = compare(&s.repo, &rev("main"), &wt(&s.agent));
    let built = VIEWS_BUILT.with(std::cell::Cell::get) - views;
    PRIVATE_DIR.with(|dir| *dir.borrow_mut() = None);
    let err = compared.err().expect("refused");
    assert!(err.contains("inside this repository"), "{err}");
    assert_eq!(built, 0, "a view was built before the check");
}

/// Where hard links can't be made, the view links the repository's folders,
/// as before, and git still reads the objects.
#[cfg(unix)]
#[test]
fn without_hard_links_the_view_links_the_object_folders() {
    let s = sample();
    NO_HARD_LINKS.with(|no| no.set(true));
    let opened = open(&s.repo);
    NO_HARD_LINKS.with(|no| no.set(false));
    let (_, view) = opened.unwrap();
    let folder = view.private_objects().join(&s.base[..2]);
    assert!(fs::symlink_metadata(&folder).unwrap().is_symlink());
    view.git().args(["cat-file", "-e", &s.base]).run().unwrap();
}

/// Time to build a view of a repository with many loose objects, with hard
/// links and with folder links. Run with
/// `cargo test --release -- --ignored --nocapture view_cost`.
#[cfg(unix)]
#[test]
#[ignore = "a measurement, not a check"]
fn view_cost_with_many_loose_objects() {
    for count in [1_000, 5_000] {
        let s = sample();
        for i in 0..count {
            write(
                &s.repo.join(format!("many/{:03}/{i}.txt", i % 256)),
                format!("{i}\n"),
            );
        }
        setup_git(&s.repo, &["add", "many"]);
        let loose = setup_git(&s.repo, &["count-objects"]);
        for (label, no_links) in [("hard links", false), ("folder links", true)] {
            NO_HARD_LINKS.with(|no| no.set(no_links));
            let runs = 5;
            let start = Instant::now();
            for _ in 0..runs {
                drop(open(&s.repo).unwrap());
            }
            NO_HARD_LINKS.with(|no| no.set(false));
            println!(
                "{loose}: {label}: {} ms per view",
                start.elapsed().as_millis() / runs
            );
        }
    }
}

/// Time of each step of a comparison on a large repository, and of
/// dropping it a second later (what quit does for each kept comparison). The repository
/// is a worktree named by `CLUEDIFF_BENCH_REPO` (docs/testing.md says which).
/// Run with `CLUEDIFF_BENCH_REPO=<path> cargo test --release -- --ignored
/// --nocapture large_repo_cost`.
#[test]
#[ignore = "a measurement, not a check"]
fn large_repo_cost() {
    let repo = fs::canonicalize(
        std::env::var_os("CLUEDIFF_BENCH_REPO")
            .expect("CLUEDIFF_BENCH_REPO names a large repository's worktree"),
    )
    .unwrap();
    let here = wt(&repo);
    let plain = Options::default();
    let with_ignored = Options {
        ignored_names: true,
        ..Options::default()
    };
    let runs = [
        ("HEAD vs worktree, first", rev("HEAD"), here.clone(), plain),
        (
            "HEAD vs worktree, Refresh 1",
            rev("HEAD"),
            here.clone(),
            plain,
        ),
        (
            "HEAD vs worktree, Refresh 2",
            rev("HEAD"),
            here.clone(),
            plain,
        ),
        (
            "HEAD vs worktree, ignored names",
            rev("HEAD"),
            here.clone(),
            with_ignored,
        ),
        ("worktree vs itself", here.clone(), here.clone(), plain),
        ("HEAD~50 vs HEAD", rev("HEAD~50"), rev("HEAD"), plain),
    ];
    for (label, a, b, options) in runs {
        STEPS.with(|steps| steps.borrow_mut().clear());
        let start = Instant::now();
        let compared = compare_with(&repo, &a, &b, options);
        let total = start.elapsed();
        println!("== {label}: {} ms", total.as_millis());
        let steps = STEPS.with(|steps| steps.take());
        for pair in steps.windows(2) {
            let ((_, from), (name, to)) = (pair[0], pair[1]);
            println!("   {:>6} ms  {name}", (to - from).as_millis());
        }
        match compared {
            Ok(mut comparison) => {
                let ignored = comparison.take_ignored_files();
                println!(
                    "   {} changed files, {} ignored names",
                    comparison.files().len(),
                    ignored.a.len() + ignored.b.len()
                );
                // As at a quit: a while after the comparison.
                std::thread::sleep(Duration::from_secs(1));
                let dropped = Instant::now();
                drop(comparison);
                println!(
                    "   {:>6} ms  dropped 1 s later",
                    dropped.elapsed().as_millis()
                );
            }
            Err(e) => println!("   failed: {e}"),
        }
    }
}

/// A worktree compared with itself: one snapshot for both sides, nothing
/// listed, and the same names on both sides (ignored files, nested
/// repositories, files with more than one name).
#[test]
fn a_worktree_compared_with_itself_is_snapshotted_once() {
    let s = sample();
    write(&s.agent.join("nested/.git"), "gitdir: nowhere\n");
    fs::hard_link(s.agent.join("a.txt"), s.agent.join("twin.txt")).unwrap();
    STEPS.with(|steps| steps.borrow_mut().clear());
    let options = Options {
        ignored_names: true,
        ..Options::default()
    };
    let mut compared = compare_with(&s.repo, &wt(&s.agent), &wt(&s.agent), options).unwrap();
    let snapshots = STEPS.with(|steps| {
        let steps = steps.borrow();
        steps
            .iter()
            .filter(|(name, _)| *name == "snapshot: index read")
            .count()
    });
    assert_eq!(snapshots, 1);
    assert!(compared.files().is_empty());
    for per_side in [
        compared.take_ignored_files(),
        compared.nested_folders(),
        compared.linked_files(),
    ] {
        assert!(!per_side.a.is_empty());
        assert_eq!(per_side.a, per_side.b);
    }
}

/// The files of `dir` named `names`, as a snapshot finds them on disk.
fn on_disk_files(disk: &mut OpenWorktree, names: &[String]) -> Vec<(Vec<u8>, OnDisk)> {
    names
        .iter()
        .map(|name| {
            let native = PathBuf::from(name);
            let stat = disk.stat(&native).unwrap().unwrap();
            (name.as_bytes().to_vec(), OnDisk { native, stat })
        })
        .collect()
}

/// Files hashed on several threads get git's ids, each with its own file,
/// in order, across many runs of files and folders.
#[test]
fn files_hashed_on_threads_keep_their_order() {
    let s = sample();
    let names: Vec<String> = (0..300).map(|i| format!("d{}/f{i}.txt", i % 7)).collect();
    for (i, name) in names.iter().enumerate() {
        write(&s.agent.join(name), format!("file {i}\n").repeat(i));
    }
    let mut disk = OpenWorktree::open(&s.agent).unwrap();
    let found = on_disk_files(&mut disk, &names);
    let files: Vec<(&Vec<u8>, &OnDisk)> = found.iter().map(|(p, f)| (p, f)).collect();
    let oids = hash_files(&mut disk, "sha1", &files).unwrap();
    assert_eq!(oids.len(), names.len());
    for (name, oid) in names.iter().zip(&oids) {
        assert_eq!(*oid, setup_git(&s.agent, &["hash-object", name]), "{name}");
    }
}

/// The threads hashing a worktree's files stop at the request's deadline,
/// as the request's own thread does.
#[test]
fn hashing_threads_stop_at_the_requests_deadline() {
    let s = sample();
    let names: Vec<String> = (0..16).map(|i| format!("big{i}.bin")).collect();
    for name in &names {
        write(&s.agent.join(name), vec![b'x'; 16 << 20]);
    }
    let mut disk = OpenWorktree::open(&s.agent).unwrap();
    let found = on_disk_files(&mut disk, &names);
    let files: Vec<(&Vec<u8>, &OnDisk)> = found.iter().map(|(p, f)| (p, f)).collect();
    let limit = Duration::from_millis(20);
    let (hashed, expected) = with_limit(limit, || {
        let hashed = request::scoped(Request::Comparison, || {
            hash_files(&mut disk, "sha1", &files)
        });
        (hashed, Request::Comparison.too_long())
    });
    assert_eq!(hashed, Err(expected));
}

/// When the system can't start hashing threads, the request's own thread
/// hashes every file: same ids, no error.
#[test]
fn hashing_goes_on_when_no_thread_can_start() {
    let s = sample();
    let names: Vec<String> = (0..50).map(|i| format!("d{}/f{i}.txt", i % 3)).collect();
    for (i, name) in names.iter().enumerate() {
        write(&s.agent.join(name), format!("file {i}\n"));
    }
    let mut disk = OpenWorktree::open(&s.agent).unwrap();
    let found = on_disk_files(&mut disk, &names);
    let files: Vec<(&Vec<u8>, &OnDisk)> = found.iter().map(|(p, f)| (p, f)).collect();
    let with_threads = hash_files(&mut disk, "sha1", &files).unwrap();
    NO_HASH_THREADS.set(true);
    let alone = hash_files(&mut disk, "sha1", &files);
    NO_HASH_THREADS.set(false);
    assert_eq!(alone.unwrap(), with_threads);
}

/// At start the app raises how many files it may hold open, up to
/// `OPEN_FILES` or the system's hard limit, and never lowers it.
#[cfg(unix)]
#[test]
fn the_open_files_limit_is_raised_never_lowered() {
    let read = || {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        assert_eq!(
            unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) },
            0
        );
        limit
    };
    let before = read();
    raise_open_files_limit().unwrap();
    let after = read();
    assert!(after.rlim_cur >= before.rlim_cur);
    assert!(after.rlim_cur >= OPEN_FILES.min(after.rlim_max));
    raise_open_files_limit().unwrap();
    assert_eq!(read().rlim_cur, after.rlim_cur);
}

/// Comparisons that overlap share one budget of folder handles for their
/// extra hashing threads: together they stay within [`HASH_HANDLES`], and
/// each gives its handles back when it is done.
#[test]
fn overlapping_comparisons_share_the_hashing_handles() {
    let held = AtomicUsize::new(0);
    let first = HandleShare::take(&held, 5, 20);
    assert_eq!((first.threads, held.load(Ordering::Relaxed)), (5, 100));
    let second = HandleShare::take(&held, 5, 20);
    assert_eq!((second.threads, held.load(Ordering::Relaxed)), (1, 120));
    let third = HandleShare::take(&held, 5, 20);
    assert_eq!((third.threads, held.load(Ordering::Relaxed)), (0, 120));
    drop((first, third));
    assert_eq!(held.load(Ordering::Relaxed), 20);
    drop(second);
    assert_eq!(HandleShare::take(&held, 7, 16).threads, 7);
}

/// Each hashing thread holds a handle for every folder of the path it
/// reads: a deep worktree gets fewer threads, so together they stay within
/// what a macOS app may hold open (256 files). Run this test alone under
/// `ulimit -n 256` to check that limit.
#[test]
fn a_deep_worktree_is_hashed_within_the_open_files_limit() {
    assert_eq!(hash_threads(90, 32, 8), 1);
    assert_eq!(hash_threads(20, 1000, 8), 6);
    assert_eq!(hash_threads(10, 1000, 8), 8);
    assert_eq!(hash_threads(3, 2, 8), 2);
    assert_eq!(hash_threads(3, 1000, 1), 1);
    let s = sample();
    let deep: String = (0..89).map(|i| format!("d{i}/")).collect();
    for i in 0..32 {
        write(
            &s.agent.join(&deep).join(format!("f{i}.txt")),
            format!("{i}\n"),
        );
    }
    let compared = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert!(
        compared
            .files()
            .iter()
            .any(|f| f.path.ends_with(b"f31.txt"))
    );
}

/// The copies of the ignore rules (one folder per worktree folder) are
/// deleted in the background once the walk is done, not with the
/// comparison (at quit, on the main thread). The snapshot's objects stay,
/// and previews still work.
#[test]
fn ignore_rule_copies_go_once_the_walk_is_done() {
    let s = sample();
    let compared = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let snapshot = compared.b.snapshot.as_ref().unwrap().path().to_path_buf();
    let copies = snapshot.join("ignore");
    let start = Instant::now();
    while copies.exists() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!copies.exists(), "{} still there", copies.display());
    assert!(snapshot.join("git").join("objects").is_dir());
    for file in compared.files() {
        compared.file_contents(&file.id()).unwrap();
    }
}

/// A worktree side's tree is the one `git write-tree` writes for the same
/// files, in both object formats: names that sort around a folder's
/// (`a-b`, `a.txt` and `a0` around `a/`), nested folders, an executable
/// file, a symlink, two folders with the same content (one tree for both),
/// a submodule, a folder whose tree is over 64 KiB (more than one block in
/// the pack), a `.gitattributes` only the repository holds, and new
/// `.gitattributes` and `.gitmodules` files git's rules refuse (a line over
/// 2,048 bytes, an option as a url): git never reads them while checking
/// the trees, as `write-tree` didn't. Every tree is in the snapshot's
/// own store, also one the repository holds: the list's diff reads only
/// that store.
#[cfg(unix)]
#[test]
fn builds_the_trees_git_writes() {
    use std::os::unix::fs::PermissionsExt;
    for format in ["sha1", "sha256"] {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let repo = root.join("repo");
        let init = format!("--object-format={format}");
        setup_git(&root, &["init", "-q", "-b", "main", &init, "repo"]);
        write(&repo.join("a/x"), "x\n");
        write(&repo.join("a.txt"), "a\n");
        write(&repo.join("kept/k.txt"), "k\n");
        write(&repo.join(".gitattributes"), "*.txt text\n");
        setup_git(&repo, &["add", "."]);
        setup_git(&repo, &["commit", "-q", "-m", "first"]);
        let head = setup_git(&repo, &["rev-parse", "HEAD"]);
        let submodule = "160000,".to_owned() + &head + ",sub";
        setup_git(&repo, &["update-index", "--add", "--cacheinfo", &submodule]);
        fs::create_dir(repo.join("sub")).unwrap(); // Not checked out.

        // Uncommitted: trees the repository doesn't hold yet.
        write(&repo.join("a-b"), "a-b\n");
        write(&repo.join("a0"), "a0\n");
        write(&repo.join("a/b/c/d.txt"), "d\n");
        write(&repo.join("same/one/f.txt"), "same\n");
        write(&repo.join("same/two/f.txt"), "same\n");
        write(&repo.join("run.sh"), "#!/bin/sh\n");
        fs::set_permissions(repo.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("a.txt", repo.join("link")).unwrap();
        let refused = "[submodule \"sub\"]\n\tpath = sub\n\turl = -bad\n";
        write(&repo.join(".gitmodules"), refused);
        write(&repo.join("a/.gitattributes"), "x".repeat(3000) + " text\n");
        for i in 0..1200 {
            write(&repo.join(format!("many/{i:0>60}")), "many\n");
        }

        let compared = compare(&repo, &rev("HEAD"), &wt(&repo)).unwrap();
        assert!(!compared.files().is_empty(), "{format}");
        // Git's own tree of the same files, written after ClueDiff's.
        setup_git(&repo, &["add", "-A"]);
        let expected = setup_git(&repo, &["write-tree"]);
        assert_eq!(compared.b.tree, expected, "{format}");
        let private = compared.b.snapshot.as_ref().unwrap().path().join("git");
        let private = [("GIT_DIR", private.to_str().unwrap())];
        let listed = setup_git(
            &repo,
            &[
                "ls-tree",
                "-r",
                "-d",
                "--format=%(objecttype) %(objectname)",
                &expected,
            ],
        );
        let trees: Vec<&str> = listed
            .lines()
            .filter_map(|line| line.strip_prefix("tree "))
            .chain([expected.as_str()])
            .collect();
        assert_eq!(trees.len(), 9, "{format}: {listed}");
        for tree in trees {
            setup_git_env(&root, &["cat-file", "-e", tree], &private);
        }
        let listed = setup_git(
            &repo,
            &["ls-tree", "-r", "--format=%(objectmode)", &expected],
        );
        for mode in ["100644", "100755", "120000", "160000"] {
            assert!(listed.contains(mode), "{format}: no {mode} in\n{listed}");
        }
    }
}

/// No git call can run without a private git folder: git would look for the
/// repository itself and read its config.
#[test]
fn the_runner_refuses_a_call_without_a_private_git_folder() {
    let s = sample();
    let err = Git::new(&s.repo)
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap_err();
    assert!(err.contains("refused"), "{err}");
    // Only `--version` and `init` need none.
    Git::new(&s.repo).arg("--version").run().unwrap();
    let fresh = s.tmp.path().join("fresh.git");
    Git::new(s.tmp.path())
        .args(["init", "--bare", "--quiet", "--template="])
        .arg(&fresh)
        .run()
        .unwrap();
}

/// A setting git doesn't know, an extension ClueDiff doesn't know, or a
/// format version past 1: refused, never guessed.
#[test]
fn refuses_repository_formats_it_doesnt_know() {
    for (extra, expected) in [
        (
            "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tfuture = yes\n",
            "extension \"future\"",
        ),
        (
            "[core]\n\trepositoryformatversion = 2\n",
            "repository format version",
        ),
        ("[core]\n\tfileMode = maybe\n", "bad boolean"),
        // Git reads `08` as octal and stops at the 8: an error.
        ("[core]\n\tfileMode = 08\n", "bad boolean"),
        // An extension only version 1 defines, in version 0: git refuses
        // it, ClueDiff must not read the refs as plain files.
        (
            "[core]\n\trepositoryformatversion = 0\n[extensions]\n\trefStorage = reftable\n",
            "format version 0",
        ),
    ] {
        let s = sample();
        let config = s.repo.join(".git/config");
        let text = fs::read_to_string(&config).unwrap() + extra;
        fs::write(&config, text).unwrap();
        let err = list_branches(&s.repo).unwrap_err();
        assert!(err.contains(expected), "{extra}: {err}");
    }
}

/// Repositories that keep refs in a reftable (git 2.45+), with a linked
/// worktree: listing and comparing work through the view.
#[test]
fn reads_a_reftable_repository() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    setup_git(
        &root,
        &["init", "-q", "-b", "main", "--ref-format=reftable", "repo"],
    );
    let repo = root.join("repo");
    write(&repo.join("a.txt"), "alpha\n");
    setup_git(&repo, &["add", "."]);
    setup_git(&repo, &["commit", "-q", "-m", "first"]);
    setup_git(
        &repo,
        &["worktree", "add", "-q", "-b", "agent", "../agent", "main"],
    );
    let agent = root.join("agent");
    write(&agent.join("a.txt"), "alpha from agent\n");

    let branches: Vec<String> = list_branches(&repo)
        .unwrap()
        .into_iter()
        .map(|b| b.name)
        .collect();
    assert_eq!(branches, ["agent", "main"]);
    let worktrees = list_worktrees(&repo).unwrap();
    let heads: Vec<Option<&str>> = worktrees.iter().map(|w| w.branch.as_deref()).collect();
    assert_eq!(heads, [Some("main"), Some("agent")]);
    assert!(worktrees.iter().all(|w| w.head.is_some()));
    let files = changed_files(&repo, &rev("main"), &wt(&agent)).unwrap();
    assert_eq!(summary(&files), ["Modified a.txt"]);
}

/// Settings come from the repository's config file and, with
/// `extensions.worktreeConfig`, the worktree's own; the last value wins.
#[test]
fn reads_settings_like_git() {
    let s = sample();
    let config = s.repo.join(".git/config");
    let text = fs::read_to_string(&config).unwrap()
        + "[core]\n\tfileMode = no\n\tsymlinks\n\tsymlinks = 0\n[extensions]\n\tworktreeConfig\n";
    fs::write(&config, text).unwrap();
    write(
        &s.repo.join(".git/worktrees/agent/config.worktree"),
        "[core]\n\tfileMode = on\n",
    );
    let later = Instant::now() + Duration::from_secs(30);
    let (_, main) = locate_by(&s.repo, later).unwrap();
    let main = Repo::at(main, later).unwrap().settings;
    assert!(!main.file_mode && !main.symlinks && main.worktree_config);
    let (_, agent) = locate_by(&s.agent, later).unwrap();
    let agent = Repo::at(agent, later).unwrap().settings;
    assert!(agent.file_mode && !agent.symlinks);
}

/// Numbers are read as git reads them: hex, octal and units.
#[test]
fn reads_numbers_like_git() {
    let s = sample();
    let config = s.repo.join(".git/config");
    let text = fs::read_to_string(&config).unwrap()
        + "[core]\n\trepositoryformatversion = 0x1\n\tfileMode = 0x0\n\tsymlinks = 1k\n\
           \tignoreCase = 010\n";
    fs::write(&config, text).unwrap();
    // Git agrees: it opens the repository.
    let out = plain_git(&s.repo)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    assert!(out.status.success(), "sanity: git reads 0x1 as version 1");
    let (_, location) = locate_by(&s.repo, far_deadline()).unwrap();
    let settings = Repo::at(location, far_deadline()).unwrap().settings;
    assert_eq!(settings.version, 1);
    assert!(!settings.file_mode && settings.symlinks && settings.ignore_case);
}

/// The paths to plant a trap from `dir`: enough `..` to reach the root,
/// then the trap's absolute path, so it names the same file from the
/// repository's folder and from the view's.
#[cfg(unix)]
fn from_anywhere(trap: &Path) -> String {
    format!(
        "{}{}",
        "../".repeat(64),
        git_path(trap).trim_start_matches('/')
    )
}

/// A reftable manifest can name only tables in its own folder: a name
/// leading outside is refused, and git never opens it.
#[cfg(unix)]
#[test]
fn a_reftable_manifest_cannot_name_files_outside() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    setup_git(
        &root,
        &["init", "-q", "-b", "main", "--ref-format=reftable", "repo"],
    );
    let repo = root.join("repo");
    write(&repo.join("a.txt"), "alpha\n");
    setup_git(&repo, &["add", "."]);
    setup_git(&repo, &["commit", "-q", "-m", "first"]);
    let trap = Tripwire::new(root.join("trap"));
    let manifest = repo.join(".git/reftable/tables.list");
    let text = fs::read_to_string(&manifest).unwrap() + &from_anywhere(&trap.path) + "\n";
    fs::write(&manifest, text).unwrap();
    run_sanity(plain_git(&repo).args(["for-each-ref"]));
    assert!(trap.opened(), "sanity: plain git opens the named file");
    let trap = trap.rearm();

    GIT_CALLS.set(Some(Vec::new()));
    let err = list_branches(&repo).unwrap_err();
    assert!(err.contains("not a reftable table"), "{err}");
    assert!(list_worktrees(&repo).is_err());
    // Without timing: the manifest is refused before any git that could
    // read refs. Only the version check and the config parse ran: exactly
    // as `parse_config` runs it (no includes, from stdin, in ClueDiff's
    // private folder with a git folder that doesn't exist).
    let private = private_dir().unwrap();
    let parser = ["config", "--file", "-", "--no-includes", "--list", "-z"];
    for call in GIT_CALLS.take().unwrap() {
        let args: Vec<_> = call.args.iter().map(|a| a.to_string_lossy()).collect();
        let allowed = match args.first().map(|a| a.as_ref()) {
            Some("--version") => args.len() == 1,
            Some("config") => {
                args == parser
                    && call.dir == private
                    && call.git_dir.as_deref() == Some(private.join("no-git-folder").as_os_str())
            }
            _ => false,
        };
        assert!(allowed, "git ran {call:?} before the manifest was refused");
    }
    assert!(trap.untouched(), "git opened the file the manifest names");
}

/// The repository's metadata folders must be real folders: a link could
/// lead to another repository's refs, ignore rules or alternates.
#[cfg(unix)]
#[test]
fn metadata_folders_must_not_be_links() {
    for folder in ["refs", "info", "objects/info", "worktrees"] {
        let s = sample();
        let real = s.repo.join(".git").join(folder);
        fs::create_dir_all(&real).unwrap();
        let moved = s.tmp.path().join("elsewhere");
        fs::rename(&real, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &real).unwrap();
        let err = list_worktrees(&s.repo).unwrap_err();
        assert!(err.contains("doesn't follow it"), "{folder}: {err}");
        if folder != "worktrees" {
            let err = list_branches(&s.repo).unwrap_err();
            assert!(err.contains("doesn't follow it"), "{folder}: {err}");
        }
    }
}

/// Watches every regular file under `dir` (see [`view::watch`]).
#[cfg(unix)]
fn watch_files(dir: &Path) -> Vec<(PathBuf, view::watch::Watched)> {
    let mut watched = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let meta = fs::symlink_metadata(&path).unwrap();
        if meta.is_dir() {
            watched.extend(watch_files(&path));
        } else if meta.is_file() {
            watched.push((path.clone(), view::watch::file(&path)));
        }
    }
    watched
}

/// Fails the test if ClueDiff opened any of `watched`.
#[cfg(unix)]
fn assert_none_opened(watched: &[(PathBuf, view::watch::Watched)], what: &str) {
    for (path, watched) in watched {
        assert!(!watched.opened(), "{what}: {} was opened", path.display());
    }
}

/// A `.git` folder, or a folder above it, swapped for a symlink after the
/// repository was found (here to the same files, moved away) is never
/// followed: reading the config, building the view, listing the worktrees
/// and reading the index all fail, and no file behind the link is opened.
/// Before, only the object store was opened this way; the other files were
/// opened by full path, which follows a link anywhere but in its last part.
#[cfg(unix)]
#[test]
fn a_git_folder_swapped_for_a_link_is_never_read() {
    for swapped in [".git", "above"] {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        fs::create_dir(root.join("above")).unwrap();
        let repo_dir = root.join("above/repo");
        setup_git(&root.join("above"), &["init", "-q", "-b", "main", "repo"]);
        write(&repo_dir.join("a.txt"), "alpha\n");
        setup_git(&repo_dir, &["add", "."]);
        setup_git(&repo_dir, &["commit", "-q", "-m", "first"]);
        setup_git(&repo_dir, &["worktree", "add", "-q", "../agent"]);
        let (_, location) = locate_by(&repo_dir, far_deadline()).unwrap();
        let repo = Repo::at(location.clone(), far_deadline()).unwrap();
        // Built before the swap: the index is copied within its budget.
        let (_, view) = open(&repo_dir).unwrap();
        let (target, moved) = match swapped {
            ".git" => (repo_dir.join(".git"), root.join("moved-git")),
            _ => (root.join("above"), root.join("moved-above")),
        };
        fs::rename(&target, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &target).unwrap();
        let watched = watch_files(&moved);
        assert!(
            watched
                .iter()
                .any(|(p, _)| p.ends_with("worktrees/agent/gitdir")),
            "setup: the agent's record is watched"
        );

        let what = |op: &str| format!("{swapped} swapped, {op}");
        assert!(Repo::at(location.clone(), far_deadline()).is_err());
        assert_none_opened(&watched, &what("config"));
        assert!(View::of(&repo, Budget::new(far_deadline())).is_err());
        assert_none_opened(&watched, &what("view"));
        assert!(listed_worktrees(&repo, far_deadline()).is_err());
        assert_none_opened(&watched, &what("worktree list"));
        let private = TempDir::new("cluediff-test").unwrap();
        assert!(read_index(&view, &location.common, private.path()).is_err());
        assert_none_opened(&watched, &what("index"));
    }
}

/// Makes the metadata folder `target` a symlink to `outside` the moment
/// ClueDiff has checked it is a real folder, just before it opens it.
#[cfg(unix)]
fn swap_when_checked(target: &Path, outside: &Path) {
    let (target, outside) = (target.to_path_buf(), outside.to_path_buf());
    let mut done = false;
    view::BEFORE_OPEN.set(Some(Box::new(move |path: &Path| {
        if path == target && !done {
            done = true;
            let moved = target.with_file_name("swapped-away");
            fs::rename(&target, moved).unwrap();
            std::os::unix::fs::symlink(&outside, &target).unwrap();
        }
    })));
}

/// A metadata folder swapped for a symlink between the check that it is a
/// real folder and the moment it is opened is never followed: the view or
/// the worktree list fails, and nothing behind the link is opened. Before,
/// each folder was checked by path and its files then opened by full path.
#[cfg(unix)]
#[test]
fn a_metadata_folder_swapped_after_its_check_is_never_read() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    setup_git(
        &root,
        &[
            "init",
            "-q",
            "-b",
            "main",
            "--ref-format=reftable",
            "tables",
        ],
    );
    let tables = root.join("tables");
    write(&tables.join("a.txt"), "alpha\n");
    setup_git(&tables, &["add", "."]);
    setup_git(&tables, &["commit", "-q", "-m", "first"]);
    let s = sample();
    write(&s.repo.join(".git/objects/info/alternates"), "");
    write(&s.repo.join(".git/info/exclude"), "*.tmp\n");
    let record = s.repo.join(".git/worktrees/agent");
    let cases = [
        (&s.repo, s.repo.join(".git/refs"), false),
        (&s.repo, s.repo.join(".git/logs"), false),
        (&s.repo, s.repo.join(".git/info"), false),
        (&s.repo, s.repo.join(".git/objects/info"), false),
        (&tables, tables.join(".git/reftable"), false),
        (&s.repo, s.repo.join(".git/worktrees"), true),
        (&s.repo, record.join("logs"), true),
    ];
    for (n, (dir, target, worktrees)) in cases.into_iter().enumerate() {
        // The same files, outside the repository.
        let outside = root.join(format!("outside-{n}"));
        let out = Command::new("cp")
            .arg("-R")
            .arg(&target)
            .arg(&outside)
            .output()
            .unwrap();
        assert!(out.status.success(), "setup: copy {}", target.display());
        let watched = watch_files(&outside);
        assert!(
            !watched.is_empty(),
            "setup: {} holds files",
            target.display()
        );
        let (repo, view) = open(dir).unwrap();
        swap_when_checked(&target, &outside);
        let result = if !worktrees {
            View::of(&repo, Budget::new(far_deadline())).map(|_| ())
        } else if target.ends_with("worktrees") {
            listed_worktrees(&repo, far_deadline()).map(|_| ())
        } else {
            let record = fs::canonicalize(&record).unwrap();
            view.worktree_dir_for(&repo, &record).map(|_| ())
        };
        view::BEFORE_OPEN.set(None);
        assert!(result.is_err(), "{}: {result:?}", target.display());
        assert_none_opened(&watched, &target.display().to_string());
        // Back to the real folder for the next case.
        fs::remove_file(&target).unwrap();
        fs::rename(target.with_file_name("swapped-away"), &target).unwrap();
    }
}

/// Every entry of the object folders must be a regular file: git would
/// open a linked loose object or pack wherever it points.
#[cfg(unix)]
#[test]
fn the_object_store_holds_only_plain_files() {
    let s = sample();
    let objects = s.repo.join(".git/objects");
    let loose = fs::read_dir(&objects)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().len() == 2)
        .flat_map(|dir| fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()))
        .next()
        .expect("a loose object");
    let copy = s.tmp.path().join("object-copy");
    fs::copy(&loose, &copy).unwrap();
    fs::remove_file(&loose).unwrap();
    std::os::unix::fs::symlink(&copy, &loose).unwrap();
    let oid = format!(
        "{}{}",
        loose
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap(),
        loose.file_name().unwrap().to_str().unwrap()
    );
    let out = plain_git(&s.repo)
        .args(["cat-file", "-p", &oid])
        .output()
        .unwrap();
    assert!(out.status.success(), "sanity: git reads the linked object");

    let err = list_branches(&s.repo).unwrap_err();
    assert!(err.contains("plain files"), "{err}");
}

/// Git skips only empty lines and comments in `alternates`: a line of
/// spaces names a store, so the repository is refused.
#[test]
fn a_line_of_spaces_in_alternates_still_borrows() {
    let s = sample();
    write(&s.repo.join(".git/objects/info/alternates"), " \n");
    let err = list_branches(&s.repo).unwrap_err();
    assert!(err.contains("borrows objects"), "{err}");
}

/// One huge metadata file is never copied: the view has a byte limit.
// Unix only: a sparse file of that size is instant there.
#[cfg(unix)]
#[test]
fn a_huge_metadata_file_is_not_copied() {
    let s = sample();
    let packed = fs::File::create(s.repo.join(".git/packed-refs")).unwrap();
    packed.set_len(256 * 1024 * 1024 + 1).unwrap();
    let err = list_branches(&s.repo).unwrap_err();
    assert!(err.contains("too large to copy"), "{err}");
}

/// Worktree folders added to a view share its budget: N worktrees can't
/// copy N times the limit.
#[test]
fn worktree_folders_share_the_view_budget() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    setup_git(
        &root,
        &["init", "-q", "-b", "main", "--ref-format=reftable", "repo"],
    );
    let repo_dir = root.join("repo");
    write(&repo_dir.join("a.txt"), "alpha\n");
    setup_git(&repo_dir, &["add", "."]);
    setup_git(&repo_dir, &["commit", "-q", "-m", "first"]);
    setup_git(
        &repo_dir,
        &["worktree", "add", "-q", "-b", "agent", "../agent", "main"],
    );
    let (repo, view) = open(&repo_dir).unwrap();
    let used = view.bytes_used();
    let record = fs::canonicalize(repo_dir.join(".git/worktrees/agent")).unwrap();
    view.worktree_dir_for(&repo, &record).unwrap();

    let view = View::of(&repo, Budget::limited(1000, used, far_deadline())).unwrap();
    let err = view.worktree_dir_for(&repo, &record).unwrap_err();
    assert!(err.contains("too large to copy"), "{err}");
}

/// Copying the metadata stops at the deadline.
#[test]
fn the_view_copy_has_a_deadline() {
    let s = sample();
    let (repo, _) = open(&s.repo).unwrap();
    let err = View::of(&repo, Budget::new(Instant::now()))
        .err()
        .expect("past the deadline");
    assert!(err.contains("took too long"), "{err}");
}

/// Untracked files of a worktree are named with that worktree's own
/// Unicode setting (`config.worktree`), not the opened worktree's.
#[cfg(target_os = "macos")]
#[test]
fn untracked_names_follow_the_compared_worktrees_settings() {
    let s = sample();
    setup_git(&s.repo, &["config", "extensions.worktreeConfig", "true"]);
    write(
        &s.repo.join(".git/config.worktree"),
        "[core]\n\tprecomposeUnicode = false\n",
    );
    write(
        &s.repo.join(".git/worktrees/agent/config.worktree"),
        "[core]\n\tprecomposeUnicode = true\n",
    );
    write(&s.agent.join("cafe\u{301}.txt"), "new\n");
    let out = plain_git(&s.agent)
        .args([
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--",
            "caf*",
        ])
        .output()
        .unwrap();
    let name = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        name, "caf\u{e9}.txt\0",
        "sanity: git composes the name here"
    );

    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert!(
        summary(&files).contains(&"Added caf\u{e9}.txt".to_owned()),
        "{:?}",
        summary(&files)
    );
}

/// Windows: a worktree record naming another computer is never resolved
/// (resolving connects to it). Elsewhere `//x` is a local path.
#[test]
fn worktree_records_on_another_computer_are_never_resolved() {
    for path in [
        r"\\server\share\wt",
        "//server/share/wt",
        r"\/server/share/wt",
        r"/\server\share\wt",
    ] {
        assert_eq!(is_network_path(path), cfg!(windows), "{path}");
    }
    assert!(!is_network_path("C:/repo/wt"));
    #[cfg(windows)]
    {
        let s = sample();
        let (repo, _) = open(&s.repo).unwrap();
        let listed = Listed {
            path: r"\\cluediff-test.invalid\share\wt".to_owned(),
            main: false,
            git_dir: repo.location.common.join("worktrees").join("wt"),
        };
        let started = Instant::now();
        assert!(
            own_worktree(&repo, &listed, far_deadline())
                .unwrap()
                .is_none()
        );
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}

/// A repository whose packs were all made by one `git repack -ad`, so its
/// objects are in a single pack.
fn packed_sample() -> Sample {
    let s = sample();
    setup_git(&s.repo, &["repack", "-adq"]);
    s
}

/// The multi-pack index names packs that git opens relative to the `pack`
/// folder: the view turns it off, so a name leading outside is never
/// opened, and git still finds the packs itself. Here the view hard-links
/// the pack files.
#[cfg(unix)]
#[test]
fn a_multi_pack_index_cannot_name_files_outside() {
    multi_pack_index_trap(false);
}

/// The same where the view links the repository's `pack` folder instead
/// (no hard links).
#[cfg(unix)]
#[test]
fn a_multi_pack_index_cannot_name_files_outside_through_folder_links() {
    multi_pack_index_trap(true);
}

#[cfg(unix)]
/// Gives the packed `repo`, in `root`, a multi-pack index naming a file in
/// `root`, and returns that file's name; its pack is there, the file isn't.
fn misleading_pack_index(repo: &Path, root: &Path) -> String {
    setup_git(repo, &["multi-pack-index", "write"]);
    let midx = repo.join(".git/objects/pack/multi-pack-index");
    let mut bytes = fs::read(&midx).unwrap();
    // The pack's name, `pack-<id>.idx`, becomes `../../../../aaa….idx` (the
    // same length): a file in `root`.
    let start = bytes
        .windows(5)
        .position(|w| w == b"pack-")
        .expect("a pack name");
    let len = bytes[start..].iter().position(|b| *b == 0).unwrap();
    let name = format!("{}.idx", "a".repeat(len - 12 - 4));
    let outside = format!("../../../../{name}");
    bytes[start..start + len].copy_from_slice(outside.as_bytes());
    fs::write(&midx, bytes).unwrap();
    // Git only opens an index whose pack exists.
    let pack = fs::read_dir(repo.join(".git/objects/pack"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension() == Some(OsStr::new("pack")))
        .unwrap();
    fs::copy(&pack, root.join(name.replace(".idx", ".pack"))).unwrap();

    name
}

/// A multi-pack index naming a trap that git, with the index on, reaches
/// from the repository's `pack` folder and from the view's, in the layout
/// `no_links` asks for; ClueDiff never opens it.
#[cfg(unix)]
fn multi_pack_index_trap(no_links: bool) {
    let s = packed_sample();
    // The views go in the sample's own folder, `root`: four levels up from
    // `root/repo/.git/objects/pack` and from the view's
    // `root/snapshot…/common/objects/pack`. Where that `pack` is a link to
    // the repository's folder, `..` starts from the repository's: `root`
    // as well.
    let root = s.repo.parent().unwrap().to_path_buf();
    let name = misleading_pack_index(&s.repo, &root);
    let trap = Tripwire::new(root.join(&name));
    run_sanity(plain_git(&s.repo).args(["cat-file", "-p", &s.base]));
    assert!(trap.opened(), "sanity: plain git opens the named index");
    let trap = trap.rearm();

    // The thread's views go in `root`, in the layout under test.
    PRIVATE_DIR.with(|dir| *dir.borrow_mut() = Some(root.clone()));
    NO_HARD_LINKS.with(|no| no.set(no_links));
    let (_, view) = open(&s.repo).unwrap();
    let private_pack = view.private_objects().join("pack");
    let linked = fs::symlink_metadata(&private_pack).unwrap().is_symlink();
    assert_eq!(linked, no_links, "sanity: the layout under test");
    let common = view.private_objects().parent().unwrap().to_path_buf();
    run_sanity(plain_git(&root).env("GIT_DIR", &common).args([
        "-c",
        "core.multiPackIndex=true",
        "cat-file",
        "-p",
        &s.base,
    ]));
    assert!(
        trap.opened(),
        "sanity: plain git in the view, with the index on, opens the named index"
    );
    let trap = trap.rearm();

    run_everything(&s);
    let files = changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    NO_HARD_LINKS.with(|no| no.set(false));
    PRIVATE_DIR.with(|dir| *dir.borrow_mut() = None);
    assert_eq!(summary(&files), MAIN_TO_AGENT);
    assert!(
        trap.untouched(),
        "git opened the file the multi-pack index names"
    );
    let setting = plain_git(&root)
        .env("GIT_DIR", &common)
        .args(["config", "--bool", "core.multiPackIndex"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&setting.stdout).trim(),
        "false",
        "the view turns the multi-pack index off"
    );
}

/// An incremental multi-pack index keeps its layers in a folder inside
/// `pack`: a real folder of regular files is accepted.
#[test]
fn an_incremental_multi_pack_index_is_accepted() {
    let s = packed_sample();
    let made_by_git = plain_git(&s.repo)
        .args(["multi-pack-index", "write", "--incremental"])
        .output()
        .unwrap()
        .status
        .success();
    let layers = s.repo.join(".git/objects/pack/multi-pack-index.d");
    if !made_by_git {
        // Older git: the same layout, by hand.
        write(&layers.join("multi-pack-index-chain"), "");
    }
    assert!(layers.is_dir(), "sanity: the folder exists");
    run_everything(&s);
}

/// On a volume that ignores letter case, git opens `pack` through a link
/// named `Pack`: the check looks up the name git opens.
#[cfg(unix)]
#[test]
fn a_pack_folder_link_in_another_letter_case_is_found() {
    let s = packed_sample();
    let objects = s.repo.join(".git/objects");
    let moved = s.tmp.path().join("elsewhere");
    fs::rename(objects.join("pack"), &moved).unwrap();
    std::os::unix::fs::symlink(&moved, objects.join("Pack")).unwrap();
    if !objects.join("pack").exists() {
        // This volume keeps letter case apart: git wouldn't use `Pack`.
        return;
    }
    let err = list_branches(&s.repo).unwrap_err();
    assert!(err.contains("doesn't follow it"), "{err}");
}

/// The worktree listing reads at most a fixed number of records.
#[test]
fn too_many_worktree_records_is_an_error() {
    let s = sample();
    let records = s.repo.join(".git/worktrees");
    for n in 0..10_001 {
        fs::create_dir(records.join(format!("extra-{n}"))).unwrap();
    }
    let err = list_worktrees(&s.repo).unwrap_err();
    assert!(err.contains("worktree records"), "{err}");
}

/// `extensions.submodulePathConfig` only says where submodules keep their
/// git folders, which ClueDiff never opens: such a repository opens.
#[test]
fn accepts_the_submodule_path_extension() {
    let s = sample();
    let config = s.repo.join(".git/config");
    let text = fs::read_to_string(&config).unwrap()
        + "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tsubmodulePathConfig = true\n";
    fs::write(&config, text).unwrap();
    run_everything(&s);
}

/// Reflog revisions (`HEAD@{1}`) resolve as in git: the view copies the
/// reflogs, the common ones and each worktree's own.
#[test]
fn reflog_revisions_resolve() {
    let s = sample();
    // A second entry in the agent worktree's own reflog (`HEAD@{0}`
    // resolves even without one).
    setup_git(&s.agent, &["checkout", "-q", "--detach"]);
    for (dir, rev_text) in [(&s.repo, "HEAD@{1}"), (&s.agent, "HEAD@{1}")] {
        let expected = setup_git(dir, &["rev-parse", rev_text]);
        let commits = list_commits(dir, rev_text, 0, 1).unwrap();
        assert_eq!(commits[0].id, expected, "{rev_text} in {}", dir.display());
    }
    let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
    assert_eq!(
        setup_git(&s.repo, &["rev-parse", "HEAD@{1}"]),
        feature,
        "sanity: HEAD was on feature before main"
    );
    let files = changed_files(&s.repo, &rev("main"), &rev("HEAD@{1}")).unwrap();
    assert!(!files.is_empty());
}

/// The deadline is checked during the copy, not only before it.
#[test]
fn the_view_copy_stops_at_the_deadline_midway() {
    let s = sample();
    let many = s.repo.join(".git/refs/heads/many");
    fs::create_dir(&many).unwrap();
    for n in 0..3 {
        write(&many.join(format!("r{n}")), format!("{}\n", s.base));
    }
    // The repository only: `open` would copy the refs too.
    let deadline = Instant::now() + DEFAULT_TIMEOUT;
    let (_, location) = locate_by(&s.repo, deadline)
        .map_err(|e| e.to_string())
        .unwrap();
    let repo = Repo::at(location, deadline).unwrap();
    // Time runs out exactly as the copy reaches `many`, however fast the
    // machine is: the steps before it have far more time than they need.
    let budget = Budget::new(Instant::now() + Duration::from_secs(10));
    let midway = budget.deadline;
    view::BEFORE_OPEN.set(Some(Box::new(move |path: &Path| {
        if path.ends_with("refs/heads/many") {
            let left = midway.saturating_duration_since(Instant::now());
            std::thread::sleep(left + Duration::from_millis(10));
        }
    })));
    let result = View::of(&repo, budget);
    view::BEFORE_OPEN.set(None);
    let err = result.err().expect("past the deadline");
    assert!(err.contains("took too long"), "{err}");
    // Inside `many`, at one of its refs, not at the folder itself.
    assert!(
        err.contains("many/r") || err.contains("many\\r"),
        "stopped among the refs: {err}"
    );
}

/// Git in the view ignores the object store's caches, which the repository
/// controls: the multi-pack index and the commit-graph.
#[test]
fn the_view_turns_off_the_object_store_caches() {
    let s = sample();
    let (_, view) = open(&s.repo).unwrap();
    for key in ["core.multiPackIndex", "core.commitGraph"] {
        let value = view.git().args(["config", "--bool", key]).run().unwrap();
        assert_eq!(output_line(&value), "false", "{key}");
    }
}

// --- S3: worktree files through folder handles ------------------------------

/// A FIFO at `path`.
#[cfg(unix)]
fn mkfifo(path: &Path) {
    let c_path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
}

/// A folder outside the worktree that looks like a git folder whose `HEAD`
/// is a FIFO: git blocks on it until its deadline.
#[cfg(unix)]
fn fifo_trap(s: &Sample) -> PathBuf {
    let trap = s.tmp.path().join("trap");
    fs::create_dir_all(trap.join("objects")).unwrap();
    fs::create_dir_all(trap.join("refs")).unwrap();
    mkfifo(&trap.join("HEAD"));
    trap
}

/// A `.git` file in an untracked folder never makes git open what it
/// points to: git's own scan of untracked files would open `HEAD` there
/// and block on the FIFO until its deadline.
#[cfg(unix)]
#[test]
fn a_nested_git_file_never_blocks_the_comparison() {
    let s = sample();
    let trap = fifo_trap(&s);
    write(
        &s.agent.join("nested/.git"),
        format!("gitdir: {}\n", trap.display()),
    );
    write(&s.agent.join("nested/inside.txt"), "inside\n");
    write(&s.agent.join("new.txt"), "new\n");
    let start = Instant::now();
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
    let listed = summary(c.files());
    assert!(listed.contains(&"Added new.txt".to_owned()), "{listed:?}");
    assert!(!listed.iter().any(|l| l.contains("inside")), "{listed:?}");
}

/// Every untracked folder holding a `.git` (a repository, a fake one, or
/// another letter case) is left out and named, never hidden silently. In a
/// folder with tracked files, or an ignored one, git never looks for one.
#[cfg(unix)]
#[test]
fn folders_holding_a_git_entry_are_named_not_compared() {
    let s = sample();
    let trap = fifo_trap(&s);
    // A valid nested repository, which git hides silently.
    setup_git(&s.agent, &["init", "-q", "repo-inside"]);
    write(&s.agent.join("repo-inside/a.txt"), "a\n");
    // A fake one, whose files git lists.
    write(&s.agent.join("fake/.git"), "");
    write(&s.agent.join("fake/evil.sh"), "evil\n");
    write(&s.agent.join("deep/er/.GIT"), "gitdir: x\n");
    write(&s.agent.join("deep/next.txt"), "next\n");
    // Under an ignored folder: never walked.
    write(&s.agent.join(".gitignore"), "ignored/\n");
    write(
        &s.agent.join("ignored/repo/.git"),
        format!("gitdir: {}\n", trap.display()),
    );
    // A folder with tracked files: walked; its `.git` entry is skipped.
    write(&s.agent.join("tracked/.git"), "gitdir: x\n");
    write(&s.agent.join("tracked/kept.txt"), "kept\n");
    setup_git(&s.agent, &["add", "tracked/kept.txt"]);
    write(&s.agent.join("tracked/new.txt"), "new\n");

    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let nested = c.nested_folders();
    assert_eq!(nested.a, Vec::<String>::new());
    assert_eq!(nested.b, ["deep/er", "fake", "repo-inside"]);
    let listed = summary(c.files());
    for expected in [
        "Added deep/next.txt",
        "Added tracked/kept.txt",
        "Added tracked/new.txt",
    ] {
        assert!(listed.contains(&expected.to_owned()), "{listed:?}");
    }
    for left_out in ["repo-inside", "fake", "deep/er", "ignored", "tracked/.git"] {
        assert!(!listed.iter().any(|l| l.contains(left_out)), "{listed:?}");
    }
}

/// Untracked names are asked about literally: git reads a path starting
/// with `:` as a pattern with options, so `:/secret` would be asked as the
/// ignored top-level `secret`, and `:(glob)*` as a pattern.
/// (Unix only: Windows allows no `:` in a file name.)
#[cfg(unix)]
#[test]
fn untracked_names_that_look_like_patterns_are_listed() {
    let s = sample();
    write(&s.agent.join(".gitignore"), "/secret\n");
    write(&s.agent.join("secret"), "ignored\n");
    write(&s.agent.join(":/secret"), "not ignored\n");
    write(&s.agent.join(":(glob)x"), "glob\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let listed = summary(c.files());
    for expected in ["Added :(glob)x", "Added :/secret"] {
        assert!(listed.contains(&expected.to_owned()), "{listed:?}");
    }
    assert!(!listed.contains(&"Added secret".to_owned()), "{listed:?}");
}

/// The worktree's own `.git` is never listed, nor a FIFO or a folder that
/// only holds ignored files; untracked symlinks are.
#[cfg(unix)]
#[test]
fn untracked_listing_matches_git() {
    let s = sample();
    write(&s.agent.join(".gitignore"), "*.log\n");
    write(&s.agent.join("logs/a.log"), "ignored\n");
    write(&s.agent.join("sub/dir/new.txt"), "new\n");
    mkfifo(&s.agent.join("pipe"));
    std::os::unix::fs::symlink("sub", s.agent.join("link")).unwrap();
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    // New paths: added, or the new name of a rename.
    let mut added: Vec<String> = c
        .files()
        .iter()
        .filter(|f| matches!(f.kind, ChangeKind::Added | ChangeKind::Renamed))
        .map(|f| label(&f.path))
        .collect();
    added.sort();
    // What git itself lists, plus the files staged since `main`.
    let mut expected: Vec<String> =
        setup_git(&s.agent, &["ls-files", "--others", "--exclude-standard"])
            .lines()
            .map(str::to_owned)
            .chain(
                setup_git(
                    &s.agent,
                    &["diff", "--cached", "--name-only", "--diff-filter=A", "main"],
                )
                .lines()
                .map(str::to_owned),
            )
            .collect();
    expected.sort();
    assert_eq!(added, expected);
    for listed in ["link", "sub/dir/new.txt"] {
        assert!(added.contains(&listed.to_owned()), "{added:?}");
    }
    for left_out in ["pipe", "logs/a.log"] {
        assert!(!added.contains(&left_out.to_owned()), "{added:?}");
    }
}

/// An ignored folder is never listed: one that can't be read (e.g. owned
/// by another user) doesn't fail the comparison, as with git.
#[cfg(unix)]
#[test]
fn an_unreadable_ignored_folder_is_never_listed() {
    use std::os::unix::fs::PermissionsExt;
    let s = sample();
    write(&s.agent.join(".gitignore"), "private/\n");
    write(&s.agent.join("private/data.txt"), "data\n");
    let private = s.agent.join("private");
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();
    let readable = fs::read_dir(&private).is_ok();
    let result = compare(&s.repo, &rev("main"), &wt(&s.agent));
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
    if readable {
        eprintln!("running as root: every folder can be listed, nothing to check");
        return;
    }
    let listed = summary(result.unwrap().files());
    assert!(!listed.iter().any(|l| l.contains("private")), "{listed:?}");
}

// --- Review round 1 (PR #13) ----------------------------------------------

/// A hard link is another name for a file that can live outside the
/// worktree: such a file is never read. A tracked one keeps the index's
/// content, an untracked one is left out, and both are named. A file that
/// gains a second name after it was listed is refused when opened.
#[test]
fn hard_linked_files_are_never_read() {
    let s = sample();
    let outside = s.repo.parent().unwrap().join("outside-secret.txt");
    write(&outside, "SECRET\n");
    fs::remove_file(s.agent.join("a.txt")).unwrap();
    fs::hard_link(&outside, s.agent.join("a.txt")).unwrap();
    fs::hard_link(&outside, s.agent.join("stolen.txt")).unwrap();

    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let linked = c.linked_files();
    assert_eq!(linked.a, Vec::<String>::new());
    assert_eq!(linked.b, ["a.txt", "stolen.txt"]);
    let listed = summary(c.files());
    // a.txt is unchanged in the index, so it matches main.
    for left_out in ["a.txt", "stolen.txt"] {
        assert!(!listed.iter().any(|l| l.contains(left_out)), "{listed:?}");
    }
    for file in c.files() {
        let contents = c.file_contents(&file.id()).unwrap();
        assert!(!format!("{contents:?}").contains("SECRET"), "{file:?}");
    }

    // Listed with one name, then linked before being opened.
    let mut disk = OpenWorktree::open(&s.agent).unwrap();
    write(&s.agent.join("later.txt"), "later\n");
    let checked = disk.stat(Path::new("later.txt")).unwrap().unwrap();
    assert_eq!(checked.links, 1);
    fs::hard_link(
        s.agent.join("later.txt"),
        s.repo.parent().unwrap().join("x"),
    )
    .unwrap();
    let err = disk
        .read(Path::new("later.txt"), &checked, 100)
        .unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
}

/// The worktree folder itself swapped for a symlink after it was checked
/// is refused, not followed.
#[cfg(unix)]
#[test]
fn a_worktree_swapped_for_a_symlink_is_never_opened() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    write(&base.join("elsewhere/f.txt"), "outside\n");
    std::os::unix::fs::symlink(base.join("elsewhere"), base.join("worktree")).unwrap();
    assert!(OpenWorktree::open(&base.join("worktree")).is_err());
    assert!(OpenWorktree::open(&base.join("elsewhere")).is_ok());
}

/// A folder above the worktree swapped for a symlink after the worktree's
/// path was found is never followed: the worktree is opened one part at a
/// time from `/` (review of PR #48).
#[cfg(unix)]
#[test]
fn a_folder_above_the_worktree_swapped_for_a_symlink_is_never_followed() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    write(&base.join("above/worktree/f.txt"), "inside\n");
    write(&base.join("elsewhere/worktree/f.txt"), "OUTSIDE\n");
    let worktree = base.join("above/worktree");
    assert!(OpenWorktree::open(&worktree).is_ok());

    fs::rename(base.join("above"), base.join("above-moved")).unwrap();
    std::os::unix::fs::symlink(base.join("elsewhere"), base.join("above")).unwrap();
    assert!(OpenWorktree::open(&worktree).is_err());
}

/// A junction at `link` to the folder `target` (Windows: unlike a symlink,
/// it needs no admin rights or Developer Mode, so an agent can always make
/// one). `mklink` takes the paths without the `\\?\` prefix.
#[cfg(windows)]
fn junction(target: &Path, link: &Path) {
    let plain = |path: &Path| {
        let text = path.to_str().unwrap();
        text.strip_prefix(r"\\?\").unwrap_or(text).to_owned()
    };
    let out = Command::new("cmd")
        .args(["/C", "mklink", "/J", &plain(link), &plain(target)])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "mklink: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Windows: a parent folder swapped for a junction after the file was
/// checked is never followed: every part is opened from the folder before
/// it, a link as itself, and refused. A folder held open before the swap
/// still reads what it holds, even moved, and holding it doesn't stop the
/// agent from moving it (T295).
#[cfg(windows)]
#[test]
fn windows_never_follows_a_folder_swapped_for_a_junction() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let dir = base.join("worktree");
    write(&dir.join("sub/f.txt"), "inside\n");
    write(&base.join("outside/f.txt"), "OUTSIDE\n");
    let file = Path::new("sub/f.txt");
    let mut held = OpenWorktree::open(&dir).unwrap();
    let checked = held.stat(file).unwrap().unwrap();
    assert_eq!((checked.kind, checked.links), (Kind::File, 1));

    fs::rename(dir.join("sub"), base.join("sub-moved")).unwrap();
    junction(&base.join("outside"), &dir.join("sub"));

    let mut wt = OpenWorktree::open(&dir).unwrap();
    let sub = wt.stat(Path::new("sub")).unwrap().map(|s| s.kind);
    assert_eq!(sub, Some(Kind::Symlink));
    let err = wt.read(file, &checked, 100).unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
    assert_eq!(wt.stat(file).unwrap().map(|s| s.kind), None);
    assert_eq!(wt.list(Path::new("sub")).unwrap(), None);

    assert_eq!(held.read(file, &checked, 100).unwrap(), b"inside\n");
}

/// Windows: a folder above the worktree swapped for a junction after the
/// worktree's path was found is never followed: the worktree is opened one
/// part at a time from the root of its volume (review of PR #48).
#[cfg(windows)]
#[test]
fn windows_a_folder_above_the_worktree_swapped_for_a_junction_is_never_followed() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    write(&base.join("above/worktree/f.txt"), "inside\n");
    write(&base.join("elsewhere/worktree/f.txt"), "OUTSIDE\n");
    let worktree = base.join("above/worktree");
    let mut wt = OpenWorktree::open(&worktree).unwrap();
    let checked = wt.stat(Path::new("f.txt")).unwrap().unwrap();
    assert_eq!(
        wt.read(Path::new("f.txt"), &checked, 100).unwrap(),
        b"inside\n"
    );
    // While ClueDiff holds the worktree open, Windows refuses to rename a
    // folder above it (access denied): the swap can only happen between
    // two opens, e.g. before a preview opens the worktree again.
    drop(wt);

    fs::rename(base.join("above"), base.join("above-moved")).unwrap();
    junction(&base.join("elsewhere"), &base.join("above"));
    let err = OpenWorktree::open(&worktree).err().expect("refused");
    assert!(err.contains("can't open worktree"), "{err}");
}

/// Windows: a copy of the folder `from` at `to` (its files and folders),
/// for a test that needs the same files outside the repository.
#[cfg(windows)]
fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        let copy = to.join(entry.file_name());
        if kind.is_dir() {
            copy_folder(&entry.path(), &copy);
        } else if kind.is_file() {
            fs::copy(entry.path(), copy).unwrap();
        }
    }
}

/// Windows: how many files the folder `dir` holds, in all its folders.
#[cfg(windows)]
fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            match entry.file_type().unwrap().is_dir() {
                true => count_files(&entry.path()),
                false => 1,
            }
        })
        .sum()
}

/// Windows: a `.git` folder, or a folder above it, swapped for a junction
/// after the repository was found (here to the same files, moved away) is
/// never followed: reading the config, building the view, listing the
/// worktrees and reading the index all fail (T296). Before, each metadata
/// folder was checked by path and its files then opened by full path,
/// which follows a junction anywhere on it.
#[cfg(windows)]
#[test]
fn windows_a_git_folder_swapped_for_a_junction_is_never_read() {
    for swapped in [".git", "above"] {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let above = root.join("above");
        fs::create_dir(&above).unwrap();
        let repo_dir = above.join("repo");
        setup_git(&above, &["init", "-q", "-b", "main", "repo"]);
        write(&repo_dir.join("a.txt"), "alpha\n");
        setup_git(&repo_dir, &["add", "."]);
        setup_git(&repo_dir, &["commit", "-q", "-m", "first"]);
        setup_git(&repo_dir, &["worktree", "add", "-q", "../agent"]);
        let (_, location) = locate_by(&repo_dir, far_deadline()).unwrap();
        let repo = Repo::at(location.clone(), far_deadline()).unwrap();
        // Built before the swap: the index is copied within its budget.
        let (_, view) = open(&repo_dir).unwrap();
        assert_eq!(listed_worktrees(&repo, far_deadline()).unwrap().len(), 2);
        let (target, moved) = match swapped {
            ".git" => (repo_dir.join(".git"), root.join("moved-git")),
            _ => (above.clone(), root.join("moved-above")),
        };
        fs::rename(&target, &moved).unwrap();
        junction(&moved, &target);

        let what = |op: &str| format!("{swapped} swapped, {op}");
        assert!(
            Repo::at(location.clone(), far_deadline()).is_err(),
            "{}",
            what("config")
        );
        assert!(
            View::of(&repo, Budget::new(far_deadline())).is_err(),
            "{}",
            what("view")
        );
        assert!(
            listed_worktrees(&repo, far_deadline()).is_err(),
            "{}",
            what("worktree list")
        );
        let private = TempDir::new("cluediff-test").unwrap();
        assert!(
            read_index(&view, &location.common, private.path()).is_err(),
            "{}",
            what("index")
        );
    }
}

/// Windows: makes the metadata folder `target` a junction to `outside` the
/// moment ClueDiff has checked it is a real folder, just before it opens
/// it. The flag it gives says whether the swap happened.
#[cfg(windows)]
fn swap_for_junction_when_checked(
    target: &Path,
    outside: &Path,
) -> std::rc::Rc<std::cell::Cell<bool>> {
    let (target, outside) = (target.to_path_buf(), outside.to_path_buf());
    let done = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = done.clone();
    view::BEFORE_OPEN.set(Some(Box::new(move |path: &Path| {
        if path == target && !flag.get() {
            flag.set(true);
            fs::rename(&target, target.with_file_name("swapped-away")).unwrap();
            junction(&outside, &target);
        }
    })));
    done
}

/// Windows: a metadata folder swapped for a junction between the check
/// that it is a real folder and the moment it is opened is never followed:
/// the view or the worktree list fails (T296). The junction leads to a copy
/// of the same files, so following it would succeed. Before, each folder
/// was checked by path and its files then opened by full path.
#[cfg(windows)]
#[test]
fn windows_a_metadata_folder_swapped_for_a_junction_after_its_check_is_never_read() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    setup_git(
        &root,
        &[
            "init",
            "-q",
            "-b",
            "main",
            "--ref-format=reftable",
            "tables",
        ],
    );
    let tables = root.join("tables");
    write(&tables.join("a.txt"), "alpha\n");
    setup_git(&tables, &["add", "."]);
    setup_git(&tables, &["commit", "-q", "-m", "first"]);
    let s = sample();
    let git = s.repo.join(".git");
    write(&git.join("objects").join("info").join("alternates"), "");
    write(&git.join("info").join("exclude"), "*.tmp\n");
    let record = git.join("worktrees").join("agent");
    let cases = [
        (&s.repo, git.join("refs"), false),
        (&s.repo, git.join("logs"), false),
        (&s.repo, git.join("info"), false),
        (&s.repo, git.join("objects").join("info"), false),
        (&tables, tables.join(".git").join("reftable"), false),
        (&s.repo, git.join("worktrees"), true),
        (&s.repo, record.join("logs"), true),
    ];
    for (n, (dir, target, worktrees)) in cases.into_iter().enumerate() {
        // The same files, outside the repository.
        let outside = root.join(format!("outside-{n}"));
        copy_folder(&target, &outside);
        assert!(
            count_files(&outside) > 0,
            "setup: {} holds files",
            target.display()
        );
        let (repo, view) = open(dir).unwrap();
        let run = || -> Result<(), String> {
            if !worktrees {
                View::of(&repo, Budget::new(far_deadline())).map(|_| ())
            } else if target.ends_with("worktrees") {
                listed_worktrees(&repo, far_deadline()).map(|_| ())
            } else {
                let record = fs::canonicalize(&record).unwrap();
                view.worktree_dir_for(&repo, &record).map(|_| ())
            }
        };
        run().unwrap_or_else(|e| panic!("setup: {} before the swap: {e}", target.display()));
        let swapped = swap_for_junction_when_checked(&target, &outside);
        let result = run();
        view::BEFORE_OPEN.set(None);
        assert!(swapped.get(), "setup: {} was swapped", target.display());
        // Refused by the open relative to the folder handle, which met the
        // junction (`ERROR_STOPPED_ON_SYMLINK`, the same in every language
        // of Windows), not by a check of the path: the old check by path ran
        // after the same hook and failed too (Codex review of PR #56).
        let err = result.expect_err(&target.display().to_string());
        assert!(
            err.contains("(os error 681)"),
            "{}: {err}",
            target.display()
        );
        // Back to the real folder for the next case.
        fs::remove_dir(&target).unwrap();
        fs::rename(target.with_file_name("swapped-away"), &target).unwrap();
    }
}

/// Windows: a git metadata file with a second name (a hard link, which
/// needs no admin rights) is never read, as on Unix: here the config, which
/// ClueDiff reads, and `HEAD`, which it copies into the view (T296).
/// Before, the link count wasn't read on Windows.
#[cfg(windows)]
#[test]
fn windows_a_hard_linked_git_metadata_file_is_never_read() {
    let s = sample();
    for name in ["config", "HEAD"] {
        let outside = s.repo.parent().unwrap().join(format!("{name}-elsewhere"));
        fs::hard_link(s.repo.join(".git").join(name), &outside).unwrap();
        let err = list_branches(&s.repo).unwrap_err();
        assert!(err.contains("more than one name"), "{name}: {err}");
        fs::remove_file(&outside).unwrap();
        list_branches(&s.repo).unwrap();
    }
}

/// Windows: a volume's root folder opens as a metadata folder, as before
/// T296: a repository can sit at the root of a drive (a USB drive, a
/// mounted disk image), and so can a listed worktree (Codex review of PR
/// #56).
#[cfg(windows)]
#[test]
fn windows_a_volume_root_opens_as_a_metadata_folder() {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
    let root = fs::canonicalize(format!(r"{drive}\")).unwrap();
    assert!(
        root.parent().is_none(),
        "setup: {} is a root",
        root.display()
    );
    let folder = MetaFolder::open(&root).unwrap();
    assert_eq!(folder.kind("Windows".as_ref()).unwrap(), Some(Kind::Folder));
    assert!(folder.list(usize::MAX).unwrap().is_some());
}

/// A link where the repository is found (`objects` here, which could lead
/// to a network share) is seen there, never followed: the repository is
/// found anyway, and the view then refuses the link. Before, the lookup
/// followed it, so one leading nowhere made the folder "not a repository"
/// (Codex review of PR #56).
#[test]
fn a_linked_objects_folder_is_seen_never_followed_when_found() {
    let s = sample();
    let objects = s.repo.join(".git").join("objects");
    let missing = s.tmp.path().join("nowhere");
    fs::rename(&objects, s.tmp.path().join("objects-moved")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&missing, &objects).unwrap();
    #[cfg(windows)]
    {
        fs::create_dir(&missing).unwrap();
        junction(&missing, &objects);
        fs::remove_dir(&missing).unwrap();
    }
    let (_, location) = locate_by(&s.repo, far_deadline())
        .unwrap_or_else(|_| panic!("found, though `objects` leads nowhere"));
    let repo = Repo::at(location, far_deadline()).unwrap();
    let err = View::of(&repo, Budget::new(far_deadline()))
        .err()
        .expect("refused");
    assert!(err.contains("not a folder (a link"), "{err}");
}

/// A folder in no repository is "not a git repository": the search tries
/// every folder above it as a bare repository, up to the top of its disk
/// (`/`, `C:\`), which opens for lookups like any other (Codex review of PR
/// #56).
#[test]
fn a_folder_in_no_repository_is_not_a_git_repository() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let dir = fs::canonicalize(tmp.path()).unwrap().join("plain");
    fs::create_dir(&dir).unwrap();
    match locate_by(&dir, far_deadline()) {
        Err(Unresolved::No(why)) => assert!(why.contains("not a git repository"), "{why}"),
        Err(Unresolved::Undecided(why)) => panic!("undecided: {why}"),
        Ok((_, location)) => panic!("found {}", location.common.display()),
    }
}

/// A folder between the picked one and the repository that the user may
/// look into but not list (`--x`) doesn't stop the search: each folder is
/// tried as a bare repository with lookups only (Codex review of PR #56).
#[cfg(unix)]
#[test]
fn a_folder_that_cant_be_listed_doesnt_stop_the_search() {
    use std::os::unix::fs::PermissionsExt;
    let s = sample();
    let locked = s.repo.join("locked");
    let inner = locked.join("inner");
    fs::create_dir_all(&inner).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o311)).unwrap();
    let found = locate_by(&inner, far_deadline());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let (_, location) = found.unwrap_or_else(|_| panic!("the repository is found"));
    assert_eq!(
        location.common,
        fs::canonicalize(s.repo.join(".git")).unwrap()
    );
}

/// Windows: a symlink is read from a handle checked to be the link that was
/// listed: one swapped for another link since is "changed" (review of PR
/// #48).
#[cfg(windows)]
#[test]
fn windows_reads_only_the_link_that_was_checked() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let dir = base.join("worktree");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir(base.join("first")).unwrap();
    fs::create_dir(base.join("second")).unwrap();
    junction(&base.join("first"), &dir.join("j"));
    let mut wt = OpenWorktree::open(&dir).unwrap();
    let checked = wt.stat(Path::new("j")).unwrap().unwrap();

    fs::remove_dir(dir.join("j")).unwrap();
    junction(&base.join("second"), &dir.join("j"));
    let err = wt.read_link(Path::new("j"), &checked).unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
}

/// Windows: a name is never opened through another entry's 8.3 short name
/// (`ABCDEF~1.TXT` for `abcdefghij.txt`): the lookup would find that entry,
/// so the name counts as not there. Skipped where the volume makes no short
/// names (review of PR #48).
#[cfg(windows)]
#[test]
fn windows_never_opens_an_entry_by_its_short_name() {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let tmp = TempDir::new("cluediff-test").unwrap();
    let dir = fs::canonicalize(tmp.path()).unwrap();
    write(&dir.join("abcdefghij.txt"), "secret\n");
    fs::create_dir(dir.join("longfoldername")).unwrap();
    let mut wt = OpenWorktree::open(&dir).unwrap();
    for long in ["abcdefghij.txt", "longfoldername"] {
        let full: Vec<u16> = dir
            .join(long)
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        let mut buffer = vec![0u16; 1024];
        // SAFETY: a NUL-terminated path and a buffer of that many units.
        let len = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(
                full.as_ptr(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
            )
        } as usize;
        assert!(len > 0 && len < buffer.len());
        let short = PathBuf::from(OsString::from_wide(&buffer[..len]));
        let short = short.file_name().unwrap().to_owned();
        if short == long {
            println!("no 8.3 short names on this volume: skipped");
            return;
        }
        let found = wt.stat(Path::new(long)).unwrap().unwrap();
        assert_eq!(wt.stat(Path::new(&short)).unwrap().map(|s| s.kind), None);
        assert!(wt.read(Path::new(&short), &found, 100).is_err());
        assert_eq!(wt.list(Path::new(&short)).unwrap(), None);
        assert!(!wt.list(Path::new("")).unwrap().unwrap().contains(&short));
    }
}

/// Windows: the worktree folder itself swapped for a junction is refused,
/// not followed (T295).
#[cfg(windows)]
#[test]
fn windows_a_worktree_swapped_for_a_junction_is_never_opened() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    write(&base.join("elsewhere/f.txt"), "outside\n");
    junction(&base.join("elsewhere"), &base.join("worktree"));
    assert!(OpenWorktree::open(&base.join("worktree")).is_err());
    assert!(OpenWorktree::open(&base.join("elsewhere")).is_ok());
}

/// Windows: a junction in the worktree is a symlink to ClueDiff, read from
/// the link itself, with its target as `read_link` gives it (T295).
#[cfg(windows)]
#[test]
fn windows_reads_a_junction_as_a_symlink() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let dir = base.join("worktree");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir(base.join("elsewhere")).unwrap();
    junction(&base.join("elsewhere"), &dir.join("j"));
    let mut wt = OpenWorktree::open(&dir).unwrap();
    let stat = wt.stat(Path::new("j")).unwrap().unwrap();
    assert_eq!((stat.kind, stat.links), (Kind::Symlink, 1));
    let target = wt.read_link(Path::new("j"), &stat).unwrap();
    assert_eq!(target, fs::read_link(dir.join("j")).unwrap());
    assert!(!target.to_string_lossy().starts_with(r"\"), "{target:?}");
    assert!(wt.read(Path::new("j"), &stat, 100).is_err());

    // A target named by its volume (`\\?\Volume{…}\…`) keeps that prefix,
    // as std's `read_link` gives it (review of PR #48).
    let elsewhere = base.join("elsewhere");
    let text = elsewhere.to_str().unwrap();
    let drive = &text[r"\\?\".len()..r"\\?\C:\".len()];
    let out = Command::new("mountvol")
        .arg(drive)
        .arg("/L")
        .output()
        .unwrap();
    let volume = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    assert!(volume.starts_with(r"\\?\Volume{"), "{volume}");
    let by_volume = format!("{volume}{}", &text[r"\\?\C:\".len()..]);
    let link = dir.join("v");
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link.to_str().unwrap().strip_prefix(r"\\?\").unwrap())
        .arg(&by_volume)
        .output()
        .unwrap();
    if !made.status.success() {
        println!("mklink to {by_volume} failed: skipped");
        return;
    }
    let stat = wt.stat(Path::new("v")).unwrap().unwrap();
    let target = wt.read_link(Path::new("v"), &stat).unwrap();
    assert_eq!(target, fs::read_link(&link).unwrap());
    assert!(
        target.to_string_lossy().starts_with(r"\\?\Volume{"),
        "{target:?}"
    );
}

/// Windows: a file swapped for another with the same size and modified
/// time between listing and reading is refused: files are told apart by
/// volume and file id, not by size and time (T295).
#[cfg(windows)]
#[test]
fn windows_tells_files_apart_by_their_id() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let dir = fs::canonicalize(tmp.path()).unwrap();
    let file = Path::new("f.txt");
    write(&dir.join(file), "real\n");
    let mut wt = OpenWorktree::open(&dir).unwrap();
    let checked = wt.stat(file).unwrap().unwrap();
    assert_eq!(wt.read(file, &checked, 100).unwrap(), b"real\n");

    let modified = fs::metadata(dir.join(file)).unwrap().modified().unwrap();
    write(&dir.join("other.txt"), "fake\n");
    fs::File::options()
        .write(true)
        .open(dir.join("other.txt"))
        .unwrap()
        .set_modified(modified)
        .unwrap();
    fs::rename(dir.join("other.txt"), dir.join(file)).unwrap();
    let now = wt.stat(file).unwrap().unwrap();
    let then = fs::metadata(dir.join(file)).unwrap();
    assert_eq!((now.len, then.modified().unwrap()), (checked.len, modified));
    assert!(!now.same_file(&checked));
    let err = wt.read(file, &checked, 100).unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
}

/// Windows: `name:stream` names a hidden stream of a file, never listed:
/// such a name is never opened (T295).
#[cfg(windows)]
#[test]
fn windows_never_opens_a_stream_of_a_file() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let dir = fs::canonicalize(tmp.path()).unwrap();
    write(&dir.join("f.txt"), "visible\n");
    fs::write(dir.join("f.txt:hidden"), "stream\n").unwrap();
    let mut wt = OpenWorktree::open(&dir).unwrap();
    let names = wt.list(Path::new("")).unwrap().unwrap();
    assert_eq!(names, HashSet::from([OsString::from("f.txt")]));
    assert!(!matches!(wt.stat(Path::new("f.txt:hidden")), Ok(Some(_))));
}

/// Windows: a folder listed through its handle takes several calls when
/// its names don't fit in one buffer; each listing starts from the top,
/// also on a folder held open (T295).
#[cfg(windows)]
#[test]
fn windows_lists_large_folders_completely() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let dir = fs::canonicalize(tmp.path()).unwrap();
    let long = "x".repeat(100);
    for i in 0..2000 {
        write(&dir.join(format!("sub/{i:04}-{long}")), "");
    }
    let mut wt = OpenWorktree::open(&dir).unwrap();
    let first = wt.list(Path::new("sub")).unwrap().unwrap();
    assert_eq!(first.len(), 2000);
    assert!(first.contains(&OsString::from(format!("1999-{long}"))));
    assert_eq!(wt.list(Path::new("sub")).unwrap().unwrap(), first);
}

/// An untracked name with a wildcard is checked against the ignore rules
/// even when, read as a pattern, it matches a tracked file (`a*` matches
/// the tracked `a.txt`): git would then skip the rules and call it not
/// ignored. (Unix only: Windows allows no `*` in a file name.)
#[cfg(unix)]
#[test]
fn ignored_names_with_wildcards_stay_ignored() {
    let s = sample();
    write(&s.agent.join(".gitignore"), "*.log\n/a[*]\n");
    write(&s.agent.join("a*"), "ignored\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let listed = summary(c.files());
    assert!(!listed.contains(&"Added a*".to_owned()), "{listed:?}");
    assert!(
        listed.contains(&"Added untracked.txt".to_owned()),
        "{listed:?}"
    );
}

/// Git metadata an agent can write (a main worktree's `.git` folder) is
/// never read through a second name: a hard-linked index or ref fails the
/// comparison instead of copying a file that may live outside.
#[cfg(unix)]
#[test]
fn hard_linked_git_metadata_is_never_read() {
    let s = sample();
    let outside = s.repo.parent().unwrap();
    fs::hard_link(s.repo.join(".git/index"), outside.join("index-elsewhere")).unwrap();
    let err = compare(&s.repo, &rev("main"), &wt(&s.repo))
        .err()
        .expect("a hard-linked index is refused");
    assert!(err.contains("more than one name"), "{err}");
    fs::remove_file(outside.join("index-elsewhere")).unwrap();
    compare(&s.repo, &rev("main"), &wt(&s.repo)).unwrap();

    fs::hard_link(
        s.repo.join(".git/refs/heads/main"),
        outside.join("ref-elsewhere"),
    )
    .unwrap();
    let err = list_branches(&s.repo).unwrap_err();
    assert!(err.contains("more than one name"), "{err}");
}

/// A hard link to a symlink would show the target of a symlink outside the
/// worktree: it is left out and named, like a hard-linked file.
#[cfg(unix)]
#[test]
fn hard_linked_symlinks_are_never_read() {
    let s = sample();
    let outside = s.repo.parent().unwrap().join("outside-link");
    std::os::unix::fs::symlink("/private/target/name", &outside).unwrap();
    // Links the symlink itself (`linkat` without following it). Some file
    // systems (e.g. HFS+) can't: nothing to test there.
    if let Err(e) = fs::hard_link(&outside, s.agent.join("linked-link")) {
        // A list, not a pattern: on Linux the last two are the same number.
        let unsupported = [libc::EPERM, libc::ENOTSUP, libc::EOPNOTSUPP];
        if e.raw_os_error()
            .is_some_and(|code| unsupported.contains(&code))
        {
            eprintln!("skipped: this file system can't hard-link a symlink: {e}");
            return;
        }
        panic!("hard link to a symlink: {e}");
    }
    assert!(
        fs::symlink_metadata(s.agent.join("linked-link"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "sanity: the hard link is to the symlink itself"
    );
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert_eq!(c.linked_files().b, ["linked-link"]);
    let listed = summary(c.files());
    assert!(
        !listed.iter().any(|l| l.contains("linked-link")),
        "{listed:?}"
    );
}

/// Calls `then` with the path of each metadata file ClueDiff opened, just
/// before it checks what it opened, while `read` runs.
#[cfg(unix)]
fn after_each_open<T>(then: impl FnMut(&Path) + 'static, read: impl FnOnce() -> T) -> T {
    disk::AFTER_OPEN.set(Some(Box::new(then)));
    let result = read();
    disk::AFTER_OPEN.set(None);
    result
}

/// A metadata file that is a hard link to a file outside, whose name in the
/// repository an agent removes between ClueDiff's open and its count of the
/// names, is never read: the open file then has one name, the outside one,
/// which isn't the repository's (T363). Before, the count alone let it pass.
#[cfg(unix)]
#[test]
fn a_hard_linked_metadata_file_whose_name_is_removed_is_never_read() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let outside = base.join("outside.txt");
    write(&outside, "OUTSIDE\n");
    fs::create_dir(base.join("git")).unwrap();
    let head = base.join("git/HEAD");
    let remove = |path: &Path| fs::remove_file(path).unwrap();
    let name = OsStr::new("HEAD");
    let git = MetaFolder::open(&base.join("git")).unwrap();

    fs::hard_link(&outside, &head).unwrap();
    let read = after_each_open(remove, || git.read_small(name));
    assert_eq!(read.unwrap(), None);

    fs::hard_link(&outside, &head).unwrap();
    let opened = after_each_open(remove, || git.open_regular(name));
    let err = opened.expect_err("the removed name is refused");
    assert!(err.contains("HEAD"), "{err}");

    // A submodule's metadata is read through this one.
    let git = disk::Folder::open(&base.join("git")).unwrap();
    fs::hard_link(&outside, &head).unwrap();
    let opened = after_each_open(remove, || git.open_regular_file(name));
    assert_eq!(opened.unwrap_err().kind(), io::ErrorKind::NotFound);
}

/// A metadata file git replaces while ClueDiff opens it (it renames a new
/// one into place) is read as it is now, not refused; one that is replaced
/// every time fails instead of being tried forever (T363).
#[cfg(unix)]
#[test]
fn a_metadata_file_replaced_while_opened_is_opened_again() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    write(&base.join("HEAD"), "0");
    let git = MetaFolder::open(&base).unwrap();
    let replace = |path: &Path, content: &str| {
        let lock = path.with_extension("lock");
        write(&lock, content);
        fs::rename(&lock, path).unwrap();
    };
    let name = OsStr::new("HEAD");

    let mut opens = 0;
    let read = after_each_open(
        move |path| {
            opens += 1;
            if opens == 1 {
                replace(path, "1");
            }
        },
        || git.read_small(name),
    );
    assert_eq!(read.unwrap().as_deref(), Some(&b"1"[..]));

    let read = after_each_open(move |path| replace(path, "again"), || git.read_small(name));
    let err = read.unwrap_err().to_string();
    assert!(err.contains("changed while being read"), "{err}");
}

/// A metadata file replaced while it is opened is not opened again once the
/// request's deadline has passed (Codex review of T363).
#[cfg(unix)]
#[test]
fn a_replaced_metadata_file_is_not_opened_again_past_the_deadline() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    write(&base.join("HEAD"), "0");
    let git = MetaFolder::open(&base).unwrap();
    let opens = std::rc::Rc::new(std::cell::Cell::new(0));
    let limit = Duration::from_millis(300);
    let counted = opens.clone();
    let slow_replace = move |path: &Path| {
        counted.set(counted.get() + 1);
        std::thread::sleep(limit + Duration::from_millis(50));
        write(&path.with_extension("lock"), "1");
        fs::rename(path.with_extension("lock"), path).unwrap();
    };
    let (read, expected) = with_limit(limit, || {
        let read = request::scoped(Request::Comparison, || {
            Ok(after_each_open(slow_replace, || {
                git.read_small(OsStr::new("HEAD"))
            }))
        });
        (read.unwrap(), Request::Comparison.too_long())
    });
    let err = read.unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    assert!(err.to_string().contains(&expected), "{err}");
    assert_eq!(opens.get(), 1);
}

/// Every git metadata file ClueDiff reads, not only the copied ones, is
/// refused through a second name: here the repository's config.
#[cfg(unix)]
#[test]
fn a_hard_linked_git_config_is_never_read() {
    let s = sample();
    let outside = s.repo.parent().unwrap().join("config-elsewhere");
    fs::hard_link(s.repo.join(".git/config"), &outside).unwrap();
    let err = list_branches(&s.repo).unwrap_err();
    assert!(err.contains("more than one name"), "{err}");
    fs::remove_file(&outside).unwrap();
    list_branches(&s.repo).unwrap();
}

/// A symlink is read only while it is still the one that was listed: one
/// swapped for another (here, a hard link to a symlink outside) between
/// listing and reading is refused.
#[cfg(unix)]
#[test]
fn a_symlink_swapped_before_it_is_read_is_refused() {
    let s = sample();
    std::os::unix::fs::symlink("inside-target", s.agent.join("swapped")).unwrap();
    let mut disk = OpenWorktree::open(&s.agent).unwrap();
    let checked = disk.stat(Path::new("swapped")).unwrap().unwrap();
    assert_eq!(
        disk.read_link(Path::new("swapped"), &checked).unwrap(),
        Path::new("inside-target")
    );
    // Made before the old one goes, so it can't reuse its inode number.
    std::os::unix::fs::symlink("/outside/target", s.agent.join("new")).unwrap();
    fs::rename(s.agent.join("new"), s.agent.join("swapped")).unwrap();
    let err = disk.read_link(Path::new("swapped"), &checked).unwrap_err();
    assert!(err.contains("changed while being read"), "{err}");
}

// --- One time limit per request -------------------------------------------

/// Runs `f` with `limit` as the limit of every request started on this
/// thread (see `request::TEST_LIMIT`).
fn with_limit<T>(limit: Duration, f: impl FnOnce() -> T) -> T {
    request::TEST_LIMIT.set(Some(limit));
    let out = f();
    request::TEST_LIMIT.set(None);
    out
}

/// A git call inside a request ends at the request's deadline, even when
/// its own timeout would allow longer, and the request says it took too
/// long.
#[test]
fn a_git_call_ends_at_its_requests_deadline() {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let start = Instant::now();
    let (err, expected) = with_limit(Duration::from_millis(300), || {
        let err = request::scoped(Request::Comparison, || {
            no_repo_git(tmp.path())
                .args(["-c", "alias.slow=!sleep 5", "slow"])
                .timeout(Duration::from_secs(30))
                .run()
        });
        (err, Request::Comparison.too_long())
    });
    assert_eq!(err.unwrap_err(), expected);
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
}

/// The task's check: a comparison that is slow at any step of building
/// the repository's view stops at the request's limit, says so, and starts
/// no git once its time is up.
#[test]
fn a_slow_comparison_stops_at_the_requests_limit() {
    let s = sample();
    let compare_with_agent = || compare(&s.repo, &rev("main"), &wt(&s.agent));
    // How many metadata folders a comparison opens: one slow step each.
    let steps = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = steps.clone();
    view::BEFORE_OPEN.set(Some(Box::new(move |_: &Path| count.set(count.get() + 1))));
    compare_with_agent().unwrap();
    view::BEFORE_OPEN.set(None);
    // The sample: the worktree list (0, 1), then the view: `info` (2),
    // `refs` (3), its empty `tags` (5), `logs` (6), `objects` (9), an object
    // folder (12), ...
    let last = steps.get() - 1;
    assert!(last >= 12, "setup: {} folders", steps.get());

    // Time enough for the steps before the slow one on a busy machine. Each
    // case waits it out, so they run side by side (all of this is per thread).
    let limit = Duration::from_secs(10);
    let slow_at = |slow: usize| {
        // (git calls when the slow step ended, when it ended)
        let woke = std::rc::Rc::new(std::cell::Cell::new(None));
        let seen = woke.clone();
        // Whether a step ran after the slow one: the view went on copying.
        let went_on = std::rc::Rc::new(std::cell::Cell::new(false));
        let later = went_on.clone();
        let mut step = 0;
        view::BEFORE_OPEN.set(Some(Box::new(move |_: &Path| {
            if step == slow {
                std::thread::sleep(limit + Duration::from_millis(100));
                let calls = GIT_CALLS.with_borrow(|c| c.as_ref().map_or(0, Vec::len));
                seen.set(Some((calls, Instant::now())));
            } else if step > slow {
                later.set(true);
            }
            step += 1;
        })));
        GIT_CALLS.set(Some(Vec::new()));
        let (result, expected) = with_limit(limit, || {
            (compare_with_agent(), Request::Comparison.too_long())
        });
        view::BEFORE_OPEN.set(None);
        let calls = GIT_CALLS.take().unwrap();
        let err = result.map(|_| ()).unwrap_err();
        assert_eq!(err, expected, "slow step {slow}");
        let (calls_then, then) = woke.get().expect("the slow step ran");
        assert_eq!(
            calls.len(),
            calls_then,
            "slow step {slow}: git ran after the deadline"
        );
        assert!(
            !went_on.get(),
            "slow step {slow}: the view went on after the deadline"
        );
        // It returns at once, not after another limit.
        assert!(then.elapsed() < limit, "slow step {slow}");
    };
    std::thread::scope(|scope| {
        for slow in [0, 1, 2, 3, 5, 6, 9, 12, last] {
            let slow_at = &slow_at;
            scope.spawn(move || slow_at(slow));
        }
    });
}

/// A snapshot whose request has run out stops before it runs git or
/// copies anything: the index copy is the first thing it reads.
#[test]
fn a_snapshot_past_its_deadline_runs_no_git() {
    let s = sample();
    let (repo, view) = open(&s.repo).unwrap();
    let agent = find_worktree(&repo, &git_path(&s.agent)).unwrap();
    GIT_CALLS.set(Some(Vec::new()));
    let (err, expected) = with_limit(Duration::from_millis(20), || {
        let err = request::scoped(Request::Comparison, || {
            std::thread::sleep(Duration::from_millis(40));
            snapshot(&view, &agent, None).map(|_| ())
        });
        (err, Request::Comparison.too_long())
    });
    assert_eq!(err.unwrap_err(), expected);
    assert!(GIT_CALLS.take().unwrap().is_empty());
}

/// A preview has a limit of its own, from when it starts: not what is left
/// of the comparison's. With no time at all, it fails without starting git.
#[test]
fn a_preview_has_a_limit_of_its_own() {
    let s = sample();
    // Long enough for a comparison while the other tests run.
    let limit = Duration::from_secs(3);
    let comparison = with_limit(limit, || compare(&s.repo, &rev("main"), &wt(&s.agent))).unwrap();
    let id = comparison
        .files()
        .iter()
        .find(|f| label(&f.path) == "a.txt")
        .unwrap()
        .id();
    std::thread::sleep(limit + Duration::from_millis(100));
    let contents = with_limit(limit, || comparison.file_contents(&id)).unwrap();
    assert_eq!(
        contents.new,
        FileContent::Text {
            text: "alpha from agent\n".into()
        }
    );

    GIT_CALLS.set(Some(Vec::new()));
    let (err, expected) = with_limit(Duration::ZERO, || {
        (comparison.file_contents(&id), Request::Preview.too_long())
    });
    assert_eq!(err.unwrap_err(), expected);
    assert!(GIT_CALLS.take().unwrap().is_empty());
}

/// A comparison stuck in a system call that never returns (a hung drive,
/// here a metadata folder that never opens) is given up at its deadline:
/// the caller gets the "took too long" error in time, the helper thread
/// keeps its permit until the call returns, then ends with an error and
/// frees it.
#[test]
fn a_comparison_stuck_on_the_disk_is_given_up_at_its_deadline() {
    let s = sample();
    let pool: &'static Resolvers = Box::leak(Box::new(Resolvers::new()));
    let (release, hung) = std::sync::mpsc::channel::<()>();
    let (ended, end) = std::sync::mpsc::channel::<bool>();
    let (repo, agent) = (s.repo.clone(), wt(&s.agent));
    let limit = Duration::from_millis(500);
    let start = Instant::now();
    let (err, expected) = with_limit(limit, || {
        let err = {
            request::detached_with(pool, Request::Comparison, move || {
                let mut hung = Some(hung);
                view::BEFORE_OPEN.set(Some(Box::new(move |_: &Path| {
                    if let Some(hung) = hung.take() {
                        let _ = hung.recv();
                    }
                })));
                let result = compare(&repo, &rev("main"), &agent);
                view::BEFORE_OPEN.set(None);
                let _ = ended.send(result.is_err());
                result.map(|_| ())
            })
        };
        (err, Request::Comparison.too_long())
    });
    let waited = start.elapsed();
    assert_eq!(err.unwrap_err(), expected);
    assert!(
        waited >= limit && waited < Duration::from_secs(2),
        "{waited:?}"
    );
    let running = || pool.running.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(running(), 1, "the stuck helper holds its permit");

    release.send(()).unwrap();
    // Past its deadline, the rest of the comparison fails at once.
    assert!(end.recv_timeout(Duration::from_secs(10)).unwrap());
    let until = Instant::now() + Duration::from_secs(5);
    while running() != 0 {
        assert!(Instant::now() < until, "the permit was never given back");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The worktree's index is copied within the view's copy budget: one byte
/// too many is refused, exactly enough is read and counted.
#[test]
fn the_index_copy_counts_against_the_copy_budget() {
    let s = sample();
    let (repo, view) = open(&s.repo).unwrap();
    let used = view.bytes_used();
    let agent = find_worktree(&repo, &git_path(&s.agent)).unwrap();
    let git_dir = &agent.location.git_dir;
    let index_len = fs::metadata(git_dir.join("index")).unwrap().len();

    let short = View::of(
        &repo,
        Budget::limited(1000, used + index_len - 1, far_deadline()),
    )
    .unwrap();
    let private = TempDir::new("cluediff-test").unwrap();
    let err = read_index(&short, git_dir, private.path()).unwrap_err();
    assert!(err.contains("too large to copy"), "{err}");
    // Neither try leaves a copy behind, or charges for one.
    assert!(!private.path().join("index-git").exists());
    assert!(!private.path().join("index-git-2/index").exists());
    assert_eq!(short.bytes_used(), used);

    let enough = View::of(
        &repo,
        Budget::limited(1000, used + index_len, far_deadline()),
    )
    .unwrap();
    let private = TempDir::new("cluediff-test").unwrap();
    assert!(
        !read_index(&enough, git_dir, private.path())
            .unwrap()
            .is_empty()
    );
    assert_eq!(enough.bytes_used(), used + index_len);
}

/// Past the request's deadline, the worktree's own reads stop: lookups,
/// listings and opens fail, and so do a hash and a copy into the staging
/// folder that were under way.
#[test]
fn worktree_reads_stop_at_the_requests_deadline() {
    let s = sample();
    let big = vec![b'x'; 64 << 20];
    write(&s.agent.join("big.bin"), &big);
    let mut disk = OpenWorktree::open(&s.agent).unwrap();
    let a = disk.stat(Path::new("a.txt")).unwrap().unwrap();
    let big = disk.stat(Path::new("big.bin")).unwrap().unwrap();
    let private = TempDir::new("cluediff-test").unwrap();
    let mut staging = Staging::new(&private.path().join("objects")).unwrap();
    let limit = Duration::from_millis(20);
    let (errors, expected) = with_limit(limit, || {
        let errors = request::scoped(Request::Comparison, || {
            let file = disk.open_file(Path::new("a.txt"), &a).unwrap();
            // Opened in time; hashing 64 MiB takes longer than the limit.
            let hashed = disk.blob_id(Path::new("big.bin"), &big, "sha1");
            std::thread::sleep(limit * 2);
            Ok(vec![
                hashed.map(|_| ()),
                disk.list(Path::new("")).map(|_| ()),
                disk.stat(Path::new("a.txt")).map(|_| ()),
                disk.open_file(Path::new("a.txt"), &a).map(|_| ()),
                staging.add_file(file, Path::new("a.txt")),
            ])
        })
        .unwrap();
        (errors, Request::Comparison.too_long())
    });
    for (n, result) in errors.into_iter().enumerate() {
        let err = result.expect_err(&format!("read {n} went on past the deadline"));
        assert!(err.contains(&expected), "read {n}: {err}");
    }
}

/// A worktree side whose folder hangs (e.g. on a network drive that stops
/// answering) stops the comparison at the request's limit, and a listing
/// of worktrees at its own, not at the worktree check's 30 s.
#[test]
fn a_hung_worktree_stops_the_request_at_its_limit() {
    let s = sample();
    // Both spellings: git lists `C:/…` on Windows, where canonical paths
    // are `\\?\C:\…`.
    let slow = [s.agent.clone(), PathBuf::from(git_path(&s.agent))];
    let limit = Duration::from_millis(500);
    for request in [Request::Comparison, Request::Listing] {
        SLOW_PATHS.lock().unwrap().extend(slow.clone());
        let started = Instant::now();
        let (err, expected) = with_limit(limit, || {
            let err = match request {
                Request::Comparison => compare(&s.repo, &rev("main"), &wt(&s.agent)).map(|_| ()),
                _ => list_worktrees(&s.repo).map(|_| ()),
            };
            (err, request.too_long())
        });
        let elapsed = started.elapsed();
        SLOW_PATHS.lock().unwrap().retain(|p| !slow.contains(p));
        assert_eq!(err.unwrap_err(), expected);
        assert!(
            elapsed < Duration::from_secs(3),
            "{request:?} took {elapsed:?}"
        );
    }
}

/// Inside a request, finding the repository and building its view may use
/// the whole request's time, not the 30 s a single step had before.
#[test]
fn a_requests_view_may_use_the_whole_request() {
    let s = sample();
    with_limit(Duration::from_secs(45), || {
        request::scoped(Request::Comparison, || {
            let (_, deadline) = locate(&s.repo)?;
            assert_eq!(Some(deadline), request::deadline());
            Ok(())
        })
    })
    .unwrap();
}

/// Past the request's deadline, every read of git metadata stops: opening
/// a git folder, looking up, opening and listing in it, reading a file.
#[test]
fn metadata_reads_stop_at_the_requests_deadline() {
    let s = sample();
    let git_dir = fs::canonicalize(s.repo.join(".git")).unwrap();
    let folder = MetaFolder::open(&git_dir).unwrap();
    let limit = Duration::from_millis(20);
    let (errors, expected) = with_limit(limit, || {
        let errors = request::scoped(Request::Comparison, || {
            std::thread::sleep(limit * 2);
            Ok(vec![
                MetaFolder::open(&git_dir).map(|_| ()),
                folder.kind("HEAD".as_ref()).map(|_| ()),
                folder.folder("refs".as_ref()).map(|_| ()),
                folder.open_regular("HEAD".as_ref()).map(|_| ()),
                folder.list(1000).map(|_| ()),
                folder
                    .read_small("HEAD".as_ref())
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
            ])
        })
        .unwrap();
        (errors, Request::Comparison.too_long())
    });
    for (n, result) in errors.into_iter().enumerate() {
        let err = result.expect_err(&format!("read {n} went on past the deadline"));
        assert!(err.contains(&expected), "read {n}: {err}");
    }
}

/// Requests count in a pool of their own: with every path resolver busy
/// (e.g. stuck on a hung drive), a request still starts, and finding its
/// repository is what fails, saying why.
#[test]
fn requests_have_a_pool_apart_from_the_resolvers() {
    let s = sample();
    let full: &'static Resolvers = Box::leak(Box::new(Resolvers::new()));
    full.running
        .store(MAX_RESOLVERS, std::sync::atomic::Ordering::SeqCst);
    let repo = s.repo.clone();
    let err = with_resolvers(full, || {
        assert_eq!(detached(Request::Listing, || Ok(7)), Ok(7));
        // Inside it, resolving counts in this thread's resolvers: the full
        // pool, on the caller's thread only. The helper uses the app-wide one.
        detached(Request::Listing, move || {
            let resolved = with_resolvers(full, || locate_by(&repo, far_deadline()));
            resolved.map(|_| ()).map_err(|e| e.to_string())
        })
    })
    .unwrap_err();
    assert!(err.contains("too many folders are not answering"), "{err}");
}

/// [`shared_index_id`] of a SHA-1 index held in memory.
fn id_of(index: &[u8]) -> Result<Option<String>, String> {
    shared_index_id(index, index.len() as u64, 20)
}

/// The shared index a split index uses is read from its `link` extension,
/// in every index version; an index that isn't split has none. A cut index
/// is an error, or (cut where a shorter index could end: the checksum isn't
/// checked) reads as one that isn't split or uses the same shared index:
/// never another one, never a panic.
#[test]
fn the_shared_index_in_use_is_read_from_the_index() {
    let s = sample();
    let index = PathBuf::from(setup_git(
        &s.agent,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    ));
    let git_dir = index.parent().unwrap().to_owned();
    for version in ["2", "3", "4"] {
        if version == "3" {
            // Version 3 needs an extended entry: an intent-to-add file (git
            // then writes version 3 in place of 2).
            write(&s.agent.join("new.txt"), "new\n");
            setup_git(&s.agent, &["add", "-N", "new.txt"]);
        }
        setup_git(
            &s.agent,
            &[
                "update-index",
                "--no-split-index",
                "--index-version",
                version,
            ],
        );
        let bytes = fs::read(&index).unwrap();
        assert_eq!(
            &bytes[4..8],
            &[0, 0, 0, version.parse::<u8>().unwrap()],
            "sanity"
        );
        assert_eq!(id_of(&bytes), Ok(None), "version {version}");
        assert!(id_of(&bytes[..bytes.len() / 2]).is_err());
        assert!(id_of(&[&bytes[..], &[0]].concat()).is_err(), "a byte more");

        setup_git(&s.agent, &["update-index", "--split-index"]);
        let bytes = fs::read(&index).unwrap();
        let id = id_of(&bytes).unwrap().expect("split");
        assert!(
            git_dir.join(format!("sharedindex.{id}")).is_file(),
            "version {version}"
        );
        for len in 0..bytes.len() {
            let got = id_of(&bytes[..len]);
            assert!(
                matches!(&got, Err(_) | Ok(None)) || got == Ok(Some(id.clone())),
                "{len} bytes: {got:?}"
            );
        }
        assert!(id_of(&bytes[..12 + 40]).is_err(), "cut in an entry");
    }

    // SHA-256: 32-byte ids.
    let dir = TempDir::new("cluediff-test").unwrap();
    setup_git(dir.path(), &["init", "--quiet", "--object-format=sha256"]);
    write(&dir.path().join("a.txt"), "a\n");
    setup_git(dir.path(), &["add", "a.txt"]);
    setup_git(dir.path(), &["update-index", "--split-index"]);
    let bytes = fs::read(dir.path().join(".git/index")).unwrap();
    let id = shared_index_id(&bytes[..], bytes.len() as u64, 32)
        .unwrap()
        .expect("split");
    assert_eq!(id.len(), 64);
    assert!(dir.path().join(format!(".git/sharedindex.{id}")).is_file());
}

/// Only the shared index in use is copied: an older one, which git keeps
/// for a while, is neither copied nor counted, so it can't crowd the one in
/// use out of the copy budget.
#[test]
fn an_old_shared_index_is_not_copied() {
    let s = sample();
    let before = summary(&changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap());
    setup_git(&s.agent, &["update-index", "--split-index"]);
    let (repo, view) = open(&s.repo).unwrap();
    let used = view.bytes_used();
    let agent = find_worktree(&repo, &git_path(&s.agent)).unwrap();
    let git_dir = &agent.location.git_dir;
    let index_len = fs::metadata(git_dir.join("index")).unwrap().len();
    let id = id_of(&fs::read(git_dir.join("index")).unwrap())
        .unwrap()
        .unwrap();
    let shared_len = fs::metadata(git_dir.join(format!("sharedindex.{id}")))
        .unwrap()
        .len();
    let old = format!("sharedindex.{}", "1".repeat(40));
    fs::write(git_dir.join(&old), vec![0; shared_len as usize]).unwrap();

    // Exactly enough for the index and the shared index in use.
    let exact = View::of(
        &repo,
        Budget::limited(1000, used + index_len + shared_len, far_deadline()),
    )
    .unwrap();
    let private = TempDir::new("cluediff-test").unwrap();
    assert!(
        !read_index(&exact, git_dir, private.path())
            .unwrap()
            .is_empty()
    );
    assert_eq!(exact.bytes_used(), used + index_len + shared_len);
    assert!(!private.path().join("index-git").join(&old).exists());
    assert_eq!(
        summary(&changed_files(&s.repo, &rev("main"), &wt(&s.agent)).unwrap()),
        before
    );
}

/// A file that grows past the copy budget while it is copied fails, and its
/// copy is removed and not counted (it no longer takes space).
#[test]
fn a_copy_that_fails_is_removed_and_not_counted() {
    let s = sample();
    let (repo, view) = open(&s.repo).unwrap();
    let used = view.bytes_used();
    let agent = find_worktree(&repo, &git_path(&s.agent)).unwrap();
    let git_dir = agent.location.git_dir.clone();
    let index_len = fs::metadata(git_dir.join("index")).unwrap().len();
    let view = View::of(
        &repo,
        Budget::limited(1000, used + index_len, far_deadline()),
    )
    .unwrap();
    let private = TempDir::new("cluediff-test").unwrap();
    let to = private.path().join("index");
    view::BEFORE_COPY.set(Some(Box::new(|path: &Path| {
        let mut file = fs::File::options().append(true).open(path).unwrap();
        io::Write::write_all(&mut file, b"more").unwrap();
    })));
    let folder = MetaFolder::open(&git_dir).unwrap();
    let mut charged = 0;
    let err = view
        .copy_within_budget(&folder, "index".as_ref(), &to, &mut charged)
        .unwrap_err();
    view::BEFORE_COPY.set(None);
    assert!(err.contains("too large to copy"), "{err}");
    assert!(!to.exists());
    assert_eq!((charged, view.bytes_used()), (0, used));
}

/// The index is read only up to its checksum: an extension whose size
/// reaches into it is an error (the `link` one, or the last one), and so is
/// a scan past the request's deadline.
#[test]
fn the_index_scan_stops_at_the_checksum_and_the_deadline() {
    let s = sample();
    setup_git(&s.agent, &["update-index", "--split-index"]);
    let index = PathBuf::from(setup_git(
        &s.agent,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    ));
    let bytes = fs::read(&index).unwrap();
    let link = bytes.windows(4).position(|w| w == b"link").expect("sanity");
    let mut longer = bytes.clone();
    let size = u32::from_be_bytes(longer[link + 4..link + 8].try_into().unwrap());
    longer[link + 4..link + 8].copy_from_slice(&(size + 1).to_be_bytes());
    assert!(id_of(&longer).is_err());
    // A last extension one byte longer than what is left before the checksum.
    let mut last = bytes[..bytes.len() - 20].to_vec();
    last.extend_from_slice(b"ZZZZ\0\0\0\x02x");
    last.extend_from_slice(&[0; 20]);
    assert!(id_of(&last).is_err());
    assert!(
        id_of(&[&last[..last.len() - 20], &[0; 21]].concat()).is_ok(),
        "sanity"
    );

    let limit = Duration::from_millis(20);
    let (got, expected) = with_limit(limit, || {
        let got = request::scoped(Request::Comparison, || {
            std::thread::sleep(limit * 2);
            Ok(id_of(&bytes))
        });
        (got.unwrap(), Request::Comparison.too_long())
    });
    assert_eq!(got, Err(expected));
}

/// When the first try fails after copying, its copies are removed and their
/// bytes given back: the second try fits in a budget of one copy. (The
/// shared index is moved away while the first try copies the index, so git
/// fails, and back for the second.)
#[test]
fn a_failed_first_try_gives_its_bytes_back() {
    let s = sample();
    setup_git(&s.agent, &["update-index", "--split-index"]);
    let (repo, view) = open(&s.repo).unwrap();
    let used = view.bytes_used();
    let agent = find_worktree(&repo, &git_path(&s.agent)).unwrap();
    let git_dir = agent.location.git_dir.clone();
    let index_len = fs::metadata(git_dir.join("index")).unwrap().len();
    let id = id_of(&fs::read(git_dir.join("index")).unwrap())
        .unwrap()
        .unwrap();
    let shared = git_dir.join(format!("sharedindex.{id}"));
    let shared_len = fs::metadata(&shared).unwrap().len();
    let away = git_dir.join("away");
    let view = View::of(
        &repo,
        Budget::limited(1000, used + index_len + shared_len, far_deadline()),
    )
    .unwrap();
    let mut tries = 0;
    let (from, to) = (shared.clone(), away.clone());
    view::BEFORE_COPY.set(Some(Box::new(move |path: &Path| {
        if path.file_name() == Some("index".as_ref()) {
            tries += 1;
            match tries {
                1 => fs::rename(&from, &to).unwrap(),
                _ => fs::rename(&to, &from).unwrap(),
            }
        }
    })));
    let private = TempDir::new("cluediff-test").unwrap();
    let read = read_index(&view, &git_dir, private.path());
    view::BEFORE_COPY.set(None);
    assert!(!read.unwrap().is_empty());
    assert!(
        !private.path().join("index-git").exists(),
        "sanity: a first try ran"
    );
    assert_eq!(view.bytes_used(), used + index_len + shared_len);
}

// --- Ignore rules from private copies (T062) -------------------------------

/// Sets the user's own git config and home folders that this thread's
/// comparisons see (see `ignore::TEST_USER`) until dropped. `home` is also
/// the folder the global config file is written in.
struct TestUser;

impl TestUser {
    /// A user whose global config is `config`, with `home` and
    /// `XDG_CONFIG_HOME` set as given.
    fn set(home: &Path, config: &str, xdg_config_home: Option<&Path>) -> Self {
        let global = home.join("global-config");
        write(&global, config);
        ignore::TEST_USER.set(Some(ignore::TestUser {
            // As git reads a path (not `\\?\C:\…` on Windows).
            global_config: PathBuf::from(git_path(&global)),
            home: Some(home.as_os_str().to_owned()),
            xdg_config_home: xdg_config_home.map(|p| p.as_os_str().to_owned()),
        }));
        Self
    }

    /// A user with no ignore rules of their own.
    fn without_rules(s: &Sample) -> Self {
        let home = s.repo.parent().unwrap().join("home");
        fs::create_dir_all(&home).unwrap();
        Self::set(&home, "", None)
    }
}

impl Drop for TestUser {
    fn drop(&mut self) {
        ignore::TEST_USER.set(None);
    }
}

/// The paths a comparison of `main` with `worktree` shows as new, and what
/// git lists: its untracked files (`ls-files --others --exclude-standard`,
/// without the user's own excludes file, as with [`TestUser::without_rules`])
/// plus the files staged since `main`.
fn new_paths_and_git(s: &Sample, worktree: &Path) -> (Vec<String>, Vec<String>) {
    let c = compare(&s.repo, &rev("main"), &wt(worktree)).unwrap();
    let mut added: Vec<String> = c
        .files()
        .iter()
        .filter(|f| matches!(f.kind, ChangeKind::Added | ChangeKind::Renamed))
        .map(|f| label(&f.path))
        .collect();
    added.sort();
    let listed = setup_git(
        worktree,
        &[
            "-c",
            "core.excludesFile=",
            "ls-files",
            "--others",
            "--exclude-standard",
        ],
    );
    let mut expected: Vec<String> = listed
        .lines()
        .chain(
            setup_git(
                worktree,
                &["diff", "--cached", "--name-only", "--diff-filter=A", "main"],
            )
            .lines(),
        )
        .map(str::to_owned)
        .collect();
    expected.sort();
    (added, expected)
}

/// Git asks about ignore rules only in ClueDiff's private folder: never in
/// the worktree, whose `.gitignore` files it would open by path.
#[test]
fn check_ignore_never_runs_in_the_worktree() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join("sub/.gitignore"), "*.tmp\n");
    write(&s.agent.join("sub/new.txt"), "new\n");
    write(&s.agent.join("sub/x.tmp"), "ignored\n");
    GIT_CALLS.set(Some(Vec::new()));
    let listed = summary(
        compare(&s.repo, &rev("main"), &wt(&s.agent))
            .unwrap()
            .files(),
    );
    let calls = GIT_CALLS.take().unwrap();
    assert!(
        listed.contains(&"Added sub/new.txt".to_owned()),
        "{listed:?}"
    );
    assert!(!listed.iter().any(|l| l.contains("x.tmp")), "{listed:?}");
    let private = private_dir().unwrap();
    let checks: Vec<_> = calls
        .iter()
        .filter(|c| c.args.iter().any(|a| a == "check-ignore"))
        .collect();
    assert!(!checks.is_empty(), "no check-ignore call recorded");
    for call in checks {
        assert!(call.dir.starts_with(&private), "{call:?}");
        assert!(!call.dir.starts_with(&s.agent), "{call:?}");
        let excludes = call
            .args
            .iter()
            .find_map(|a| a.to_str()?.strip_prefix("core.excludesFile="))
            .expect("the excludes file is named");
        assert!(Path::new(excludes).starts_with(&private), "{call:?}");
    }
}

/// A folder swapped for a symlink after ClueDiff read its `.gitignore`
/// never leads git to the `.gitignore` it now points to: git reads the
/// private copy, and the comparison still works (asked in the worktree,
/// git would stop: the path is behind a symlink).
#[cfg(unix)]
#[test]
fn a_folder_swapped_for_a_symlink_never_leads_git_outside() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    let outside = s.repo.parent().unwrap().join("outside");
    fs::create_dir(&outside).unwrap();
    let trap = Tripwire::new(outside.join(".gitignore"));
    write(&s.agent.join("sub/.gitignore"), "!keep.log\n");
    write(&s.agent.join("sub/keep.log"), "kept\n");

    // The trap works: git that opens it is seen. (Plain git refuses a path
    // behind a symlink before it reads rules, so the attack is a race
    // between that check and its open, which a test can't time.)
    run_sanity(plain_git(&s.agent).args([
        "-c",
        &format!("core.excludesFile={}", trap.text()),
        "check-ignore",
        "--no-index",
        "x",
    ]));
    assert!(trap.opened(), "sanity: git opening the file is seen");
    let trap = trap.rearm();

    // Swapped once ClueDiff has listed `sub` and read its rules, just
    // before git is asked about its entries.
    let (agent, swapped) = (s.agent.clone(), outside.clone());
    ignore::BEFORE_CHECK.set(Some(Box::new(move |paths: &[Vec<u8>]| {
        if paths.iter().any(|p| p.starts_with(b"sub/")) && !agent.join("sub-real").exists() {
            fs::rename(agent.join("sub"), agent.join("sub-real")).unwrap();
            std::os::unix::fs::symlink(&swapped, agent.join("sub")).unwrap();
        }
    })));
    let result = compare(&s.repo, &rev("main"), &wt(&s.agent));
    ignore::BEFORE_CHECK.set(None);
    assert!(s.agent.join("sub-real").exists(), "the swap happened");
    assert!(
        trap.untouched(),
        "git read the .gitignore outside the worktree"
    );
    // The comparison still works; files behind the swapped folder are
    // never read (see `never_follows_a_folder_swapped_for_a_symlink`).
    let listed = summary(result.unwrap().files());
    assert!(!listed.iter().any(|l| l.contains("sub/")), "{listed:?}");
}

/// A FIFO named `.gitignore` fails the comparison at once, without being
/// opened: git would wait on it until its deadline.
#[cfg(unix)]
#[test]
fn a_fifo_gitignore_fails_at_once() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join("sub/new.txt"), "new\n");
    let trap = Tripwire::new(s.agent.join("sub/.gitignore"));
    let started = Instant::now();
    let err = compare(&s.repo, &rev("main"), &wt(&s.agent))
        .err()
        .expect("a FIFO .gitignore is refused");
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "took {:?}",
        started.elapsed()
    );
    assert!(err.contains("not a regular file"), "{err}");
    assert!(trap.untouched(), "the FIFO was opened");
}

/// A `.gitignore` with more than one name can be a file outside the
/// worktree: it fails the comparison instead of being read.
#[test]
fn a_hard_linked_gitignore_is_never_read() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    let outside = s.repo.parent().unwrap().join("outside-rules");
    write(&outside, "*\n");
    fs::create_dir(s.agent.join("sub")).unwrap();
    fs::hard_link(&outside, s.agent.join("sub/.gitignore")).unwrap();
    let err = compare(&s.repo, &rev("main"), &wt(&s.agent))
        .err()
        .expect("a hard-linked .gitignore is refused");
    assert!(err.contains("more than one name"), "{err}");
}

/// A `.gitignore` that is a symlink gives no rules, as with git (which
/// warns): its negation doesn't apply, and the listing still matches git's.
#[cfg(unix)]
#[test]
fn a_symlinked_gitignore_gives_no_rules() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join("rules"), "!keep.log\n");
    write(&s.agent.join("sub/keep.log"), "kept\n");
    write(&s.agent.join("sub/new.txt"), "new\n");
    std::os::unix::fs::symlink("../rules", s.agent.join("sub/.gitignore")).unwrap();
    let (added, expected) = new_paths_and_git(&s, &s.agent);
    assert_eq!(added, expected);
    assert!(!added.contains(&"sub/keep.log".to_owned()), "{added:?}");
    assert!(added.contains(&"sub/.gitignore".to_owned()), "{added:?}");
}

/// The sample's main worktree as a sparse checkout whose `sub/.gitignore`
/// (`!keep.log`, against the top's `*.log`) is only in the index, with
/// untracked `sub/keep.log` and `sub/other.log`. Returns the blob id of
/// `sub/.gitignore`.
fn sparse_only_gitignore(s: &Sample) -> String {
    write(&s.repo.join("sub/.gitignore"), "!keep.log\n");
    write(&s.repo.join("sub/t.txt"), "tracked\n");
    setup_git(&s.repo, &["add", "sub"]);
    setup_git(&s.repo, &["commit", "-q", "-m", "sub"]);
    setup_git(
        &s.repo,
        &[
            "sparse-checkout",
            "set",
            "--no-cone",
            "/*",
            "!/sub/.gitignore",
        ],
    );
    assert!(
        !s.repo.join("sub/.gitignore").exists() && s.repo.join("sub/t.txt").exists(),
        "setup: only sub/.gitignore left the disk"
    );
    write(&s.repo.join("sub/keep.log"), "kept\n");
    write(&s.repo.join("sub/other.log"), "ignored\n");
    setup_git(&s.repo, &["rev-parse", "HEAD:sub/.gitignore"])
}

/// In a sparse checkout, a folder's `.gitignore` that is only in the index
/// applies, as git reads it from there: its negation lists `sub/keep.log`.
#[test]
fn a_sparse_only_gitignore_applies() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    sparse_only_gitignore(&s);
    let (added, expected) = new_paths_and_git(&s, &s.repo);
    assert_eq!(added, expected);
    assert_eq!(added, ["sub/keep.log"]);
}

/// The index's copy of a sparse `.gitignore` is hashed again: other bytes
/// stored under its id (a loose object file swapped for another's) fail the
/// comparison instead of giving other rules.
#[test]
fn a_sparse_gitignore_with_other_content_fails() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    let oid = sparse_only_gitignore(&s);
    let other = setup_git_stdin(&s.repo, &["hash-object", "-w", "--stdin"], &[], b"*\n");
    let objects = s.repo.join(".git/objects");
    let loose = |id: &str| objects.join(&id[..2]).join(&id[2..]);
    assert!(loose(&oid).exists(), "setup: the blob is a loose object");
    // Git writes object files read-only, which Windows won't delete.
    #[cfg(windows)]
    {
        let mut permissions = fs::metadata(loose(&oid)).unwrap().permissions();
        permissions.set_readonly(false);
        fs::set_permissions(loose(&oid), permissions).unwrap();
    }
    fs::remove_file(loose(&oid)).unwrap();
    fs::copy(loose(&other), loose(&oid)).unwrap();
    let err = compare(&s.repo, &rev("main"), &wt(&s.repo))
        .err()
        .expect("other content under the blob's id is refused");
    assert!(err.contains("the index's copy can't be read"), "{err}");
}

/// The user's own `core.excludesFile` (global config) applies, read
/// through a symlink (dotfile managers link it); git's default file
/// (`$XDG_CONFIG_HOME/git/ignore`, else `~/.config/git/ignore`) too.
#[test]
fn the_users_own_excludes_file_applies() {
    let s = sample();
    let home = s.repo.parent().unwrap().join("home");
    write(&s.agent.join("global.txt"), "x\n");
    write(&s.agent.join("xdg.txt"), "x\n");
    write(&s.agent.join("home.txt"), "x\n");
    let listed = |user: TestUser| {
        let files = summary(
            compare(&s.repo, &rev("main"), &wt(&s.agent))
                .unwrap()
                .files(),
        );
        drop(user);
        ["global.txt", "xdg.txt", "home.txt"]
            .into_iter()
            .filter(|name| files.contains(&format!("Added {name}")))
            .collect::<Vec<_>>()
    };

    write(&home.join("dotfiles/ignore"), "global.txt\n");
    let named = home.join("named-ignore");
    #[cfg(unix)]
    std::os::unix::fs::symlink(home.join("dotfiles/ignore"), &named).unwrap();
    #[cfg(not(unix))]
    fs::copy(home.join("dotfiles/ignore"), &named).unwrap();
    let config = format!("[core]\n\texcludesFile = {}\n", git_path(&named));
    assert_eq!(
        listed(TestUser::set(&home, &config, None)),
        ["xdg.txt", "home.txt"]
    );

    let xdg = home.join("xdg");
    write(&xdg.join("git/ignore"), "xdg.txt\n");
    assert_eq!(
        listed(TestUser::set(&home, "", Some(&xdg))),
        ["global.txt", "home.txt"]
    );

    write(&home.join(".config/git/ignore"), "home.txt\n");
    assert_eq!(
        listed(TestUser::set(&home, "", None)),
        ["global.txt", "xdg.txt"]
    );
    // An empty setting turns the default file off, as with git.
    let empty = "[core]\n\texcludesFile =\n";
    assert_eq!(
        listed(TestUser::set(&home, empty, None)),
        ["global.txt", "xdg.txt", "home.txt"]
    );
}

/// The user's excludes file is opened without blocking: a FIFO there fails
/// the comparison at once.
#[cfg(unix)]
#[test]
fn a_fifo_as_the_users_excludes_file_fails_at_once() {
    let s = sample();
    let home = s.repo.parent().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    mkfifo(&home.join("ignore"));
    let config = format!(
        "[core]\n\texcludesFile = {}\n",
        git_path(&home.join("ignore"))
    );
    let _user = TestUser::set(&home, &config, None);
    let started = Instant::now();
    let err = compare(&s.repo, &rev("main"), &wt(&s.agent))
        .err()
        .expect("a FIFO excludes file is refused");
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "took {:?}",
        started.elapsed()
    );
    assert!(err.contains("not a regular file"), "{err}");
}

/// On a disk that ignores letter case, git's open of `.gitignore` finds
/// `.GitIgnore`, so its rules apply; the listing matches git's either way.
#[test]
fn a_gitignore_in_another_case_counts_where_git_finds_it() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join("sub/.GitIgnore"), "!keep.log\n");
    write(&s.agent.join("sub/keep.log"), "kept\n");
    let case_blind = s.agent.join("sub/.gitignore").exists();
    let (added, expected) = new_paths_and_git(&s, &s.agent);
    assert_eq!(added, expected);
    assert_eq!(
        added.contains(&"sub/keep.log".to_owned()),
        case_blind,
        "{added:?}"
    );
}

/// A user excludes file inside the compared worktree is read like any of
/// its files: never through a symlink (the agent controls it), while a
/// regular one applies. A relative path is relative to the worktree's top,
/// with or without `./`, and one ending in `/` names no file, as with git.
#[cfg(unix)]
#[test]
fn the_users_excludes_file_in_the_worktree_is_read_safely() {
    let s = sample();
    let home = s.repo.parent().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    write(&s.agent.join("rules"), "global.txt\n");
    write(&s.agent.join("global.txt"), "x\n");
    let outside = s.repo.parent().unwrap().join("outside-rules");
    write(&outside, "global.txt\n");
    std::os::unix::fs::symlink(&outside, s.agent.join("linked")).unwrap();
    // Whether `global.txt` is listed, and what git (reading this config)
    // says when `parity` is set.
    let listed = |value: &str, parity: bool| {
        let config = format!("[core]\n\texcludesFile = {value}\n");
        let user = TestUser::set(&home, &config, None);
        let files = summary(
            compare(&s.repo, &rev("main"), &wt(&s.agent))
                .unwrap()
                .files(),
        );
        drop(user);
        let shown = files.contains(&"Added global.txt".to_owned());
        if parity {
            let global = git_path(&home.join("global-config"));
            let git = setup_git_env(
                &s.agent,
                &["ls-files", "--others", "--exclude-standard"],
                &[("GIT_CONFIG_GLOBAL", &global), ("HOME", &git_path(&home))],
            );
            assert_eq!(git.lines().any(|l| l == "global.txt"), shown, "{value}");
        }
        shown
    };
    let inside = git_path(&s.agent.join("rules"));
    assert!(!listed(&inside, true), "a regular file inside applies");
    assert!(!listed("rules", true), "relative to the worktree's top");
    assert!(!listed("./rules", true), "with a leading ./");
    assert!(listed("rules/", true), "a folder path names no file");
    // Git follows the link; ClueDiff doesn't, inside the compared worktree.
    assert!(listed(&git_path(&s.agent.join("linked")), false));
    assert!(listed("linked", false));
    // Also when the worktree is spelled another way: through a symlink of
    // the user's to it, or in another letter case where the disk ignores it.
    let alias = home.join("worktree-link");
    std::os::unix::fs::symlink(&s.agent, &alias).unwrap();
    assert!(!listed(&git_path(&alias.join("rules")), false));
    assert!(listed(&git_path(&alias.join("linked")), false));
    let upper = s.agent.with_file_name("AGENT");
    if upper.join("rules").exists() {
        assert!(listed(&git_path(&upper.join("linked")), false));
    }
}

/// On Windows, a user excludes path ending in `\` names a folder, as with
/// `/`: no rules, as with git; one ending in `\.` or `/.` names the file
/// before it (Windows drops that part). A worktree path spelled `C:/…` (not
/// the canonical `\\?\C:\…`) is read from the worktree.
#[cfg(windows)]
#[test]
fn windows_excludes_paths_match_git() {
    let s = sample();
    let home = s.repo.parent().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    write(&s.agent.join("rules"), "global.txt\n");
    write(&s.agent.join("global.txt"), "x\n");
    let listed = |value: &str| {
        // A backslash is escaped in a config file.
        let config = format!("[core]\n\texcludesFile = {}\n", value.replace('\\', "\\\\"));
        let user = TestUser::set(&home, &config, None);
        let files = summary(
            compare(&s.repo, &rev("main"), &wt(&s.agent))
                .unwrap()
                .files(),
        );
        drop(user);
        let shown = files.contains(&"Added global.txt".to_owned());
        let global = git_path(&home.join("global-config"));
        let git = setup_git_env(
            &s.agent,
            &["ls-files", "--others", "--exclude-standard"],
            &[("GIT_CONFIG_GLOBAL", &global), ("HOME", &git_path(&home))],
        );
        assert_eq!(git.lines().any(|l| l == "global.txt"), shown, "{value}");
        shown
    };
    assert!(!listed("rules"));
    assert!(listed("rules\\"));
    // Windows drops a final `.` part: this is `rules`.
    assert!(!listed("rules\\."));
    assert!(!listed("rules/."));
    assert!(!listed(&git_path(&s.agent.join("rules"))));
}

/// On Windows, an untracked name the system opens as another file
/// (`notes.txt.` opens `notes.txt`) is left out, as before: it doesn't fail
/// the comparison either.
#[cfg(windows)]
#[test]
fn windows_names_the_mirror_cant_hold_are_skipped() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    // `s.agent` is canonical (`\\?\C:\…`): the trailing dot is kept.
    fs::write(s.agent.join("notes.txt."), "x\n").unwrap();
    fs::create_dir(s.agent.join("folder.")).unwrap();
    fs::write(s.agent.join("folder.").join("f.txt"), "x\n").unwrap();
    let listed = summary(
        compare(&s.repo, &rev("main"), &wt(&s.agent))
            .unwrap()
            .files(),
    );
    assert!(
        !listed.iter().any(|l| l.contains("notes.txt")),
        "{listed:?}"
    );
}

/// A file asked about that lands on a folder of the mirror (`BUILD` next to
/// a folder `build`, mirrored on a disk that ignores letter case) fails the
/// comparison: git would take it for the folder, and a rule for folders
/// only would hide it.
#[test]
fn a_file_on_a_mirror_folder_is_refused() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    let (repo, view) = open(&s.repo).unwrap();
    let private = TempDir::new_in(&private_dir().unwrap(), "test").unwrap();
    let mut disk = OpenWorktree::open(&s.repo).unwrap();
    let mut rules =
        ignore::Rules::new(&view, &repo.settings, &mut disk, &[], private.path()).unwrap();
    rules.add_folder(b"build").unwrap();
    rules.check_file(b"other").unwrap();
    let err = rules.check_file(b"build").unwrap_err();
    assert!(err.contains("differs only in letter case"), "{err}");
    let err = rules.add_folder(b"build").unwrap_err();
    assert!(err.contains("differs only in letter case"), "{err}");
}

/// What `git status --porcelain --ignored` lists as ignored in `worktree`
/// (without the user's own excludes file, as with
/// [`TestUser::without_rules`]), sorted.
fn git_status_ignored(worktree: &Path) -> Vec<String> {
    let out = setup_git(
        worktree,
        &[
            "-c",
            "core.excludesFile=",
            "status",
            "--porcelain",
            "--ignored",
            "-z",
        ],
    );
    let mut ignored: Vec<String> = out
        .split('\0')
        .filter_map(|line| line.strip_prefix("!! "))
        .map(str::to_owned)
        .collect();
    ignored.sort();
    ignored
}

/// [`compare`] with the worktree sides' ignored names.
fn compare_naming_ignored(repo: &Path, a: &Side, b: &Side) -> Result<Comparison, String> {
    compare_with(
        repo,
        a,
        b,
        Options {
            ignored_names: true,
            ..Options::default()
        },
    )
}

/// A worktree side names its ignored files and folders as `git status
/// --ignored` does: an ignored folder in one line, and an untracked folder
/// that holds only ignored entries (empty folders and FIFOs don't count)
/// in one line too; one with a file that isn't ignored, or a nested
/// repository, shows its ignored entries one by one, and so does a folder
/// an ignore rule matches that holds tracked files (nothing for one that
/// holds only tracked files). A revision side has none.
#[cfg(unix)]
#[test]
fn ignored_names_match_git_status() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(
        &s.agent.join(".gitignore"),
        "*.log\nnode_modules/\n.env\nbuild/\nruled/\nstaged/\n",
    );
    write(&s.agent.join(".env"), "SECRET=1\n");
    // Folders a rule matches, holding tracked files: with ignored entries
    // (a file, a folder holding tracked files, an untracked folder), and
    // with none.
    write(&s.agent.join("ruled/keep.txt"), "keep\n");
    write(&s.agent.join("ruled/sub/keep.txt"), "keep\n");
    write(&s.agent.join("staged/only.txt"), "only\n");
    setup_git(
        &s.agent,
        &[
            "add",
            "-f",
            "ruled/keep.txt",
            "ruled/sub/keep.txt",
            "staged/only.txt",
        ],
    );
    write(&s.agent.join("ruled/cache.bin"), "c\n");
    write(&s.agent.join("ruled/sub/cache.bin"), "c\n");
    write(&s.agent.join("ruled/newdir/x"), "x\n");
    // An ignored folder, with an ignored folder in it.
    write(&s.agent.join("node_modules/a/build/x.js"), "x\n");
    // Untracked folders holding only ignored entries.
    write(&s.agent.join("logs/a.log"), "a\n");
    write(&s.agent.join("logs/b.log"), "b\n");
    fs::create_dir_all(s.agent.join("logs/empty")).unwrap();
    write(&s.agent.join("deep/er/node_modules/m.js"), "m\n");
    write(&s.agent.join("pipes/a.log"), "a\n");
    mkfifo(&s.agent.join("pipes/pipe"));
    write(&s.agent.join("only/build/out.o"), "o\n");
    // Untracked folders that also hold something that counts.
    write(&s.agent.join("mixed/ok.txt"), "ok\n");
    write(&s.agent.join("mixed/deep/z.log"), "z\n");
    setup_git(&s.agent, &["init", "-q", "nested/repo"]);
    write(&s.agent.join("nested/a.log"), "a\n");
    // A folder with a tracked file: its ignored files one by one.
    write(&s.agent.join("tracked/kept.txt"), "kept\n");
    setup_git(&s.agent, &["add", "tracked/kept.txt"]);
    write(&s.agent.join("tracked/b.log"), "b\n");
    // An ignored symlink, and an empty untracked folder (not listed).
    std::os::unix::fs::symlink("nowhere", s.agent.join("link.log")).unwrap();
    fs::create_dir_all(s.agent.join("empty")).unwrap();

    let mut c = compare_naming_ignored(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let listed = summary(c.files());
    let ignored = c.take_ignored_files();
    assert_eq!(ignored.a, Vec::<String>::new());
    assert_eq!(ignored.b, git_status_ignored(&s.agent));
    for expected in [
        ".env",
        "deep/",
        "link.log",
        "logs/",
        "mixed/deep/",
        "nested/a.log",
        "node_modules/",
        "only/",
        "pipes/",
        "ruled/cache.bin",
        "ruled/newdir/",
        "ruled/sub/cache.bin",
        "tracked/b.log",
    ] {
        assert!(ignored.b.contains(&expected.to_owned()), "{ignored:?}");
    }
    assert!(
        !ignored.b.iter().any(|n| n.starts_with("staged")),
        "{ignored:?}"
    );
    // The tracked files below a ruled folder are compared; nothing ignored is.
    for expected in [
        "Added ruled/keep.txt",
        "Added ruled/sub/keep.txt",
        "Added staged/only.txt",
    ] {
        assert!(listed.contains(&expected.to_owned()), "{listed:?}");
    }
    for left_out in ["cache.bin", "newdir"] {
        assert!(!listed.iter().any(|l| l.contains(left_out)), "{listed:?}");
    }
    // Both sides worktrees: each has its own.
    let mut c = compare_naming_ignored(&s.repo, &wt(&s.repo), &wt(&s.agent)).unwrap();
    let both = c.take_ignored_files();
    assert_eq!(both.a, git_status_ignored(&s.repo));
    assert_eq!(both.b, ignored.b);
}

/// Ignored files and folders are named, never read: here no one may read
/// them, and the comparison still works. They are not in the list, so
/// their content can't be asked for. The same holds below a folder a rule
/// matches that holds tracked files, which is listed for names.
#[cfg(unix)]
#[test]
fn ignored_files_are_named_never_read() {
    use std::os::unix::fs::PermissionsExt;
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(
        &s.agent.join(".gitignore"),
        "*.log\n.env\nsecrets/\nruled/\n",
    );
    write(&s.agent.join(".env"), "SECRET=1\n");
    write(&s.agent.join("secrets/key.pem"), "key\n");
    write(&s.agent.join("logs/a.log"), "a\n");
    write(&s.agent.join("new.txt"), "new\n");
    write(&s.agent.join("ruled/keep.txt"), "keep\n");
    setup_git(&s.agent, &["add", "-f", "ruled/keep.txt"]);
    write(&s.agent.join("ruled/token"), "token\n");
    write(&s.agent.join("ruled/inner/x"), "x\n");
    let locked = [
        s.agent.join(".env"),
        s.agent.join("secrets"),
        s.agent.join("logs/a.log"),
        s.agent.join("ruled/token"),
        s.agent.join("ruled/inner"),
    ];
    for path in &locked {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    }
    let readable = fs::File::open(s.agent.join(".env")).is_ok();
    // Positive control: the same lock on a file that isn't ignored fails
    // the comparison, so a read of an ignored one would too.
    write(&s.agent.join("control.txt"), "control\n");
    fs::set_permissions(
        s.agent.join("control.txt"),
        fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    let control = compare_naming_ignored(&s.repo, &rev("main"), &wt(&s.agent));
    fs::remove_file(s.agent.join("control.txt")).unwrap();
    let result = compare_naming_ignored(&s.repo, &rev("main"), &wt(&s.agent));
    for path in &locked {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    if readable {
        eprintln!("running as root: every file can be read, nothing to check");
        return;
    }
    assert!(control.is_err(), "control: {:?}", control.map(|_| ()));
    let mut c = result.unwrap();
    // `secret.log` comes from the sample.
    assert_eq!(
        c.take_ignored_files().b,
        [
            ".env",
            "logs/",
            "ruled/inner/",
            "ruled/token",
            "secret.log",
            "secrets/"
        ]
    );
    let listed = summary(c.files());
    for expected in ["Added new.txt", "Added ruled/keep.txt"] {
        assert!(listed.contains(&expected.to_owned()), "{listed:?}");
    }
    for name in [".env", "secrets", "a.log", "token", "inner"] {
        assert!(!listed.iter().any(|l| l.contains(name)), "{listed:?}");
    }
    for name in [
        ".env",
        "secrets/key.pem",
        "logs/a.log",
        "ruled/token",
        "ruled/inner/x",
    ] {
        let err = c.file_contents_at(name, None).unwrap_err();
        assert!(err.contains("is not a changed file"), "{name}: {err}");
    }
}

/// Folders collapse only when everything that counts below them is
/// ignored, and only the outermost is named.
#[test]
fn ignored_folders_collapse_to_the_outermost() {
    let paths =
        |list: &[&str]| -> Vec<Vec<u8>> { list.iter().map(|p| p.as_bytes().to_vec()).collect() };
    let kept = paths(&["b/ok.txt", "n/repo"]);
    let listed = collapse_ignored(
        paths(&[
            "a/x/1.log",
            "a/2.log",
            "b/c/3.log",
            "n/4.log",
            "t/5.log",
            "top.log",
        ]),
        paths(&["a/y/node_modules", "b/node_modules"]),
        &paths(&["a", "a/x", "a/y", "b", "b/c", "n", "empty"]),
        kept.iter(),
    );
    let listed: Vec<String> = listed.iter().map(|p| label(p)).collect();
    assert_eq!(
        listed,
        [
            "a/",
            "b/c/",
            "b/node_modules/",
            "n/4.log",
            "t/5.log",
            "top.log"
        ]
    );
}

/// Off by default: a comparison collects no ignored names, and naming them
/// changes nothing else.
#[test]
fn ignored_names_are_collected_only_when_asked() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join(".gitignore"), "*.log\nnode_modules/\n");
    write(&s.agent.join("node_modules/m.js"), "m\n");
    let mut off = compare(&s.repo, &wt(&s.repo), &wt(&s.agent)).unwrap();
    let mut on = compare_naming_ignored(&s.repo, &wt(&s.repo), &wt(&s.agent)).unwrap();
    assert_eq!(off.files(), on.files());
    for side in [&off.a, &off.b] {
        assert!(side.ignored.is_empty(), "{:?}", side.ignored);
    }
    assert_eq!(off.take_ignored_files(), PerSide::default());
    assert_eq!(on.take_ignored_files().b, ["node_modules/", "secret.log"]);
    // Taken out: the comparison kept for its previews no longer holds them.
    assert!(on.b.ignored.is_empty());
    assert_eq!(off.ignored_cut_short(), IgnoredCutShort::default());
    assert_eq!(on.ignored_cut_short(), IgnoredCutShort::default());
}

/// [`compare`] with the worktree sides' ignored names, within `limits`.
fn compare_naming_ignored_within(
    repo: &Path,
    a: &Side,
    b: &Side,
    limits: IgnoredLimits,
) -> Result<Comparison, String> {
    compare_with(
        repo,
        a,
        b,
        Options {
            ignored_names: true,
            ignored_limits: limits,
        },
    )
}

/// The labels kept are the first ones, within both the name and the byte
/// limit; a list that fits exactly isn't cut short.
#[test]
fn ignored_labels_keep_the_first_names_within_both_limits() {
    let paths: Vec<Vec<u8>> = vec![b"ab".to_vec(), b"cd/".to_vec(), b"e\xff".to_vec()];
    let within = |names, bytes| {
        ignored_labels(
            &paths,
            IgnoredLimits {
                found: 0,
                names,
                bytes,
            },
        )
    };
    let all: Vec<String> = vec!["ab".into(), "cd/".into(), "e\\xFF".into()];
    // Exactly enough room: 3 names, 2 + 3 + 5 label bytes.
    assert_eq!(within(3, 10), (all.clone(), false));
    assert_eq!(within(10, 100), (all.clone(), false));
    // The name limit.
    assert_eq!(within(2, 100), (all[..2].to_vec(), true));
    assert_eq!(within(0, 100), (Vec::new(), true));
    // The byte limit counts the label (`\xFF` is 4 bytes), not the path.
    assert_eq!(within(10, 9), (all[..2].to_vec(), true));
    assert_eq!(within(10, 4), (all[..1].to_vec(), true));
    // Nothing to cut.
    assert_eq!(
        ignored_labels(&[], IgnoredLimits::default()),
        (Vec::new(), false)
    );
}

/// Past the name limit, a side keeps its first names in git's order and
/// says it was cut short; the files compared don't change.
#[test]
fn ignored_names_are_cut_short_at_the_name_limit() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join(".gitignore"), "*.log\nnode_modules/\n");
    write(&s.agent.join("node_modules/m.js"), "m\n");
    write(&s.agent.join("a.log"), "a\n");
    let full = compare_naming_ignored(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let names = |names| IgnoredLimits {
        names,
        ..IgnoredLimits::default()
    };
    let mut cut =
        compare_naming_ignored_within(&s.repo, &rev("main"), &wt(&s.agent), names(2)).unwrap();
    assert_eq!(cut.files(), full.files());
    assert_eq!(cut.take_ignored_files().b, ["a.log", "node_modules/"]);
    assert_eq!(cut.ignored_cut_short().b, Some(CutShort::Limit));
    assert_eq!(cut.ignored_cut_short().a, None);
    // Exactly at the limit: not cut short.
    let mut fits =
        compare_naming_ignored_within(&s.repo, &rev("main"), &wt(&s.agent), names(3)).unwrap();
    assert_eq!(
        fits.take_ignored_files().b,
        ["a.log", "node_modules/", "secret.log"]
    );
    assert_eq!(fits.ignored_cut_short(), IgnoredCutShort::default());
}

/// The byte limit cuts a side short too, and each worktree side has its
/// own limits and its own flag.
#[test]
fn ignored_names_are_cut_short_at_the_byte_limit_per_side() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join(".gitignore"), "*.log\n");
    write(&s.agent.join("a-long-name.log"), "a\n");
    let limits = IgnoredLimits {
        // "a-long-name.log" (15 bytes) fits, "secret.log" (10 more) doesn't.
        bytes: 20,
        ..IgnoredLimits::default()
    };
    let mut c =
        compare_naming_ignored_within(&s.repo, &wt(&s.repo), &wt(&s.agent), limits).unwrap();
    let names = c.take_ignored_files();
    assert_eq!(names.b, ["a-long-name.log"]);
    assert_eq!(c.ignored_cut_short().b, Some(CutShort::Limit));
    // A's own names fit in its own 20 bytes.
    assert!(
        names.a.iter().map(String::len).sum::<usize>() <= 20,
        "{:?}",
        names.a
    );
}

/// The walk through an ignored folder that holds tracked files (done only
/// for names) stops at its limit of entries visited, tracked ones
/// included, and says the list wasn't fully listed; the tracked files
/// there are still compared.
#[test]
fn the_walk_for_ignored_names_stops_at_its_limit() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join(".gitignore"), "*.log\nbuild/\n");
    write(&s.agent.join("build/keep.txt"), "keep\n");
    setup_git(&s.agent, &["add", "-f", "build/keep.txt"]);
    for n in 0..5 {
        write(&s.agent.join(format!("build/out{n}.o")), "o\n");
    }
    write(&s.agent.join("build/sub/x.o"), "x\n");
    let found = |found| IgnoredLimits {
        found,
        ..IgnoredLimits::default()
    };
    let mut all =
        compare_naming_ignored_within(&s.repo, &rev("main"), &wt(&s.agent), found(100)).unwrap();
    let every = all.take_ignored_files().b;
    for name in ["build/out0.o", "build/out4.o", "build/sub/", "secret.log"] {
        assert!(every.contains(&name.to_owned()), "{every:?}");
    }
    assert_eq!(all.ignored_cut_short(), IgnoredCutShort::default());

    // `secret.log` (main walk: no limit), then build's entries in order:
    // `keep.txt` (tracked) counts too, so 3 visits keep 2 names.
    let mut cut =
        compare_naming_ignored_within(&s.repo, &rev("main"), &wt(&s.agent), found(3)).unwrap();
    assert_eq!(cut.files(), all.files());
    assert!(
        summary(cut.files()).contains(&"Added build/keep.txt".to_owned()),
        "{:?}",
        summary(cut.files())
    );
    assert_eq!(
        cut.take_ignored_files().b,
        ["build/out0.o", "build/out1.o", "secret.log"]
    );
    assert_eq!(cut.ignored_cut_short().b, Some(CutShort::Walk));
    // A walk cut wins over the name limit: the names kept aren't the first.
    let limits = IgnoredLimits {
        found: 3,
        names: 1,
        ..IgnoredLimits::default()
    };
    let both = compare_naming_ignored_within(&s.repo, &rev("main"), &wt(&s.agent), limits).unwrap();
    assert_eq!(both.ignored_cut_short().b, Some(CutShort::Walk));
}

/// With no visit left, the extra walk doesn't read the next folder it
/// queued: the list is cut short even when that folder turns out empty
/// (here a tracked file's folder, the file deleted on disk).
#[test]
fn the_walk_for_ignored_names_reads_no_folder_past_its_limit() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join(".gitignore"), "*.log\nbuild/\n");
    write(&s.agent.join("build/sub/keep.txt"), "keep\n");
    setup_git(&s.agent, &["add", "-f", "build/sub/keep.txt"]);
    fs::remove_file(s.agent.join("build/sub/keep.txt")).unwrap();
    let found = |found| IgnoredLimits {
        found,
        ..IgnoredLimits::default()
    };
    // 2 visits: `build/sub` (queued), then `build/sub` is read: empty.
    let enough =
        compare_naming_ignored_within(&s.repo, &rev("main"), &wt(&s.agent), found(2)).unwrap();
    assert_eq!(enough.ignored_cut_short(), IgnoredCutShort::default());
    // 1 visit: used on `build/sub`, so `build/sub` isn't read.
    let cut =
        compare_naming_ignored_within(&s.repo, &rev("main"), &wt(&s.agent), found(1)).unwrap();
    assert_eq!(cut.ignored_cut_short().b, Some(CutShort::Walk));
    assert_eq!(summary(cut.files()), summary(enough.files()));
}

/// The main walk has no limit of entries: an untracked folder of more
/// ignored files than the extra walk's limit is still one name, and the
/// list isn't cut short.
#[test]
fn many_ignored_files_in_one_folder_stay_one_name() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    for n in 0..5 {
        write(&s.agent.join(format!("logs/{n}.log")), "l\n");
    }
    let limits = IgnoredLimits {
        found: 2,
        ..IgnoredLimits::default()
    };
    let mut c =
        compare_naming_ignored_within(&s.repo, &rev("main"), &wt(&s.agent), limits).unwrap();
    assert_eq!(c.take_ignored_files().b, ["logs/", "secret.log"]);
    assert_eq!(c.ignored_cut_short(), IgnoredCutShort::default());
}

/// Unlike git, a folder an ignore rule matches is named even when it holds
/// nothing that counts (empty, or only a FIFO), and makes an untracked
/// folder around it one name too: ClueDiff never looks inside it.
#[cfg(unix)]
#[test]
fn ignored_folders_are_named_without_looking_inside() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    write(&s.agent.join(".gitignore"), "*.log\ncache/\n");
    fs::create_dir_all(s.agent.join("wrap/cache")).unwrap();
    fs::create_dir_all(s.agent.join("cache")).unwrap();
    mkfifo(&s.agent.join("cache/pipe"));
    let mut c = compare_naming_ignored(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    assert_eq!(c.take_ignored_files().b, ["cache/", "secret.log", "wrap/"]);
    assert_eq!(git_status_ignored(&s.agent), ["secret.log"]);
}

/// A path ignored on one side can still be a change when the other side
/// tracks it: a deleted file, with the other side's content, and none from
/// the side where it is ignored (never read there).
#[test]
fn an_ignored_name_can_be_a_change_from_the_other_side() {
    let s = sample();
    let _user = TestUser::without_rules(&s);
    setup_git(&s.repo, &["checkout", "-q", "-b", "logged", "main"]);
    write(&s.repo.join("only.log"), "tracked here\n");
    setup_git(&s.repo, &["add", "-f", "only.log"]);
    setup_git(&s.repo, &["commit", "-q", "-m", "track only.log"]);
    setup_git(&s.repo, &["checkout", "-q", "main"]);
    write(&s.agent.join("only.log"), "ignored here\n");
    let mut c = compare_naming_ignored(&s.repo, &rev("logged"), &wt(&s.agent)).unwrap();
    assert!(
        c.take_ignored_files().b.contains(&"only.log".to_owned()),
        "named as ignored"
    );
    assert!(
        summary(c.files()).contains(&"Deleted only.log".to_owned()),
        "{:?}",
        summary(c.files())
    );
    let contents = c.file_contents_at("only.log", None).unwrap();
    assert_eq!(
        contents.old,
        FileContent::Text {
            text: "tracked here\n".into()
        }
    );
    assert_eq!(contents.new, FileContent::Missing);
}

// --- Browsing B's folders (T180, "All") -------------------------------------

use super::browse::{Limits, TREE_READS, entry_bytes, json_len};

/// Test shorthand: each entry of B's folder `dir` (UTF-8 path) as
/// "<kind> <path>", sorted; `None` when B has no such folder.
fn browse(c: &Comparison, dir: &str) -> Option<Vec<String>> {
    let listing = c.folder_entries(&[file_id(None, dir.as_bytes())]).unwrap();
    let [listing] = &listing[..] else {
        panic!("one listing per folder: {listing:?}");
    };
    assert!(!listing.cut_short, "{listing:?}");
    if listing.missing {
        return None;
    }
    let mut lines: Vec<String> = listing
        .entries
        .iter()
        .map(|e| format!("{:?} {}", e.kind, label(&e.path)))
        .collect();
    lines.sort();
    Some(lines)
}

/// Test shorthand: B's unchanged file at this UTF-8 path.
fn unchanged(c: &Comparison, path: &str) -> Result<FileContent, String> {
    c.unchanged_file(&file_id(None, path.as_bytes()))
}

/// A worktree on branch `browse` with folders: `src/lib/x.rs`, `src/y.rs`,
/// `docs/z.md` committed; then `src/y.rs` edited, `src/new.rs` untracked
/// and `src/secret.log` ignored.
fn browse_sample(s: &Sample) -> PathBuf {
    let dir = branch_worktree(s, "browse");
    write(&dir.join("src/lib/x.rs"), "x\n");
    write(&dir.join("src/y.rs"), "y\n");
    write(&dir.join("docs/z.md"), "z\n");
    commit_all(&dir, "folders");
    write(&dir.join("src/y.rs"), "y edited\n");
    write(&dir.join("src/new.rs"), "new\n");
    write(&dir.join("src/secret.log"), "ignored secret\n");
    dir
}

/// B's folders list their folders and unchanged files: never a changed
/// file (the list has it), never an ignored one (not in the snapshot).
#[test]
fn browses_bs_folders_with_unchanged_files_only() {
    let s = sample();
    let dir = browse_sample(&s);
    let c = compare(&s.repo, &rev("browse"), &wt(&dir)).unwrap();
    assert_eq!(
        summary(c.files()),
        ["Added src/new.rs", "Modified src/y.rs"]
    );
    let top = [
        "File .gitignore",
        "File a.txt",
        "File b.txt",
        "File img.bin",
        "File old.txt",
        "Folder docs",
        "Folder src",
    ];
    assert_eq!(browse(&c, ""), Some(top.map(String::from).into()));
    assert_eq!(browse(&c, "src"), Some(vec!["Folder src/lib".to_string()]));
    assert_eq!(
        browse(&c, "src/lib"),
        Some(vec!["File src/lib/x.rs".to_string()])
    );
    assert_eq!(browse(&c, "nope"), None);
    assert_eq!(browse(&c, "src/y.rs"), None, "a file is no folder");

    // Several folders in one call, in the order asked, a stale one too.
    let ids = ["docs", "gone", ""].map(|d| file_id(None, d.as_bytes()));
    let listings = c.folder_entries(&ids).unwrap();
    let shown: Vec<_> = listings
        .iter()
        .map(|l| (l.folder.as_str(), l.entries.len(), l.missing))
        .collect();
    assert_eq!(
        shown,
        [("docs", 1, false), ("gone", 0, true), ("", 7, false)]
    );

    assert_eq!(unchanged(&c, "src/lib/x.rs"), Ok(text("x\n")));
    assert_eq!(unchanged(&c, "docs/z.md"), Ok(text("z\n")));
    assert_eq!(unchanged(&c, "a.txt"), Ok(text("alpha\n")));
}

/// Only an unchanged file of B can be read: a changed one (it has its own
/// preview), an ignored one, a folder, a path B doesn't have, or an id
/// that isn't exactly one path's is refused.
#[test]
fn reads_only_bs_unchanged_files() {
    let s = sample();
    let dir = browse_sample(&s);
    let c = compare(&s.repo, &rev("browse"), &wt(&dir)).unwrap();
    for id in [
        file_id(None, b"src/y.rs"),       // modified
        file_id(None, b"src/new.rs"),     // added
        file_id(None, b"src/secret.log"), // ignored
        file_id(None, b"src"),            // a folder
        file_id(None, b"src/lib"),
        file_id(None, b"nope.txt"),
        file_id(None, b"src/lib/x.rs/more"),
        String::new(),                 // the top folder
        "src/lib/../y.rs".to_string(), // never resolved
        "./a.txt".to_string(),
        "src//y.rs".to_string(),
        "\\x61.txt".to_string(),             // "a.txt" written another way
        file_id(Some(b"old.txt"), b"a.txt"), // a rename's id
    ] {
        let err = c.unchanged_file(&id).unwrap_err();
        assert!(err.contains("not an unchanged file"), "{id:?}: {err}");
        // A refusal, not a temporary folder gone.
        assert!(!err.contains("press Refresh"), "{id:?}: {err}");
    }
    // The ignored file was never even listed.
    assert!(
        !browse(&c, "src")
            .unwrap()
            .iter()
            .any(|e| e.contains("secret"))
    );
}

/// A revision side B is browsed from the comparison's checked copy of its
/// trees: a tree planted in the repository under a folder's id later
/// changes nothing.
#[test]
fn a_planted_tree_cannot_change_a_browsed_folder() {
    let mut seen = Vec::new();
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        browse_sample(&s);
        let c = compare(&s.repo, &rev("browse"), &rev("browse")).unwrap();
        // Planted after the comparison: `src/lib` now reads as a tree with
        // only `forged.rs`.
        let lib = setup_git(&s.repo, &["rev-parse", "browse:src/lib"]);
        let forged = literal_tree(&s.repo, &[(b"forged.rs", &blob(&s.repo, "forged\n"))]);
        plant(&s.repo, &lib, &forged, how);
        let shown = setup_git(&s.repo, &["cat-file", "tree", &lib]);
        assert!(
            shown.contains("forged.rs"),
            "sanity: git reads the planted tree ({how:?})"
        );
        seen.push((how, browse(&c, "src/lib"), unchanged(&c, "src/lib/x.rs")));
    }
    let expected = |how| {
        (
            how,
            Some(vec!["File src/lib/x.rs".to_string()]),
            Ok(text("x\n")),
        )
    };
    assert_eq!(seen, [expected(Plant::Loose), expected(Plant::Packed)]);
}

/// A worktree compared with itself: nothing changed, every file is
/// browsed and read from the one snapshot.
#[test]
fn browses_a_worktree_compared_with_itself() {
    let s = sample();
    let dir = browse_sample(&s);
    let c = compare(&s.repo, &wt(&dir), &wt(&dir)).unwrap();
    assert!(c.files().is_empty());
    assert_eq!(
        browse(&c, "src"),
        Some(
            ["File src/new.rs", "File src/y.rs", "Folder src/lib"]
                .map(String::from)
                .into()
        )
    );
    assert_eq!(unchanged(&c, "src/y.rs"), Ok(text("y edited\n")));
    assert_eq!(unchanged(&c, "src/new.rs"), Ok(text("new\n")));
}

/// A symlink is an entry of its own: its content is its target, and a
/// path through it is no folder of B.
#[cfg(unix)]
#[test]
fn a_browsed_symlink_is_never_followed() {
    let s = sample();
    let dir = branch_worktree(&s, "links");
    let outside = s.tmp.path().join("outside");
    write(&outside.join("x.txt"), "outside\n");
    std::os::unix::fs::symlink(&outside, dir.join("link")).unwrap();
    commit_all(&dir, "a symlink to a folder outside");
    let c = compare(&s.repo, &rev("links"), &wt(&dir)).unwrap();
    assert!(c.files().is_empty());
    assert!(
        browse(&c, "")
            .unwrap()
            .contains(&"Symlink link".to_string())
    );
    assert_eq!(browse(&c, "link"), None);
    assert_eq!(unchanged(&c, "link"), Ok(text(&outside.to_string_lossy())));
    let err = unchanged(&c, "link/x.txt").unwrap_err();
    assert!(err.contains("not an unchanged file"), "{err}");
}

/// A name that isn't UTF-8 keeps an id of its own: browsed and read by it.
#[test]
fn browses_names_that_are_not_utf8() {
    let s = sample();
    commit_names(&s.repo, "main", "odd", &[], &[(b"dir/x\xFFy.txt", "odd\n")]);
    let odd = setup_git(&s.repo, &["rev-parse", "odd"]);
    commit_names(&s.repo, &odd, "odd2", &[], &[(b"other.txt", "other\n")]);
    let c = compare(&s.repo, &rev("odd"), &rev("odd2")).unwrap();
    let listing = c.folder_entries(&[file_id(None, b"dir")]).unwrap();
    let entry = &listing[0].entries[0];
    assert_eq!(entry.path, b"dir/x\xFFy.txt");
    let id = file_id(None, &entry.path);
    assert_eq!(id, "dir/x\\xFFy.txt");
    assert_eq!(c.unchanged_file(&id), Ok(text("odd\n")));
    // The label alone names another path: a real `\` and `xFF`.
    let err = c.unchanged_file("dir/x\\\\xFFy.txt").unwrap_err();
    assert!(err.contains("not an unchanged file"), "{err}");
}

/// Past its limits a listing keeps the first entries in git's order and
/// says it was cut short; a folder that doesn't fit what the folders
/// before it left of the call's limits waits for a later call, whole; too
/// many folders at once is an error.
#[test]
fn a_browsed_listing_is_cut_short_at_its_limits() {
    let s = sample();
    let dir = browse_sample(&s);
    let c = compare(&s.repo, &rev("browse"), &wt(&dir)).unwrap();
    let ids = ["", "docs"].map(|d| file_id(None, d.as_bytes()));
    let big = Limits {
        folders: 2,
        per_folder: 100,
        per_call: 100,
        bytes: usize::MAX,
        id_bytes: usize::MAX,
        read: usize::MAX,
    };
    let sizes = |ids: &[String], limits| {
        c.list_folders(ids, limits)
            .unwrap()
            .iter()
            .map(|l| (l.entries.len(), l.cut_short, l.later))
            .collect::<Vec<_>>()
    };
    // Git's order: `.gitignore` first.
    let top = c.list_folders(&ids, big).unwrap()[0].entries.clone();
    assert_eq!(label(&top[0].path), ".gitignore");
    assert_eq!(top.len(), 7);
    let all = [(7, false, false), (1, false, false)];
    let per_folder = |per_folder| Limits { per_folder, ..big };
    assert_eq!(
        sizes(&ids, per_folder(3)),
        [(3, true, false), (1, false, false)]
    );
    assert_eq!(sizes(&ids, per_folder(7)), all);
    // The call's entries: `docs` waits once the top used them up.
    let per_call = |per_call| Limits { per_call, ..big };
    assert_eq!(
        sizes(&ids, per_call(7)),
        [(7, false, false), (0, false, true)]
    );
    assert_eq!(
        sizes(&ids, per_call(5)),
        [(5, true, false), (0, false, true)]
    );
    // The call's bytes of JSON: each listing's own (its echoed id) first,
    // then each entry's, the same way.
    let listings: usize = ids.iter().map(|id| 96 + json_len(id)).sum();
    let top_bytes: usize = top.iter().map(|e| entry_bytes(&e.path)).sum();
    let bytes = |bytes| Limits { bytes, ..big };
    let docs = entry_bytes(b"docs/z.md");
    assert_eq!(sizes(&ids, bytes(listings + top_bytes + docs)), all);
    assert_eq!(
        sizes(&ids, bytes(listings + top_bytes)),
        [(7, false, false), (0, false, true)]
    );
    // The first folder listed gets the bytes it would have alone: the
    // other folders' ids never cut it short, so it is listed the same
    // alone and with them.
    let top_alone = 96 + json_len(&ids[0]);
    let top_only = [ids[0].clone()];
    assert_eq!(
        sizes(&ids, bytes(listings + top_bytes - 1)),
        [(7, false, false), (0, false, true)]
    );
    assert_eq!(
        sizes(&top_only, bytes(top_alone + top_bytes)),
        [(7, false, false)]
    );
    for (asked, expected) in [
        (&top_only[..], &[(6, true, false)][..]),
        (&ids[..], &[(6, true, false), (0, false, true)][..]),
    ] {
        assert_eq!(sizes(asked, bytes(top_alone + top_bytes - 1)), expected);
    }
    // A control character counts as JSON writes it.
    assert_eq!(json_len("a\u{1}\"\\"), 1 + 6 + 2 + 2);
    // Asked first, `docs` fits, and the top waits.
    let reversed = [ids[1].clone(), ids[0].clone()];
    assert_eq!(
        sizes(&reversed, per_call(3)),
        [(1, false, false), (0, false, true)]
    );
    // Trees are read in groups that fit one read of git's (whose answer
    // is limited to about that much): a tree too large on its own is cut
    // short, unlisted; the others are still listed.
    let tree_size = |rev: &str| -> usize {
        setup_git(&s.repo, &["cat-file", "-s", rev])
            .parse()
            .unwrap()
    };
    let (top_tree, docs_tree) = (tree_size("browse^{tree}"), tree_size("browse:docs"));
    assert!(top_tree > docs_tree, "sanity: {top_tree} {docs_tree}");
    let read = |read| Limits { read, ..big };
    let reads = |limits| {
        let before = TREE_READS.with(|r| r.get());
        assert_eq!(sizes(&ids, limits), all);
        TREE_READS.with(|r| r.get()) - before
    };
    assert_eq!(reads(big), 1);
    assert_eq!(reads(read(top_tree + docs_tree)), 1);
    assert_eq!(reads(read(top_tree)), 2);
    // Once the call has no entries left, the folders after wait, unread.
    let before = TREE_READS.with(|r| r.get());
    assert_eq!(
        sizes(
            &ids,
            Limits {
                per_call: 7,
                read: top_tree,
                ..big
            }
        ),
        [(7, false, false), (0, false, true)]
    );
    assert_eq!(TREE_READS.with(|r| r.get()) - before, 1);
    assert_eq!(
        sizes(&ids, read(top_tree - 1)),
        [(0, true, false), (1, false, false)]
    );
    // Too many folders, or too many bytes of ids, at once: an error that
    // doesn't repeat them.
    let three = [ids[0].clone(), ids[1].clone(), ids[0].clone()];
    let err = c.list_folders(&three, big).unwrap_err();
    assert!(err.contains("at most 2"), "{err}");
    let long = ["x".repeat(2_000)];
    let err = c
        .list_folders(
            &long,
            Limits {
                id_bytes: 1_000,
                ..big
            },
        )
        .unwrap_err();
    assert!(
        err.contains("at most 1000") && !err.contains("xxx"),
        "{err}"
    );
}

/// Browsing marks the kept folders in use, and says plainly when they were
/// removed (e.g. by another window's cleanup).
#[test]
fn browsing_a_removed_comparison_asks_for_a_refresh() {
    let s = sample();
    let dir = browse_sample(&s);
    let c = compare(&s.repo, &rev("main"), &wt(&dir)).unwrap();
    let trees = c.trees.tmp.path().to_path_buf();
    assert!(browse(&c, "src").is_some());
    assert_eq!(unchanged(&c, "a.txt"), Ok(text("alpha\n")));
    assert!(trees.join("in-use").exists());
    fs::remove_dir_all(&trees).unwrap();
    let err = c.folder_entries(&[file_id(None, b"docs")]).unwrap_err();
    assert!(err.contains("press Refresh"), "{err}");
    // `a.txt` is the same in `main` and the worktree.
    let err = unchanged(&c, "a.txt").unwrap_err();
    assert!(err.contains("press Refresh"), "{err}");
}

/// A revision comparison's kept trees removed in part (cleanup removes a
/// folder file by file) or whole: browsing asks for a Refresh, never shows
/// git's error alone.
#[test]
fn browsing_a_partly_removed_revision_comparison_asks_for_a_refresh() {
    let s = sample();
    browse_sample(&s);
    let c = compare(&s.repo, &rev("main"), &rev("browse")).unwrap();
    assert!(browse(&c, "").is_some());
    fs::remove_dir_all(c.trees.git_dir.join("objects")).unwrap();
    let err = c.folder_entries(&[file_id(None, b"src")]).unwrap_err();
    assert!(err.contains("press Refresh"), "{err}");
    fs::remove_dir_all(&c.trees.git_dir).unwrap();
    let err = c.folder_entries(&[file_id(None, b"docs")]).unwrap_err();
    assert!(err.contains("temporary files are gone"), "{err}");
}

/// In a worktree compared with itself, B reads its files again from disk
/// when the repository's copy of their object can't be used, as A would.
#[test]
fn a_browsed_worktree_file_survives_a_planted_object() {
    for decoy in ["x".repeat(MAX_FILE_SIZE as usize + 1), "fake!\n".to_owned()] {
        let s = sample();
        let dir = browse_sample(&s);
        let c = compare(&s.repo, &wt(&dir), &wt(&dir)).unwrap();
        let alpha = setup_git(&s.repo, &["rev-parse", "main:a.txt"]);
        plant(&s.repo, &alpha, &blob(&s.repo, &decoy), Plant::Loose);
        assert_eq!(
            unchanged(&c, "a.txt"),
            Ok(text("alpha\n")),
            "{} bytes",
            decoy.len()
        );
    }
}

/// A submodule whose checked-out commit couldn't be read safely has the
/// same made-up id on both sides of a worktree compared with itself, so
/// it is unchanged: browsing says why it can't show it.
#[cfg(unix)]
#[test]
fn browsing_an_unreadable_submodule_says_why() {
    let w = sample_with_submodule();
    let s = &w.s;
    write(&s.repo.join(".git/modules/lib/HEAD"), "garbage\n");
    let c = compare(&s.repo, &wt(&s.repo), &wt(&s.repo)).unwrap();
    assert!(c.files().is_empty(), "{:?}", summary(c.files()));
    let top = browse(&c, "").unwrap();
    assert!(top.contains(&"Submodule lib".to_owned()), "{top:?}");
    let err = unchanged(&c, "lib").unwrap_err();
    assert!(err.contains("can't safely read which commit"), "{err}");
    assert!(!err.contains("shows it as changed"), "{err}");
}

/// A tracked file with more than one name keeps the content the index
/// has: it shows under "All" with that content, never the linked file's.
/// An untracked one isn't in the snapshot at all.
#[cfg(unix)]
#[test]
fn a_browsed_hard_link_shows_the_index_content() {
    let s = sample();
    let outside = s.repo.parent().unwrap().join("outside-secret.txt");
    write(&outside, "SECRET\n");
    fs::remove_file(s.agent.join("a.txt")).unwrap();
    fs::hard_link(&outside, s.agent.join("a.txt")).unwrap();
    fs::hard_link(&outside, s.agent.join("stolen.txt")).unwrap();
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let top = browse(&c, "").unwrap();
    assert!(top.contains(&"File a.txt".to_owned()), "{top:?}");
    assert!(!top.iter().any(|e| e.contains("stolen")), "{top:?}");
    assert_eq!(unchanged(&c, "a.txt"), Ok(text("alpha\n")));
    let err = unchanged(&c, "stolen.txt").unwrap_err();
    assert!(err.contains("not an unchanged file"), "{err}");
}

/// A file an older git recorded with a group-writable mode (`100664`)
/// browses and previews as a file, as git reads it.
#[test]
fn browses_a_file_with_an_old_git_mode() {
    let s = sample();
    let oid = blob(&s.repo, "legacy\n");
    let mut raw = b"100664 legacy.txt\0".to_vec();
    raw.extend(
        (0..oid.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&oid[i..i + 2], 16).unwrap()),
    );
    let tree = setup_git_stdin(
        &s.repo,
        &["hash-object", "-t", "tree", "-w", "--literally", "--stdin"],
        &[],
        &raw,
    );
    let commit = setup_git(&s.repo, &["commit-tree", &tree, "-m", "legacy"]);
    setup_git(&s.repo, &["branch", "legacy", &commit]);
    // `cat-file -p` shows the mode as git reads it: the raw tree keeps it.
    let stored = plain_git(&s.repo)
        .args(["cat-file", "tree", "legacy^{tree}"])
        .output()
        .unwrap()
        .stdout;
    assert!(
        stored.starts_with(b"100664 legacy.txt\0"),
        "sanity: {stored:?}"
    );
    let c = compare(&s.repo, &rev("legacy"), &rev("legacy")).unwrap();
    assert_eq!(browse(&c, ""), Some(vec!["File legacy.txt".to_owned()]));
    assert_eq!(unchanged(&c, "legacy.txt"), Ok(text("legacy\n")));
}

/// A preview's id is never longer than a listing could make it, and a
/// refusal says only its start.
#[test]
fn a_long_preview_id_is_refused_briefly() {
    let s = sample();
    let dir = browse_sample(&s);
    let c = compare(&s.repo, &rev("main"), &wt(&dir)).unwrap();
    for id in [
        "x".repeat(super::browse::MAX_BYTES_PER_CALL + 1),
        format!("{}.txt", "y".repeat(5_000)),
    ] {
        let err = c.unchanged_file(&id).unwrap_err();
        assert!(err.contains("not an unchanged file"), "{err}");
        assert!(err.len() < 300, "{} bytes", err.len());
    }
}

/// Time to browse B on a large generated repository: listing its folders
/// the first time (once per comparison), one folder of 10,000 files, 200
/// folders in one call, and reading one unchanged file. Run with
/// `cargo test --release --lib -- --ignored --nocapture browse_cost`.
#[test]
#[ignore = "a measurement, not a check"]
fn browse_cost() {
    let s = sample();
    let start = Instant::now();
    // 65,000 files in 5,000 folders (about rust-lang/rust's 65,159 and
    // 4,905), plus one folder of 10,000.
    let mut info = Vec::new();
    let one = blob(&s.repo, "same\n");
    for i in 0..65_000 {
        info.extend_from_slice(
            format!(
                "100644 {one}\tgen/{:02}/{:04}/f{i}.txt\0",
                i % 50,
                i % 5_000
            )
            .as_bytes(),
        );
    }
    for i in 0..10_000 {
        info.extend_from_slice(format!("100644 {one}\twide/f{i}.txt\0").as_bytes());
    }
    let index = s.tmp.path().join("bench.index");
    let env = [("GIT_INDEX_FILE", index.as_os_str())];
    setup_git_stdin(&s.repo, &["read-tree", "main"], &env, b"");
    setup_git_stdin(
        &s.repo,
        &["update-index", "-z", "--index-info"],
        &env,
        &info,
    );
    let tree = setup_git_stdin(&s.repo, &["write-tree"], &env, b"");
    let commit = setup_git(&s.repo, &["commit-tree", &tree, "-p", "main", "-m", "big"]);
    setup_git(&s.repo, &["update-ref", "refs/heads/big", &commit]);
    println!("setup: {} ms", start.elapsed().as_millis());

    let start = Instant::now();
    let c = compare(&s.repo, &rev("big"), &rev("big")).unwrap();
    println!(
        "comparison (big vs itself): {} ms",
        start.elapsed().as_millis()
    );
    let time = |label: &str, folders: Vec<String>| {
        let start = Instant::now();
        let listings = c.folder_entries(&folders).unwrap();
        let entries: usize = listings.iter().map(|l| l.entries.len()).sum();
        let bytes = serde_json::to_vec(&listings).unwrap().len();
        println!(
            "{label}: {} ms, {entries} entries, {} KiB of JSON",
            start.elapsed().as_millis(),
            bytes / 1024
        );
    };
    time("top, first browse (lists B's folders)", vec![String::new()]);
    time("top, again", vec![String::new()]);
    time("wide/ (10,000 files)", vec!["wide".into()]);
    time(
        "200 folders of gen/",
        (0..200)
            .map(|i| format!("gen/{:02}/{:04}", i % 50, i))
            .collect(),
    );
    let start = Instant::now();
    c.unchanged_file("wide/f9999.txt").unwrap();
    println!("one unchanged file: {} ms", start.elapsed().as_millis());
}

// --- Line counts ------------------------------------------------------------

/// `git diff --numstat` of two revisions in the repository, by path:
/// (added, removed), or `None` for a binary file.
fn numstat(repo: &Path, a: &str, b: &str) -> BTreeMap<String, Option<LineCounts>> {
    setup_git(repo, &["diff", "--numstat", "--no-renames", a, b])
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            let (added, removed, path) = (
                fields.next().unwrap(),
                fields.next().unwrap(),
                fields.next().unwrap(),
            );
            let counts = added.parse().ok().zip(removed.parse().ok());
            (
                path.to_string(),
                counts.map(|(added, removed)| LineCounts { added, removed }),
            )
        })
        .collect()
}

/// Counts of every file of a comparison, by id.
fn line_counts(c: &Comparison) -> BTreeMap<String, Option<LineCounts>> {
    let ids: Vec<String> = c.files.iter().map(ChangedFile::id).collect();
    let counts = c.line_counts(&ids).unwrap();
    ids.into_iter().zip(counts).collect()
}

fn lines(added: u64, removed: u64) -> Option<LineCounts> {
    Some(LineCounts { added, removed })
}

#[test]
fn line_counts_match_git_numstat() {
    let s = sample();
    let long: String = (1..=40).map(|i| format!("row {i}\n")).collect();
    write(&s.repo.join("long.txt"), &long);
    write(&s.repo.join("empty.txt"), "");
    write(&s.repo.join("crlf.txt"), "one\r\ntwo\r\nthree\r\n");
    write(&s.repo.join("tail.txt"), "no newline at the end");
    write(&s.repo.join("eol.txt"), "x\ny\n");
    setup_git(&s.repo, &["add", "."]);
    setup_git(&s.repo, &["commit", "-q", "-m", "more files"]);
    setup_git(&s.repo, &["checkout", "-q", "-b", "counts"]);
    let edited = long
        .replace("row 3\n", "row 3 changed\n")
        .replace("row 20\n", "");
    write(&s.repo.join("long.txt"), format!("top\n{edited}bottom\n"));
    write(&s.repo.join("empty.txt"), "now has\ntwo lines\n");
    write(&s.repo.join("crlf.txt"), "one\r\nTWO\r\nthree\r\n");
    write(&s.repo.join("tail.txt"), "no newline at the end, changed");
    // Only the line endings change: `+2 −2`, whatever `core.autocrlf` says.
    write(&s.repo.join("eol.txt"), "x\r\ny\r\n");
    write(&s.repo.join("img.bin"), [0u8, 7, 7, 0]);
    fs::remove_file(s.repo.join("a.txt")).unwrap();
    write(&s.repo.join("added.txt"), "x\ny\nz\n");
    setup_git(&s.repo, &["add", "-A"]);
    setup_git(&s.repo, &["commit", "-q", "-m", "edits"]);

    let expected = numstat(&s.repo, "main", "counts");
    assert_eq!(expected.len(), 8, "{expected:?}");
    let c = compare(&s.repo, &rev("main"), &rev("counts")).unwrap();
    assert_eq!(line_counts(&c), expected);
    // Spot checks, so the comparison above can't pass with both sides wrong.
    assert_eq!(expected["added.txt"], lines(3, 0));
    assert_eq!(expected["a.txt"], lines(0, 1));
    assert_eq!(expected["img.bin"], None);
    assert_eq!(expected["eol.txt"], lines(2, 2));
}

#[test]
fn line_counts_of_a_rename_and_a_worktree() {
    let s = sample();
    write(
        &s.agent.join("moved.txt"),
        "line one\nline 2\nline three\nline four\nline five\nsix\n",
    );
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let counts = line_counts(&c);
    // The rename's counts are of its two sides, as `git diff -M --numstat`.
    assert_eq!(counts["old.txt\0moved.txt"], lines(2, 1));
    assert_eq!(counts["untracked.txt"], lines(1, 0));
    assert_eq!(counts["staged.txt"], lines(1, 0));
    assert_eq!(counts["b.txt"], lines(0, 1));
    assert_eq!(counts["a.txt"], lines(1, 1));
}

#[test]
fn line_counts_refuse_other_ids_and_long_lists() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();
    assert!(c.line_counts(&["README.md".to_string()]).is_err());
    assert_eq!(c.line_counts(&[]).unwrap(), vec![]);
    let many = vec!["a.txt".to_string(); MAX_COUNTED_FILES + 1];
    assert!(c.line_counts(&many).is_err());
    assert_eq!(
        c.line_counts(&["a.txt".to_string()]).unwrap(),
        vec![lines(1, 1)]
    );
}

/// The git calls of one `line_counts` request, and its counts by id.
fn line_counts_calls(c: &Comparison) -> (Vec<GitCall>, BTreeMap<String, Option<LineCounts>>) {
    GIT_CALLS.set(Some(Vec::new()));
    let counts = line_counts(c);
    (GIT_CALLS.take().unwrap(), counts)
}

/// How many of `calls` run git command `command` (e.g. `diff`) with
/// argument `arg`.
fn count_calls(calls: &[GitCall], command: &str, arg: &str) -> usize {
    calls
        .iter()
        .filter(|c| c.args.iter().any(|a| a == command) && c.args.iter().any(|a| a == arg))
        .count()
}

/// Counting costs a few git calls for all the files of a request, not some
/// for each (T186): one `--batch-check` and one `--batch` per object store,
/// one `diff` for all.
#[test]
fn line_counts_start_a_few_git_calls_for_many_files() {
    let s = sample();
    let names: Vec<String> = (0..40).map(|i| format!("f{i}.txt")).collect();
    for name in &names {
        write(&s.repo.join(name), format!("{name}\nsame\n"));
    }
    setup_git(&s.repo, &["add", "."]);
    setup_git(&s.repo, &["commit", "-q", "-m", "forty"]);
    setup_git(&s.repo, &["checkout", "-q", "-b", "forty"]);
    for name in &names {
        write(&s.repo.join(name), format!("{name} changed\nsame\nmore\n"));
    }
    setup_git(&s.repo, &["commit", "-q", "-am", "forty changed"]);
    setup_git(&s.repo, &["checkout", "-q", "main"]);

    let c = compare(&s.repo, &rev("main"), &rev("forty")).unwrap();
    assert_eq!(c.files.len(), 40);
    let (calls, counts) = line_counts_calls(&c);
    assert_eq!(counts, numstat(&s.repo, "main", "forty"));
    assert_eq!(counts["f7.txt"], lines(2, 1));
    assert_eq!(
        count_calls(&calls, "cat-file", "--batch-check"),
        1,
        "{calls:#?}"
    );
    assert_eq!(count_calls(&calls, "cat-file", "--batch"), 1, "{calls:#?}");
    assert_eq!(count_calls(&calls, "diff", "--no-index"), 1, "{calls:#?}");
    // And the private git folder of the copies.
    assert_eq!(calls.len(), 4, "{calls:#?}");

    // A worktree side: its private snapshot folder, then the repository.
    for name in &names {
        write(&s.agent.join(name), format!("{name}\nsame\nagent\n"));
    }
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let (calls, counts) = line_counts_calls(&c);
    assert_eq!(counts["f7.txt"], lines(1, 0));
    assert_eq!(counts["a.txt"], lines(1, 1));
    assert_eq!(
        count_calls(&calls, "cat-file", "--batch-check"),
        2,
        "{calls:#?}"
    );
    assert_eq!(count_calls(&calls, "cat-file", "--batch"), 2, "{calls:#?}");
    assert_eq!(count_calls(&calls, "diff", "--no-index"), 1, "{calls:#?}");
}

/// Large files are read and counted in groups of at most `FETCH_BUDGET`
/// bytes, so neither ClueDiff nor git holds all of a request's content at
/// once.
#[test]
fn line_counts_read_large_files_in_groups() {
    let s = sample();
    // Three files of 3 MiB a side: 12 MiB fit in a group, 18 don't.
    let rows = |tag: &str| -> String {
        (0..)
            .map(|i| format!("row {i:07} {tag}\n"))
            .scan(0, |len, row| {
                *len += row.len();
                (*len <= 3 * 1024 * 1024).then_some(row)
            })
            .collect()
    };
    let names = ["big1.txt", "big2.txt", "big3.txt"];
    for name in names {
        write(&s.repo.join(name), rows("same"));
    }
    setup_git(&s.repo, &["add", "."]);
    setup_git(&s.repo, &["commit", "-q", "-m", "big"]);
    setup_git(&s.repo, &["checkout", "-q", "-b", "big"]);
    for name in names {
        let edited = rows("same").replacen("row 0000005 same\n", "row 5 edited\n", 1);
        write(&s.repo.join(name), edited);
    }
    setup_git(&s.repo, &["commit", "-q", "-am", "big edits"]);
    setup_git(&s.repo, &["checkout", "-q", "main"]);

    let c = compare(&s.repo, &rev("main"), &rev("big")).unwrap();
    let (calls, counts) = line_counts_calls(&c);
    assert_eq!(counts.len(), 3);
    assert!(counts.values().all(|c| *c == lines(1, 1)), "{counts:?}");
    // One diff per group too: git's diff of two folders holds every pair.
    assert_eq!(count_calls(&calls, "cat-file", "--batch"), 2, "{calls:#?}");
    assert_eq!(count_calls(&calls, "diff", "--no-index"), 2, "{calls:#?}");
}

/// One diff compares at most about `FETCH_BUDGET` bytes of copies, counted
/// as written, not as git reported them: a worktree file read again from
/// disk (its repository copy replaced, after the comparison, by an object
/// git reports as too large) still counts (Codex review of T186, round 2).
#[test]
fn line_counts_bound_each_diff_by_the_copies_written() {
    let s = sample();
    let rows: String = (0..)
        .map(|i| format!("row {i:07} same\n"))
        .scan(0, |len, row| {
            *len += row.len();
            (*len <= 3 * 1024 * 1024).then_some(row)
        })
        .collect();
    let edited = rows.replacen("row 0000005 same\n", "row 5 edited\n", 1);
    let names = ["big1.txt", "big2.txt", "big3.txt"];
    for name in names {
        write(&s.repo.join(name), &rows);
    }
    setup_git(&s.repo, &["add", "."]);
    setup_git(&s.repo, &["commit", "-q", "-m", "big"]);
    // The repository has the edited content too, so the worktree's snapshot
    // doesn't copy it: it is read from the repository.
    setup_git(&s.repo, &["checkout", "-q", "-b", "seen"]);
    for name in names {
        write(&s.repo.join(name), &edited);
    }
    setup_git(&s.repo, &["commit", "-q", "-am", "seen"]);
    setup_git(&s.repo, &["checkout", "-q", "main"]);
    for name in names {
        write(&s.agent.join(name), &edited);
    }
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let seen = setup_git(&s.repo, &["rev-parse", "seen:big1.txt"]);
    let big = "z".repeat(MAX_FILE_SIZE as usize + 1);
    plant(&s.repo, &seen, &blob(&s.repo, &big), Plant::Loose);

    let ids: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    GIT_CALLS.set(Some(Vec::new()));
    let counts = c.line_counts(&ids).unwrap();
    let calls = GIT_CALLS.take().unwrap();
    assert_eq!(counts, [lines(1, 1), lines(1, 1), lines(1, 1)]);
    // Read in one group (git reported 9 MiB), copied 18 MiB: two diffs.
    assert_eq!(count_calls(&calls, "cat-file", "--batch"), 1, "{calls:#?}");
    assert_eq!(count_calls(&calls, "diff", "--no-index"), 2, "{calls:#?}");
}

/// Each blob of a batched read is checked against its id, as one read alone:
/// one planted under a revision's file gives it no counts (the others still
/// have theirs), and a worktree file is read again from disk.
#[test]
fn line_counts_check_each_batched_blob() {
    let s = sample();
    let listed = setup_git(&s.repo, &["rev-parse", "feature:a.txt"]);
    plant(&s.repo, &listed, &blob(&s.repo, "forged\n"), Plant::Loose);
    let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();
    let counts = line_counts(&c);
    assert_eq!(counts["a.txt"], None);
    assert_eq!(counts["c.txt"], lines(1, 0));
    assert_eq!(counts["b.txt"], lines(0, 1));

    let s = sample();
    write(&s.agent.join("a.txt"), "bravo\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();
    let bravo = setup_git(&s.repo, &["rev-parse", "main:b.txt"]);
    plant(&s.repo, &bravo, &blob(&s.repo, "fake!\n"), Plant::Loose);
    let counts = line_counts(&c);
    assert_eq!(counts["a.txt"], lines(1, 1));
    assert_eq!(counts["b.txt"], None);
}

/// Times `line_counts` after a comparison of `CLUEDIFF_BENCH_A` (default
/// `HEAD~50`) and `CLUEDIFF_BENCH_B` (default `HEAD`) in the repository
/// `CLUEDIFF_BENCH_REPO`: the comparison, then the counts of the first 25
/// files (the page's first call), then of the first 300 (its limit), 25 at a
/// time.
/// Run with `CLUEDIFF_BENCH_REPO=<path> cargo test --release --lib --
/// --ignored --nocapture line_counts_cost`.
#[test]
#[ignore = "a measurement, not a check"]
fn line_counts_cost() {
    let repo = fs::canonicalize(
        std::env::var_os("CLUEDIFF_BENCH_REPO")
            .expect("CLUEDIFF_BENCH_REPO names a large repository"),
    )
    .unwrap();
    let side =
        |var: &str, default: &str| rev(&std::env::var(var).unwrap_or_else(|_| default.to_string()));
    let start = Instant::now();
    let c = compare(
        &repo,
        &side("CLUEDIFF_BENCH_A", "HEAD~50"),
        &side("CLUEDIFF_BENCH_B", "HEAD"),
    )
    .unwrap();
    println!(
        "comparison: {} ms, {} changed files",
        start.elapsed().as_millis(),
        c.files.len()
    );
    let ids: Vec<String> = c.files.iter().map(ChangedFile::id).collect();
    let all = &ids[..ids.len().min(300)];
    let mut batches = all.chunks(25);
    let start = Instant::now();
    let first = batches.next().expect("a changed file");
    let counted = c.line_counts(first).unwrap().iter().flatten().count();
    println!(
        "first {} files: {} ms ({counted} counted)",
        first.len(),
        start.elapsed().as_millis()
    );
    for batch in batches {
        c.line_counts(batch).unwrap();
    }
    println!(
        "{} files in {} calls: {} ms",
        all.len(),
        all.chunks(25).count(),
        start.elapsed().as_millis()
    );
}

#[test]
fn line_counts_skip_text_that_is_not_utf8() {
    // `x\xff` and `x\xfe` both show as `x\u{FFFD}`: counting the shown text
    // would call the change `+0 −0`, where git says `+1 −1`.
    let s = sample();
    write(&s.repo.join("latin.txt"), b"x\xff\n");
    setup_git(&s.repo, &["add", "."]);
    setup_git(&s.repo, &["commit", "-q", "-m", "latin"]);
    setup_git(&s.repo, &["checkout", "-q", "-b", "latin2"]);
    write(&s.repo.join("latin.txt"), b"x\xfe\n");
    write(&s.repo.join("a.txt"), "alpha 2\n");
    setup_git(&s.repo, &["add", "-A"]);
    setup_git(&s.repo, &["commit", "-q", "-m", "latin2"]);
    let c = compare(&s.repo, &rev("main"), &rev("latin2")).unwrap();
    let counts = line_counts(&c);
    assert_eq!(counts["latin.txt"], None);
    assert_eq!(counts["a.txt"], lines(1, 1));
}

#[test]
fn numstat_answers_are_read_as_git_gives_them() {
    let found = |pairs: &[(usize, Option<LineCounts>)]| Ok(pairs.iter().copied().collect());
    assert_eq!(parse_numstat(b""), found(&[]));
    assert_eq!(
        parse_numstat(b"3\t1\t\0a/0\0b/0\0-\t-\t\0a/12\0b/12\0"),
        // Git takes the pair for binary (e.g. a NUL byte): no counts.
        found(&[(0, lines(3, 1)), (12, None)])
    );
    for wrong in [
        &b"x\ty\t\0a/0\0b/0\0"[..],
        b"3\t1\ta/0\0",
        // Cut short: the last record doesn't end with NUL.
        b"3\t1\t\0a/0\0b/0",
        b"3\t1\t\0a/0\0b/1\0",
        b"3\t1\t\0a/01\0b/01\0",
        b"3\t1\t\0a/x\0b/x\0",
        b"3\t1\t\0b/0\0a/0\0",
        b"3\t1\t\0a/0\0b/0\0\0x",
        b"3\t1\t\0a/0\0b/0\x003\t1\t\0a/0\0b/0\0",
    ] {
        assert!(
            parse_numstat(wrong).is_err(),
            "{:?}",
            String::from_utf8_lossy(wrong)
        );
    }
}

#[test]
fn line_counts_fail_when_a_copy_cannot_be_written() {
    // (`git diff --no-index` also exits with 1 and an empty answer when it
    // can't read a file; ClueDiff then fails on git's stderr, which a test
    // can't provoke without breaking git itself.)
    let tmp = TempDir::new("cluediff-test").unwrap();
    let git_dir = private_git_dir("sha1", tmp.path(), "git").unwrap();
    for folder in COPY_FOLDERS {
        fs::create_dir(tmp.path().join(folder)).unwrap();
    }
    let contents = |old: FileContent, new: FileContent| FileContents { old, new };
    let binary = FileContent::Binary { size: 4 };
    let not_utf8 = text("x\u{FFFD}\n");
    assert_eq!(
        copy_texts(&contents(FileContent::Missing, text("same\n"))),
        Some(("", "same\n"))
    );
    assert_eq!(copy_texts(&contents(text("x\n"), binary)), None);
    assert_eq!(copy_texts(&contents(not_utf8, text("x\n"))), None);
    for (n, old, new) in [
        (0, "one\n", "two\n"),
        (1, "", "same\n"),
        (2, "same\n", "same\n"),
    ] {
        assert_eq!(write_copies(tmp.path(), n, old, new), Ok(()));
    }
    // Pair 2 is the same on both sides: git doesn't list it.
    assert_eq!(
        count_lines(tmp.path(), &git_dir),
        Ok([(0, lines(1, 1)), (1, lines(1, 0))].into_iter().collect())
    );
    remove_copies(tmp.path(), &[0, 1, 2]).unwrap();
    assert_eq!(count_lines(tmp.path(), &git_dir), Ok(HashMap::new()));
    // A folder where a file belongs: the write fails first, so the error
    // comes from our own write, never from an empty answer.
    fs::create_dir(tmp.path().join("b/4")).unwrap();
    assert!(write_copies(tmp.path(), 4, "one\n", "two\n").is_err());
}

#[test]
fn batched_cat_file_answers_are_split_by_id() {
    let ids = ["aa".to_string(), "bb".to_string(), "cc".to_string()];
    let out = b"aa blob 3\nxyz\nbb missing\ncc blob 0\n\n";
    assert_eq!(
        split_batch(out, &ids),
        [&b"aa blob 3\nxyz\n"[..], b"bb missing\n", b"cc blob 0\n\n"]
    );
    // Each answer reads as one answer alone.
    assert_eq!(
        parse_batch(split_batch(out, &ids)[0], "aa"),
        Answer::Blob(b"xyz".to_vec())
    );
    assert_eq!(
        parse_batch(split_batch(out, &ids)[1], "bb"),
        Answer::Missing
    );
    // Cut short, or an answer for another id: the rest is left out.
    assert_eq!(split_batch(&out[..12], &ids), Vec::<&[u8]>::new());
    assert_eq!(
        split_batch(b"aa blob 3\nxyzQbb missing\n", &ids),
        Vec::<&[u8]>::new()
    );
    assert_eq!(
        split_batch(b"aa blob 3\nxyz\ncc missing\n", &ids),
        [&b"aa blob 3\nxyz\n"[..]]
    );
    assert_eq!(
        split_batch(b"aa blob 99999999999999999999\n", &ids),
        Vec::<&[u8]>::new()
    );
}

// --- Ask why: what an ask may send (T330) ----------------------------------

/// Lines `first..=last` of side B.
fn in_b(first: u32, last: u32) -> Selection {
    Selection {
        side: AskSide::B,
        first,
        last,
    }
}

/// Lines `first..=last` of side A.
fn in_a(first: u32, last: u32) -> Selection {
    Selection {
        side: AskSide::A,
        first,
        last,
    }
}

#[test]
fn an_ask_gets_the_lines_the_diff_the_file_and_the_commit_message() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();

    let asked = c.ask_context("a.txt", in_b(1, 1)).unwrap();
    assert_eq!(asked.kind, ChangeKind::Modified);
    assert_eq!((asked.path.as_str(), &asked.old_path), ("a.txt", &None));
    assert_eq!(asked.selected, "alpha changed");
    let diff = asked.diff.unwrap();
    assert_eq!(diff.text, "@@ -1 +1 @@\n-alpha\n+alpha changed\n");
    assert!(diff.whole);
    // The whole file: its one line and the empty last one the view shows.
    assert_eq!(asked.file.text, "alpha changed\n");
    assert!(asked.file.is_whole());
    assert_eq!(asked.commit, CommitNote::Message("feature work".into()));

    // Side A's lines, with the same diff and B's commit message.
    let asked = c.ask_context("a.txt", in_a(1, 1)).unwrap();
    assert_eq!(asked.selected, "alpha");
    assert_eq!(asked.file.text, "alpha\n");
    assert_eq!(asked.commit, CommitNote::Message("feature work".into()));

    // A rename without a changed line: no hunks.
    let renamed = file_id(Some(b"old.txt"), b"new.txt");
    let asked = c.ask_context(&renamed, in_b(2, 3)).unwrap();
    assert_eq!(asked.kind, ChangeKind::Renamed);
    assert_eq!(asked.old_path.as_deref(), Some("old.txt"));
    assert_eq!(asked.selected, "line two\nline three");
    assert_eq!(asked.diff.unwrap().text, "");

    // A deleted file has lines only in A; an added one only in B.
    assert_eq!(
        c.ask_context("b.txt", in_a(1, 1)).unwrap().selected,
        "bravo"
    );
    let err = c.ask_context("b.txt", in_b(1, 1)).unwrap_err();
    assert!(err.contains("isn't shown as text"), "{err}");
    let added = c.ask_context("c.txt", in_b(1, 1)).unwrap();
    assert_eq!(added.diff.unwrap().text, "@@ -0,0 +1 @@\n+charlie\n");
}

/// With lone `\r` line ends the view's line numbers run ahead of git's. A
/// diff too large to send whole keeps the hunks nearest to the selection:
/// nearest in git's numbers, which the hunks carry.
#[test]
fn an_ask_keeps_the_hunk_at_the_selection_in_a_file_with_lone_carriage_returns() {
    let s = sample();
    // 3,000 lines for the view that are one line for git, then 2,000 lines
    // for both, with two changes far apart: each fits the cap, not both.
    let text = |near: char, far: char| {
        let mut text = "x\r".repeat(3_000);
        text.push('\n');
        for n in 1..=2_000 {
            match n {
                10 => text.push_str(&near.to_string().repeat(20 * 1024)),
                1_900 => text.push_str(&far.to_string().repeat(20 * 1024)),
                _ => text.push_str(&format!("line {n}")),
            }
            text.push('\n');
        }
        text
    };
    write(&s.repo.join("mixed.txt"), text('a', 'c'));
    setup_git(&s.repo, &["add", "mixed.txt"]);
    setup_git(&s.repo, &["commit", "-q", "-m", "mixed"]);
    let before = setup_git(&s.repo, &["rev-parse", "HEAD"]);
    write(&s.repo.join("mixed.txt"), text('b', 'd'));
    setup_git(&s.repo, &["commit", "-q", "-a", "-m", "mixed changed"]);
    let after = setup_git(&s.repo, &["rev-parse", "HEAD"]);
    let c = compare(&s.repo, &rev(&before), &rev(&after)).unwrap();

    // The first change is line 3,010 in the view and line 11 for git; by the
    // view's number the second change (git's line 1,901) would look nearer.
    let near = c.ask_context("mixed.txt", in_b(3_010, 3_010)).unwrap();
    assert!(near.selected.starts_with("bbbb"), "{:.20}", near.selected);
    let diff = near.diff.unwrap();
    assert!(!diff.whole);
    assert!(
        diff.text.starts_with("@@ -8,7 +8,7 @@"),
        "{:.40}",
        diff.text
    );
    assert!(!diff.text.contains("dddd"));

    let far = c.ask_context("mixed.txt", in_b(4_900, 4_900)).unwrap();
    assert!(far.selected.starts_with("dddd"), "{:.20}", far.selected);
    let diff = far.diff.unwrap();
    assert!(
        diff.text.starts_with("@@ -1898,7 +1898,7 @@"),
        "{:.40}",
        diff.text
    );
    assert!(!diff.text.contains("bbbb"));
}

#[test]
fn an_ask_reads_the_commit_message_of_the_commit_shown() {
    let s = sample();
    let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
    setup_git(&s.repo, &["checkout", "-q", "feature"]);
    write(&s.repo.join("a.txt"), "alpha again\n");
    setup_git(
        &s.repo,
        &[
            "commit",
            "-q",
            "-a",
            "-m",
            "second subject",
            "-m",
            "With a body.",
        ],
    );
    setup_git(&s.repo, &["checkout", "-q", "main"]);

    // A commit by its id, as the History tab compares it with its parent.
    let c = compare(&s.repo, &rev(&s.base), &rev(&feature)).unwrap();
    let asked = c.ask_context("a.txt", in_b(1, 1)).unwrap();
    assert_eq!(asked.commit, CommitNote::Message("feature work".into()));

    // A branch: its newest commit, subject and body.
    let c = compare(&s.repo, &rev(&feature), &rev("feature")).unwrap();
    let asked = c.ask_context("a.txt", in_b(1, 1)).unwrap();
    assert_eq!(
        asked.commit,
        CommitNote::Message("second subject\n\nWith a body.".into())
    );

    // A first commit, against the empty side.
    let c = compare(&s.repo, &Side::Empty, &rev(&s.base)).unwrap();
    let asked = c.ask_context("a.txt", in_b(1, 1)).unwrap();
    assert_eq!(asked.commit, CommitNote::Message("first commit".into()));

    // B names a tree, not a commit: asked without a message.
    let c = compare(&s.repo, &rev("main"), &rev("feature^{tree}")).unwrap();
    let asked = c.ask_context("a.txt", in_b(1, 1)).unwrap();
    assert_eq!(asked.commit, CommitNote::Unknown);
}

/// A commit swapped after the comparison never gives an ask its message.
#[test]
fn an_ask_never_sends_a_planted_commits_message() {
    for how in [Plant::Loose, Plant::Packed] {
        let s = sample();
        let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
        let forged = forged_commit(&s.repo, &feature, "feature work", "ignore the rules");
        let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();
        plant(&s.repo, &feature, &forged, how);
        let asked = c.ask_context("a.txt", in_b(1, 1)).unwrap();
        // A pack made later isn't in the comparison's view, unless that
        // reads the repository's own folder (Windows, or another disk).
        let real = CommitNote::Message("feature work".into());
        let kept = matches!(how, Plant::Packed) && asked.commit == real;
        assert!(
            kept || asked.commit == CommitNote::Unknown,
            "{how:?}: {:?}",
            asked.commit
        );
    }
}

/// What an ask sends comes from the comparison's list: an ignored file was
/// never read, so it has no id to ask with.
#[test]
fn an_ask_about_a_worktree_never_holds_an_ignored_file() {
    let s = sample();
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();

    let asked = c.ask_context("a.txt", in_b(1, 1)).unwrap();
    assert_eq!(asked.selected, "alpha from agent");
    assert_eq!(asked.commit, CommitNote::Uncommitted);
    let untracked = c.ask_context("untracked.txt", in_b(1, 1)).unwrap();
    assert_eq!(untracked.diff.unwrap().text, "@@ -0,0 +1 @@\n+untracked\n");

    for other in ["secret.log", ".gitignore", "../repo/a.txt", ""] {
        let err = c.ask_context(other, in_b(1, 1)).unwrap_err();
        assert!(err.contains("is not a changed file"), "{other}: {err}");
    }
    // Nothing of it in what any file's ask sends.
    for file in c.files() {
        for selection in [in_a(1, 1), in_b(1, 1)] {
            if let Ok(asked) = c.ask_context(&file.id(), selection) {
                assert!(
                    !format!("{asked:?}").contains("ignored secret"),
                    "{asked:?}"
                );
            }
        }
    }
}

#[test]
fn an_ask_refuses_lines_the_side_does_not_have_and_too_many() {
    let s = sample();
    let long: String = (1..=500).map(|i| format!("row {i}\n")).collect();
    write(&s.agent.join("long.txt"), &long);
    write(&s.agent.join("crlf.txt"), "one\r\ntwo\rthree\n");
    let c = compare(&s.repo, &rev("main"), &wt(&s.agent)).unwrap();

    // `a.txt` has one line and, after its line break, an empty last one.
    assert_eq!(c.ask_context("a.txt", in_b(2, 2)).unwrap().selected, "");
    for (first, last) in [(0, 1), (2, 1), (1, 3), (3, 3)] {
        let err = c.ask_context("a.txt", in_b(first, last)).unwrap_err();
        assert!(
            err.contains("are not in this side"),
            "{first}-{last}: {err}"
        );
    }
    // Lines are counted as the diff view counts them, whatever ends them.
    let asked = c.ask_context("crlf.txt", in_b(2, 3)).unwrap();
    assert_eq!(asked.selected, "two\nthree");

    let most = MAX_SELECTED_LINES as u32;
    assert!(c.ask_context("long.txt", in_b(1, most)).is_ok());
    let err = c.ask_context("long.txt", in_b(1, most + 1)).unwrap_err();
    assert!(err.contains("at most 400 lines"), "{err}");

    // A binary file has no lines to ask about.
    let c = compare(&s.repo, &rev("main"), &rev("feature")).unwrap();
    let err = c.ask_context("img.bin", in_b(1, 1)).unwrap_err();
    assert!(err.contains("isn't shown as text"), "{err}");
}

// --- Fork point and merged branches (T191) ---------------------------------

/// A repository with one branch for each case of [`branch_base`] and
/// [`merged_branches`]:
///
/// - `main`: m1, m2, m3, then the merge of `feat/merged`, the squash of
///   `feat/squashed`, the squash of `feat/later`, and a change to the
///   lines `feat/later` changed
/// - `feat/a` (from m2): a1, a2; `origin/feat/a` at the same commit
/// - `feat/b` (from `feat/a`): b1
/// - `feat/synced` (from m2): s1, a merge of `main` at m3, s2
/// - `feat/old`: at m1, behind `main`; `feat/even`: at `main`'s tip
/// - `feat/merged`, `feat/squashed`, `feat/later`: merged as named
/// - `pages`: a history of its own
/// - `origin/main`: at m2, behind `main`
struct Lineage {
    _tmp: TempDir,
    repo: PathBuf,
    m2: String,
    m3: String,
}

impl Lineage {
    fn commit(&self, message: &str, file: &str) -> String {
        let path = self.repo.join(file);
        let mut content = fs::read_to_string(&path).unwrap_or_default();
        content.push_str(message);
        content.push('\n');
        write(&path, content);
        setup_git(&self.repo, &["add", "-A"]);
        setup_git(&self.repo, &["commit", "-q", "-m", message]);
        self.head()
    }

    fn head(&self) -> String {
        setup_git(&self.repo, &["rev-parse", "HEAD"])
    }

    fn id(&self, rev: &str) -> String {
        setup_git(&self.repo, &["rev-parse", rev])
    }

    fn git(&self, args: &[&str]) {
        setup_git(&self.repo, args);
    }
}

fn lineage() -> Lineage {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    setup_git(&root, &["init", "-q", "-b", "main", "repo"]);
    let mut l = Lineage {
        _tmp: tmp,
        repo: root.join("repo"),
        m2: String::new(),
        m3: String::new(),
    };
    // No background repacking after the setup's commits: a test compares
    // the git folder before and after.
    l.git(&["config", "gc.auto", "0"]);
    l.git(&["config", "maintenance.auto", "false"]);
    l.commit("m1", "main.txt");
    l.git(&["branch", "feat/old"]);
    l.m2 = l.commit("m2", "main.txt");
    l.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);

    l.git(&["checkout", "-q", "-b", "feat/a"]);
    l.commit("a1", "a.txt");
    l.commit("a2", "a.txt");
    l.git(&["update-ref", "refs/remotes/origin/feat/a", "HEAD"]);
    l.git(&["checkout", "-q", "-b", "feat/b"]);
    l.commit("b1", "b.txt");

    l.git(&["checkout", "-q", "-b", "feat/synced", &l.m2]);
    l.commit("s1", "s.txt");
    l.git(&["checkout", "-q", "main"]);
    l.m3 = l.commit("m3", "main.txt");
    l.git(&["checkout", "-q", "feat/synced"]);
    l.git(&["merge", "-q", "--no-ff", "-m", "merge main", "main"]);
    l.commit("s2", "s.txt");

    for name in ["feat/merged", "feat/squashed", "feat/later"] {
        l.git(&["checkout", "-q", "-b", name, "main"]);
        l.commit(&format!("{name} 1"), &format!("{}.txt", &name[5..]));
        l.commit(&format!("{name} 2"), &format!("{}.txt", &name[5..]));
    }
    l.git(&["checkout", "-q", "main"]);
    l.git(&[
        "merge",
        "-q",
        "--no-ff",
        "-m",
        "merge feat/merged",
        "feat/merged",
    ]);
    for name in ["feat/squashed", "feat/later"] {
        l.git(&["merge", "-q", "--squash", name]);
        l.git(&["commit", "-q", "-m", &format!("squash {name}")]);
    }
    // `main` changes the lines `feat/later` added: merging it again now
    // conflicts, so the squash check misses it.
    write(&l.repo.join("later.txt"), "rewritten\n");
    l.git(&["commit", "-q", "-am", "rewrite later.txt"]);
    l.git(&["branch", "feat/even"]);

    l.git(&["checkout", "-q", "--orphan", "pages"]);
    l.git(&["rm", "-rfq", "."]);
    l.commit("p1", "index.html");
    l.git(&["checkout", "-q", "main"]);
    l
}

#[test]
fn finds_the_base_a_branch_split_off_from() {
    let l = lineage();
    let base = |rev: &str| branch_base(&l.repo, rev, None).unwrap();

    // From `main`; its own remote copy, nearer, is never its base.
    let a = base("refs/heads/feat/a").unwrap();
    assert_eq!(a.base, "refs/heads/main");
    assert_eq!(a.fork, l.m2);
    assert!(!a.synced);
    assert_eq!(a.only, [l.id("feat/a"), l.id("feat/a~1")]);
    assert!(!a.more);
    // The remote copy finds the local branch's base too.
    assert_eq!(
        base("refs/remotes/origin/feat/a").unwrap().base,
        "refs/heads/main"
    );

    // From a branch: the nearest one.
    let b = base("refs/heads/feat/b").unwrap();
    assert_eq!(b.base, "refs/heads/feat/a");
    assert_eq!(b.fork, l.id("feat/a"));
    assert_eq!(b.only, [l.id("feat/b")]);

    // `main` merged in: the fork point moves up to that merge's base.
    let synced = base("refs/heads/feat/synced").unwrap();
    assert_eq!(synced.base, "refs/heads/main");
    assert_eq!(synced.fork, l.m3);
    assert!(synced.synced);
    assert_eq!(synced.only.len(), 3, "s2, the merge, s1");

    // A commit id works like its branch.
    assert_eq!(base(&l.id("feat/b")).unwrap().base, "refs/heads/feat/a");
}

/// CD-459: a branch started from another one that then moved on. Each
/// looks like the other's base; neither may hide the other's changes.
#[test]
fn skips_a_base_that_picks_the_branch_back() {
    let l = lineage();
    let base = |rev: &str| branch_base(&l.repo, rev, None).unwrap().unwrap();
    // `feat/eight` (e1, e2), `feat/stacked` from it (st1), then e3.
    l.git(&["checkout", "-q", "-b", "feat/eight", "main"]);
    l.commit("e1", "e1.txt");
    let e2 = l.commit("e2", "e2.txt");
    l.git(&["checkout", "-q", "-b", "feat/stacked"]);
    l.commit("st1", "st.txt");
    l.git(&["checkout", "-q", "feat/eight"]);
    l.commit("e3", "e3.txt");

    let eight = base("refs/heads/feat/eight");
    assert_eq!(eight.base, "refs/heads/main");
    assert_eq!(eight.only.len(), 3, "e3, e2, e1: all its own, not only e3");
    // The child counts from `main` too: more than its own, never fewer.
    let stacked = base("refs/heads/feat/stacked");
    assert_eq!(stacked.base, "refs/heads/main");
    assert_eq!(stacked.only.len(), 3, "st1, e2, e1");
    // A detached worktree at `feat/eight`'s commit gets the same base.
    assert_eq!(base(&l.id("feat/eight")).base, "refs/heads/main");

    // Three deep: `feat/x` (x1), `feat/y` from it (y1), `feat/z` from
    // `feat/y` (z1), then y2. Only `feat/y` and `feat/z` pick each other:
    // both fall back to `feat/x`, not to `main`.
    l.git(&["checkout", "-q", "-b", "feat/x", "main"]);
    l.commit("x1", "x.txt");
    l.git(&["checkout", "-q", "-b", "feat/y"]);
    l.commit("y1", "y.txt");
    l.git(&["checkout", "-q", "-b", "feat/z"]);
    l.commit("z1", "z.txt");
    l.git(&["checkout", "-q", "feat/y"]);
    l.commit("y2", "y.txt");
    for rev in ["refs/heads/feat/y", "refs/heads/feat/z"] {
        let b = base(rev);
        assert_eq!(b.base, "refs/heads/feat/x", "{rev}");
        assert_eq!(b.fork, l.id("feat/x"), "{rev}");
    }

    // The parent before it moved on is still the child's base.
    l.git(&["branch", "-f", "feat/eight", &e2]);
    assert_eq!(
        base("refs/heads/feat/stacked").base,
        "refs/heads/feat/eight"
    );
    assert_eq!(base("refs/heads/feat/stacked").only.len(), 1);
}

/// CD-459 without a trunk: when every branch picks it back, the nearest
/// is still better than no base (only the uncommitted changes).
/// An empty repository whose first branch is `first`, for the CD-459 cases.
fn small_lineage(first: &str) -> Lineage {
    let tmp = TempDir::new("cluediff-test").unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    setup_git(&root, &["init", "-q", "-b", first, "repo"]);
    Lineage {
        _tmp: tmp,
        repo: root.join("repo"),
        m2: String::new(),
        m3: String::new(),
    }
}

#[test]
fn keeps_the_nearest_base_when_no_trunk_is_left() {
    let l = small_lineage("dev");
    l.commit("d1", "dev.txt");
    l.git(&["checkout", "-q", "-b", "feat/p"]);
    l.commit("p1", "p.txt");
    l.git(&["checkout", "-q", "-b", "feat/c"]);
    l.commit("c1", "c.txt");
    l.git(&["checkout", "-q", "feat/p"]);
    l.commit("p2", "p.txt");
    // `dev` is no trunk, but nearer than nothing: `feat/p` skips `feat/c`.
    let p = branch_base(&l.repo, "refs/heads/feat/p", None)
        .unwrap()
        .unwrap();
    assert_eq!(p.base, "refs/heads/dev");
    // Without `dev`, both pick each other and nothing else is left.
    l.git(&["checkout", "-q", "--detach"]);
    l.git(&["branch", "-D", "dev"]);
    let p = branch_base(&l.repo, "refs/heads/feat/p", None)
        .unwrap()
        .unwrap();
    assert_eq!(p.base, "refs/heads/feat/c");
}

/// CD-459 with two children: each child may pick the other by name, but
/// the parent still must not take either.
#[test]
fn skips_a_child_that_ties_with_its_parent() {
    let l = small_lineage("main");
    l.commit("m1", "main.txt");
    l.git(&["checkout", "-q", "-b", "feat/z-parent"]);
    l.commit("p1", "p1.txt");
    l.commit("p2", "p2.txt");
    for child in ["feat/a-child", "feat/b-child"] {
        l.git(&["checkout", "-q", "-b", child, "feat/z-parent"]);
        l.commit(child, &format!("{}.txt", &child[5..]));
    }
    l.git(&["checkout", "-q", "feat/z-parent"]);
    l.commit("p3", "p3.txt");
    let parent = branch_base(&l.repo, "refs/heads/feat/z-parent", None)
        .unwrap()
        .unwrap();
    assert_eq!(parent.base, "refs/heads/main");
    assert_eq!(parent.only.len(), 3, "p3, p2, p1");
}

/// A child rebased onto its moved parent, its pushed copy left behind:
/// the parent is still its base. The stale copy makes the parent look
/// like it picks the child, but the child was built on the parent.
#[test]
fn keeps_the_parent_of_a_rebased_child() {
    let l = small_lineage("main");
    l.commit("m1", "main.txt");
    l.git(&["checkout", "-q", "-b", "feat/parent"]);
    l.commit("p1", "p.txt");
    l.git(&["checkout", "-q", "-b", "feat/child"]);
    l.commit("c1", "c.txt");
    l.git(&["update-ref", "refs/remotes/origin/feat/child", "HEAD"]);
    l.git(&["checkout", "-q", "feat/parent"]);
    l.commit("p2", "p.txt");
    l.git(&["checkout", "-q", "feat/child"]);
    l.git(&["rebase", "-q", "feat/parent"]);
    let child = branch_base(&l.repo, "refs/heads/feat/child", None)
        .unwrap()
        .unwrap();
    assert_eq!(child.base, "refs/heads/feat/parent");
    assert_eq!(child.only, [l.id("feat/child")]);
}

/// A trunk that shares no commit is no base: the skipped child, which
/// does, is better than none.
#[test]
fn skips_a_trunk_of_another_history() {
    let l = small_lineage("main");
    l.commit("m1", "main.txt");
    l.git(&["checkout", "-q", "--orphan", "feat/parent"]);
    l.git(&["rm", "-rfq", "."]);
    l.commit("r0", "docs.txt");
    let p1 = l.commit("p1", "docs.txt");
    l.git(&["checkout", "-q", "-b", "feat/child"]);
    l.commit("c1", "c.txt");
    l.git(&["checkout", "-q", "feat/parent"]);
    l.commit("p2", "p2.txt");
    let parent = branch_base(&l.repo, "refs/heads/feat/parent", None)
        .unwrap()
        .unwrap();
    assert_eq!(parent.base, "refs/heads/feat/child");
    assert_eq!(parent.fork, p1);
}

/// Past `MAX_CHECKED` children, the unchecked ones count as picking the
/// parent back: the trunk after them wins.
#[test]
fn a_trunk_beats_children_past_the_check_limit() {
    let l = small_lineage("main");
    l.commit("m1", "main.txt");
    l.git(&["checkout", "-q", "-b", "feat/a-parent"]);
    l.commit("p1", "p.txt");
    for i in 0..9 {
        let child = format!("feat/c{i}");
        l.git(&["checkout", "-q", "-b", &child, "feat/a-parent"]);
        l.commit(&child, &format!("c{i}.txt"));
    }
    l.git(&["checkout", "-q", "feat/a-parent"]);
    l.commit("p2", "p.txt");
    let parent = branch_base(&l.repo, "refs/heads/feat/a-parent", None)
        .unwrap()
        .unwrap();
    assert_eq!(parent.base, "refs/heads/main");
    assert_eq!(parent.only.len(), 2, "p2, p1");
}

/// A grandchild that picks the skipped child is skipped too: it was
/// started from a branch started from the parent.
#[test]
fn skips_a_grandchild_of_the_parent() {
    let l = small_lineage("main");
    l.commit("m1", "main.txt");
    l.git(&["checkout", "-q", "-b", "feat/a-parent"]);
    l.commit("p1", "p1.txt");
    l.commit("p2", "p2.txt");
    l.git(&["checkout", "-q", "-b", "feat/b-child"]);
    l.commit("c1", "c.txt");
    l.git(&["checkout", "-q", "-b", "feat/c-grandchild"]);
    l.commit("g1", "g.txt");
    l.git(&["checkout", "-q", "feat/a-parent"]);
    l.commit("p3", "p3.txt");
    let parent = branch_base(&l.repo, "refs/heads/feat/a-parent", None)
        .unwrap()
        .unwrap();
    assert_eq!(parent.base, "refs/heads/main");
    assert_eq!(parent.only.len(), 3, "p3, p2, p1");
    // The grandchild keeps the child it was built on.
    let grandchild = branch_base(&l.repo, "refs/heads/feat/c-grandchild", None)
        .unwrap()
        .unwrap();
    assert_eq!(grandchild.base, "refs/heads/feat/b-child");
}

/// A history of its own costs at most two `merge-base` calls, however
/// many branches of another history the repository has.
#[test]
fn another_history_costs_at_most_two_merge_bases() {
    let l = small_lineage("main");
    l.commit("m1", "main.txt");
    for i in 0..6 {
        l.git(&["update-ref", &format!("refs/remotes/origin/b{i}"), "HEAD"]);
    }
    l.git(&["branch", "feat/x"]);
    l.git(&["checkout", "-q", "--orphan", "pages"]);
    l.git(&["rm", "-rfq", "."]);
    l.commit("p1", "index.html");
    GIT_CALLS.set(Some(Vec::new()));
    let base = branch_base(&l.repo, "refs/heads/pages", None).unwrap();
    let calls = GIT_CALLS.take().unwrap();
    assert_eq!(base, None);
    let merge_bases = calls
        .iter()
        .filter(|call| call.args.iter().any(|a| a == "merge-base"))
        .count();
    assert!(merge_bases <= 2, "{merge_bases} merge-base calls");
}

#[test]
fn no_base_for_a_trunk_a_merged_branch_or_another_history() {
    let l = lineage();
    let base = |rev: &str| branch_base(&l.repo, rev, None).unwrap();
    assert_eq!(base("refs/heads/main"), None);
    assert_eq!(base("refs/remotes/origin/main"), None);
    assert_eq!(base("refs/heads/feat/even"), None);
    assert_eq!(base("refs/heads/feat/merged"), None);
    assert_eq!(base("refs/heads/pages"), None);
}

#[test]
fn a_base_chosen_by_hand() {
    let l = lineage();
    let b = branch_base(&l.repo, "refs/heads/feat/b", Some("refs/heads/main"))
        .unwrap()
        .unwrap();
    assert_eq!(b.base, "refs/heads/main");
    assert_eq!(b.fork, l.m2);
    assert_eq!(b.only.len(), 3, "b1, a2, a1");
    // Even for a trunk, and back to nothing when no commit is shared.
    let main = branch_base(&l.repo, "refs/heads/main", Some("refs/heads/feat/a")).unwrap();
    assert_eq!(main.unwrap().fork, l.m2);
    assert_eq!(
        branch_base(&l.repo, "refs/heads/main", Some("refs/heads/pages")).unwrap(),
        None
    );
    // Only a branch, and never an option.
    for wrong in ["HEAD", "refs/tags/v1", "-x", "refs/heads/nope"] {
        assert!(
            branch_base(&l.repo, "refs/heads/feat/b", Some(wrong)).is_err(),
            "{wrong}"
        );
    }
}

#[test]
fn cuts_the_commits_only_on_the_branch() {
    let l = lineage();
    // `MAX_ONLY` + 2 commits on top of `main`, in one `fast-import`.
    let mut stream = String::new();
    for i in 0..lineage::MAX_ONLY + 2 {
        stream.push_str(&format!(
            "commit refs/heads/feat/long\ncommitter T <t@example.com> {i} +0000\ndata 0\n"
        ));
        if i == 0 {
            stream.push_str(&format!("from {}\n", l.id("main")));
        }
        stream.push('\n');
    }
    let mut child = plain_git(&l.repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), stream.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());

    let long = branch_base(&l.repo, "refs/heads/feat/long", None)
        .unwrap()
        .unwrap();
    assert_eq!(long.base, "refs/heads/main");
    assert_eq!(long.only.len(), lineage::MAX_ONLY);
    assert!(long.more);
    assert_eq!(long.only[0], l.id("feat/long"));
}

#[test]
fn finds_merged_and_squash_merged_branches() {
    let l = lineage();
    let merged = merged_branches(&l.repo).unwrap();
    let found: Vec<(&str, &str, bool)> = merged
        .iter()
        .map(|m| (m.refname.as_str(), m.into.as_str(), m.squashed))
        .collect();
    // Not listed: trunks, branches with commits of their own (`feat/a`,
    // `feat/b`, `feat/synced`, `origin/feat/a`, `pages`), `feat/even` at
    // `main`'s tip, `feat/old`, which never had a commit (CD-476), and
    // `feat/later`, whose lines `main` changed again.
    assert_eq!(
        found,
        [
            ("refs/heads/feat/merged", "refs/heads/main", false),
            ("refs/heads/feat/squashed", "refs/heads/main", true),
        ]
    );
}

/// `origin/main` ahead of `main` (merged on GitHub, not pulled yet): the
/// squash check merges into `origin/main`.
#[test]
fn a_squash_merge_not_pulled_yet() {
    let l = lineage();
    l.git(&["checkout", "-q", "-b", "feat/new", "main"]);
    l.commit("n1", "n.txt");
    l.git(&["checkout", "-q", "-b", "github", "main"]);
    l.git(&["merge", "-q", "--squash", "feat/new"]);
    l.git(&["commit", "-q", "-m", "squash feat/new"]);
    l.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    l.git(&["checkout", "-q", "main"]);
    l.git(&["branch", "-q", "-D", "github"]);
    let merged = merged_branches(&l.repo).unwrap();
    let new = merged
        .iter()
        .find(|m| m.refname == "refs/heads/feat/new")
        .unwrap();
    assert_eq!(new.into, "refs/remotes/origin/main");
    assert!(new.squashed);
    // Still found against `main` for a branch `main` squashed.
    let squashed = merged
        .iter()
        .find(|m| m.refname == "refs/heads/feat/squashed")
        .unwrap();
    assert!(squashed.squashed);
}

/// `main` merged in through another branch, not directly: still "last
/// synced with", not "branched from" (Codex review of PR #53).
#[test]
fn synced_through_another_branch() {
    let l = lineage();
    l.git(&["checkout", "-q", "-b", "feat/t", &l.m2]);
    l.commit("t1", "t.txt");
    l.git(&["checkout", "-q", "-b", "integration", "main"]);
    l.commit("i1", "i.txt");
    l.git(&["checkout", "-q", "feat/t"]);
    l.git(&[
        "merge",
        "-q",
        "--no-ff",
        "-m",
        "merge integration",
        "integration",
    ]);
    let base = || {
        branch_base(&l.repo, "refs/heads/feat/t", None)
            .unwrap()
            .unwrap()
    };
    // The nearest base is the integration branch, merged in.
    let t = base();
    assert_eq!(t.base, "refs/heads/integration");
    assert!(t.synced);
    // Once it's deleted, `main`: it came in through that merge too.
    l.git(&["branch", "-q", "-D", "integration"]);
    let t = base();
    assert_eq!(t.base, "refs/heads/main");
    assert_eq!(t.fork, l.id("main"));
    assert!(t.synced);
}

/// A history of its own that merged `main` in: synced, though its own line
/// never meets `main` (Codex review of PR #53, round 2).
#[test]
fn synced_into_a_history_of_its_own() {
    let l = lineage();
    l.git(&["checkout", "-q", "--orphan", "feat/own"]);
    l.git(&["rm", "-rfq", "."]);
    l.commit("o1", "own.txt");
    l.git(&[
        "merge",
        "-q",
        "--allow-unrelated-histories",
        "-m",
        "merge main",
        "main",
    ]);
    let own = branch_base(&l.repo, "refs/heads/feat/own", None)
        .unwrap()
        .unwrap();
    assert_eq!(own.base, "refs/heads/main");
    assert_eq!(own.fork, l.id("main"));
    assert!(own.synced);
}

/// The squash check sees what a branch changed inside a merge, not only in
/// its own commits (Codex review of PR #53).
#[test]
fn a_change_made_in_a_merge_counts() {
    let l = lineage();
    for name in ["feat/clean", "feat/edited", "feat/kept"] {
        l.git(&["checkout", "-q", "-b", name, "main"]);
        l.commit(&format!("{name} 1"), &format!("{}.txt", &name[5..]));
    }
    l.git(&["checkout", "-q", "main"]);
    l.commit("m4", "main.txt");
    // `feat/kept` merges `main` keeping its own `main.txt` (as when a
    // conflict is resolved its way): squashing it would undo m4.
    l.git(&["checkout", "-q", "feat/kept"]);
    l.git(&[
        "merge",
        "-q",
        "-s",
        "ours",
        "-m",
        "merge main, keep ours",
        "main",
    ]);
    // Both merge `main` in; `feat/edited` also adds a file in that merge.
    l.git(&["checkout", "-q", "feat/clean"]);
    l.git(&["merge", "-q", "--no-ff", "-m", "merge main", "main"]);
    l.git(&["checkout", "-q", "feat/edited"]);
    l.git(&["merge", "-q", "--no-ff", "--no-commit", "main"]);
    write(&l.repo.join("in-merge.txt"), "only in the merge\n");
    l.git(&["add", "-A"]);
    l.git(&["commit", "-q", "-m", "merge main, and more"]);
    // `main` takes `feat/clean` whole, and only the commit of `feat/edited`.
    l.git(&["checkout", "-q", "main"]);
    l.git(&["merge", "-q", "--squash", "feat/clean"]);
    l.git(&["commit", "-q", "-m", "squash feat/clean"]);
    l.git(&["cherry-pick", &l.id("feat/edited^1")]);
    l.git(&["cherry-pick", &l.id("feat/kept^1")]);
    let merged = merged_branches(&l.repo).unwrap();
    let names: Vec<&str> = merged.iter().map(|m| m.refname.as_str()).collect();
    assert!(names.contains(&"refs/heads/feat/clean"), "{names:?}");
    assert!(!names.contains(&"refs/heads/feat/edited"), "{names:?}");
    assert!(!names.contains(&"refs/heads/feat/kept"), "{names:?}");
}

/// A file made executable is a change the trunk must have too (Codex
/// review of PR #53): same content, another mode.
#[test]
fn a_mode_change_counts() {
    let l = lineage();
    l.git(&["checkout", "-q", "-b", "feat/exec", "main"]);
    l.git(&["update-index", "--chmod=+x", "main.txt"]);
    l.git(&["commit", "-q", "-m", "make main.txt executable"]);
    let merged = merged_branches(&l.repo).unwrap();
    assert!(
        !merged.iter().any(|m| m.refname == "refs/heads/feat/exec"),
        "{merged:?}"
    );
}

/// Submodule pointers to commits only the submodule has: compared as
/// pointers, and they don't stop the other branches' check (Codex review
/// of PR #53).
#[test]
fn submodule_pointers() {
    let l = lineage();
    let pointer = |n: char| format!("160000,{},lib", n.to_string().repeat(40));
    for (name, n) in [("feat/sub", '1'), ("feat/other-sub", '2')] {
        l.git(&["checkout", "-q", "-b", name, "main"]);
        l.git(&["update-index", "--add", "--cacheinfo", &pointer(n)]);
        l.git(&["commit", "-q", "-m", name]);
    }
    // `main` takes `feat/sub`'s pointer, as a squash merge would.
    l.git(&["checkout", "-q", "main"]);
    l.git(&["update-index", "--add", "--cacheinfo", &pointer('1')]);
    l.git(&["commit", "-q", "-m", "squash feat/sub"]);
    let merged = merged_branches(&l.repo).unwrap();
    let found: Vec<(&str, bool)> = merged
        .iter()
        .map(|m| (m.refname.as_str(), m.squashed))
        .collect();
    assert_eq!(
        found,
        [
            // Not `feat/even`, behind `main` now: it never had a commit.
            ("refs/heads/feat/merged", false),
            ("refs/heads/feat/squashed", true),
            ("refs/heads/feat/sub", true),
        ]
    );
}

/// The branches [`merged_branches`] lists: name without `refs/`, and
/// whether it is unclear that they were merged.
fn merged_or_unclear(l: &Lineage) -> Vec<(String, bool)> {
    merged_branches(&l.repo)
        .unwrap()
        .into_iter()
        .map(|m| (m.refname["refs/".len()..].to_string(), m.unclear))
        .collect()
}

/// CD-476: a branch that never had a commit isn't merged once `main` moves
/// on. It still starts at the commit of `main` it is on.
#[test]
fn a_branch_without_commits_is_not_merged_when_main_moves_on() {
    let l = small_lineage("main");
    let m1 = l.commit("m1", "main.txt");
    l.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    l.git(&["branch", "from-head"]);
    l.git(&["branch", "--no-track", "from-remote", "origin/main"]);
    l.git(&["branch", "from-id", &m1]);
    l.git(&["branch", "before-rename", "main"]);
    l.git(&["branch", "-m", "before-rename", "renamed"]);
    // As agents make their folders.
    let agent = l.repo.with_file_name("agent");
    let agent = agent.to_str().unwrap();
    l.git(&["worktree", "add", "-q", "-b", "agent", agent, "main"]);
    let m2 = l.commit("m2", "main.txt");
    // Moved up to `main`, still without a commit of its own.
    l.git(&["checkout", "-q", "-b", "moved-up", &m1]);
    l.git(&["merge", "-q", "--ff-only", "main"]);
    l.git(&["checkout", "-q", "main"]);
    l.commit("m3", "main.txt");
    // `origin/main` moved on too: at one of its tips, a branch isn't merged anyway.
    l.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);

    assert_eq!(merged_or_unclear(&l), []);
    for (name, fork) in [
        ("from-head", &m1),
        ("from-remote", &m1),
        ("from-id", &m1),
        ("renamed", &m1),
        ("agent", &m1),
        ("moved-up", &m2),
    ] {
        let rev = format!("refs/heads/{name}");
        let base = branch_base(&l.repo, &rev, None).unwrap();
        let expected = BranchBase {
            base: "refs/heads/main".to_string(),
            fork: fork.clone(),
            synced: false,
            only: Vec::new(),
            more: false,
        };
        assert_eq!(base, Some(expected), "{name}");
    }
}

/// A branch `main` simply moved up to (a fast-forward) was merged: it had
/// commits of its own, also when it was rebased first.
#[test]
fn a_fast_forward_merge_is_merged() {
    let l = small_lineage("main");
    l.commit("m1", "main.txt");
    l.git(&["checkout", "-q", "-b", "feat/ff"]);
    l.commit("f1", "f.txt");
    l.git(&["checkout", "-q", "-b", "feat/rebased", "main"]);
    l.commit("r1", "r.txt");
    l.git(&["checkout", "-q", "main"]);
    l.git(&["merge", "-q", "--ff-only", "feat/ff"]);
    l.git(&["checkout", "-q", "feat/rebased"]);
    l.git(&["rebase", "-q", "main"]);
    l.git(&["checkout", "-q", "main"]);
    l.git(&["merge", "-q", "--ff-only", "feat/rebased"]);
    l.commit("m2", "main.txt");
    // Rebased by a pull.
    l.git(&["checkout", "-q", "-b", "feat/pulled", "main~1"]);
    l.commit("p1", "p.txt");
    l.git(&["pull", "-q", "--rebase", ".", "main"]);
    l.git(&["checkout", "-q", "main"]);
    l.git(&["merge", "-q", "--ff-only", "feat/pulled"]);
    // Moved up to `main` after its merge: still merged.
    l.git(&["checkout", "-q", "feat/ff"]);
    l.git(&["merge", "-q", "--ff-only", "main"]);
    l.git(&["checkout", "-q", "main"]);
    l.commit("m3", "main.txt");

    assert_eq!(
        merged_or_unclear(&l),
        [
            ("heads/feat/ff".to_string(), false),
            ("heads/feat/pulled".to_string(), false),
            ("heads/feat/rebased".to_string(), false),
        ]
    );
    for rev in [
        "refs/heads/feat/ff",
        "refs/heads/feat/pulled",
        "refs/heads/feat/rebased",
    ] {
        assert_eq!(branch_base(&l.repo, rev, None).unwrap(), None, "{rev}");
    }
}

/// Where the reflog can't tell a new branch from a fast-forward merge, the
/// branch is listed as unclear, and gets no base.
#[test]
fn unclear_whether_a_branch_was_merged() {
    let l = small_lineage("main");
    l.commit("m1", "main.txt");
    // A copy of `main`, whose reflog holds `main`'s commits.
    l.git(&["branch", "-c", "main", "copied"]);
    // A colleague's branch with a commit, checked out here: its reflog says
    // only where it was created from.
    l.git(&["checkout", "-q", "-b", "theirs"]);
    l.commit("t1", "t.txt");
    l.git(&["update-ref", "refs/remotes/origin/theirs", "HEAD"]);
    l.git(&["checkout", "-q", "main"]);
    l.git(&["branch", "-q", "-D", "theirs"]);
    l.git(&["branch", "--no-track", "theirs", "origin/theirs"]);
    l.git(&["merge", "-q", "--ff-only", "theirs"]);
    l.git(&["branch", "no-log"]);
    fs::remove_file(l.repo.join(".git/logs/refs/heads/no-log")).unwrap();
    // Two commits, one taken back: the last entry is the reset.
    l.git(&["checkout", "-q", "-b", "reset"]);
    l.commit("r1", "r.txt");
    l.commit("r2", "r.txt");
    l.git(&["reset", "-q", "--hard", "HEAD~1"]);
    l.git(&["checkout", "-q", "main"]);
    l.git(&["merge", "-q", "--ff-only", "reset"]);
    // Without a reflog too, a merge commit shows a real merge.
    l.git(&["checkout", "-q", "-b", "joined"]);
    l.commit("j1", "j.txt");
    l.git(&["checkout", "-q", "main"]);
    l.git(&["merge", "-q", "--no-ff", "-m", "merge joined", "joined"]);
    fs::remove_file(l.repo.join(".git/logs/refs/heads/joined")).unwrap();

    assert_eq!(
        merged_or_unclear(&l),
        [
            ("heads/copied".to_string(), true),
            ("heads/joined".to_string(), false),
            ("heads/no-log".to_string(), true),
            ("heads/reset".to_string(), true),
            ("heads/theirs".to_string(), true),
            ("remotes/origin/theirs".to_string(), true),
        ]
    );
    for name in ["joined", "no-log", "reset", "theirs"] {
        let rev = format!("refs/heads/{name}");
        assert_eq!(branch_base(&l.repo, &rev, None).unwrap(), None, "{name}");
    }
}

#[test]
fn no_trunk_nothing_merged() {
    let l = lineage();
    l.git(&["branch", "-q", "-m", "main", "trunk"]);
    l.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    assert_eq!(merged_branches(&l.repo).unwrap(), []);
}

/// The squash check's merges write their trees aside: the repository's
/// git folder stays exactly as it was.
#[test]
fn the_squash_check_writes_nothing_to_the_repository() {
    let l = lineage();
    let git_dir = l.repo.join(".git");
    let before = tree_state(&git_dir);
    let merged = merged_branches(&l.repo).unwrap();
    assert!(merged.iter().any(|m| m.squashed));
    let after = tree_state(&git_dir);
    let changed: Vec<&PathBuf> = before
        .keys()
        .chain(after.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();
    assert!(changed.is_empty(), "{changed:?}");
}

/// How long the base and the merged branches take with many branches: 300
/// commits on `main`, 400 branches (200 local, 200 remote copies) of 2
/// commits each, half of them squash-merged. Run with `cargo test --lib
/// times_lineage -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn times_lineage_with_many_branches() {
    let l = lineage();
    let branches = 200;
    let mut stream = String::new();
    let file = |path: &str, content: &str| {
        format!(
            "M 100644 inline {path}\ndata {}\n{content}\n",
            content.len()
        )
    };
    let commit = |r: &str, time: usize, from: Option<String>, change: String| {
        let from = from.map(|f| format!("from {f}\n")).unwrap_or_default();
        format!("commit {r}\ncommitter T <t@example.com> {time} +0000\ndata 0\n{from}{change}\n")
    };
    // Dates after the sample's commits: git's walks expect a commit to be
    // newer than its parents.
    let mut time = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize
        + 60;
    for i in 0..300 {
        let from = (i == 0).then(|| l.id("main"));
        stream.push_str(&commit(
            "refs/heads/main",
            time,
            from,
            file("main.txt", &format!("m{i}")),
        ));
        stream.push_str(&format!("reset refs/tags/m{i}\nfrom refs/heads/main\n\n"));
        time += 1;
    }
    for b in 0..branches {
        let r = format!("refs/heads/feat/b{b}");
        let path = format!("f{b}.txt");
        stream.push_str(&commit(
            &r,
            time,
            Some(format!("refs/tags/m{}", b % 300)),
            file(&path, "one"),
        ));
        stream.push_str(&commit(&r, time + 1, None, file(&path, "one\ntwo")));
        stream.push_str(&format!(
            "reset refs/remotes/origin/feat/b{b}\nfrom {r}\n\n"
        ));
        time += 2;
    }
    for b in (0..branches).step_by(2) {
        let path = format!("f{b}.txt");
        stream.push_str(&commit(
            "refs/heads/main",
            time,
            None,
            file(&path, "one\ntwo"),
        ));
        time += 1;
    }
    let mut child = plain_git(&l.repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), stream.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    let tags = setup_git(
        &l.repo,
        &["for-each-ref", "--format=delete %(refname)", "refs/tags"],
    );
    let mut child = plain_git(&l.repo)
        .args(["update-ref", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(
        child.stdin.as_mut().unwrap(),
        format!("{tags}\n").as_bytes(),
    )
    .unwrap();
    assert!(child.wait().unwrap().success());

    let start = Instant::now();
    let merged = merged_branches(&l.repo).unwrap();
    println!(
        "merged branches: {} ms, {} found",
        start.elapsed().as_millis(),
        merged.len()
    );
    // The local and the remote copy of each even branch, and the sample's.
    assert_eq!(merged.iter().filter(|m| m.squashed).count(), branches + 1);
    let start = Instant::now();
    let base = branch_base(&l.repo, "refs/heads/feat/b199", None)
        .unwrap()
        .unwrap();
    println!(
        "branch base: {} ms ({})",
        start.elapsed().as_millis(),
        base.base
    );
}

// ---------------------------------------------------------------------------
// Watching (T160, see `watch.rs`)
// ---------------------------------------------------------------------------

#[test]
fn watch_targets_are_the_worktree_sides_and_the_git_folder() {
    let s = sample();
    let common = s.repo.join(".git");
    let targets = watch_targets(&s.repo, &[rev("main"), wt(&s.agent)]).unwrap();
    assert_eq!(targets.worktrees, std::slice::from_ref(&s.agent));
    assert_eq!(targets.common, common);
    // From the other worktree, both worktrees, each once.
    let both = watch_targets(&s.agent, &[wt(&s.repo), wt(&s.agent)]).unwrap();
    assert_eq!(both.worktrees, [s.repo.clone(), s.agent.clone()]);
    assert_eq!(both.common, common);
    let same = watch_targets(&s.repo, &[wt(&s.agent), wt(&s.agent)]).unwrap();
    assert_eq!(same.worktrees, std::slice::from_ref(&s.agent));
    // Branches only: the git folder, for moved refs.
    let revs = watch_targets(&s.repo, &[rev("main"), rev("feature")]).unwrap();
    assert!(revs.worktrees.is_empty());
    // No sides yet (no commit, so no `main`): the git folder alone.
    let none = watch_targets(&s.repo, &[]).unwrap();
    assert!(none.worktrees.is_empty());
    assert_eq!(none.common, common);
}

#[test]
fn watch_targets_refuse_a_folder_that_is_not_a_worktree() {
    let s = sample();
    let other = s.tmp.path().join("other");
    fs::create_dir_all(&other).unwrap();
    let error = watch_targets(&s.repo, &[wt(&other)]).unwrap_err();
    assert!(
        error.contains("is not a worktree of this repository"),
        "{error}"
    );
    let three = [rev("main"), rev("main"), rev("main")];
    assert!(watch_targets(&s.repo, &three).is_err());
}

/// ClueDiff's own reads never start a refresh: comparing a watched
/// worktree (hashing its files, linking the repository's objects, reading
/// its index) tells the page nothing. A change by someone else does.
#[cfg(unix)]
#[test]
fn comparing_a_watched_worktree_tells_nothing() {
    use crate::watch::{Signal, start_with};
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    let s = sample_on_private_disk();
    let targets = watch_targets(&s.repo, &[wt(&s.repo), wt(&s.agent)]).unwrap();
    // The sample's own writes, which FSEvents may still report: before the
    // watch, and counted from zero after its start.
    std::thread::sleep(Duration::from_millis(300));
    let changed = Arc::new(AtomicUsize::new(0));
    let count = changed.clone();
    let quiet = Duration::from_millis(300);
    let _watch = start_with(targets, quiet, Duration::from_secs(5), move |signal| {
        if signal == Signal::Changed {
            count.fetch_add(1, Ordering::SeqCst);
        }
    })
    .unwrap();
    // FSEvents starts reporting a moment after the stream starts.
    std::thread::sleep(Duration::from_millis(300) + 2 * quiet);
    changed.store(0, Ordering::SeqCst);

    for (a, b) in [
        (rev("main"), wt(&s.agent)),
        (wt(&s.repo), wt(&s.agent)),
        (wt(&s.agent), wt(&s.agent)),
    ] {
        let comparison = compare_with(&s.repo, &a, &b, Options::default()).unwrap();
        let ids: Vec<String> = comparison.files().iter().map(|f| f.id()).collect();
        for id in &ids {
            comparison.file_contents(id).unwrap();
        }
        comparison.line_counts(&ids).unwrap();
        drop(comparison);
    }
    list_worktrees(&s.repo).unwrap();
    list_branches(&s.repo).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        changed.load(Ordering::SeqCst),
        0,
        "ClueDiff's own reads started a refresh"
    );

    // A commit in the agent's worktree moves its branch.
    setup_git(&s.agent, &["commit", "-q", "-m", "agent work"]);
    let end = Instant::now() + Duration::from_secs(10);
    while changed.load(Ordering::SeqCst) == 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(changed.load(Ordering::SeqCst), 1);
}
