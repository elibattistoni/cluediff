//! Where a branch split off from its base, and which branches are merged
//! (Notion T191). Git records neither, so both are worked out:
//!
//! - **Base:** the branch whose shared commit with this one is the newest,
//!   i.e. the fewest commits only on this branch; ties go to a trunk
//!   (`main`, `master`), then local before remote. The branch's own copies
//!   (`origin/feat/x` for `feat/x`) are never its base, nor is a branch
//!   that already holds all of it. One `for-each-ref` call with
//!   `%(ahead-behind:…)` counts this for every branch at once.
//!   A branch that could take this one as its own base, or could take such
//!   a branch, is skipped for the next best (CD-459): when `feat/b` was started from `feat/a` and
//!   `feat/a` then moved on, each looks like the other's base, and git
//!   records nothing that tells parent from child. Taking either would hide
//!   most of the parent's commits; the next base, often a trunk, adds the
//!   child's instead. A branch this one was built on (no commits this one
//!   lacks) is never skipped. If the next best shares no commit, the
//!   nearest skipped one is kept. One more `for-each-ref`, only when a
//!   branch with commits of its own is nearer than every trunk, and at most
//!   two `merge-base` calls.
//! - **Merged:** a branch is merged into a trunk when the trunk holds all of
//!   its commits (ancestry), or when the trunk has the branch's version of
//!   every file the branch changed since it split off (a squash merge). A
//!   branch at a trunk's very tip has no commits of its own yet: not
//!   "merged" (Elisa, 6 Dec 2026).
//!
//! The squash check compares files, not lines: once the trunk changes one
//! of those files again, the branch no longer counts as merged. A branch it
//! counts as merged has all its changes in the trunk: each file's content
//! and mode (executable or not), the changes made inside its merges, and
//! submodule pointers. `git merge-tree`
//! would find more,
//! but even with its new objects written aside, git refreshes the
//! modification time of every object it would have written that the
//! repository already has (a loose object or a whole pack file): a write
//! to the repository, and backups copy the pack again (Elisa chose the
//! read-only check, 6 Dec 2026).

use super::runner::{DIFF_FLAGS, ensure_supported_git};
use super::view::View;
use super::{Request, check_rev, is_oid, open, output_line, request};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

/// Most commits [`branch_base`] lists as only on the branch: about 410 KB
/// of ids. A branch with more gets its marker on the newest ones.
pub const MAX_ONLY: usize = 10_000;

/// Most commits of branches nearer than any trunk that [`branch_base`]
/// checks for picking the branch back; branches past it count as picking
/// it back. Each adds one count to a `for-each-ref` call.
const MAX_CHECKED: usize = 8;

/// Branch names that other branches are merged into.
const TRUNKS: [&str; 2] = ["main", "master"];

/// Most commits of its own a branch may have for the squash check: one
/// with more counts as not merged. Keeps the one `git log` of all of them
/// small.
const MAX_OWN_COMMITS: u64 = 1000;

/// Where a branch split off from its base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchBase {
    /// The base branch's full ref, e.g. `refs/heads/main`.
    pub base: String,
    /// The newest commit the branch shares with its base (`git
    /// merge-base`): the fork point, or the last base commit merged in.
    pub fork: String,
    /// The base was merged into the branch after it split off: `fork` is
    /// that merge's base commit ("last synced with"), not where it split.
    pub synced: bool,
    /// The commits only on this branch (`base..branch`), newest first, at
    /// most [`MAX_ONLY`].
    pub only: Vec<String>,
    /// `only` was cut at [`MAX_ONLY`].
    pub more: bool,
}

/// A branch whose commits are all in a trunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergedBranch {
    /// The branch's full ref.
    pub refname: String,
    /// The trunk's full ref, e.g. `refs/remotes/origin/main`.
    pub into: String,
    /// Found by the squash check, not by ancestry.
    pub squashed: bool,
}

/// One branch, as `for-each-ref` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ref {
    refname: String,
    commit: String,
    /// `%(ahead-behind:…)` for each commit asked about: commits only in
    /// this ref, commits only in the other.
    counts: Vec<(u64, u64)>,
}

impl Ref {
    fn remote(&self) -> bool {
        self.refname.starts_with("refs/remotes/")
    }

    fn trunk(&self) -> bool {
        branch_name(&self.refname).is_some_and(|name| TRUNKS.contains(&name))
    }
}

/// The branch's name without `refs/heads/` or `refs/remotes/<remote>/`:
/// `feat/x` for both `refs/heads/feat/x` and `refs/remotes/origin/feat/x`.
/// `None` for anything else. (A remote whose name holds a `/` is read as
/// its first part: git can't tell them apart either without the config.)
fn branch_name(refname: &str) -> Option<&str> {
    if let Some(name) = refname.strip_prefix("refs/heads/") {
        return Some(name);
    }
    let rest = refname.strip_prefix("refs/remotes/")?;
    rest.split_once('/').map(|(_, name)| name)
}

