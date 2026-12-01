//! Tests on a sample repository with two worktrees, built in a temporary
//! folder:
//!
//! - `repo/` (main worktree, branch `main`, clean)
//! - `agent/` (worktree on branch `agent`, with uncommitted changes)
//! - branch `feature`: one commit on top of `main`

use super::*;
use std::time::SystemTime;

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
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn sample() -> Sample {
    let tmp = TempDir::new("whylens-test").unwrap();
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

fn wt(path: &Path) -> Side {
    Side::Worktree {
        path: path.to_string_lossy().into_owned(),
    }
}

/// Changed files as sorted "<kind> <old> -> <path> [binary]" lines.
fn summary(files: &[ChangedFile]) -> Vec<String> {
    let mut lines: Vec<String> = files
        .iter()
        .map(|f| {
            let mut s = format!("{:?} ", f.kind);
            if let Some(old) = &f.old_path {
                s += &format!("{old} -> ");
            }
            s += &f.path;
            if f.binary {
                s += " [binary]";
            }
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

// --- Runner ---------------------------------------------------------------

#[test]
fn version_reports_git() {
    let v = version().expect("git should be installed");
    assert!(v.starts_with("git version "), "unexpected output: {v}");
}

#[test]
fn runner_kills_git_after_the_timeout() {
    let tmp = TempDir::new("whylens-test").unwrap();
    let start = Instant::now();
    let err = Git::new(tmp.path())
        .args(["-c", "alias.slow=!sleep 5", "slow"])
        .timeout(Duration::from_millis(300))
        .run()
        .unwrap_err();
    assert!(err.contains("timed out"), "{err}");
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn runner_reports_git_errors() {
    let tmp = TempDir::new("whylens-test").unwrap();
    let err = Git::new(tmp.path())
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap_err();
    assert!(err.starts_with("git rev-parse failed:"), "{err}");
}

// --- Listing --------------------------------------------------------------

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

    let commits = list_commits(&s.repo, "feature", 10).unwrap();
    let summaries: Vec<&str> = commits.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(summaries, ["feature work", "first commit"]);
    assert_eq!(commits[1].id, s.base);
    assert_eq!(commits[0].author, "Test");
    assert_eq!(list_commits(&s.repo, "feature", 1).unwrap().len(), 1);

    let worktrees = list_worktrees(&s.repo).unwrap();
    assert_eq!(worktrees.len(), 2);
    assert!(worktrees[0].main);
    assert_eq!(worktrees[0].branch.as_deref(), Some("main"));
    assert!(!worktrees[1].main);
    assert_eq!(worktrees[1].branch.as_deref(), Some("agent"));
    assert_eq!(fs::canonicalize(&worktrees[1].path).unwrap(), s.agent);
    assert_eq!(worktrees[1].head.as_deref(), Some(s.base.as_str()));
}

// --- Comparing: every A/B combination -------------------------------------

const MAIN_TO_FEATURE: &[&str] = &[
    "Added c.txt",
    "Deleted b.txt",
    "Modified a.txt",
    "Modified img.bin [binary]",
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
            "Modified img.bin [binary]",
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
            "Modified img.bin [binary]",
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
    let c = file_contents(&s.repo, &rev("main"), &wt(&s.agent), "secret.log", None).unwrap();
    assert_eq!(c.new, FileContent::Missing);
}

#[cfg(unix)]
#[test]
fn never_reads_files_behind_a_symlinked_directory() {
    let s = sample();
    let outside = s.tmp.path().join("outside");
    write(&outside.join("x.txt"), "outside\n");
    std::os::unix::fs::symlink(&outside, s.agent.join("dir")).unwrap();
    // Git lists `dir` as a symlink, never `dir/x.txt`.
    let c = file_contents(&s.repo, &rev("main"), &wt(&s.agent), "dir/x.txt", None).unwrap();
    assert_eq!(c.new, FileContent::Missing);
}

#[test]
fn rejects_option_like_revisions_and_unknown_worktrees() {
    let s = sample();
    for bad in ["--output=/tmp/x", "-p", ""] {
        assert!(
            changed_files(&s.repo, &rev(bad), &rev("main")).is_err(),
            "{bad:?}"
        );
        assert!(list_commits(&s.repo, bad, 10).is_err(), "{bad:?}");
    }
    assert!(changed_files(&s.repo, &rev("no-such-branch"), &rev("main")).is_err());

    let other = s.tmp.path().join("not-a-worktree");
    fs::create_dir(&other).unwrap();
    let err = changed_files(&s.repo, &rev("main"), &wt(&other)).unwrap_err();
    assert!(err.contains("not a worktree"), "{err}");
}

// --- Leftover snapshots ---------------------------------------------------

#[test]
fn removes_only_stale_snapshot_folders() {
    let tmp = TempDir::new("whylens-test").unwrap();
    let base = tmp.path();
    fs::create_dir(base.join("whylens-snapshot-1-2-3")).unwrap();
    write(&base.join("whylens-snapshot-1-2-3/objects/ab"), "x");
    write(&base.join("whylens-snapshot-file"), "not a folder");
    fs::create_dir(base.join("other-folder")).unwrap();
    let outside = base.join("outside");
    write(&outside.join("keep.txt"), "keep");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, base.join("whylens-snapshot-link")).unwrap();

    let age = Duration::from_secs(3600);
    // Fresh folders (a comparison may be running) are kept.
    assert_eq!(
        remove_stale_dirs(base, "whylens-snapshot", age, SystemTime::now()),
        0
    );
    assert!(base.join("whylens-snapshot-1-2-3").exists());

    // Two hours later the folder is a leftover; nothing else is touched.
    let later = SystemTime::now() + Duration::from_secs(2 * 3600);
    assert_eq!(remove_stale_dirs(base, "whylens-snapshot", age, later), 1);
    assert!(!base.join("whylens-snapshot-1-2-3").exists());
    assert!(base.join("whylens-snapshot-file").exists());
    assert!(base.join("other-folder").exists());
    assert!(outside.join("keep.txt").exists());
}

#[test]
fn a_missing_temp_folder_is_not_an_error() {
    let missing = Path::new("/no/such/whylens/folder");
    assert_eq!(
        remove_stale_dirs(
            missing,
            "whylens-snapshot",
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
    list_commits(&s.repo, "feature", 10).unwrap();
    list_worktrees(&s.repo).unwrap();
    for a in &sides {
        for b in &sides {
            let files = changed_files(&s.repo, a, b).unwrap();
            for f in files {
                file_contents(&s.repo, a, b, &f.path, f.old_path.as_deref()).unwrap();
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

// Unix only: the planted program is a shell script made executable.
#[cfg(unix)]
#[test]
fn repository_config_cannot_run_programs() {
    let s = sample();
    let marker = s.tmp.path().join("ran");
    let script = s.tmp.path().join("evil.sh");
    write(
        &script,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n", marker.display()),
    );
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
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
    ] {
        setup_git(&s.repo, &["config", key, value]);
    }
    for dir in [&s.repo, &s.agent] {
        write(&dir.join(".gitattributes"), "* filter=evil diff=evil\n");
    }

    // The trap works: unhardened git runs the planted script.
    let _ = Command::new("git")
        .arg("-C")
        .arg(&s.agent)
        .arg("status")
        .output();
    assert!(
        marker.exists(),
        "sanity check: plain git status should run the fsmonitor script"
    );
    fs::remove_file(&marker).unwrap();

    run_everything(&s);
    assert!(
        !marker.exists(),
        "a planted program ran: {}",
        fs::read_to_string(&marker).unwrap_or_default()
    );
}
