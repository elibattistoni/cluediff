//! Commits checked against their ids (CD-437).
//!
//! Git doesn't check that an object's content matches its id when it reads
//! it (see `changes` in `git.rs`): whoever can write in the repository's
//! `.git` folder can put another commit under a commit's id, with another
//! tree, message or parents. So nothing ClueDiff shows under a commit's id
//! comes straight from the repository:
//!
//! - **the tree a comparison reads** comes from the commit's own bytes,
//!   hashed again by ClueDiff ([`tree_of_revision`]);
//! - **a listed commit** (History, a pull request, the message an ask
//!   sends) is read from a private copy ([`CommitCopy`]), where git gives
//!   each commit the id of the bytes it holds: one the repository holds
//!   under another id is missing there;
//! - **where a pull request split off, and which commits it has**, comes
//!   from walking such a copy of its history ([`CommitCopy::between`]).
//!   Its ids come from GitHub, so the answer has to be right even if the
//!   repository isn't.
//!
//! What stays the repository's own word is which commit a branch points to,
//! and what is worked out from the branches (see [`super::lineage`]):
//! whoever could swap a commit can as well move a branch.

use super::runner::Git;
use super::temp::{SNAPSHOT_PREFIX, TempDir, private_dir};
use super::view::View;
use super::{
    Commit, LOG_FORMAT, SNAPSHOT_TIMEOUT, disk, is_oid, logged, other_content, private_git_dir,
    request,
};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::PathBuf;

/// Most bytes of ids read from git in one call: about 3 million commits
/// (Linux has about 1.4 million, more than the runner's usual limit holds).
pub(super) const MAX_LISTED: usize = 128 * 1024 * 1024;
/// Most commits [`CommitCopy::between`] weighs up one by one; past it, the
/// whole history is copied, which takes only their ids in memory.
pub(super) const MOST_WEIGHED: usize = 100_000;
/// Most tags followed from one to the next.
const MOST_TAGS: usize = 10;

/// The tree of the revision `rev` (a branch, tag, commit or tree), taken
/// from the commit's own bytes once they hash to its id. A tag is followed
/// the same way, from its own bytes.
pub(super) fn tree_of_revision(view: &View, rev: &str) -> Result<String, String> {
    let mut name = rev.to_owned();
    for _ in 0..=MOST_TAGS {
        // Type, id and content in one answer, as for a file (see
        // `checked_blob`): a second read could get other bytes.
        let out = view
            .git()
            .args(["cat-file", "--batch"])
            .stdin(format!("{name}\n").into_bytes())
            .run()?;
        let (id, kind, content) = match parse_object(&out) {
            // Its content is checked when it is copied (see `copy_trees`).
            Some((id, "tree", _)) => return Ok(id.to_owned()),
            Some(found @ (_, "commit" | "tag", _)) => found,
            _ => break,
        };
        let mut timed = request::Timed::new(content);
        let len = content.len() as u64;
        match disk::object_id(kind, view.object_format(), len, &mut timed) {
            Ok(hashed) if hashed == id => {}
            Ok(_) => return Err(other_content("commit", id)),
            Err(e) => return Err(format!("{kind} {id}: {e}")),
        }
        // The first line names the commit's tree, or what the tag is for.
        let word: &[u8] = if kind == "commit" {
            b"tree "
        } else {
            b"object "
        };
        let named = content
            .split(|b| *b == b'\n')
            .next()
            .and_then(|line| line.strip_prefix(word))
            .and_then(|id| std::str::from_utf8(id).ok())
            // Git accepts either case in a commit it reads.
            .map(str::to_ascii_lowercase)
            .filter(|id| is_oid(id))
            .ok_or_else(|| format!("{kind} {id} is malformed"))?;
        if kind == "commit" {
            return Ok(named);
        }
        name = named;
    }
    Err(format!("{rev:?} is not a commit of this repository"))
}

/// The id, type and content of a `cat-file --batch` answer that is one
/// whole object ("<id> <type> <size>\n", the content, "\n"); `None` for any
/// other.
fn parse_object(out: &[u8]) -> Option<(&str, &str, &[u8])> {
    let newline = out.iter().position(|b| *b == b'\n')?;
    let header = std::str::from_utf8(&out[..newline]).ok()?;
    let [id, kind, size] = header.split(' ').collect::<Vec<_>>()[..] else {
        return None;
    };
    let content = out[newline + 1..].strip_suffix(b"\n")?;
    (is_oid(id) && size.parse() == Ok(content.len())).then_some((id, kind, content))
}

/// A commit `git rev-list --timestamp` lists.
struct Walked {
    /// Its commit date, in seconds.
    time: u64,
    id: String,
    /// Where the walk stopped (`--boundary`).
    boundary: bool,
}

