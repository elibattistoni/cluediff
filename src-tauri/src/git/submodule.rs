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
/// that holds it, and `format` the superproject's object format.
#[cfg(unix)]
pub(super) fn checked_out(folder: &Path, git_dir: &Path, format: &str) -> CheckedOut {
    match read(folder, git_dir, format) {
        Ok(found) => found,
        Err(why) => CheckedOut::Unreadable(why),
    }
}

/// Windows has no `openat` in Rust's standard library, so the reader above
/// isn't available there yet: a submodule with a `.git` is unreadable.
#[cfg(not(unix))]
pub(super) fn checked_out(_folder: &Path, _git_dir: &Path, _format: &str) -> CheckedOut {
    CheckedOut::Unreadable("ClueDiff doesn't read submodule commits on Windows yet".to_owned())
}

#[cfg(unix)]
fn read(folder: &Path, git_dir: &Path, format: &str) -> Result<CheckedOut, String> {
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
            let target = pointer(&read_small(&sub, ".git")?, folder, git_dir)?;
            Folder::open_without_links(&target).map_err(|e| {
                format!("its git folder can't be opened without following a link: {e}")
            })?
        }
        Kind::Symlink => return Err("its .git is a symlink".to_owned()),
        Kind::Other => return Err("its .git is neither a file nor a folder".to_owned()),
    };
    head(&git, hex_len(format)?).map(CheckedOut::Commit)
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
fn head(git: &Folder, len: usize) -> Result<String, String> {
    if exists(git, "reftable")? {
        return Err("its refs are in reftable format, which ClueDiff doesn't read".to_owned());
    }
    // `None`: `HEAD`.
    let mut next: Option<String> = None;
    for _ in 0..MAX_SYMREFS {
        let content = match &next {
            None => read_small(git, "HEAD")?,
            Some(name) => {
                if exists(git, "commondir")? {
                    return Err("its branches are in another git folder (commondir)".to_owned());
                }
                match loose_ref(git, name)? {
                    Some(content) => content,
                    // A packed ref is never symbolic.
                    None => {
                        return packed_ref(git, name, len)?
                            .ok_or_else(|| format!("its branch {name} has no commit"));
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
    /// `ref: <name>`.
    Symbolic(String),
}

/// `HEAD` or a loose ref file, as git reads one: a commit id, or `ref:`
/// and a ref name, then optional whitespace.
#[cfg(unix)]
fn parse_ref(bytes: &[u8], len: usize) -> Result<Ref, String> {
    let bad = || "its HEAD or branch is neither a commit id nor a ref".to_owned();
    let text = std::str::from_utf8(bytes)
        .map_err(|_| bad())?
        .trim_ascii_end();
    if let Some(name) = text.strip_prefix("ref:") {
        let name = name.trim_start_matches([' ', '\t']);
        return if is_ref_name(name) {
            Ok(Ref::Symbolic(name.to_owned()))
        } else {
            Err(bad())
        };
    }
    commit_id(text, len).map(Ref::Commit).ok_or_else(bad)
}

/// `text` as a full commit id of `len` hex digits, lowercase; never all
/// zeros (git's "no object").
#[cfg(unix)]
fn commit_id(text: &str, len: usize) -> Option<String> {
    let hex = text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit());
    (hex && !text.bytes().all(|b| b == b'0')).then(|| text.to_ascii_lowercase())
}

/// A ref name below `refs/` that is safe to look up part by part: as git's
/// rules (`git check-ref-format`), so no part is empty, `.` or `..`.
#[cfg(unix)]
fn is_ref_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("refs/") else {
        return false;
    };
    !name.contains("..")
        && !name.contains("@{")
        && rest.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with('.')
                && !part.ends_with(".lock")
                && part
                    .bytes()
                    .all(|b| b > b' ' && b != 0x7f && !b" ~^:?*[\\".contains(&b))
        })
}

/// The content of the loose ref `name` (checked by [`is_ref_name`]) in
/// `git`, its folders opened one by one; `None` when there is none (git
/// then looks in `packed-refs`).
#[cfg(unix)]
fn loose_ref(git: &Folder, name: &str) -> Result<Option<Vec<u8>>, String> {
    let parts: Vec<&str> = name.split('/').collect();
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
        folder = Some(here.folder(OsStr::new(part)).map_err(|e| e.to_string())?);
    }
    let here = folder.as_ref().unwrap_or(git);
    match kind(here, last)? {
        Some(Kind::File) => read_small(here, last).map(Some),
        None | Some(Kind::Folder) => Ok(None),
        Some(Kind::Symlink | Kind::Other) => Err(not_followed(name)),
    }
}

#[cfg(unix)]
fn not_followed(name: &str) -> String {
    format!("its ref {name} goes through a symlink or special file")
}

/// The commit that `packed-refs` in `git` lists for `name`, if any. Read a
/// line at a time, never more than [`MAX_PACKED_REFS`] bytes.
#[cfg(unix)]
fn packed_ref(git: &Folder, name: &str, len: usize) -> Result<Option<String>, String> {
    if kind(git, "packed-refs")?.is_none() {
        return Ok(None);
    }
    let file = git
        .open_file(OsStr::new("packed-refs"))
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(file.take(MAX_PACKED_REFS + 1));
    let too_large = || "its packed-refs is too large".to_owned();
    let mut read = 0u64;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = (&mut reader)
            .take(MAX_PACKED_LINE + 1)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(None);
        }
        read += n as u64;
        if read > MAX_PACKED_REFS || n as u64 > MAX_PACKED_LINE {
            return Err(too_large());
        }
        let text = line.strip_suffix(b"\n").unwrap_or(&line);
        // `# pack-refs with: …` and peeled tags (`^<oid>`).
        if text.starts_with(b"#") || text.starts_with(b"^") {
            continue;
        }
        let Some(space) = text.iter().position(|b| *b == b' ') else {
            return Err("its packed-refs has an unexpected line".to_owned());
        };
        if &text[space + 1..] == name.as_bytes() {
            let oid = std::str::from_utf8(&text[..space]).unwrap_or("");
            return commit_id(oid, len)
                .map(Some)
                .ok_or_else(|| format!("its packed-refs has no commit id for {name}"));
        }
    }
}

/// What `name` in `folder` is, without following a symlink; `None` when
/// nothing is there.
#[cfg(unix)]
fn kind(folder: &Folder, name: &str) -> Result<Option<Kind>, String> {
    match folder.stat(OsStr::new(name)) {
        Ok(stat) => Ok(Some(stat.kind)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(unix)]
fn exists(folder: &Folder, name: &str) -> Result<bool, String> {
    kind(folder, name).map(|found| found.is_some())
}

/// The regular file `name` in `folder`, at most [`MAX_SMALL`] bytes.
#[cfg(unix)]
fn read_small(folder: &Folder, name: &str) -> Result<Vec<u8>, String> {
    let file = folder
        .open_file(OsStr::new(name))
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => format!("it has no {name}"),
            _ => e.to_string(),
        })?;
    let mut bytes = Vec::new();
    file.take(MAX_SMALL + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_SMALL {
        return Err(format!("its {name} is too large"));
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
            Ok(Ref::Symbolic("refs/heads/main".to_owned()))
        );
        assert_eq!(
            parse_ref(b"ref:refs/heads/x", 40),
            Ok(Ref::Symbolic("refs/heads/x".to_owned()))
        );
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
}
