//! The commit a worktree's submodule has checked out, read by ClueDiff
//! itself.
//!
//! `git diff` shows a submodule checked out at another commit as a change
//! (`Subproject commit <old>` → `<new>`). Git learns that commit by opening
//! the submodule's repository, whose config an agent controls (e.g.
//! `core.fsmonitor` starts a program, `include.path` reads other files).
//! So git never runs in a submodule, and ClueDiff reads only its commit id,
//! never its files:
//!
//! - The submodule's `.git` is a folder (an older layout) or a file
//!   `gitdir: <path>`. The path, with `..` only at the start of a relative
//!   path (as git writes it; see [`pointer`]), must lead inside the
//!   `modules` folder of the git folder of the worktree being read:
//!   `<common>/modules/…` for the main worktree,
//!   `<common>/worktrees/<id>/modules/…` for a linked one
//!   (`modules/a/modules/b` for a nested submodule's, which is never read).
//! - Every folder is opened through handles, one part at a time from `/`,
//!   never following a symlink (see [`Folder`]); every file must be a
//!   regular file with one name, never a FIFO, and is read only up to a
//!   small limit.
//! - `HEAD` holds a commit id (detached: the usual case after `git submodule
//!   update`) or `ref: refs/…`, which is looked up as a loose ref file, then
//!   in `packed-refs`, in that git folder (at most [`MAX_SYMREFS`] refs
//!   read, `HEAD` included, as git). Refs in reftable format, or shared with another git
//!   folder (`commondir`), aren't read.
//! - The result must be a full commit id in the superproject's object
//!   format (the length a gitlink has), not all zeros.
//!
//! Anything else is [`CheckedOut::Unreadable`], never a guess: the snapshot
//! then lists the submodule as changed, with the reason (see `snapshot` in
//! the parent module). Changes to the submodule's own files ("dirty") are
//! never looked at.

use std::path::Path;
#[cfg(unix)]
use std::path::{Component, PathBuf};

#[cfg(unix)]
use super::disk::{Folder, Kind};
#[cfg(unix)]
use std::ffi::OsStr;
#[cfg(unix)]
use std::io::{self, BufRead, BufReader, Read};

/// Largest `.git` file, `HEAD` or loose ref read: git writes one line.
#[cfg(unix)]
const MAX_SMALL: u64 = 16 * 1024;
/// Most bytes of `packed-refs` read while looking for a branch, and the
/// longest line in it.
#[cfg(unix)]
const MAX_PACKED_REFS: u64 = 64 * 1024 * 1024;
#[cfg(unix)]
const MAX_PACKED_LINE: u64 = 16 * 1024;
/// Most refs read to resolve `HEAD`, `HEAD` included, as git
/// (`SYMREF_MAXDEPTH`).
#[cfg(unix)]
const MAX_SYMREFS: usize = 5;
/// Most bytes read from the git files of all of one snapshot's submodules
/// together (see [`Budget`]).
const SNAPSHOT_BYTES: u64 = 64 * 1024 * 1024;

/// The bytes still to be read for one snapshot's submodules, shared by
/// all of them: each `packed-refs` alone may be up to [`MAX_PACKED_REFS`],
/// and a worktree can hold many submodules. Every byte read from their git
/// files (`.git`, `HEAD`, a loose ref, `packed-refs`) spends from it as it
/// is read (see [`Metered`]), also when the content is then refused; once
/// it is spent, that submodule and every one read after it are unreadable.
#[derive(Debug)]
#[cfg_attr(not(unix), allow(dead_code))]
pub(super) struct Budget {
    total: u64,
    left: u64,
    spent: bool,
}

#[cfg_attr(not(unix), allow(dead_code))]
impl Budget {
    /// [`SNAPSHOT_BYTES`] to read (in a test, what it set in
    /// [`TEST_SNAPSHOT_BYTES`] for its own thread).
    pub(super) fn new() -> Self {
        #[cfg(test)]
        if let Some(total) = TEST_SNAPSHOT_BYTES.get() {
            return Self::of(total);
        }
        Self::of(SNAPSHOT_BYTES)
    }

    /// `total` bytes to read.
    pub(super) fn of(total: u64) -> Self {
        Self {
            total,
            left: total,
            spent: false,
        }
    }

    /// Takes `bytes` read from the budget: an error once it is spent.
    fn spend(&mut self, bytes: u64) -> Result<(), String> {
        match self.left.checked_sub(bytes) {
            Some(left) if !self.spent => {
                self.left = left;
                Ok(())
            }
            _ => {
                self.spent = true;
                self.left = 0;
                Err(self.why())
            }
        }
    }

