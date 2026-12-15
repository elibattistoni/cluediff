//! A pull request's commits (see `git/pull.rs`), downloaded from another
//! repository on this computer standing for GitHub.

use super::*;
use crate::git::pull::{self, Pulled, Remote};
use std::sync::atomic::AtomicBool;

/// The sample repository, and a server that has more: `main` one commit
/// ahead (`newer`), and a pull request of two commits on top of the sample's
/// `main`, the second one its `head`.
struct Server {
    sample: Sample,
    path: PathBuf,
    newer: String,
    first: String,
    head: String,
}

fn commit(dir: &Path, name: &str, content: &str) -> String {
    write(&dir.join(name), content);
    setup_git(dir, &["add", "."]);
    setup_git(dir, &["commit", "-q", "-m", &format!("Change {name}")]);
    setup_git(dir, &["rev-parse", "HEAD"])
}

fn server() -> Server {
    server_of(sample())
}

fn server_of(sample: Sample) -> Server {
    let path = sample.repo.parent().unwrap().join("server");
    let root = sample.repo.parent().unwrap().to_path_buf();
    setup_git(&root, &["clone", "-q", &git_path(&sample.repo), "server"]);
    setup_git(&path, &["checkout", "-q", "-b", "pr", &sample.base]);
    let first = commit(&path, "a.txt", "alpha, changed\n");
    let head = commit(&path, "new.txt", "new\n");
    setup_git(&path, &["checkout", "-q", "main"]);
    let newer = commit(&path, "b.txt", "bravo, changed on main\n");
    Server {
        sample,
        path,
        newer,
        first,
        head,
    }
}

impl Server {
    fn remote(&self) -> Remote {
        Remote::local(file_url(&self.path))
    }

    fn open(&self) -> Result<Pulled, String> {
        open_pull(&self.sample.repo, &self.remote(), &self.newer, &self.head)
    }
}

fn open_pull(repo: &Path, from: &Remote, base: &str, head: &str) -> Result<Pulled, String> {
    Pulled::open(repo, from, base, head, &AtomicBool::new(false))
}

fn paths(comparison: &Comparison) -> Vec<String> {
    comparison.files().iter().map(|f| label(&f.path)).collect()
}

fn has(repo: &Path, id: &str) -> bool {
    plain_git(repo)
        .args(["cat-file", "-e", id])
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
fn shows_a_pull_request_the_repository_doesnt_have() {
    let s = server();
    let repo = &s.sample.repo;
    assert!(!has(repo, &s.head) && !has(repo, &s.newer));
    let before = tree_state(&repo.join(".git"));

    let pulled = s.open().unwrap();
    assert_eq!(pulled.head(), s.head);
    assert_eq!(pulled.split_off(), s.sample.base);
    let ids: Vec<&str> = pulled.commits().iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, [&s.first, &s.head], "oldest first");
    assert_eq!(pulled.total(), 2);

    // All of it: what main got meanwhile (b.txt) isn't part of it.
    let whole = pulled.compare(repo, None).unwrap();
    assert_eq!(paths(&whole), ["a.txt", "new.txt"]);
    let contents = whole.file_contents("a.txt").unwrap();
    assert!(matches!(contents.old, FileContent::Text { text } if text == "alpha\n"));
    assert!(matches!(contents.new, FileContent::Text { text } if text == "alpha, changed\n"));
    let counts = whole.line_counts(&["new.txt".to_owned()]).unwrap();
    assert_eq!(counts[0].as_ref().unwrap().added, 1);

    // One commit at a time.
    let one = pulled.compare(repo, Some(&s.first)).unwrap();
    assert_eq!(paths(&one), ["a.txt"]);
    let one = pulled.compare(repo, Some(&s.head)).unwrap();
    assert_eq!(paths(&one), ["new.txt"]);
    // Only its own commits.
    for other in [&s.newer, &s.sample.base, "main", "--all", ""] {
        assert!(pulled.compare(repo, Some(other)).is_err(), "{other}");
    }

    // A comparison outlives the pull request it came from.
    drop(pulled);
    assert!(whole.file_contents("new.txt").is_ok());
    assert!(!has(repo, &s.head));
    assert_eq!(before, tree_state(&repo.join(".git")), "repository changed");
}

