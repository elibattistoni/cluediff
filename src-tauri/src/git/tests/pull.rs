//! A pull request's commits (see `git/pull.rs`), downloaded from another
//! repository on this computer standing for GitHub.

use super::*;
use crate::git::pull::{self, Pulled, Remote};
use std::collections::BTreeSet;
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

/// The ids of a pull request are GitHub's, so its commits must be too: a
/// commit put under another one's id, anywhere below them, could move the
/// place where the pull request split off, or change its list.
#[test]
fn a_planted_commit_cannot_change_a_pull_request() {
    for how in [Plant::Loose, Plant::Packed] {
        // main: base, old, two, three, four (the branch it is merged into);
        // the pull request: one commit on `two`. Git itself checks the
        // commits a command names, not the ones it walks to: `three`.
        let s = sample();
        let repo = &s.repo;
        commit(repo, "old.txt", "old\n");
        let two = commit(repo, "two.txt", "two\n");
        let three = commit(repo, "three.txt", "three\n");
        let four = commit(repo, "four.txt", "four\n");
        setup_git(repo, &["checkout", "-q", "-b", "pr", &two]);
        let head = commit(repo, "pr.txt", "pr\n");
        let nowhere = Remote::local(file_url(&repo.join("nowhere")));
        let opened = || open_pull(repo, &nowhere, &four, &head);
        let pulled = opened().unwrap();
        assert_eq!((pulled.split_off(), pulled.total()), (&*two, 1));

        // `three` built on `base` instead: `two` and `old` would look like
        // the pull request's own commits.
        let forged = forged_commit(repo, &three, &two, &s.base);
        plant(repo, &three, &forged, how);
        let count = setup_git(repo, &["rev-list", "--count", &format!("{four}..{head}")]);
        assert_eq!(count, "3", "sanity: git counts others ({how:?})");
        let err = opened().err().expect("a wrong list");
        assert!(
            err.contains(&says_other_content("commit", &three)),
            "{how:?}: {err}"
        );

        // Far below, where no list shows it.
        let s = sample();
        let repo = &s.repo;
        let old = commit(repo, "old.txt", "old\n");
        let two = commit(repo, "two.txt", "two\n");
        let head = commit(repo, "pr.txt", "pr\n");
        let forged = forged_commit(repo, &old, "Change old.txt", "Change nothing");
        plant(repo, &old, &forged, how);
        let err = open_pull(repo, &nowhere, &two, &head)
            .err()
            .expect("not checked");
        assert!(
            err.contains(&says_other_content("commit", &old)),
            "{how:?}: {err}"
        );
    }
}

/// A repository of the commits `history`, each its date and its parents (by
/// place in the list), and their ids.
fn history(commits: &[(u64, Vec<usize>)]) -> (Sample, Vec<String>) {
    let s = sample();
    let mut import = String::new();
    for (i, (date, parents)) in commits.iter().enumerate() {
        let name = format!("c{i}");
        import += &format!(
            "reset refs/heads/{name}\ncommit refs/heads/{name}\nmark :{}\n",
            i + 1
        );
        import += &format!("committer T <t@example.invalid> {date} +0000\n");
        import += &format!("data {}\n{name}\n", name.len());
        for (n, parent) in parents.iter().enumerate() {
            let word = if n == 0 { "from" } else { "merge" };
            import += &format!("{word} :{}\n", parent + 1);
        }
        import += "\n";
    }
    setup_git_stdin(&s.repo, &["fast-import", "--quiet"], &[], import.as_bytes());
    let id = |i| setup_git(&s.repo, &["rev-parse", &format!("refs/heads/c{i}")]);
    let ids = (0..commits.len()).map(id).collect();
    (s, ids)
}

/// Whether the last pull request opened had its whole history checked.
fn checked_all(open: impl FnOnce() -> Result<Pulled, String>) -> (Result<Pulled, String>, bool) {
    GIT_CALLS.set(Some(Vec::new()));
    let pulled = open();
    let calls = GIT_CALLS.take().unwrap();
    let all = calls
        .iter()
        .any(|c| c.args.iter().any(|a| a == "commit-graph"));
    (pulled, all)
}

/// Only the commits an answer depends on are checked, not the whole
/// history: a repository with a very long one stays fast. One planted below
/// them changes nothing the page shows.
#[test]
fn a_pull_request_checks_only_the_commits_it_needs() {
    // 0 to 9 in a line; the pull request (10, 11) starts at 7.
    let mut commits: Vec<(u64, Vec<usize>)> = vec![(1000, vec![])];
    commits.extend((1..10).map(|i| (1000 + 100 * i as u64, vec![i - 1])));
    commits.push((1750, vec![7]));
    commits.push((2000, vec![10]));
    let (s, ids) = history(&commits);
    let nowhere = Remote::local(file_url(&s.repo.join("nowhere")));
    let forged = forged_commit(&s.repo, &ids[3], "c3", "xx");
    plant(&s.repo, &ids[3], &forged, Plant::Packed);
    let (pulled, all) = checked_all(|| open_pull(&s.repo, &nowhere, &ids[9], &ids[11]));
    let pulled = pulled.unwrap();
    assert_eq!((pulled.split_off(), pulled.total()), (&*ids[7], 2));
    assert!(!all);

    // The same tips, and a pull request merged since: nothing of its own.
    for head in [9, 7] {
        let (pulled, all) = checked_all(|| open_pull(&s.repo, &nowhere, &ids[9], &ids[head]));
        let pulled = pulled.unwrap();
        assert_eq!((pulled.split_off(), pulled.total()), (&*ids[head], 0));
        assert!(!all);
    }
}