    /// An error once the budget is spent.
    fn check(&self) -> Result<(), String> {
        if self.spent { Err(self.why()) } else { Ok(()) }
    }

    fn why(&self) -> String {
        let mib = 1024 * 1024;
        let total = if self.total.is_multiple_of(mib) {
            format!("{} MiB", self.total / mib)
        } else {
            format!("{} bytes", self.total)
        };
        format!(
            "the git files of this worktree's submodules hold more than the {total} ClueDiff reads for them"
        )
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: when `Some`, the bytes a [`Budget::new`] of this thread holds.
    pub(super) static TEST_SNAPSHOT_BYTES: std::cell::Cell<Option<u64>> =
        const { std::cell::Cell::new(None) };
}

/// A file read through `budget`: every byte a read returns is spent from it
/// at once, below any buffering, so what a `BufReader` reads ahead, what is
/// read before an error, and content refused after it was read (too large,
/// a bad line) all count. A read never asks for more than is left, bar one
/// byte once nothing is: at the end of a file it reads nothing, which is
/// free; a byte past the budget spends it for good.
#[cfg(unix)]
struct Metered<'a, R> {
    inner: R,
    budget: &'a mut Budget,
}

#[cfg(unix)]
impl<R: Read> Read for Metered<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.budget.check().map_err(io::Error::other)?;
        let room = usize::try_from(self.budget.left)
            .unwrap_or(usize::MAX)
            .max(1)
            .min(buf.len());
        let n = self.inner.read(&mut buf[..room])?;
        self.budget.spend(n as u64).map_err(io::Error::other)?;
        Ok(n)
    }
}

/// What a submodule's folder says about its commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CheckedOut {
    /// No `.git` in it: not initialized, which `git diff` shows unchanged.
    NotInitialized,
    /// The commit its `HEAD` names (lowercase hex).
    Commit(String),
    /// Not readable safely: why, in a few words.
    Unreadable(String),
}

/// The commit checked out in the submodule whose folder is `folder`: an
/// absolute path, spelled as its folders list it, below the worktree's
/// canonical path. `git_dir` is the canonical git folder of the worktree
/// that holds it, and `format` the superproject's object format. What is
/// read is spent from `budget`, shared by the snapshot's submodules.
#[cfg(unix)]
pub(super) fn checked_out(
    folder: &Path,
    git_dir: &Path,
    format: &str,
    budget: &mut Budget,
) -> CheckedOut {
    match read(folder, git_dir, format, budget) {
        Ok(found) => found,
        Err(why) => CheckedOut::Unreadable(why),
    }
}

/// Windows has no `openat` in Rust's standard library, so the reader above
/// isn't available there yet: a submodule with a `.git` is unreadable.
#[cfg(not(unix))]
pub(super) fn checked_out(
    _folder: &Path,
    _git_dir: &Path,
    _format: &str,
    _budget: &mut Budget,
) -> CheckedOut {
    CheckedOut::Unreadable("ClueDiff doesn't read submodule commits on Windows yet".to_owned())
}

#[cfg(unix)]
fn read(
    folder: &Path,
    git_dir: &Path,
    format: &str,
    budget: &mut Budget,
) -> Result<CheckedOut, String> {
    budget.check()?;
    let sub = Folder::open_without_links(folder)
        .map_err(|e| format!("its folder can't be opened without following a link: {e}"))?;
    let dot_git = OsStr::new(".git");
    let stat = match sub.stat(dot_git) {
        Ok(stat) => stat,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(CheckedOut::NotInitialized),
        Err(e) => return Err(e.to_string()),
    };
    let git = match stat.kind {
        Kind::Folder => sub.folder(dot_git).map_err(|e| e.to_string())?,
        Kind::File => {
            let target = pointer(&read_small(&sub, ".git", budget)?, folder, git_dir)?;
            Folder::open_without_links(&target).map_err(|e| {
                format!("its git folder can't be opened without following a link: {e}")
            })?
        }
        Kind::Symlink => return Err("its .git is a symlink".to_owned()),
        Kind::Other => return Err("its .git is neither a file nor a folder".to_owned()),
    };
    head(&git, hex_len(format)?, budget).map(CheckedOut::Commit)
}