/// Where the branch `rev` split off. With `base` (a branch's full ref,
/// chosen by hand), from that branch; otherwise from the one picked as the
/// module comment says. `None` when there is none: `rev` is a trunk, a
/// trunk or another branch already holds all of it (no `base` given), or
/// the histories share no commit.
pub fn branch_base(
    repo: &Path,
    rev: &str,
    base: Option<&str>,
) -> Result<Option<BranchBase>, String> {
    request::scoped(Request::Listing, || find_base(repo, rev, base))
}

/// [`branch_base`], inside its request.
fn find_base(repo: &Path, rev: &str, base: Option<&str>) -> Result<Option<BranchBase>, String> {
    ensure_supported_git()?;
    check_rev(rev)?;
    if let Some(base) = base {
        check_rev(base)?;
        if branch_name(base).is_none() {
            return Err(format!("not a branch: {base:?}"));
        }
    }
    let (_, view) = open(repo)?;
    let tip = commit_of(&view, rev)?;
    if let Some(base) = base {
        let commit = commit_of(&view, base)?;
        return fork_from(&view, &tip, base, &commit);
    }
    let refs = list_refs(&view, &[tip.as_str()])?;
    let ranked = ranked_bases(&refs, rev, 0);
    // `ahead`: the commits of a branch that `rev` lacks. With none, `rev` was
    // built on it: a base for sure.
    let ahead = |r: &Ref| r.counts.first().map_or(0, |&(ahead, _)| ahead);
    // The other branches nearer than any trunk may each be one started from
    // `rev` that `rev` then moved past (CD-459). Their counts come in one
    // more call, only when there are some.
    let mut commits: Vec<&str> = Vec::new();
    for r in ranked.iter().take_while(|r| !r.trunk()) {
        if ahead(r) > 0 && !commits.contains(&r.commit.as_str()) && commits.len() < MAX_CHECKED {
            commits.push(&r.commit);
        }
    }
    let counted = if commits.is_empty() {
        Vec::new()
    } else {
        list_refs(&view, &commits)?
    };
    // Doubtful: a checked branch that could take `rev` as its base, or one
    // that could take a doubtful one (a branch started from a branch started
    // from `rev`), until nothing changes. Tracked by commit, like the counts.
    let mut doubtful: Vec<&str> = Vec::new();
    loop {
        let before = doubtful.len();
        for (at, commit) in commits.iter().enumerate() {
            let Some(of) = ranked.iter().find(|r| r.commit == *commit) else {
                continue;
            };
            if !doubtful.contains(commit)
                && picks(&counted, &of.refname, at, |r| {
                    is_own(&r.refname, rev)
                        || r.commit == tip
                        || doubtful.contains(&r.commit.as_str())
                })
            {
                doubtful.push(commit);
            }
        }
        if doubtful.len() == before {
            break;
        }
    }
    // Trusted: a trunk, a branch `rev` was built on, or one checked and not
    // doubtful. Unchecked ones (past `MAX_CHECKED`) are doubtful.
    let is_trusted = |r: &Ref| {
        r.trunk()
            || ahead(r) == 0
            || (commits.contains(&r.commit.as_str()) && !doubtful.contains(&r.commit.as_str()))
    };
    let (trusted, doubtful): (Vec<&Ref>, Vec<&Ref>) =
        ranked.iter().copied().partition(|r| is_trusted(r));
    // The nearest trusted base; if it shares no commit with `rev`, the
    // nearest doubtful one, which still shows more than no base (only the
    // uncommitted changes). Only the first of each can share one: both lists
    // are ranked by the commits of `rev` they lack, and one that shares none
    // lacks them all, as every later one then does.
    for r in [trusted.first(), doubtful.first()].into_iter().flatten() {
        if let Some(found) = fork_from(&view, &tip, &r.refname, &r.commit)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// `refname` is the branch `rev` itself or one of its copies
/// (`origin/feat/x` for `feat/x`).
fn is_own(refname: &str, rev: &str) -> bool {
    refname == rev || branch_name(rev).is_some_and(|own| branch_name(refname) == Some(own))
}

/// Whether the branch `of` could take a branch that `target` accepts as its
/// base: one is among the bases `of` ranks nearest, before the local and
/// name tiebreaks, and no trunk is. `refs` are counted against `of`'s commit
/// at count `at`.
fn picks(refs: &[Ref], of: &str, at: usize, target: impl Fn(&Ref) -> bool) -> bool {
    let ranked = ranked_bases(refs, of, at);
    let Some(first) = ranked.first() else {
        return false;
    };
    if first.trunk() {
        return false;
    }
    let behind = |r: &Ref| r.counts.get(at).map_or(0, |&(_, behind)| behind);
    ranked
        .iter()
        .take_while(|r| behind(r) == behind(first))
        .any(|r| target(r))
}

/// The bases the branch `rev` could take, best first, from `refs` counted
/// against its tip (count `at` of each). Empty when `rev` is a trunk, or
/// when a trunk (other than its own copies) holds all of it.
fn ranked_bases<'a>(refs: &'a [Ref], rev: &str, at: usize) -> Vec<&'a Ref> {
    let own = branch_name(rev);
    if own.is_some_and(|name| TRUNKS.contains(&name)) {
        return Vec::new();
    }
    let others: Vec<&Ref> = refs.iter().filter(|r| !is_own(&r.refname, rev)).collect();
    // `behind`: the commits of `rev` this branch lacks.
    let behind = |r: &Ref| r.counts.get(at).map_or(0, |&(_, behind)| behind);
    if others.iter().any(|r| r.trunk() && behind(r) == 0) {
        return Vec::new();
    }
    let mut ranked: Vec<&Ref> = others.into_iter().filter(|r| behind(r) > 0).collect();
    ranked.sort_by(|a, b| {
        (behind(a), !a.trunk(), a.remote(), &a.refname).cmp(&(
            behind(b),
            !b.trunk(),
            b.remote(),
            &b.refname,
        ))
    });
    ranked
}