/// Past the most commits weighed up one by one, the ones at the cut
/// included, the whole history is checked, with the same answer.
#[test]
fn a_pull_request_with_too_many_commits_is_checked_whole() {
    // 0 to 9 in a line; the pull request (10, 11) starts at 7.
    let mut commits: Vec<(u64, Vec<usize>)> = vec![(1000, vec![])];
    commits.extend((1..10).map(|i| (1000 + 100 * i as u64, vec![i - 1])));
    commits.push((1750, vec![7]));
    commits.push((2000, vec![10]));
    let (s, ids) = history(&commits);
    let (_, view) = open(&s.repo).unwrap();
    let git = || view.git();
    // Between the two: 8, 9, 10, 11, and 7 at the cut.
    for (most, whole) in [(3, true), (4, true), (100, false)] {
        GIT_CALLS.set(Some(Vec::new()));
        let copy = CommitCopy::between(git, "sha1", &ids[9], &ids[11], most);
        let calls = GIT_CALLS.take().unwrap();
        let copy = copy.unwrap();
        let indexed = |c: &GitCall| c.args.iter().any(|a| a == "commit-graph");
        assert_eq!(calls.iter().any(indexed), whole, "at most {most}");
        let base = copy.git().args(["merge-base", &ids[9], &ids[11]]).run();
        assert_eq!(output_line(&base.unwrap()), ids[7], "at most {most}");
    }
}

/// A commit of the base planted with a parent it never had, the pull
/// request's first commit, makes that one look merged already.
#[test]
fn a_planted_commit_cannot_hide_one_of_a_pull_request() {
    // 0, 1, 2, 3 the base; the pull request: 4 (on 1) and 5.
    let commits = [
        (1000, vec![]),
        (1100, vec![0]),
        (1200, vec![1]),
        (1300, vec![2]),
        (1150, vec![1]),
        (1400, vec![4]),
    ];
    // 2 is only in the base. 1 is on both sides, below the commits git
    // lists then: the copy's own answer differs, so all of it is checked.
    for planted in [2, 1] {
        let (s, ids) = history(&commits);
        let nowhere = Remote::local(file_url(&s.repo.join("nowhere")));
        let opened = || open_pull(&s.repo, &nowhere, &ids[3], &ids[5]);
        assert_eq!(opened().unwrap().total(), 2);
        let parent = format!("parent {}\n", ids[planted - 1]);
        let forged = forged_commit(
            &s.repo,
            &ids[planted],
            &parent,
            &format!("{parent}parent {}\n", ids[4]),
        );
        plant(&s.repo, &ids[planted], &forged, Plant::Packed);
        let range = format!("{}..{}", ids[3], ids[5]);
        let count = setup_git(&s.repo, &["rev-list", "--count", &range]);
        assert_eq!(count, "1", "sanity: git leaves one out");
        match opened() {
            Ok(pulled) => panic!("{} commits of 2 listed", pulled.total()),
            Err(err) => assert!(
                err.contains(&says_other_content("commit", &ids[planted])),
                "{err}"
            ),
        }
    }
}