/// The git folder that a `.git` file's content `bytes` names, relative to
/// the submodule's `folder` unless absolute; only a folder inside
/// `<git_dir>/modules`. As git reads it: `gitdir: <path>`, trailing line
/// endings removed.
///
/// Git resolves the path on disk: a `..` goes back up from where the folder
/// before it really leads, e.g. a symlink's target. So `..` is accepted only
/// at the start of a relative path, as git writes it (`../.git/modules/s`,
/// `../../main/.git/worktrees/wt/modules/s`): there it goes back up from
/// `folder` itself, whose parts are real folders (canonical worktree path,
/// then folders listed without following a link, and just opened that way
/// by [`read`]), so taking it as text gives the folder git reaches. A `.` or
/// a `..` anywhere else (`a/../b`), or in an absolute path, is refused, even
/// when `a` is a real folder: checking that would mean opening folders git
/// never names in a path it writes, and a refused pointer shows the
/// submodule as changed, never hides a move.
#[cfg(unix)]
fn pointer(bytes: &[u8], folder: &Path, git_dir: &Path) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStrExt;
    let mut text = bytes;
    while let [rest @ .., b'\n' | b'\r'] = text {
        text = rest;
    }
    let path = text
        .strip_prefix(b"gitdir: ")
        .filter(|p| !p.is_empty())
        .ok_or("its .git file isn't a \"gitdir:\" line")?;
    let modules = git_dir.join("modules");
    let outside = || format!("its .git points outside {}", modules.display());
    let absolute = path.starts_with(b"/");
    let mut target = if absolute {
        PathBuf::from("/")
    } else {
        let plain = folder
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
        if !folder.is_absolute() || !plain {
            return Err(format!(
                "its folder {} isn't a plain path",
                folder.display()
            ));
        }
        folder.to_path_buf()
    };
    let mut leading = !absolute;
    for part in path.split(|b| *b == b'/') {
        match part {
            // `a//b`, or a trailing `/`: no part, as for git.
            b"" => {}
            b".." if leading => {
                if !target.pop() {
                    return Err(outside());
                }
            }
            b"." | b".." => {
                return Err("its .git path has a `.`, or a `..` after a folder name".to_owned());
            }
            name => {
                leading = false;
                target.push(OsStr::from_bytes(name));
            }
        }
    }
    if target == modules || !target.starts_with(&modules) {
        return Err(outside());
    }
    Ok(target)
}

/// The hex length of an object id in object format `format`.
#[cfg(unix)]
fn hex_len(format: &str) -> Result<usize, String> {
    match format {
        "sha1" => Ok(40),
        "sha256" => Ok(64),
        other => Err(format!("unknown object format {other:?}")),
    }
}

/// The commit that `HEAD` in the git folder `git` leads to. As git's
/// `refs_resolve_ref_unsafe`, at most [`MAX_SYMREFS`] refs are read in
/// all, `HEAD` and the ref that holds the commit (loose or packed)
/// included.
#[cfg(unix)]
fn head(git: &Folder, len: usize, budget: &mut Budget) -> Result<String, String> {
    if exists(git, "reftable")? {
        return Err("its refs are in reftable format, which ClueDiff doesn't read".to_owned());
    }
    // `None`: `HEAD`.
    let mut next: Option<Vec<u8>> = None;
    for _ in 0..MAX_SYMREFS {
        let content = match &next {
            None => read_small(git, "HEAD", budget)?,
            Some(name) => {
                if exists(git, "commondir")? {
                    return Err("its branches are in another git folder (commondir)".to_owned());
                }
                match loose_ref(git, name, budget)? {
                    Some(content) => content,
                    // A packed ref is never symbolic.
                    None => {
                        return packed_ref(git, name, len, budget)?
                            .ok_or_else(|| format!("its branch {} has no commit", shown(name)));
                    }
                }
            }
        };
        match parse_ref(&content, len)? {
            Ref::Commit(oid) => return Ok(oid),
            Ref::Symbolic(name) => next = Some(name),
        }
    }
    Err("its HEAD goes through too many symbolic refs".to_owned())
}

/// A ref file's content.
#[cfg(unix)]
#[derive(Debug, PartialEq, Eq)]
enum Ref {
    Commit(String),
    /// `ref: <name>`: a ref name is bytes, as for git, not always UTF-8.
    Symbolic(Vec<u8>),
}