impl Walked {
    /// `id`, where a copy is cut.
    fn cut_at(id: &str) -> Self {
        Self {
            time: 0,
            id: id.to_owned(),
            boundary: true,
        }
    }
}

/// How every [`walk`] starts.
const REV_LIST: [&str; 2] = ["rev-list", "--timestamp"];

/// What `git rev-list --timestamp` lists with the arguments of `git`.
/// `None` if it is more than `most` commits: counted here, before each takes
/// memory of its own, since git's `--max-count` leaves out the boundary ones.
fn walk(git: Git, most: usize) -> Result<Option<Vec<Walked>>, String> {
    let out = git.max_output(MAX_LISTED).run()?;
    if out.iter().filter(|b| **b == b'\n').count() > most {
        return Ok(None);
    }
    // "<seconds> <id>", with a `-` before the id of a boundary commit.
    let parse = |line: &str| {
        let (time, id) = line.split_once(' ')?;
        let bare = id.strip_prefix('-');
        let boundary = bare.is_some();
        let id = bare.unwrap_or(id);
        is_oid(id).then_some(Walked {
            time: time.parse().ok()?,
            id: id.to_owned(),
            boundary,
        })
    };
    String::from_utf8_lossy(&out)
        .lines()
        .map(|line| parse(line).ok_or_else(|| format!("unexpected git rev-list output: {line:?}")))
        .collect::<Result<_, _>>()
        .map(Some)
}

/// A private git folder, in a temporary folder of its own, that holds
/// checked copies of commits and nothing else: git there never reads the
/// repository. Deleted when dropped.
pub(super) struct CommitCopy {
    tmp: TempDir,
    git_dir: PathBuf,
}

impl CommitCopy {
    /// The commits `ids` (full ids), without their parents. `source` is git
    /// in a folder that has them.
    pub(super) fn of(source: Git, format: &str, ids: &[&str]) -> Result<Self, String> {
        if let Some(bad) = ids.iter().find(|id| !is_oid(id)) {
            return Err(format!("unexpected commit id: {bad:?}"));
        }
        let copy = Self::new(format)?;
        let listed: String = ids.iter().map(|id| format!("{id}\n")).collect();
        copy.take(source, listed.clone().into_bytes())?;
        copy.check_has(listed.into_bytes())?;
        Ok(copy)
    }

    /// The commits it takes to tell what `base` and `head` have in common:
    /// a walk between them here gives git's answer for a repository nobody
    /// touched. `source` gives git in a folder that has them.
    ///
    /// Copying the whole history always would do, but takes 8 to 17 s for
    /// the 352,878 commits of `rust-lang/rust`, for each pull request. So
    /// only the commits at least as new as the oldest one the answer needs
    /// are copied (5,165 there, for one of 486 commits), and the ones just
    /// below, where the copy is cut. Which ones is the repository's word;
    /// what makes the answer right is checked in the copy, on the commits'
    /// real bytes (see [`answers`](Self::answers)). When it doesn't hold
    /// (e.g. commits with wrong dates), or it takes more than `most` commits
    /// ([`MOST_WEIGHED`]; fewer in a test), the whole history is copied.
    pub(super) fn between(
        source: impl Fn() -> Git,
        format: &str,
        base: &str,
        head: &str,
        most: usize,
    ) -> Result<Self, String> {
        let sides = format!("{base}...{head}");
        let max_count = format!("--max-count={}", most + 1);
        let claimed = walk(
            source()
                .args(REV_LIST)
                .args(["--boundary", &max_count, &sides, "--"]),
            most,
        )
        // Git itself checks the commits a command names: ours says it.
        .map_err(|e| {
            let named = Self::of(source(), format, &[base, head]);
            named.err().unwrap_or(e)
        })?;
        let Some(claimed) = claimed else {
            return Self::with_history(source, format, [base, head]);
        };
        // Nothing between them: only the two themselves (`u64::MAX` is git's
        // own word for "no limit").
        let newest = i64::MAX as u64;
        let oldest = claimed.iter().map(|c| c.time).min().unwrap_or(newest);
        let listed = walk(
            source().args(REV_LIST).args([
                "--boundary",
                &max_count,
                &format!("--max-age={oldest}"),
                base,
                head,
                "--",
            ]),
            most,
        )?;
        let Some(mut listed) = listed else {
            return Self::with_history(source, format, [base, head]);
        };
        for tip in [base, head] {
            if !listed.iter().any(|c| c.id == tip) {
                listed.push(Walked::cut_at(tip));
            }
        }
        let copy = Self::new(format)?;
        let ids: String = listed.iter().map(|c| format!("{}\n", c.id)).collect();
        copy.take(source(), ids.clone().into_bytes())?;
        let cut: HashSet<&str> = listed
            .iter()
            .filter(|c| c.boundary)
            .map(|c| c.id.as_str())
            .collect();
        // Git takes these as first commits, as in a shallow clone.
        let shallow: String = cut.iter().map(|id| format!("{id}\n")).collect();
        fs::write(copy.git_dir.join("shallow"), shallow)
            .map_err(|e| format!("temporary file: {e}"))?;
        copy.check_has(ids.into_bytes())?;
        if copy.answers(&claimed, &cut, base, head) {
            return Ok(copy);
        }
        drop(copy);
        Self::with_history(source, format, [base, head])
    }