/// Commits with dates out of order (a wrong clock) can't be told apart by
/// date: the whole history is checked then, and the answer is git's.
#[test]
fn a_pull_request_is_right_whatever_the_dates() {
    // 3, on both sides, is far older than 2, which it is built on, and the
    // pull request (5) starts at 2 as well as at 3 (a merge).
    let (s, ids) = history(&[
        (1000, vec![]),
        (1100, vec![0]),
        (1200, vec![1]),
        (10, vec![2]),
        (1300, vec![3]),
        (1400, vec![2, 3]),
    ]);
    let nowhere = Remote::local(file_url(&s.repo.join("nowhere")));
    let (pulled, _) = checked_all(|| open_pull(&s.repo, &nowhere, &ids[4], &ids[5]));
    let pulled = pulled.unwrap();
    assert_eq!((pulled.split_off(), pulled.total()), (&*ids[3], 1));

    // Two shared commits (1 and 3), the older one an ancestor of the newer
    // only through one with a wrong, very old date (2): the pull request (5)
    // starts at 3, not at 1.
    let (s, ids) = history(&[
        (1000, vec![]),
        (1100, vec![0]),
        (10, vec![1]),
        (1050, vec![2]),
        (1300, vec![3, 1]),
        (1400, vec![3, 1]),
    ]);
    let nowhere = Remote::local(file_url(&s.repo.join("nowhere")));
    let pulled = open_pull(&s.repo, &nowhere, &ids[4], &ids[5]).unwrap();
    assert_eq!((pulled.split_off(), pulled.total()), (&*ids[3], 1));

    // Histories made at random, one commit in five with a wrong date.
    let mut seed = 437u64;
    let mut random = move |below: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % below
    };
    let commits: Vec<(u64, Vec<usize>)> = (0..60u64)
        .map(|i| {
            let date = match random(5) {
                0 => 1000 + random(6000),
                _ => 1000 + 100 * i,
            };
            let parent = |r: u64| i.saturating_sub(1 + r % i.clamp(1, 8)) as usize;
            let (a, b) = (parent(random(100)), parent(random(100)));
            let parents = match (i, a == b || random(3) > 0) {
                (0, _) => vec![],
                (_, true) => vec![a],
                _ => vec![a, b],
            };
            (date, parents)
        })
        .collect();
    let (s, ids) = history(&commits);
    let below = |tip: usize| {
        let mut seen = BTreeSet::from([tip]);
        let mut left = vec![tip];
        while let Some(i) = left.pop() {
            left.extend(commits[i].1.iter().filter(|p| seen.insert(**p)));
        }
        seen
    };
    let mut whole = 0;
    for _ in 0..PAIRS {
        let (base, head) = (random(60) as usize, random(60) as usize);
        let (pulled, all) = checked_all(|| open_pull(&s.repo, &nowhere, &ids[base], &ids[head]));
        let pulled = pulled.unwrap();
        let own = below(head).difference(&below(base)).count();
        assert_eq!(pulled.total(), own, "{base}..{head}, whole history: {all}");
        // One of the newest shared commits: no other shared one is built on it.
        let shared: Vec<usize> = below(head).intersection(&below(base)).copied().collect();
        let split_off = ids.iter().position(|id| id == pulled.split_off()).unwrap();
        assert!(shared.contains(&split_off), "{base}..{head}");
        let newer = shared
            .iter()
            .find(|&&c| c != split_off && below(c).contains(&split_off));
        assert_eq!(
            newer, None,
            "{base}..{head} from {split_off}, whole history: {all}"
        );
        whole += usize::from(all);
    }
    println!("{whole} of {PAIRS} checked the whole history");
}

/// Pull requests opened of the random history.
const PAIRS: usize = 20;

/// How long the user waits for what reads commits: a pull request with
/// nothing to download, the first page of History and a comparison of two
/// commits. `CLUEDIFF_BENCH_REPO` is any git folder, `CLUEDIFF_BENCH_PULL`
/// its pull request as `<base>..<head>`, two full ids (docs/testing.md).
#[test]
#[ignore = "a measurement, not a check"]
fn commit_checks_cost() {
    let setting = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let repo = fs::canonicalize(setting("CLUEDIFF_BENCH_REPO")).unwrap();
    let pull = setting("CLUEDIFF_BENCH_PULL");
    let (base, head) = pull.split_once("..").expect("<base>..<head>");
    let nowhere = Remote::local(file_url(&repo.join("nowhere")));
    for run in 1..=3 {
        let start = Instant::now();
        let said = match open_pull(&repo, &nowhere, base, head) {
            Ok(pulled) => format!("{} commits from {}", pulled.total(), pulled.split_off()),
            Err(e) => e,
        };
        println!(
            "{run} pull request: {} ms, {said}",
            start.elapsed().as_millis()
        );
        let start = Instant::now();
        let said = list_commits(&repo, head, 0, 200).map(|commits| commits.len());
        println!(
            "{run} History page: {} ms, {said:?}",
            start.elapsed().as_millis()
        );
        let start = Instant::now();
        let said = changed_files(&repo, &rev(base), &rev(head)).map(|files| files.len());
        println!(
            "{run} comparison: {} ms, {said:?}",
            start.elapsed().as_millis()
        );
    }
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

/// Where a shallow clone is cut decides which commits git lists: here those
/// of the base branch, merged into the pull request, would count as its own.
/// So none is opened, and the repository's whole history puts it right.
#[test]
fn a_shallow_clone_says_so() {
    let s = server();
    let root = s.sample.repo.parent().unwrap();
    setup_git(&s.path, &["checkout", "-q", "pr"]);
    setup_git(&s.path, &["merge", "-q", "-m", "Merge main", &s.newer]);
    let head = setup_git(&s.path, &["rev-parse", "HEAD"]);
    let url = file_url(&s.path);
    let clone = ["clone", "-q", "--depth=1", "--branch=main", &url, "shallow"];
    setup_git(root, &clone);
    let shallow = root.join("shallow");
    let before = tree_state(&shallow.join(".git"));
    let error = open_pull(&shallow, &s.remote(), &s.newer, &head).err();
    let error = error.expect("the list would be wrong");
    assert!(error.contains("git fetch --unshallow"), "{error}");
    assert_eq!(before, tree_state(&shallow.join(".git")));

    setup_git(&shallow, &["fetch", "-q", "--unshallow"]);
    let pulled = open_pull(&shallow, &s.remote(), &s.newer, &head).unwrap();
    assert_eq!((pulled.total(), pulled.split_off()), (3, &*s.newer));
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