/// `HEAD` or a loose ref file, as git reads one: a commit id, or `ref:`
/// and a ref name, then optional whitespace.
#[cfg(unix)]
fn parse_ref(bytes: &[u8], len: usize) -> Result<Ref, String> {
    let bad = || "its HEAD or branch is neither a commit id nor a ref".to_owned();
    let text = bytes.trim_ascii_end();
    if let Some(mut name) = text.strip_prefix(b"ref:") {
        while let [b' ' | b'\t', rest @ ..] = name {
            name = rest;
        }
        return if is_ref_name(name) {
            Ok(Ref::Symbolic(name.to_vec()))
        } else {
            Err(bad())
        };
    }
    let text = std::str::from_utf8(text).map_err(|_| bad())?;
    commit_id(text, len).map(Ref::Commit).ok_or_else(bad)
}

/// `text` as a full commit id of `len` hex digits, lowercase; never all
/// zeros (git's "no object").
#[cfg(unix)]
fn commit_id(text: &str, len: usize) -> Option<String> {
    (is_hex(text.as_bytes(), len) && !text.bytes().all(|b| b == b'0'))
        .then(|| text.to_ascii_lowercase())
}

/// A ref name below `refs/` that git accepts, checked as bytes as git does
/// (`check_refname_format` in git 2.54's `refs.c`, no options): each part
/// as [`is_ref_part`], and the whole name not ending with `.` (a part may:
/// `refs/heads/a./b`). Bytes outside ASCII are accepted, as by git, so a
/// name isn't always UTF-8. No part is empty, `.` or `..`, so the name is
/// safe to look up part by part.
#[cfg(unix)]
fn is_ref_name(name: &[u8]) -> bool {
    name.starts_with(b"refs/")
        && !name.ends_with(b".")
        && name.split(|b| *b == b'/').all(is_ref_part)
}

/// A part of a ref name as git's `check_refname_component`: not empty, not
/// starting with `.` or ending with `.lock`, without `..` or `@{`, and
/// without an ASCII control character, space, `~ ^ : ? * [` or `\`.
#[cfg(unix)]
fn is_ref_part(part: &[u8]) -> bool {
    !part.is_empty()
        && !part.starts_with(b".")
        && !part.ends_with(b".lock")
        && !part.windows(2).any(|pair| pair == b".." || pair == b"@{")
        && part
            .iter()
            .all(|&b| b > b' ' && b != 0x7f && !b"~^:?*[\\".contains(&b))
}

/// A ref name for a message: bytes that aren't UTF-8 replaced.
#[cfg(unix)]
fn shown(name: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(name)
}

/// The content of the loose ref `name` (checked by [`is_ref_name`]) in
/// `git`, its folders opened one by one; `None` when there is none (git
/// then looks in `packed-refs`).
#[cfg(unix)]
fn loose_ref(git: &Folder, name: &[u8], budget: &mut Budget) -> Result<Option<Vec<u8>>, String> {
    use std::os::unix::ffi::OsStrExt;
    let parts: Vec<&OsStr> = name.split(|b| *b == b'/').map(OsStr::from_bytes).collect();
    let (last, folders) = parts.split_last().ok_or("empty ref name")?;
    let mut folder: Option<Folder> = None;
    for part in folders {
        let here = folder.as_ref().unwrap_or(git);
        match kind(here, part)? {
            Some(Kind::Folder) => {}
            // No loose ref under a file, as for git.
            None | Some(Kind::File) => return Ok(None),
            Some(Kind::Symlink | Kind::Other) => return Err(not_followed(name)),
        }
        folder = Some(here.folder(part).map_err(|e| e.to_string())?);
    }
    let here = folder.as_ref().unwrap_or(git);
    match kind(here, last)? {
        Some(Kind::File) => read_small(here, last, budget).map(Some),
        None | Some(Kind::Folder) => Ok(None),
        Some(Kind::Symlink | Kind::Other) => Err(not_followed(name)),
    }
}

#[cfg(unix)]
fn not_followed(name: &[u8]) -> String {
    format!(
        "its ref {} goes through a symlink or special file",
        shown(name)
    )
}

/// The commit that `packed-refs` in `git` lists for `name`, if any. Read a
/// line at a time, never more than [`MAX_PACKED_REFS`] bytes.
#[cfg(unix)]
fn packed_ref(
    git: &Folder,
    name: &[u8],
    len: usize,
    budget: &mut Budget,
) -> Result<Option<String>, String> {
    if kind(git, "packed-refs")?.is_none() {
        return Ok(None);
    }
    let file = git
        .open_regular_file(OsStr::new("packed-refs"))
        .map_err(|e| e.to_string())?;
    let metered = Metered {
        inner: file,
        budget,
    };
    find_packed(BufReader::new(metered.take(MAX_PACKED_REFS + 1)), name, len)
}