/// The fork point of `tip` and the branch `base` (at `base_commit`), and the
/// commits only on `tip`'s side. `None` when they share no commit.
fn fork_from(
    view: &View,
    tip: &str,
    base: &str,
    base_commit: &str,
) -> Result<Option<BranchBase>, String> {
    // Exit code 1 and no output: no shared commit.
    let out = view
        .git()
        .args(["merge-base", tip, base_commit])
        .success_codes(&[0, 1])
        .run()?;
    let fork = output_line(&out);
    if fork.is_empty() {
        return Ok(None);
    }
    if !is_oid(&fork) {
        return Err(format!("unexpected git merge-base output: {fork:?}"));
    }
    let out = view
        .git()
        .args([
            "rev-list",
            &format!("--max-count={}", MAX_ONLY + 1),
            tip,
            &format!("^{base_commit}"),
            "--",
        ])
        .run()?;
    let mut only = Vec::new();
    for line in String::from_utf8_lossy(&out).lines() {
        if !is_oid(line) {
            return Err(format!("unexpected git rev-list output: {line:?}"));
        }
        only.push(line.to_string());
    }
    let synced = came_through_a_merge(view, tip, &fork)?;
    let more = only.len() > MAX_ONLY;
    only.truncate(MAX_ONLY);
    Ok(Some(BranchBase {
        base: base.to_string(),
        fork,
        synced,
        only,
        more,
    }))
}

/// Whether the fork point `fork` reached `tip` through a merge (the base
/// merged in, directly or through another branch) rather than by the branch
/// splitting off there. The branch's own line is its first parents: `n`
/// steps down that line from the tip leave the commits `fork` doesn't hold,
/// and land on `fork` only if the branch split off there. They land on
/// nothing when that line has its own root (a history of its own that
/// merged the base in). Two git calls, however long the branch.
fn came_through_a_merge(view: &View, tip: &str, fork: &str) -> Result<bool, String> {
    let out = view
        .git()
        .args([
            "rev-list",
            "--first-parent",
            "--count",
            tip,
            &format!("^{fork}"),
            "--",
        ])
        .run()?;
    let line = output_line(&out);
    let steps: u64 = line
        .parse()
        .map_err(|_| format!("unexpected git rev-list output: {line:?}"))?;
    if steps == 0 {
        return Ok(false);
    }
    let out = view
        .git()
        .args([
            "rev-list",
            "--first-parent",
            &format!("--skip={steps}"),
            "--max-count=1",
            tip,
            "--",
        ])
        .run()?;
    let next = output_line(&out);
    if !next.is_empty() && !is_oid(&next) {
        return Err(format!("unexpected git rev-list output: {next:?}"));
    }
    Ok(next != fork)
}

/// The branches merged into a trunk, as the module comment says. Trunks
/// themselves are never listed. Empty when the repository has no trunk.
pub fn merged_branches(repo: &Path) -> Result<Vec<MergedBranch>, String> {
    request::scoped(Request::Listing, || find_merged(repo))
}