/// A pull request with a file the repository has already: that object comes
/// with it, and the repository's own keeps its date (the view shares its
/// file).
#[test]
fn the_download_leaves_objects_already_there_alone() {
    let s = server();
    let repo = &s.sample.repo;
    let published = &s.sample.base;
    setup_git(repo, &["update-ref", "refs/remotes/origin/main", published]);
    write(&repo.join("mine.txt"), "new\n");
    setup_git(repo, &["hash-object", "-w", "mine.txt"]);
    let before = tree_state(&repo.join(".git"));
    s.open().unwrap();
    assert!(
        before == tree_state(&repo.join(".git")),
        "repository changed"
    );
}

/// With every commit there, nothing is asked: there is no such server.
#[test]
fn downloads_nothing_it_has() {
    let s = sample();
    let nowhere = Remote::local(file_url(&s.repo.join("nowhere")));
    let feature = setup_git(&s.repo, &["rev-parse", "feature"]);
    let pulled = open_pull(&s.repo, &nowhere, &s.base, &feature).unwrap();
    assert_eq!(pulled.total(), 1);
    assert!(!pulled.compare(&s.repo, None).unwrap().files().is_empty());
}

/// The repository's config names a file outside it: opened while the
/// download looks for what the repository has, it would hang (a FIFO) or
/// reach a file of the config's choice.
#[cfg(unix)]
#[test]
fn the_download_never_reads_the_repositorys_config() {
    let s = server();
    let repo = &s.sample.repo;
    let trap = Tripwire::new(repo.parent().unwrap().join("outside.cfg"));
    let config = repo.join(".git").join("config");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str(&format!("[include]\n\tpath = {}\n", trap.text()));
    // Not for the private view either, were it ever copied there.
    text.push_str("[core]\n\talternateRefsCommand = exit 1\n");
    fs::write(&config, text).unwrap();

    let pulled = s.open().unwrap();
    assert_eq!(pulled.total(), 2);
    assert_eq!(pulled.compare(repo, None).unwrap().files().len(), 2);
    assert!(trap.untouched(), "the repository's include was opened");

    // The trap works: a download that borrows from the repository itself
    // opens the file its config names.
    let trap = Tripwire::new(repo.parent().unwrap().join("again.cfg"));
    fs::write(&config, format!("[include]\n\tpath = {}\n", trap.text())).unwrap();
    let root = repo.parent().unwrap();
    setup_git(root, &["init", "-q", "--bare", "borrower"]);
    run_sanity(
        plain_git(&root.join("borrower"))
            .env(
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                repo.join(".git").join("objects"),
            )
            .args(["fetch", "-q", &file_url(&s.path), "pr"]),
    );
    assert!(trap.opened());
}

/// The repository's multi-pack index names a file outside it: neither the
/// download nor what reads the commits afterwards opens it.
#[cfg(unix)]
#[test]
fn the_download_never_trusts_the_repositorys_pack_index() {
    let s = server_of(packed_sample());
    let repo = &s.sample.repo;
    let root = repo.parent().unwrap().to_path_buf();
    let name = misleading_pack_index(repo, &root);
    let trap = Tripwire::new(root.join(&name));
    // The private folders go in `root`: the name leads there from them too.
    PRIVATE_DIR.with(|dir| *dir.borrow_mut() = Some(root.clone()));

    // The trap works: a git that borrows from the view, with the index on.
    let (_, view) = open(repo).unwrap();
    setup_git(&root, &["init", "-q", "--bare", "borrower"]);
    run_sanity(
        plain_git(&root.join("borrower"))
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", view.objects_folder())
            .args(["cat-file", "-p", &s.sample.base]),
    );
    assert!(trap.opened());
    let trap = trap.rearm();

    let files = s
        .open()
        .and_then(|pulled| pulled.compare(repo, None))
        .map(|whole| paths(&whole));
    PRIVATE_DIR.with(|dir| *dir.borrow_mut() = None);
    assert_eq!(files.unwrap(), ["a.txt", "new.txt"]);
    assert!(trap.untouched(), "git opened the file the index names");
}