/// The commit that the `packed-refs` content `reader` lists for `name`.
/// The whole file is checked first, as strictly as git (`packed-backend.c`
/// in git 2.54): an optional first line `# pack-refs with: <traits>`, then
/// records `<object id> <ref name>`, each maybe followed by its peeled id
/// `^<object id>`, every line ending with a line break. Anything else is an
/// error, which git reports too, even after `name` was found. Records must
/// also be in ascending order with no ref listed twice, as git writes them:
/// git searches a file marked sorted by halves and sorts any other, so in
/// a file out of order it may find another record than a read from the top.
#[cfg(unix)]
fn find_packed(
    mut reader: impl BufRead,
    name: &[u8],
    len: usize,
) -> Result<Option<String>, String> {
    let unexpected = || "its packed-refs has an unexpected line".to_owned();
    let mut read = 0u64;
    let mut line = Vec::new();
    let mut previous: Vec<u8> = Vec::new();
    let mut first = true;
    let mut after_record = false;
    let mut found = None;
    loop {
        line.clear();
        let n = (&mut reader)
            .take(MAX_PACKED_LINE + 1)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(found);
        }
        read += n as u64;
        if read > MAX_PACKED_REFS || n as u64 > MAX_PACKED_LINE {
            return Err("its packed-refs is too large".to_owned());
        }
        let Some(text) = line.strip_suffix(b"\n") else {
            return Err("its packed-refs doesn't end with a line break".to_owned());
        };
        // Git requires the space after the colon too.
        let header = first && text.starts_with(b"# pack-refs with: ");
        first = false;
        if header {
            continue;
        }
        if let Some(peeled) = text.strip_prefix(b"^") {
            if !after_record || !is_hex(peeled, len) {
                return Err(unexpected());
            }
            after_record = false;
            continue;
        }
        let (oid, refname) = match text.iter().position(|b| *b == b' ') {
            Some(space) => (&text[..space], &text[space + 1..]),
            None => return Err(unexpected()),
        };
        if !is_hex(oid, len) || !is_ref_name(refname) {
            return Err(unexpected());
        }
        // Bytewise, as git sorts and compares ref names.
        if !previous.is_empty() && previous.as_slice() >= refname {
            return Err("its packed-refs isn't sorted as git writes it".to_owned());
        }
        if refname == name {
            let oid = std::str::from_utf8(oid).map_err(|_| unexpected())?;
            let commit = commit_id(oid, len)
                .ok_or_else(|| format!("its packed-refs has no commit id for {}", shown(name)))?;
            found = Some(commit);
        }
        previous.clear();
        previous.extend_from_slice(refname);
        after_record = true;
    }
}

/// True when `bytes` is `len` hex digits, in any letter case, as git reads
/// an object id.
#[cfg(unix)]
fn is_hex(bytes: &[u8], len: usize) -> bool {
    bytes.len() == len && bytes.iter().all(u8::is_ascii_hexdigit)
}