/// [`merged_branches`], inside its request.
fn find_merged(repo: &Path) -> Result<Vec<MergedBranch>, String> {
    ensure_supported_git()?;
    let (_, view) = open(repo)?;
    let mut trunks: Vec<Ref> = list_refs(&view, &[])?
        .into_iter()
        .filter(Ref::trunk)
        .collect();
    if trunks.is_empty() {
        return Ok(Vec::new());
    }
    // Local first: "merged into main" before "into origin/main".
    trunks.sort_by(|a, b| (a.remote(), &a.refname).cmp(&(b.remote(), &b.refname)));
    let ids: Vec<&str> = trunks.iter().map(|t| t.commit.as_str()).collect();
    let refs = list_refs(&view, &ids)?;
    let mut merged = Vec::new();
    let mut pending: Vec<&Ref> = Vec::new();
    for r in refs.iter().filter(|r| !r.trunk()) {
        if trunks.iter().any(|t| t.commit == r.commit) {
            continue;
        }
        // `ahead`: commits of this branch the trunk lacks.
        match r.counts.iter().position(|&(ahead, _)| ahead == 0) {
            Some(i) => merged.push(MergedBranch {
                refname: r.refname.clone(),
                into: trunks[i].refname.clone(),
                squashed: false,
            }),
            None => pending.push(r),
        }
    }
    for (j, top) in newest_trunks(&trunks, &refs) {
        let left: Vec<&Ref> = pending
            .iter()
            .copied()
            .filter(|r| !merged.iter().any(|m| m.refname == r.refname))
            .collect();
        // A guess on top of the ancestry check: when it can't finish, the
        // branches merged by ancestry still show.
        let Ok(found) = squashed(&view, top, j, &left) else {
            continue;
        };
        for r in found {
            merged.push(MergedBranch {
                refname: r.refname.clone(),
                into: top.refname.clone(),
                squashed: true,
            });
        }
    }
    merged.sort_by(|a, b| a.refname.cmp(&b.refname));
    Ok(merged)
}

/// The trunks the squash check compares with, each with its index in
/// `trunks`: one per commit, and none that another trunk holds entirely
/// (an older `main` behind `origin/main`). `refs` carries each ref's counts
/// against `trunks`, in order.
fn newest_trunks<'a>(trunks: &'a [Ref], refs: &[Ref]) -> Vec<(usize, &'a Ref)> {
    let counts = |t: &Ref| {
        refs.iter()
            .find(|r| r.refname == t.refname)
            .map(|r| &r.counts)
    };
    let mut tops: Vec<(usize, &Ref)> = Vec::new();
    for (i, t) in trunks.iter().enumerate() {
        if tops.iter().any(|(_, top)| top.commit == t.commit) {
            continue;
        }
        // Held by another trunk: none of its commits is missing there.
        let held = counts(t).is_some_and(|c| {
            c.iter()
                .enumerate()
                .any(|(j, &(ahead, behind))| j != i && ahead == 0 && behind > 0)
        });
        if !held {
            tops.push((i, t));
        }
    }
    tops
}

/// The branches of `pending` that `trunk` squash-merged: the trunk has the
/// branch's version of every file the branch's own commits changed, merges
/// included (a merge can change files too). `j` is the trunk's index in
/// each ref's counts. Three git calls for all branches: one `git log` of
/// their own commits and the files each changed; one `cat-file` comparing
/// those files' contents, which rules out most branches; one `diff-tree`
/// comparing the trunk's tree with each branch left, which also sees a
/// file's mode (a script made executable) and submodule pointers, and
/// opens no submodule. `cat-file` can't report modes before git 2.51
/// (`%(objectmode)`).
fn squashed<'a>(
    view: &View,
    trunk: &Ref,
    j: usize,
    pending: &[&'a Ref],
) -> Result<Vec<&'a Ref>, String> {
    let own = |r: &Ref| r.counts.get(j).map_or(0, |&(ahead, _)| ahead);
    let checked: Vec<&Ref> = pending
        .iter()
        .copied()
        .filter(|r| (1..=MAX_OWN_COMMITS).contains(&own(r)))
        .collect();
    if checked.is_empty() {
        return Ok(Vec::new());
    }
    let mut revs = format!("^{}\n", trunk.commit);
    for r in &checked {
        revs.push_str(&r.commit);
        revs.push('\n');
    }
    let out = view
        .git()
        .arg("log")
        .args(DIFF_FLAGS)
        .args([
            "--no-show-signature",
            "--format=%x01%H %T %P",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "-z",
            // A merge's files against each parent: against the first (the
            // branch's own line), what it brought in and changed itself;
            // against the others, the branch's changes, including a file
            // it kept its own version of. Git lists the merge once per
            // parent.
            "--diff-merges=separate",
            "--stdin",
            "--",
        ])
        .stdin(revs.into_bytes())
        .run()?;
    let commits = parse_log(&out)?;

    // "<commit>:<path>" for the trunk, then for the branch, per file.
    let mut lookups: Vec<u8> = Vec::new();
    let mut checks: Vec<(&Ref, BTreeSet<Vec<u8>>)> = Vec::new();
    for &r in &checked {
        let Some(files) = own_files(&commits, &r.commit, own(r)) else {
            continue;
        };
        if files.is_empty() {
            continue;
        }
        for path in &files {
            for commit in [&trunk.commit, &r.commit] {
                lookups.extend_from_slice(commit.as_bytes());
                lookups.push(b':');
                lookups.extend_from_slice(path);
                lookups.push(0);
            }
        }
        checks.push((r, files));
    }
    if checks.is_empty() {
        return Ok(Vec::new());
    }
    let out = view
        .git()
        .args(["cat-file", "--batch-check=%(objectname)", "-z", "-Z"])
        .stdin(lookups)
        .run()?;
    let found = parse_lookups(&out)?;
    let total: usize = checks.iter().map(|(_, files)| files.len()).sum();
    if found.len() != 2 * total {
        return Err(format!(
            "git cat-file answered {} of {} lookups",
            found.len(),
            2 * total
        ));
    }
    let mut candidates = Vec::new();
    let mut at = 0;
    for (r, files) in checks {
        let n = files.len();
        if found[at..at + 2 * n]
            .chunks(2)
            .all(|pair| pair[0] == pair[1])
        {
            candidates.push((r, files));
        }
        at += 2 * n;
    }
    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    // The trunk's tree against each candidate's, as tree entries.
    let trunk_tree = tree_of(view, &trunk.commit)?;
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    for (r, _) in &candidates {
        let tree = commits
            .get(&r.commit)
            .map(|c| c.tree.as_str())
            .ok_or_else(|| format!("{} is missing from git log's output", r.commit))?;
        pairs.push((&trunk_tree, tree));
    }
    let mut input = String::new();
    for (a, b) in &pairs {
        input.push_str(&format!("{a} {b}\n"));
    }
    let out = view
        .git()
        .arg("diff-tree")
        .args(DIFF_FLAGS)
        .args([
            "--stdin",
            "-r",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
        ])
        .stdin(input.into_bytes())
        .run()?;
    let differ = parse_tree_diffs(&out, &pairs)?;
    Ok(candidates
        .into_iter()
        .zip(differ)
        .filter(|((_, files), differ)| files.iter().all(|f| !differ.contains(f)))
        .map(|((r, _), _)| r)
        .collect())
}