/// The server hears which commits the repository has, to send only the
/// others: those a remote has, not the user's unpublished ones.
#[test]
fn the_download_keeps_unpublished_commits_to_itself() {
    let s = server();
    let repo = &s.sample.repo;
    let published = &s.sample.base;
    setup_git(repo, &["update-ref", "refs/remotes/origin/main", published]);
    setup_git(repo, &["checkout", "-q", "-b", "secret"]);
    let secret = commit(repo, "secret.txt", "not yet\n");

    let (_, view) = open(repo).unwrap();
    let folder = TempDir::new("cluediff-test").unwrap();
    let git_dir = crate::git::private_git_dir("sha1", folder.path(), "git").unwrap();
    let deadline = Instant::now() + DEFAULT_TIMEOUT;
    let said = folder.path().join("said");
    let mut cmd = pull::command(&view, folder.path(), &git_dir, &s.remote(), deadline).unwrap();
    cmd.env("GIT_TRACE_PACKET", &said)
        .arg(format!("+{}:refs/cluediff/x", s.head));
    run_sanity(&mut cmd);
    let said = fs::read_to_string(said).unwrap();
    assert!(said.contains(&format!("have {published}")), "{said}");
    assert!(!said.contains(&secret), "{said}");
}

/// The app quits: the download ends, and its folder goes with it.
#[test]
fn a_download_can_be_stopped() {
    let s = server();
    let stop = AtomicBool::new(true);
    let stopped = Pulled::open(&s.sample.repo, &s.remote(), &s.newer, &s.head, &stop);
    assert_eq!(stopped.err().unwrap(), "git fetch was stopped.");
}

/// The base merged into the branch: its commits aren't the pull request's,
/// and the merge is compared with its first parent.
#[test]
fn a_merge_of_the_base_brings_no_commits_of_its_own() {
    let s = server();
    setup_git(&s.path, &["checkout", "-q", "pr"]);
    setup_git(&s.path, &["merge", "-q", "-m", "Merge main", "main"]);
    let head = setup_git(&s.path, &["rev-parse", "HEAD"]);
    let pulled = open_pull(&s.sample.repo, &s.remote(), &s.newer, &head).unwrap();
    let ids: Vec<&str> = pulled.commits().iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, [&s.first, &s.head, &head]);
    assert_eq!(pulled.split_off(), s.newer);
    let whole = pulled.compare(&s.sample.repo, None).unwrap();
    assert_eq!(paths(&whole), ["a.txt", "new.txt"]);
    let merge = pulled.compare(&s.sample.repo, Some(&head)).unwrap();
    assert_eq!(paths(&merge), ["b.txt"]);
}

#[test]
fn a_shallow_clone_without_the_split_says_so() {
    let s = server();
    let root = s.sample.repo.parent().unwrap();
    // Its history starts at `newer`, after the pull request split off.
    let url = file_url(&s.path);
    setup_git(root, &["clone", "-q", "--depth=1", &url, "shallow"]);
    let shallow = root.join("shallow");
    let before = tree_state(&shallow.join(".git"));
    let opened = open_pull(&shallow, &s.remote(), &s.newer, &s.head);
    let error = opened.err().expect("no split to compare with");
    assert!(error.contains("git fetch --unshallow"), "{error}");
    assert_eq!(before, tree_state(&shallow.join(".git")));
}