/// What `name` in `folder` is, without following a symlink; `None` when
/// nothing is there.
#[cfg(unix)]
fn kind(folder: &Folder, name: impl AsRef<OsStr>) -> Result<Option<Kind>, String> {
    match folder.stat(name.as_ref()) {
        Ok(stat) => Ok(Some(stat.kind)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(unix)]
fn exists(folder: &Folder, name: &str) -> Result<bool, String> {
    kind(folder, name).map(|found| found.is_some())
}

/// The regular file `name` in `folder`, at most [`MAX_SMALL`] bytes, read
/// through `budget` (see [`Metered`]).
#[cfg(unix)]
fn read_small(
    folder: &Folder,
    name: impl AsRef<OsStr>,
    budget: &mut Budget,
) -> Result<Vec<u8>, String> {
    let name = name.as_ref();
    let file = folder.open_regular_file(name).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => format!("it has no {}", name.display()),
        _ => e.to_string(),
    })?;
    let mut bytes = Vec::new();
    Metered {
        inner: file,
        budget,
    }
    .take(MAX_SMALL + 1)
    .read_to_end(&mut bytes)
    .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_SMALL {
        return Err(format!("its {} is too large", name.display()));
    }
    Ok(bytes)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A commit id (any letter case, trailing newline) and `ref:` with or
    /// without a space are read as git reads them.
    #[test]
    fn reads_detached_and_symbolic_heads() {
        let oid = "a".repeat(40);
        assert_eq!(
            parse_ref(format!("{oid}\n").as_bytes(), 40),
            Ok(Ref::Commit(oid.clone()))
        );
        assert_eq!(
            parse_ref(oid.to_uppercase().as_bytes(), 40),
            Ok(Ref::Commit(oid.clone()))
        );
        assert_eq!(
            parse_ref(b"ref: refs/heads/main\n", 40),
            Ok(Ref::Symbolic(b"refs/heads/main".to_vec()))
        );
        assert_eq!(
            parse_ref(b"ref:refs/heads/x", 40),
            Ok(Ref::Symbolic(b"refs/heads/x".to_vec()))
        );
    }

    /// Ref names git accepts (`git check-ref-format`, git 2.54): a part
    /// may end with `.` or hold `@` and bytes that aren't UTF-8.
    #[test]
    fn accepts_ref_names_git_accepts() {
        for name in [
            &b"refs/heads/main"[..],
            b"refs/heads/a./b",
            b"refs/heads/a.b",
            b"refs/heads/a@b",
            b"refs/heads/@",
            b"refs/heads/\xff\xfe",
            "refs/heads/caf\u{e9}".as_bytes(),
        ] {
            assert!(is_ref_name(name), "{}", shown(name));
            let mut file = b"ref: ".to_vec();
            file.extend_from_slice(name);
            file.push(b'\n');
            assert_eq!(parse_ref(&file, 40), Ok(Ref::Symbolic(name.to_vec())));
        }
    }

    /// Ref names git refuses, as `git check-ref-format` does.
    #[test]
    fn refuses_ref_names_git_refuses() {
        for name in [
            &b"refs/heads/a/b."[..],
            b"refs/heads/a.",
            b"refs/heads/x/",
            b"refs/heads//x",
            b"refs/heads/.x",
            b"refs/heads/a/.",
            b"refs/heads/a..b",
            b"refs/heads/a.lock",
            b"refs/heads/x.lock/y",
            b"refs/heads/a@{b",
            b"refs/heads/a b",
            b"refs/heads/a\tb",
            b"refs/heads/a\x7fb",
            b"refs/heads/a\0b",
            b"refs/heads/a~b",
            b"refs/heads/a^b",
            b"refs/heads/a:b",
            b"refs/heads/a?b",
            b"refs/heads/a*b",
            b"refs/heads/a[b",
            b"refs/heads/a\\b",
            b"refs/",
            b"refs",
            b"HEAD",
            b"@",
        ] {
            assert!(!is_ref_name(name), "{}", shown(name));
        }
    }

    /// A short, long, all-zero or garbled id and ref names that would lead
    /// out of the git folder are refused.
    #[test]
    fn refuses_bad_heads() {
        for bad in [
            "a".repeat(39),
            "a".repeat(64),
            "0".repeat(40),
            format!("{} trailing", "a".repeat(40)),
            "ref: refs/../../x".to_owned(),
            "ref: refs/heads/./x".to_owned(),
            "ref: refs/heads//x".to_owned(),
            "ref: HEAD".to_owned(),
            "ref: /etc/passwd".to_owned(),
            "ref: refs/heads/x.lock".to_owned(),
            String::new(),
        ] {
            assert!(parse_ref(bad.as_bytes(), 40).is_err(), "{bad:?}");
        }
        assert!(parse_ref(&[0xff, b'\n'], 40).is_err());
    }

    /// Pointers as git writes them (`..` only at the start) are accepted
    /// when they lead inside `modules` of the worktree's git folder; a `.`
    /// or a `..` after a folder name never is (see [`pointer`]).
    #[test]
    fn accepts_pointers_into_modules_only() {
        let git_dir = Path::new("/r/.git");
        let folder = Path::new("/r/lib");
        assert_eq!(
            pointer(b"gitdir: ../.git/modules/lib\n", folder, git_dir),
            Ok(PathBuf::from("/r/.git/modules/lib"))
        );
        assert_eq!(
            pointer(b"gitdir: /r/.git/modules/a/modules/b", folder, git_dir),
            Ok(PathBuf::from("/r/.git/modules/a/modules/b"))
        );
        // A linked worktree's submodule, as git writes its pointer.
        assert_eq!(
            pointer(
                b"gitdir: ../../main/.git/worktrees/wt/modules/s1\n",
                Path::new("/w/wt/s1"),
                Path::new("/w/main/.git/worktrees/wt"),
            ),
            Ok(PathBuf::from("/w/main/.git/worktrees/wt/modules/s1"))
        );
        assert_eq!(
            pointer(b"gitdir: ..//.git/modules/lib/", folder, git_dir),
            Ok(PathBuf::from("/r/.git/modules/lib"))
        );
        for bad in [
            &b"gitdir: ../.git/modules"[..],
            b"gitdir: ../.git/modules/..",
            b"gitdir: ../.git/modules/../../../outside",
            b"gitdir: ../.git/modulesX/lib",
            b"gitdir: /elsewhere/.git/modules/lib",
            b"gitdir: ../../../../../../..",
            b"gitdir: ",
            b"../.git/modules/lib",
            // Text would give `/r/.git/modules/lib`; on disk, `a` may be
            // a symlink that leads elsewhere.
            b"gitdir: a/../../.git/modules/lib",
            b"gitdir: ../.git/x/../modules/lib",
            b"gitdir: /r/x/../.git/modules/lib",
            b"gitdir: ./../.git/modules/lib",
            b"gitdir: ../.git/./modules/lib",
        ] {
            assert!(
                pointer(bad, folder, git_dir).is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    /// `name` looked up in a `packed-refs` holding `content`.
    fn packed(content: impl AsRef<[u8]>, name: &str) -> Result<Option<String>, String> {
        let tmp = crate::git::temp::TempDir::new("cluediff-packed").unwrap();
        std::fs::write(tmp.path().join("packed-refs"), content).unwrap();
        let git = Folder::open(tmp.path()).unwrap();
        packed_ref(&git, name.as_bytes(), 40, &mut Budget::new())
    }

    const HEADER: &str = "# pack-refs with: peeled fully-peeled sorted \n";

    /// A `packed-refs` as git writes it is read: header, sorted records,
    /// peeled lines right after a record; no header at all; no file.
    #[test]
    fn reads_packed_refs_as_git_writes_them() {
        let (a, b, p) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
        let file = format!("{HEADER}{a} refs/heads/main\n{b} refs/tags/v1\n^{p}\n");
        assert_eq!(packed(&file, "refs/heads/main"), Ok(Some(a.clone())));
        assert_eq!(packed(&file, "refs/tags/v1"), Ok(Some(b.clone())));
        assert_eq!(packed(&file, "refs/heads/other"), Ok(None));
        let bare = format!("{a} refs/heads/main\n");
        assert_eq!(packed(&bare, "refs/heads/main"), Ok(Some(a)));
        assert_eq!(packed(HEADER, "refs/heads/main"), Ok(None));
        assert_eq!(packed("", "refs/heads/main"), Ok(None));
    }

    /// Names git accepts never make the file unreadable, also when they
    /// aren't UTF-8; they are sorted bytewise, as git sorts them.
    #[test]
    fn reads_packed_refs_with_any_name_git_accepts() {
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let mut file = format!("{HEADER}{b} refs/heads/a./b\n{a} refs/heads/main\n").into_bytes();
        file.extend_from_slice(format!("{b} refs/heads/").as_bytes());
        file.extend_from_slice(b"\xff\xfe\n");
        assert_eq!(packed(&file, "refs/heads/main"), Ok(Some(a)));
        assert_eq!(packed(&file, "refs/heads/a./b"), Ok(Some(b.clone())));
        let found = packed_ref_bytes(&file, b"refs/heads/\xff\xfe");
        assert_eq!(found, Ok(Some(b)));
    }

    /// The bytes name `name` looked up in a `packed-refs` holding `content`.
    fn packed_ref_bytes(content: &[u8], name: &[u8]) -> Result<Option<String>, String> {
        let metered = Metered {
            inner: content,
            budget: &mut Budget::new(),
        };
        find_packed(BufReader::new(metered), name, 40)
    }

    /// Any line git would refuse makes the file unreadable, even after the
    /// ref looked for was found: git reads such a file differently, or
    /// not at all.
    #[test]
    fn refuses_packed_refs_git_would_not_read() {
        let (a, b, p) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
        let main = format!("{a} refs/heads/main\n");
        for (why, file) in [
            (
                "unterminated last line",
                format!("{HEADER}{a} refs/heads/main"),
            ),
            ("header not first", format!("{main}{HEADER}")),
            ("another comment", format!("# sorted\n{main}")),
            (
                "no space in the header",
                format!("# pack-refs with:sorted\n{main}"),
            ),
            ("garbage line", format!("{main}garbage\n")),
            ("garbage after a space", format!("{main}x y\n")),
            (
                "short id",
                format!("{main}{} refs/heads/z\n", "b".repeat(39)),
            ),
            ("bad ref name", format!("{main}{b} refs/heads/a..b\n")),
            ("tab, not a space", format!("{main}{b}\trefs/heads/z\n")),
            ("CRLF", format!("{a} refs/heads/main\r\n")),
            ("peeled first", format!("^{p}\n{main}")),
            ("peeled twice", format!("{main}^{p}\n^{p}\n")),
            ("bad peeled id", format!("{main}^{}\n", "c".repeat(39))),
            ("unsorted", format!("{b} refs/heads/z\n{main}")),
            ("twice", format!("{main}{b} refs/heads/main\n")),
        ] {
            assert!(packed(&file, "refs/heads/main").is_err(), "{why}");
        }
    }

    /// `content` read as `packed-refs` through `budget`, as [`packed_ref`]
    /// reads it.
    fn packed_through(content: &[u8], budget: &mut Budget) -> Result<Option<String>, String> {
        let metered = Metered {
            inner: content,
            budget,
        };
        find_packed(
            BufReader::new(metered.take(MAX_PACKED_REFS + 1)),
            b"refs/heads/main",
            40,
        )
    }

    /// `packed-refs` is spent from the budget as it is read.
    #[test]
    fn packed_refs_spend_the_budget() {
        let file = format!("{HEADER}{} refs/heads/main\n", "a".repeat(40));
        let read = |total: usize| packed_through(file.as_bytes(), &mut Budget::of(total as u64));
        assert_eq!(read(file.len()), Ok(Some("a".repeat(40))));
        let err = read(file.len() - 1).unwrap_err();
        assert!(err.contains("ClueDiff reads for them"), "{err}");
    }

    /// Every byte read is spent, also when it is then refused: a `HEAD`
    /// too large leaves less for the next file, which then no longer fits,
    /// and the budget stays spent for every read after.
    #[test]
    fn refused_bytes_spend_the_budget() {
        let tmp = crate::git::temp::TempDir::new("cluediff-budget").unwrap();
        let too_large = MAX_SMALL as usize + 1;
        std::fs::write(tmp.path().join("HEAD"), "a".repeat(too_large)).unwrap();
        std::fs::write(tmp.path().join("ref"), "b".repeat(41)).unwrap();
        std::fs::write(tmp.path().join("one"), "c").unwrap();
        let git = Folder::open(tmp.path()).unwrap();

        let mut budget = Budget::of(too_large as u64 + 40);
        let err = read_small(&git, "HEAD", &mut budget).unwrap_err();
        assert!(err.contains("too large"), "{err}");
        assert_eq!(budget.left, 40, "the refused HEAD is spent");
        let err = read_small(&git, "ref", &mut budget).unwrap_err();
        assert!(err.contains("ClueDiff reads for them"), "{err}");
        for name in ["one", "ref"] {
            let err = read_small(&git, name, &mut budget).unwrap_err();
            assert!(err.contains("ClueDiff reads for them"), "{name}: {err}");
        }

        // With enough for both, both are read.
        let mut budget = Budget::of(too_large as u64 + 41);
        assert!(read_small(&git, "HEAD", &mut budget).is_err());
        assert_eq!(
            read_small(&git, "ref", &mut budget),
            Ok("b".repeat(41).into())
        );
    }

    /// A `packed-refs` line too long, and what the buffer read ahead of a
    /// refused line, are spent too.
    #[test]
    fn refused_packed_refs_spend_the_budget() {
        let long = format!("{}\n", "x".repeat(MAX_PACKED_LINE as usize + 1));
        let mut budget = Budget::of(MAX_PACKED_REFS);
        let err = packed_through(long.as_bytes(), &mut budget).unwrap_err();
        assert!(err.contains("too large"), "{err}");
        assert!(
            MAX_PACKED_REFS - budget.left > MAX_PACKED_LINE,
            "spent {}",
            MAX_PACKED_REFS - budget.left
        );

        let garbage = format!("garbage\n{}", "y".repeat(1000));
        let mut budget = Budget::of(500);
        let err = packed_through(garbage.as_bytes(), &mut budget).unwrap_err();
        assert!(err.contains("unexpected line"), "{err}");
        assert_eq!(budget.left, 0, "the read-ahead is spent");
        // Nothing left: one byte more spends the budget for good.
        for content in [&b"\n"[..], b""] {
            let err = packed_through(content, &mut budget).unwrap_err();
            assert!(err.contains("ClueDiff reads for them"), "{err}");
        }
    }
}