    /// Whether what `base` and `head` have in common can be told from this
    /// copy, cut at the commits `cut`, which are here without their parents.
    ///
    /// It can when each cut commit is one both sides have, and older than
    /// every other commit here. Then all that is missing is common too, and
    /// none of the commits only one side has here can be among it: a commit
    /// is older than the ones built on it. The answer must also be the one
    /// the repository gives (`claimed`): where dates are wrong, it has seen
    /// more than this copy.
    ///
    /// The newest commit both sides have must be the only one: of two that
    /// look unrelated here, one may be built on the other through a commit
    /// that is missing, one with a wrong date (security audit of CD-437).
    /// All others here, and so all that is missing, are below a single one.
    fn answers(&self, claimed: &[Walked], cut: &HashSet<&str>, base: &str, head: &str) -> bool {
        // Fails if a commit between the tips and the cut ones is missing.
        // No more than the ones copied, so no limit of its own.
        let walked = |tips: &[&str]| walk(self.git().args(REV_LIST).args(tips), usize::MAX);
        let Ok(Some(all)) = walked(&[base, head, "--"]) else {
            return false;
        };
        let Ok(Some(own)) = walked(&[&format!("{base}...{head}"), "--"]) else {
            return false;
        };
        let newest_shared = self
            .git()
            .args(["merge-base", "--all", base, head])
            .success_codes(&[0, 1])
            .run();
        if !newest_shared.is_ok_and(|out| String::from_utf8_lossy(&out).lines().count() <= 1) {
            return false;
        }
        let is_cut = |c: &&Walked| cut.contains(c.id.as_str());
        let newest_cut = all.iter().filter(is_cut).map(|c| c.time).max();
        let oldest_kept = all.iter().filter(|c| !is_cut(c)).map(|c| c.time).min();
        let in_order = match (newest_cut, oldest_kept) {
            (Some(cut), Some(kept)) => cut < kept,
            _ => true,
        };
        let ids = |commits: &[Walked]| -> HashSet<String> {
            let shown = commits.iter().filter(|c| !c.boundary);
            shown.map(|c| c.id.clone()).collect()
        };
        in_order && !own.iter().any(|c| is_cut(&c)) && ids(&own) == ids(claimed)
    }

    /// The commits `tips` with every commit they were built on. `source`
    /// gives git in a folder that has them.
    fn with_history(
        source: impl Fn() -> Git,
        format: &str,
        tips: [&str; 2],
    ) -> Result<Self, String> {
        let copy = Self::new(format)?;
        let mut listed = source()
            .arg("rev-list")
            .args(tips)
            .arg("--")
            .max_output(MAX_LISTED)
            .timeout(SNAPSHOT_TIMEOUT)
            .run()?;
        copy.take(source(), listed.clone())?;
        // Git's index of the commits' parents. Making it reads every commit
        // from the tips on and fails if one is missing; a walk alone doesn't
        // always: `rev-list a ^b` skips one missing among `b`'s in silence,
        // and then lists too much. It also makes the walks that follow fast.
        // `commitGraph.changedPaths` would need the trees.
        let tips: String = tips.iter().map(|tip| format!("{tip}\n")).collect();
        let indexed = copy
            .git()
            .args([
                "commit-graph",
                "write",
                "--stdin-commits",
                "--no-changed-paths",
                "--no-progress",
            ])
            .stdin(tips.clone().into_bytes())
            .timeout(SNAPSHOT_TIMEOUT)
            .run();
        if let Err(e) = indexed {
            // Which one, if that is why.
            listed.extend_from_slice(tips.as_bytes());
            copy.check_has(listed)?;
            return Err(e);
        }
        Ok(copy)
    }

    fn new(format: &str) -> Result<Self, String> {
        let tmp = TempDir::new_in(&private_dir()?, SNAPSHOT_PREFIX)
            .map_err(|e| format!("temporary folder: {e}"))?;
        let git_dir = private_git_dir(format, tmp.path(), "git")?;
        // The index of `with_history`, also when the user's config turns
        // it off: git would then write none, and say so only on stderr.
        fs::File::options()
            .append(true)
            .open(git_dir.join("config"))
            .and_then(|mut config| {
                io::Write::write_all(&mut config, b"[core]\n\tcommitGraph = true\n")
            })
            .map_err(|e| format!("temporary file: {e}"))?;
        Ok(Self { tmp, git_dir })
    }