/// Parses the squash check's `git diff-tree --stdin -r --raw -z` of the
/// tree pairs `pairs`: per pair, a header "<tree> <tree>" ended by a newline
/// (git prints it even when the trees are the same), then per file a field
/// ":<modes> <ids> <status>" and the path. A header starts the field after
/// a path, or the output. The paths that differ, per pair.
fn parse_tree_diffs(out: &[u8], pairs: &[(&str, &str)]) -> Result<Vec<HashSet<Vec<u8>>>, String> {
    let bad = |what: &[u8]| {
        format!(
            "unexpected git diff-tree output: {:?}",
            String::from_utf8_lossy(&what[..what.len().min(100)])
        )
    };
    let mut diffs: Vec<HashSet<Vec<u8>>> = Vec::new();
    let mut fields = out.split(|b| *b == 0);
    while let Some(mut field) = fields.next() {
        while let Some(end) = field.iter().position(|b| *b == b'\n') {
            let (a, b) = pairs.get(diffs.len()).ok_or_else(|| bad(field))?;
            if field[..end] != *format!("{a} {b}").as_bytes() {
                return Err(bad(field));
            }
            diffs.push(HashSet::new());
            field = &field[end + 1..];
        }
        if field.is_empty() {
            continue;
        }
        if !field.starts_with(b":") {
            return Err(bad(field));
        }
        let path = fields.next().ok_or_else(|| bad(field))?;
        diffs
            .last_mut()
            .ok_or_else(|| bad(field))?
            .insert(path.to_vec());
    }
    if diffs.len() != pairs.len() {
        return Err(format!(
            "git diff-tree answered {} of {} comparisons",
            diffs.len(),
            pairs.len()
        ));
    }
    Ok(diffs)
}

/// A commit `git log` listed: its parents and the files it changed.
struct Logged {
    tree: String,
    parents: Vec<String>,
    files: Vec<Vec<u8>>,
}