/// The split is there, but the history of a branch merged into the pull
/// request is cut: a commit would be missing from the list, and the one at
/// the cut would look like a first commit, with every file added.
#[test]
fn a_shallow_clone_with_a_cut_branch_says_so() {
    let s = server();
    let root = s.sample.repo.parent().unwrap();
    setup_git(&s.path, &["checkout", "-q", "-b", "side", &s.sample.base]);
    commit(&s.path, "one.txt", "1\n");
    commit(&s.path, "two.txt", "2\n");
    setup_git(&s.path, &["checkout", "-q", "pr"]);
    setup_git(&s.path, &["merge", "-q", "-m", "Merge side", "side"]);
    let head = setup_git(&s.path, &["rev-parse", "HEAD"]);
    let url = file_url(&s.path);
    let clone = ["clone", "-q", "--depth=1", "--branch=side", &url, "shallow"];
    setup_git(root, &clone);
    let shallow = root.join("shallow");
    setup_git(&shallow, &["fetch", "-q", "origin", "main", "pr"]);
    let split = setup_git(&shallow, &["merge-base", &s.newer, &head]);
    assert_eq!(split, s.sample.base, "sanity: the split is there");
    let error = open_pull(&shallow, &s.remote(), &s.newer, &head).err();
    let error = error.expect("a commit is missing");
    assert!(error.contains("git fetch --unshallow"), "{error}");

    // A cut before the split changes nothing.
    let clone = ["clone", "-q", "--depth=2", "--branch=main", &url, "deeper"];
    setup_git(root, &clone);
    let deeper = root.join("deeper");
    let pulled = open_pull(&deeper, &s.remote(), &s.newer, &s.head).unwrap();
    assert_eq!((pulled.total(), pulled.split_off()), (2, &*s.sample.base));
}

#[test]
fn says_when_the_commits_cant_be_had() {
    let s = server();
    let gone = "0123456789012345678901234567890123456789";
    let error = open_pull(&s.sample.repo, &s.remote(), &s.newer, gone).err();
    let error = error.expect("there is no such commit");
    assert!(error.contains("no longer has these commits"), "{error}");
    // Never anything but a commit's id.
    for odd in ["main", "--upload-pack=x", "HEAD", ""] {
        let error = open_pull(&s.sample.repo, &s.remote(), odd, &s.head).err();
        assert!(error.unwrap().contains("unexpected commit id"), "{odd}");
    }
}

/// Deleted by another window's cleanup: said, with what to do.
#[test]
fn a_download_that_is_gone_is_an_error() {
    let s = server();
    let pulled = s.open().unwrap();
    let whole = pulled.compare(&s.sample.repo, None).unwrap();
    fs::remove_dir_all(pulled.folder()).unwrap();
    for error in [
        pulled.compare(&s.sample.repo, None).err(),
        whole.file_contents("a.txt").err(),
    ] {
        assert!(error.unwrap().contains("temporary files are gone"));
    }
}

/// The download's whole command and environment: https to one address of
/// github.com, with nothing of the user's or the repository's setup.
#[test]
fn the_download_may_reach_only_github() {
    let s = sample();
    let (_, view) = open(&s.repo).unwrap();
    let remote = Remote::github("octo", "app", PathBuf::from("/opt/it's here/gh"));
    let folder = TempDir::new("cluediff-test").unwrap();
    let git_dir = folder.path().join("git");
    let deadline = Instant::now() + DEFAULT_TIMEOUT;
    let cmd = pull::command(&view, folder.path(), &git_dir, &remote, deadline).unwrap();
    let args: Vec<String> = cmd
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args.last().unwrap(), "https://github.com/octo/app.git");
    for setting in [
        "http.followRedirects=false",
        "credential.helper=",
        r"credential.https://github.com.helper=!'/opt/it'\''s here/gh' auth git-credential",
    ] {
        assert!(args.iter().any(|arg| arg == setting), "{setting}: {args:?}");
    }
    let env: BTreeMap<String, String> = cmd
        .get_envs()
        .filter_map(|(key, value)| {
            let text = |s: &OsStr| s.to_string_lossy().into_owned();
            Some((text(key), text(value?)))
        })
        .collect();
    assert_eq!(env["GIT_ALLOW_PROTOCOL"], "https");
    assert_eq!(env["GIT_CONFIG_GLOBAL"], "/dev/null");
    assert_eq!(env["GIT_CONFIG_NOSYSTEM"], "1");
    // Borrows from the private view, never from the repository.
    let borrowed = PathBuf::from(&env["GIT_ALTERNATE_OBJECT_DIRECTORIES"]);
    assert!(borrowed.starts_with(private_dir().unwrap()));
    for name in env.keys() {
        assert!(
            ["PATH", "HOME", "USER", "LOGNAME"].contains(&name.as_str())
                || name.starts_with("GIT_")
                || name.starts_with("GH_"),
            "{name}"
        );
    }
    assert!(!env.contains_key("GH_TOKEN") && !env.contains_key("GITHUB_TOKEN"));
}