    /// Copies the commits `ids` (one per line) from `source`. Only their
    /// bytes count: `index-pack` works out each one's id again.
    fn take(&self, source: Git, ids: Vec<u8>) -> Result<(), String> {
        // Straight to a file: a long history is larger than the runner
        // reads from git.
        source
            // One pack, whatever limit the user's config sets.
            .args(["-c", "pack.packSizeLimit=0", "pack-objects", "-q"])
            .args(["--window=0", "--delta-base-offset"])
            .arg(self.tmp.path().join("commits"))
            .stdin(ids)
            .timeout(SNAPSHOT_TIMEOUT)
            .run()?;
        let failed = |e: io::Error| format!("temporary file: {e}");
        // Never the index git wrote next to it: that one has the ids the
        // repository claims.
        let packs = self.git_dir.join("objects").join("pack");
        let pack = packs.join("pack-commits.pack");
        for entry in fs::read_dir(self.tmp.path()).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            if path.extension().is_some_and(|ext| ext == "pack") {
                fs::rename(&path, &pack).map_err(failed)?;
            }
        }
        self.git()
            .arg("index-pack")
            .arg(&pack)
            .timeout(SNAPSHOT_TIMEOUT)
            .run()?;
        Ok(())
    }

    /// An error that names the first of the commits `ids` (one per line)
    /// that isn't here: the repository holds something else under its id.
    fn check_has(&self, ids: Vec<u8>) -> Result<(), String> {
        let out = self
            .git()
            .args(["cat-file", "--batch-check=%(objectname) %(objecttype)"])
            .stdin(ids)
            .max_output(MAX_LISTED)
            .run()?;
        match out
            .split(|b| *b == b'\n')
            .find(|line| !line.is_empty() && !line.ends_with(b" commit"))
        {
            None => Ok(()),
            Some(line) => {
                let line = String::from_utf8_lossy(line);
                let id = line.split(' ').next().unwrap_or_default();
                Err(other_content("commit", id))
            }
        }
    }

    /// Git in this folder.
    pub(super) fn git(&self) -> Git {
        Git::new(self.tmp.path()).env("GIT_DIR", &self.git_dir)
    }

    /// "<id> <parents>" of each of the commits `ids`, in that order, one per
    /// line.
    pub(super) fn parents(&self, ids: &[&str]) -> Result<Vec<u8>, String> {
        let listed: String = ids.iter().map(|id| format!("{id}\n")).collect();
        self.git()
            .args([
                "log",
                "--no-show-signature",
                "--no-walk=unsorted",
                "--format=tformat:%H %P",
                "--stdin",
            ])
            .stdin(listed.into_bytes())
            .max_output(MAX_LISTED)
            .run()
    }

    /// The commits `ids`, in that order. A commit names its parents here
    /// even where a shallow clone cut the history.
    pub(super) fn read(&self, ids: &[&str]) -> Result<Vec<Commit>, String> {
        let listed: String = ids.iter().map(|id| format!("{id}\n")).collect();
        let commits = logged(
            self.git()
                .args([
                    "log",
                    "--no-show-signature",
                    "--no-walk=unsorted",
                    "-z",
                    LOG_FORMAT,
                    "--stdin",
                ])
                .stdin(listed.into_bytes()),
        )?;
        if !commits
            .iter()
            .map(|c| c.id.as_str())
            .eq(ids.iter().copied())
        {
            return Err("git log answered with other commits".to_owned());
        }
        Ok(commits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines are counted before any is read: two that are no commits
    /// are only an error when that many are allowed.
    #[test]
    fn counts_the_commits_before_it_reads_them() {
        let copy = CommitCopy::new("sha1").unwrap();
        let git = || {
            let two = b"no\nnone\n".to_vec();
            copy.git().args(["cat-file", "--batch-check"]).stdin(two)
        };
        assert!(walk(git(), 1).unwrap().is_none());
        let err = walk(git(), 2).err().unwrap();
        assert!(err.contains("unexpected git rev-list output"), "{err}");
    }

    #[test]
    fn parses_only_one_whole_object() {
        let id = "a".repeat(40);
        let content = "tree x\nauthor y\n\nmsg\n";
        let answer = |id: &str, size: usize, end: &str| {
            format!("{id} commit {size}\n{content}{end}").into_bytes()
        };
        let size = content.len();
        assert_eq!(
            parse_object(&answer(&id, size, "\n")),
            Some((id.as_str(), "commit", content.as_bytes()))
        );
        for bad in [
            answer("main", size, "\n"),
            answer(&id, size + 1, "\n"),
            answer(&id, size, ""),
            answer(&id, size, "\nmore\n"),
            format!("{id} missing\n").into_bytes(),
            Vec::new(),
        ] {
            assert_eq!(parse_object(&bad), None, "{bad:?}");
        }
    }
}