/// The files the commits from `tip` changed, walking parents among the
/// listed commits only (the branch's own). `None` when the walk doesn't
/// reach exactly `own` commits: the listing and the counts disagree.
fn own_files(commits: &HashMap<String, Logged>, tip: &str, own: u64) -> Option<BTreeSet<Vec<u8>>> {
    let mut files = BTreeSet::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut stack = vec![tip];
    while let Some(id) = stack.pop() {
        let Some(commit) = commits.get(id) else {
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        files.extend(commit.files.iter().cloned());
        stack.extend(commit.parents.iter().map(String::as_str));
    }
    (seen.len() as u64 == own).then_some(files)
}

/// Parses the squash check's `git log --format=%x01%H %T %P --raw -z`: per
/// commit, a field "\x01<id> <tree> <parents>", then per file a field
/// ":<modes> <ids> <status>" and the path. The path is always the field
/// after one starting with ":", so no path can pass for a commit. Git puts
/// a newline before a commit's first file. A merge comes once per parent:
/// its files add up.
fn parse_log(out: &[u8]) -> Result<HashMap<String, Logged>, String> {
    let bad = |what: &[u8]| {
        format!(
            "unexpected git log output: {:?}",
            String::from_utf8_lossy(&what[..what.len().min(100)])
        )
    };
    let mut commits: HashMap<String, Logged> = HashMap::new();
    let mut current: Option<String> = None;
    let mut fields = out.split(|b| *b == 0);
    while let Some(field) = fields.next() {
        let field = field.strip_prefix(b"\n").unwrap_or(field);
        if field.is_empty() {
            continue;
        }
        if let Some(header) = field.strip_prefix(b"\x01") {
            let header = std::str::from_utf8(header).map_err(|_| bad(field))?;
            let mut ids = header.split(' ').filter(|id| !id.is_empty());
            let id = ids
                .next()
                .filter(|id| is_oid(id))
                .ok_or_else(|| bad(field))?;
            let tree = ids
                .next()
                .filter(|id| is_oid(id))
                .ok_or_else(|| bad(field))?;
            let parents: Vec<String> = ids.map(String::from).collect();
            if !parents.iter().all(|p| is_oid(p)) {
                return Err(bad(field));
            }
            commits.entry(id.to_string()).or_insert_with(|| Logged {
                tree: tree.to_string(),
                parents,
                files: Vec::new(),
            });
            current = Some(id.to_string());
        } else if field.starts_with(b":") {
            let path = fields.next().ok_or_else(|| bad(field))?;
            let logged = current
                .as_ref()
                .and_then(|id| commits.get_mut(id))
                .ok_or_else(|| bad(field))?;
            logged.files.push(path.to_vec());
        } else {
            return Err(bad(field));
        }
    }
    Ok(commits)
}

/// Parses `git cat-file --batch-check=%(objectname) -z -Z` output: per
/// lookup, the object id, or the lookup followed by " missing" (a file the
/// commit doesn't have), each ended by a NUL. Recent git answers a
/// submodule pointer to a commit this repository doesn't have with
/// "<id> submodule"; older git may say " missing". Either way the
/// `diff-tree` pass compares the pointers themselves.
fn parse_lookups(out: &[u8]) -> Result<Vec<Option<String>>, String> {
    let Some(out) = out.strip_suffix(b"\0") else {
        return if out.is_empty() {
            Ok(Vec::new())
        } else {
            Err("unexpected git cat-file output".to_string())
        };
    };
    out.split(|b| *b == 0)
        .map(|answer| {
            if answer.ends_with(b" missing") {
                return Ok(None);
            }
            let id = answer.strip_suffix(b" submodule").unwrap_or(answer);
            match std::str::from_utf8(id) {
                Ok(id) if is_oid(id) => Ok(Some(id.to_string())),
                _ => Err(format!(
                    "unexpected git cat-file output: {:?}",
                    String::from_utf8_lossy(answer)
                )),
            }
        })
        .collect()
}

/// The commit `rev` names (`git rev-parse --verify <rev>^{commit}`).
pub(super) fn commit_of(view: &View, rev: &str) -> Result<String, String> {
    peeled(view, rev, "commit")
}

/// The tree of the commit `commit` (`git rev-parse --verify <commit>^{tree}`).
fn tree_of(view: &View, commit: &str) -> Result<String, String> {
    peeled(view, commit, "tree")
}

/// The object of type `kind` that `rev` peels to.
fn peeled(view: &View, rev: &str, kind: &str) -> Result<String, String> {
    let out = view
        .git()
        .args([
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{rev}^{{{kind}}}"),
        ])
        .run()?;
    let id = output_line(&out);
    if !is_oid(&id) {
        return Err(format!("unexpected git rev-parse output: {id:?}"));
    }
    Ok(id)
}

/// Local and remote-tracking branches, with `%(ahead-behind:…)` against each
/// commit of `against` (full ids). Symbolic refs and names that aren't
/// UTF-8 are left out, as in `list_branches`.
fn list_refs(view: &View, against: &[&str]) -> Result<Vec<Ref>, String> {
    let mut format = String::from("--format=%(refname)%00%(objectname)%00%(symref)");
    for id in against {
        if !is_oid(id) {
            return Err(format!("not a commit id: {id:?}"));
        }
        format.push_str(&format!("%00%(ahead-behind:{id})"));
    }
    let out = view
        .git()
        .args(["for-each-ref", &format, "refs/heads", "refs/remotes"])
        .run()?;
    parse_refs(&out, against.len())
}

/// Parses [`list_refs`]' output: one line per ref, NUL between fields.
fn parse_refs(out: &[u8], counted: usize) -> Result<Vec<Ref>, String> {
    let mut refs = Vec::new();
    // A ref name holds no newline or other control character.
    for line in out.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        let fields: Vec<&str> = line.split('\0').collect();
        let bad = || format!("unexpected git for-each-ref output: {line:?}");
        if fields.len() != 3 + counted {
            return Err(bad());
        }
        if !fields[2].is_empty() || branch_name(fields[0]).is_none() {
            continue;
        }
        let counts = fields[3..]
            .iter()
            .map(|c| {
                let (ahead, behind) = c.split_once(' ').ok_or_else(bad)?;
                Ok((
                    ahead.parse().map_err(|_| bad())?,
                    behind.parse().map_err(|_| bad())?,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        refs.push(Ref {
            refname: fields[0].to_string(),
            commit: fields[1].to_string(),
            counts,
        });
    }
    Ok(refs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The base `rev` would take before the check for branches that pick
    /// each other.
    fn pick_base<'a>(refs: &'a [Ref], rev: &str, at: usize) -> Option<&'a Ref> {
        ranked_bases(refs, rev, at).into_iter().next()
    }

    fn r(refname: &str, behind: u64) -> Ref {
        Ref {
            refname: refname.to_string(),
            commit: "c".repeat(40),
            counts: vec![(1, behind)],
        }
    }

    #[test]
    fn names_branches_without_their_prefix() {
        assert_eq!(branch_name("refs/heads/feat/x"), Some("feat/x"));
        assert_eq!(branch_name("refs/remotes/origin/feat/x"), Some("feat/x"));
        assert_eq!(branch_name("refs/remotes/origin"), None);
        assert_eq!(branch_name("refs/tags/v1"), None);
    }

    #[test]
    fn picks_the_nearest_base_then_a_trunk_then_local() {
        let refs = [
            r("refs/heads/feat/x", 0),
            r("refs/remotes/origin/feat/x", 1),
            r("refs/heads/feat/a", 3),
            r("refs/remotes/origin/main", 3),
            r("refs/heads/main", 3),
            r("refs/heads/old", 9),
        ];
        let pick = |rev| pick_base(&refs, rev, 0).map(|r| r.refname.as_str());
        // Its own remote copy is nearer, but never its base; the tie goes
        // to a trunk, local first.
        assert_eq!(pick("refs/heads/feat/x"), Some("refs/heads/main"));
        let nearer = [r("refs/heads/feat/a", 2), r("refs/heads/main", 3)];
        assert_eq!(
            pick_base(&nearer, "refs/heads/feat/x", 0).map(|r| r.refname.as_str()),
            Some("refs/heads/feat/a")
        );
        // A trunk has no base.
        assert_eq!(pick("refs/heads/main"), None);
        assert_eq!(pick("refs/remotes/origin/master"), None);
    }

    #[test]
    fn ranks_by_the_count_asked_for() {
        let two = |refname: &str, first: u64, second: u64| Ref {
            counts: vec![(1, first), (1, second)],
            ..r(refname, 0)
        };
        let refs = [
            two("refs/heads/feat/a", 1, 4),
            two("refs/heads/feat/b", 2, 1),
            two("refs/heads/main", 3, 3),
        ];
        let names = |at| -> Vec<&str> {
            ranked_bases(&refs, "refs/heads/feat/x", at)
                .iter()
                .map(|r| r.refname.as_str())
                .collect()
        };
        assert_eq!(
            names(0),
            ["refs/heads/feat/a", "refs/heads/feat/b", "refs/heads/main"]
        );
        assert_eq!(
            names(1),
            ["refs/heads/feat/b", "refs/heads/main", "refs/heads/feat/a"]
        );
        assert!(is_own("refs/remotes/origin/feat/x", "refs/heads/feat/x"));
        assert!(!is_own("refs/heads/feat/xy", "refs/heads/feat/x"));
    }

    #[test]
    fn no_base_when_a_trunk_holds_the_branch() {
        let refs = [r("refs/heads/main", 0), r("refs/heads/feat/a", 2)];
        assert!(pick_base(&refs, "refs/heads/feat/x", 0).is_none());
        // Its own copies holding it don't count; branches holding it are
        // never the base.
        let refs = [
            r("refs/remotes/origin/feat/x", 0),
            r("refs/heads/feat/child", 0),
            r("refs/heads/main", 2),
        ];
        assert_eq!(
            pick_base(&refs, "refs/heads/feat/x", 0).map(|r| r.refname.as_str()),
            Some("refs/heads/main")
        );
    }

    #[test]
    fn parses_lookups() {
        let id = "a".repeat(40);
        let out = format!("{id}\0{id}:dir/new file.txt missing\0");
        assert_eq!(
            parse_lookups(out.as_bytes()).unwrap(),
            [Some(id.clone()), None]
        );
        // A submodule pointer to a commit only the submodule has.
        let out = format!("{id} submodule\0");
        assert_eq!(parse_lookups(out.as_bytes()).unwrap(), [Some(id.clone())]);
        assert_eq!(parse_lookups(b"").unwrap(), []);
        assert!(parse_lookups(id.as_bytes()).is_err(), "not ended by a NUL");
        assert!(parse_lookups(b"ambiguous\0").is_err());
    }

    #[test]
    fn parses_the_log_of_own_commits() {
        let (a, b, c, t) = (
            "a".repeat(40),
            "b".repeat(40),
            "c".repeat(40),
            "f".repeat(40),
        );
        let meta = format!(":100644 100644 {c} {c} M");
        // A path that looks like a commit header stays a path.
        let out = format!("\x01{a} {t} {b}\0\n{meta}\0x.txt\0{meta}\0\x01{c}\0\x01{b} {t} {c}\0");
        let commits = parse_log(out.as_bytes()).unwrap();
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[&a].tree, t);
        assert_eq!(commits[&a].parents, std::slice::from_ref(&b));
        assert_eq!(
            commits[&a].files,
            [b"x.txt".to_vec(), format!("\x01{c}").into_bytes()]
        );
        assert!(commits[&b].files.is_empty());
        assert!(
            parse_log(format!("{meta}\0x\0").as_bytes()).is_err(),
            "a file before any commit"
        );
        assert!(parse_log(b"\x01nope\0").is_err());
        assert!(
            parse_log(format!("\x01{a}\0").as_bytes()).is_err(),
            "no tree"
        );
        // A merge once per parent: its files add up.
        let m = "d".repeat(40);
        let out =
            format!("\x01{m} {t} {a} {b}\0\n{meta}\0x.txt\0\x01{m} {t} {a} {b}\0\n{meta}\0y.txt\0");
        let commits = parse_log(out.as_bytes()).unwrap();
        assert_eq!(commits[&m].files, [b"x.txt".to_vec(), b"y.txt".to_vec()]);
        assert_eq!(commits[&m].parents, [a.clone(), b.clone()]);
    }

    #[test]
    fn parses_the_tree_comparisons() {
        let (t, u, v, o) = (
            "1".repeat(40),
            "2".repeat(40),
            "3".repeat(40),
            "0".repeat(40),
        );
        let pairs = [
            (t.as_str(), u.as_str()),
            (t.as_str(), t.as_str()),
            (t.as_str(), v.as_str()),
        ];
        let meta = format!(":100644 100755 {o} {o} M");
        // The second pair has no differences: its header runs into the
        // third's. A path that looks like a header stays a path.
        let out =
            format!("{t} {u}\n{meta}\0a.sh\0{meta}\0{t} {v}\n\0{t} {t}\n{t} {v}\n{meta}\0b\0");
        let diffs = parse_tree_diffs(out.as_bytes(), &pairs).unwrap();
        assert_eq!(diffs.len(), 3);
        assert_eq!(diffs[0].len(), 2);
        assert!(diffs[0].contains(&format!("{t} {v}\n").into_bytes()));
        assert!(diffs[1].is_empty());
        assert!(diffs[2].contains(b"b".as_slice()));
        // A missing answer, or one for another pair.
        assert!(parse_tree_diffs(format!("{t} {u}\n").as_bytes(), &pairs).is_err());
        assert!(parse_tree_diffs(format!("{t} {v}\n").as_bytes(), &pairs[..1]).is_err());
        assert!(parse_tree_diffs(format!("{meta}\0x\0").as_bytes(), &pairs[..1]).is_err());
    }

    #[test]
    fn walks_only_a_branchs_own_commits() {
        let id = |n: u8| (n as char).to_string().repeat(40);
        let logged = |parents: Vec<String>, file: &str| Logged {
            tree: id(b't'),
            parents,
            files: vec![file.as_bytes().to_vec()],
        };
        // a <- b <- c, and d (another branch's); `a`'s parent isn't listed.
        let commits = HashMap::from([
            (id(b'a'), logged(vec![id(b'z')], "a.txt")),
            (id(b'b'), logged(vec![id(b'a')], "b.txt")),
            (id(b'c'), logged(vec![id(b'b')], "a.txt")),
            (id(b'd'), logged(vec![id(b'z')], "d.txt")),
        ]);
        let files = own_files(&commits, &id(b'c'), 3).unwrap();
        assert_eq!(files.len(), 2, "a.txt once, b.txt");
        assert!(
            own_files(&commits, &id(b'c'), 4).is_none(),
            "counts disagree"
        );
    }

    #[test]
    fn parses_refs_and_their_counts() {
        let id = "b".repeat(40);
        let out = format!(
            "refs/heads/main\0{id}\0\x003 4\nrefs/remotes/origin/HEAD\0{id}\0refs/remotes/origin/main\x000 0\n"
        );
        let refs = parse_refs(out.as_bytes(), 1).unwrap();
        assert_eq!(refs.len(), 1, "the symbolic ref is left out");
        assert_eq!(refs[0].counts, [(3, 4)]);
        assert!(parse_refs(out.as_bytes(), 2).is_err());
        assert!(parse_refs(format!("refs/heads/x\0{id}\0\0three 4\n").as_bytes(), 1).is_err());
    }
}
