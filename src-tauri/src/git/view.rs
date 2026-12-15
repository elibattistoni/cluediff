//! A trusted view of a repository: git never reads the repository's config.
//!
//! A repository's config can make git read files it names, with the user's
//! permissions: another config file (`include.path`, `includeIf`), another
//! object store (`objects/info/alternates`), attribute and ignore files
//! (`core.attributesFile`, `core.excludesFile`). A FIFO stalls git, a
//! network path makes the system connect to a server (on Windows, sending
//! the user's login hash), and another store can make another repository's
//! objects appear. No command-line setting turns `include.path` off, and
//! git follows it even while it only looks for the repository (`git
//! rev-parse --git-common-dir`).
//!
//! So git never runs in the repository's own git folder:
//!
//! - ClueDiff finds the git folder itself ([`Location::find`]): the `.git`
//!   folder or file, and `commondir`. A worktree the repository lists is
//!   checked from the repository's side instead ([`Location::listed`]): its
//!   `.git` must lead to the record the repository names, and is never
//!   followed anywhere else.
//! - It reads the config file itself, without its includes (`git config
//!   --file - --no-includes`, fed the file's bytes), and keeps only the
//!   settings it needs ([`Settings`]).
//! - Every git call runs with a private git folder ([`View`]): a config
//!   ClueDiff writes from those settings, copies of `HEAD`, the refs,
//!   `shallow` and `info/exclude`, and on Unix the object folders as private
//!   folders of hard links to the files checked ([`link_objects`]), so git
//!   never reads the repository's `objects/info/alternates`, and a file
//!   swapped afterwards no longer reaches git. Where hard links can't be
//!   made (another disk), the view links the repository's folders; on
//!   Windows, which has no links without admin rights, git reads the object
//!   folder itself, checked just before. A repository that borrows objects
//!   through alternates is refused.
//! - Nothing copied or linked leads outside the repository: the metadata
//!   folders (`refs`, `logs`, `reftable`, `info`, `objects/info`,
//!   `worktrees`) must be real folders, not links; a reftable manifest
//!   (`tables.list`) may name only plain table files, and the view gets a
//!   manifest of its own; every entry of the object folders must be a
//!   regular file. Every metadata file and folder is opened relative to the
//!   git folder, itself opened one part at a time without following a link
//!   ([`MetaFolder`], on Unix and Windows): a `.git`, a folder above it or a
//!   metadata folder swapped for a link after its check fails instead, and
//!   a metadata file with a second name (a hard link) is refused. The
//!   copies share one budget per request (files, bytes, deadline).
//!
//! What git still reads: the user's own global and system config and the
//! repository's objects. Never a worktree's files: ignore rules come from
//! private copies (see [`super::ignore`]). The user's `includeIf
//! "gitdir:…"` rules no longer match, since git sees the private folder.

use super::disk::{Folder, Kind, Stat};
use super::runner::Git;
use super::temp::{SNAPSHOT_PREFIX, TempDir, private_dir};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Largest config, `.git` or `commondir` file read: real ones are tiny.
const MAX_SMALL_FILE: u64 = 1024 * 1024;
/// Most refs copied (loose ref files and folders), so a repository with
/// millions of crafted ref files can't fill the disk or stall the copy.
const MAX_REF_FILES: usize = 200_000;
/// Most object files and folders hard-linked into one view (Unix), so a
/// store of millions of loose objects can't fill memory or stall the view.
/// Git packs loose objects itself long before (`gc.auto`, about 6,700).
const MAX_OBJECT_FILES: usize = 200_000;
/// Deepest ref folder copied.
const MAX_REF_DEPTH: usize = 64;
/// Most bytes copied into one view (`HEAD`, refs, reftable tables,
/// `shallow`, `info/exclude`), so one huge file can't fill the temporary
/// folder. Real repositories with a million refs stay well under it.
const MAX_COPY_BYTES: u64 = 256 * 1024 * 1024;

/// What copying a repository's metadata may use, for one request: shared
/// by the view and every worktree folder it adds.
#[derive(Debug)]
pub(crate) struct Budget {
    pub max_files: usize,
    pub max_bytes: u64,
    /// Unix: object files are hard-linked (on Windows git reads them). Also
    /// the most entries an object folder may hold.
    pub max_objects: usize,
    pub deadline: Instant,
    files: usize,
    bytes: u64,
    #[cfg_attr(not(unix), allow(dead_code))]
    objects: usize,
}

impl Budget {
    pub(crate) fn new(deadline: Instant) -> Self {
        Self {
            max_files: MAX_REF_FILES,
            max_bytes: MAX_COPY_BYTES,
            max_objects: MAX_OBJECT_FILES,
            deadline,
            files: 0,
            bytes: 0,
            objects: 0,
        }
    }

    /// Counts one more file or folder at `path`; an error past the deadline
    /// or the file limit.
    fn file(&mut self, path: &Path) -> Result<(), String> {
        self.in_time(path)?;
        self.files += 1;
        if self.files > self.max_files {
            return Err(format!("{}: too many files to copy", path.display()));
        }
        Ok(())
    }

    /// Counts one more object file or folder at `path`; an error past the
    /// deadline or the object limit.
    #[cfg(unix)]
    fn object(&mut self, path: &Path) -> Result<(), String> {
        self.in_time(path)?;
        self.objects += 1;
        if self.objects > self.max_objects {
            return Err(self.too_many_objects(path));
        }
        Ok(())
    }

    /// How many more object files or folders [`Budget::object`] still
    /// counts.
    #[cfg(unix)]
    fn objects_left(&self) -> usize {
        self.max_objects.saturating_sub(self.objects)
    }

    fn too_many_objects(&self, path: &Path) -> String {
        format!(
            "{}: more than {} object files; run `git gc` in the repository to pack them",
            path.display(),
            self.max_objects
        )
    }

    fn in_time(&self, path: &Path) -> Result<(), String> {
        if Instant::now() >= self.deadline {
            return Err(format!("{}: took too long to copy", path.display()));
        }
        Ok(())
    }

    /// How many more files or folders [`Budget::file`] still counts.
    fn files_left(&self) -> usize {
        self.max_files.saturating_sub(self.files)
    }

    /// The bytes still allowed.
    fn bytes_left(&self) -> u64 {
        self.max_bytes.saturating_sub(self.bytes)
    }

    #[cfg(test)]
    pub(crate) fn bytes_used(&self) -> u64 {
        self.bytes
    }

    /// A budget with other limits, to test them.
    #[cfg(test)]
    pub(crate) fn limited(max_files: usize, max_bytes: u64, deadline: Instant) -> Self {
        Self {
            max_files,
            max_bytes,
            ..Self::new(deadline)
        }
    }
}

// ---------------------------------------------------------------------------
// Finding the git folder
// ---------------------------------------------------------------------------

/// Where a repository's git folders are, as ClueDiff found them without
/// git. All paths are canonical.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Location {
    /// The worktree's top folder (the one that holds `.git`); `None` when
    /// the folder is inside a git folder.
    pub worktree: Option<PathBuf>,
    /// The worktree's own git folder: the common one for the main
    /// worktree, `<common>/worktrees/<id>` for a linked one.
    pub git_dir: PathBuf,
    /// The git folder shared by all worktrees (config, refs, objects).
    pub common: PathBuf,
}

impl Location {
    /// The repository that holds `dir`, found as git finds it: in `dir` and
    /// then each folder above it, a `.git` folder, a `.git` file pointing to
    /// one (`gitdir: <path>`), or the folder itself being a git folder.
    /// Unlike git, `core.worktree` and environment variables play no part.
    ///
    /// Touches the disk: call it through a deadline (see `locate_by` in
    /// `git.rs`).
    pub(crate) fn find(dir: &Path) -> io::Result<Location> {
        let dir = fs::canonicalize(dir)?;
        for folder in dir.ancestors() {
            let dot_git = folder.join(".git");
            // Followed like git does: `.git` may be a symlink.
            match fs::metadata(&dot_git) {
                Ok(meta) if meta.is_dir() => {
                    if let Some(found) = git_folder(&dot_git, Some(folder))? {
                        return Ok(found);
                    }
                }
                Ok(meta) if meta.is_file() => {
                    let target = read_pointer(&dot_git, folder, "gitdir: ")?;
                    return git_folder(&target, Some(folder))?.ok_or_else(|| {
                        invalid(format!(
                            "{} points to {}, which is not a git folder",
                            dot_git.display(),
                            target.display()
                        ))
                    });
                }
                Ok(_) => {}
                Err(e) if is_absent(&e) => {}
                Err(e) => return Err(e),
            }
            if let Some(found) = git_folder(folder, None)? {
                return Ok(found);
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{}: not a git repository", dir.display()),
        ))
    }

    /// The worktree at `worktree` (canonical) that the repository whose
    /// common folder is `common` lists with the git folder `git_dir`
    /// (`common` for the main worktree, `<common>/worktrees/<id>` for a
    /// linked one), if the worktree's own `.git` leads there; `None` when it
    /// doesn't.
    ///
    /// Checked from the repository's side, unlike [`Location::find`]:
    /// nothing the worktree's `.git` names is opened. For the main worktree
    /// `.git` must be the common folder itself, a real folder. For a linked
    /// one it must be a plain file (not a symlink, which could lead to a
    /// file outside the worktree) whose `gitdir:` path is `git_dir`,
    /// compared by identity without opening anything there or following a
    /// symlink on the way (see [`MetaFolder::reached_by`]), and `git_dir`
    /// must hold a `HEAD` file and a `commondir` naming `common`, compared
    /// the same way. A `.git` that points to any other git folder is never
    /// followed into it.
    ///
    /// Touches the disk: call it through a deadline (see `own_worktree` in
    /// `git.rs`).
    pub(crate) fn listed(
        worktree: &Path,
        git_dir: &Path,
        common: &Path,
    ) -> io::Result<Option<Location>> {
        let dot_git = std::ffi::OsStr::new(".git");
        let top = MetaFolder::open(worktree).map_err(invalid)?;
        let kind = top.kind(dot_git).map_err(invalid)?;
        let common_folder = MetaFolder::open(common).map_err(invalid)?;
        let leads_there = if git_dir == common {
            match kind {
                Some(Kind::Folder) => match top.folder(dot_git).map_err(invalid)? {
                    Some(dot_git) => dot_git.same_as(&common_folder)?,
                    None => false,
                },
                _ => false,
            }
        } else {
            kind == Some(Kind::File) && linked_to(&top, worktree, git_dir, &common_folder)?
        };
        Ok(leads_there.then(|| Location {
            worktree: Some(worktree.to_path_buf()),
            git_dir: git_dir.to_path_buf(),
            common: common.to_path_buf(),
        }))
    }
}

/// True when the `.git` file of the worktree folder `top` (at `worktree`)
/// names the git folder `git_dir`, and that folder holds a `HEAD` file and a
/// `commondir` naming `common` (see [`Location::listed`]).
fn linked_to(
    top: &MetaFolder,
    worktree: &Path,
    git_dir: &Path,
    common: &MetaFolder,
) -> io::Result<bool> {
    let file = worktree.join(".git");
    let Some(bytes) = top.read_small(".git".as_ref())? else {
        return Ok(false);
    };
    let named = walked_pointer(&bytes, &file, worktree, "gitdir: ")?;
    let record = MetaFolder::open(git_dir).map_err(invalid)?;
    if !record.reached_by(&named, worktree)?
        || record.kind("HEAD".as_ref()).map_err(invalid)? != Some(Kind::File)
    {
        return Ok(false);
    }
    let Some(bytes) = record.read_small("commondir".as_ref())? else {
        return Ok(false);
    };
    let named = walked_pointer(&bytes, &git_dir.join("commondir"), git_dir, "")?;
    common.reached_by(&named, git_dir)
}

/// `dir` as a git folder (with `worktree` as its worktree), or `None` when
/// it isn't one: not a folder, no `HEAD` file, or no `objects` and `refs`
/// folders in its common folder.
///
/// The git folder and the common folder are opened for lookups only (see
/// [`MetaFolder::for_lookups`]): every folder above a worktree is tried as
/// a bare repository, `/` included, and one the user may look into but not
/// list mustn't stop the search. `HEAD`, `objects` and `refs` are looked up
/// in them and never followed: a link there (e.g. `objects` to a network
/// share) is never reached, only seen. It still counts as there, so the
/// view's checks refuse it with their reason (a link is never read).
fn git_folder(dir: &Path, worktree: Option<&Path>) -> io::Result<Option<Location>> {
    let git_dir = match fs::canonicalize(dir) {
        Ok(path) => path,
        Err(e) if is_absent(&e) => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(folder) = MetaFolder::for_lookups(&git_dir)? else {
        return Ok(None);
    };
    if !has(&folder, "HEAD", Kind::File)? {
        return Ok(None);
    }
    let common = match folder.read_small("commondir".as_ref())? {
        Some(bytes) => {
            let file = git_dir.join("commondir");
            fs::canonicalize(parse_pointer(&bytes, &file, &git_dir, "")?)?
        }
        None => git_dir.clone(),
    };
    let common_folder = if common == git_dir {
        folder
    } else {
        match MetaFolder::for_lookups(&common)? {
            Some(folder) => folder,
            None => return Ok(None),
        }
    };
    if !has(&common_folder, "objects", Kind::Folder)? || !has(&common_folder, "refs", Kind::Folder)?
    {
        return Ok(None);
    }
    Ok(Some(Location {
        worktree: worktree.map(Path::to_path_buf),
        git_dir,
        common,
    }))
}

/// The path in a pointer file (`.git`: `gitdir: <path>`; `commondir`:
/// `<path>`), relative to `base` unless absolute. Like git, trailing line
/// endings are removed.
fn read_pointer(file: &Path, base: &Path, prefix: &str) -> io::Result<PathBuf> {
    let bytes = read_small(file)?.unwrap_or_default();
    parse_pointer(&bytes, file, base, prefix)
}

/// The path in the content `bytes` of the pointer file `file` (see
/// [`read_pointer`]).
fn parse_pointer(bytes: &[u8], file: &Path, base: &Path, prefix: &str) -> io::Result<PathBuf> {
    Ok(base.join(pointer_path(bytes, file, prefix)?))
}

/// The path in the content `bytes` of the pointer file `file`, relative to
/// `base` unless absolute, as [`parse_pointer`] gives it but never taken by
/// its text: for [`MetaFolder::reached_by`], which walks each part.
///
/// On Windows, `Path::join` onto a `\\?\` base (as canonical paths are)
/// drops each `..` with the part before it right away, so a relative
/// pointer through a junction or a folder off the approved paths
/// (`link/../repo/.git/worktrees/x`) would reach the walk without that part,
/// though git resolves the junction before the `..`. The path is appended as
/// written instead (`/` as `\`, which a `\\?\` path needs), so the walk
/// checks every part: a relative one to `base`, one with a root but no
/// drive (`\x`, `/x`, which git takes on the current drive) to the root
/// folder of `base`'s drive or share. A path with a drive (`C:\x`, `C:x`)
/// is joined as `Path::join` joins it, which keeps every part of it.
fn walked_pointer(bytes: &[u8], file: &Path, base: &Path, prefix: &str) -> io::Result<PathBuf> {
    let path = pointer_path(bytes, file, prefix)?;
    #[cfg(windows)]
    {
        use std::path::Component;
        let volume = match base.components().next() {
            Some(Component::Prefix(volume)) => Some(volume.as_os_str()),
            _ => None,
        };
        let drive = matches!(path.components().next(), Some(Component::Prefix(_)));
        // Read as UTF-8 (see `bytes_path`), so nothing is lost.
        let text = path.to_string_lossy();
        let start = match (drive, path.has_root(), volume) {
            (false, false, _) => Some((base.as_os_str(), text.as_ref())),
            (false, true, Some(volume)) => Some((volume, text.trim_start_matches(['/', '\\']))),
            _ => None,
        };
        if let Some((start, rest)) = start {
            let mut joined = start.to_owned();
            if !start.to_string_lossy().ends_with('\\') {
                joined.push(r"\");
            }
            joined.push(rest.replace('/', r"\"));
            return Ok(PathBuf::from(joined));
        }
    }
    Ok(base.join(path))
}

/// The path in the content `bytes` of the pointer file `file`, not joined to
/// anything (see [`parse_pointer`]).
fn pointer_path(bytes: &[u8], file: &Path, prefix: &str) -> io::Result<PathBuf> {
    let mut text = bytes;
    while let [rest @ .., b'\n' | b'\r'] = text {
        text = rest;
    }
    let path = text
        .strip_prefix(prefix.as_bytes())
        .filter(|p| !p.is_empty())
        .ok_or_else(|| invalid(format!("{}: unexpected content", file.display())))?;
    let path = bytes_path(path).ok_or_else(|| invalid(format!("{}: bad path", file.display())))?;
    refuse_network_path(&path, file)?;
    Ok(path)
}

/// Windows: a path the repository names must not be on another computer
/// (`\\server\share`, `//server/share`): just opening it makes Windows
/// connect to that server.
/// True when `text` names a path on another computer (Windows only:
/// `\\server\share`, `//server/share` or any mix of the two separators, and
/// device paths, which start the same way). On Unix, `//x` is a local path.
pub(crate) fn is_network_path(text: &str) -> bool {
    // Windows reads `/` and `\` alike: `\/server` and `/\server` are
    // network paths too.
    let separator = |b: Option<&u8>| matches!(b, Some(b'/' | b'\\'));
    let bytes = text.as_bytes();
    cfg!(windows) && separator(bytes.first()) && separator(bytes.get(1))
}

#[cfg(windows)]
fn refuse_network_path(path: &Path, named_in: &Path) -> io::Result<()> {
    if is_network_path(&path.to_string_lossy()) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} points to a network path; ClueDiff doesn't follow it",
                named_in.display()
            ),
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn refuse_network_path(_path: &Path, _named_in: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn bytes_path(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

#[cfg(not(unix))]
fn bytes_path(bytes: &[u8]) -> Option<PathBuf> {
    std::str::from_utf8(bytes).ok().map(PathBuf::from)
}

/// True when `folder` holds `name` as a `kind`, or as a link, which isn't
/// followed (see [`git_folder`]).
fn has(folder: &MetaFolder, name: &str, kind: Kind) -> io::Result<bool> {
    let found = folder.kind(name.as_ref()).map_err(invalid)?;
    Ok(found == Some(kind) || found == Some(Kind::Symlink))
}

fn is_absent(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

// ---------------------------------------------------------------------------
// Small files
// ---------------------------------------------------------------------------

/// The content of the regular file at `path` (at most [`MAX_SMALL_FILE`]
/// bytes), opened by path, following symlinks: only for the pointer the
/// picked folder holds (its `.git` file, see [`Location::find`]); every
/// file of a git folder is read through a [`MetaFolder`]. `None` when there
/// is none. Never waits on a FIFO or device; a file with more than one name
/// is an error (see [`one_name`]).
pub(crate) fn read_small(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if is_absent(&e) => return Ok(None),
        Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
    };
    read_opened(file, path).map(Some)
}

/// The content of `file`, opened at `path` (for messages), if it is a
/// regular file with one name and at most [`MAX_SMALL_FILE`] bytes.
fn read_opened(file: fs::File, path: &Path) -> io::Result<Vec<u8>> {
    check_opened(&file, path)?;
    let mut bytes = Vec::new();
    file.take(MAX_SMALL_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SMALL_FILE {
        return Err(invalid(format!("{}: too large", path.display())));
    }
    Ok(bytes)
}

/// Copies the regular file `name` of `from` to `to` (a new file), without
/// following a symlink or waiting on a pipe, within `budget`: the file
/// counts, and so do its bytes. A missing file copies nothing. A failed copy
/// is removed; if it can't be, the bytes written still count.
fn copy_capped(
    from: &MetaFolder,
    name: &std::ffi::OsStr,
    to: &Path,
    budget: &mut Budget,
) -> Result<(), String> {
    let shown = from.path().join(name);
    budget.file(&shown)?;
    let Some((file, len)) = from.open_regular(name)? else {
        return Ok(());
    };
    let left = budget.bytes_left();
    let too_large = || format!("{}: too large to copy", shown.display());
    if len > left {
        return Err(too_large());
    }
    let mut copy = fs::File::create_new(to).map_err(|e| format!("{}: {e}", to.display()))?;
    #[cfg(test)]
    BEFORE_COPY.with_borrow_mut(|hook| {
        if let Some(hook) = hook {
            hook(&shown);
        }
    });
    // The file may grow meanwhile: never more than what is left.
    let copied = io::copy(&mut file.take(left + 1), &mut copy)
        .map_err(|e| format!("{}: {e}", shown.display()))
        .and_then(|copied| {
            if copied > left {
                Err(too_large())
            } else {
                Ok(copied)
            }
        });
    match copied {
        Ok(copied) => {
            budget.bytes += copied;
            Ok(())
        }
        Err(e) => {
            let written = copy.metadata().map_or(left + 1, |meta| meta.len());
            drop(copy);
            if fs::remove_file(to).is_err() {
                budget.bytes = budget.bytes.saturating_add(written);
            }
            Err(e)
        }
    }
}

/// `file`, opened at `path` (for messages), and its size, if it is a
/// regular file with one name.
fn checked_regular(file: fs::File, path: &Path) -> Result<(fs::File, u64), String> {
    let len = check_opened(&file, path).map_err(|e| e.to_string())?;
    Ok((file, len))
}

/// The size of the opened `file` (at `path`, for messages), if it is a
/// regular file with one name; checked on the handle, so on what was
/// opened, not on what the name leads to now. Every git metadata file
/// ClueDiff reads goes through here.
fn check_opened(file: &fs::File, path: &Path) -> io::Result<u64> {
    let stat = Stat::of_opened(file)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    #[cfg(all(test, unix))]
    watch::opened(&file.metadata()?);
    if stat.kind != Kind::File {
        return Err(invalid(format!("{}: not a regular file", path.display())));
    }
    one_name(stat.links, path)?;
    Ok(stat.len)
}

/// An error for an opened git metadata file with more than one name (a
/// hard link; `links` is how many it has): an agent can write in a main
/// worktree's `.git` folder, and a hard link there can be another name for
/// a file outside it. Git writes these files under a new name and renames
/// them, so it never leaves one with a second name. Read from the open
/// handle on every system (Windows: `FILE_STANDARD_INFO`, see `disk.rs`).
fn one_name(links: u64, path: &Path) -> io::Result<()> {
    if links != 1 {
        return Err(invalid(format!(
            "{}: has more than one name (a hard link); ClueDiff doesn't read it",
            path.display()
        )));
    }
    Ok(())
}

/// The error for a metadata folder that is a link or a file (see
/// [`MetaFolder::folder`]).
fn not_a_folder(path: &Path) -> String {
    format!(
        "{}: not a folder (a link or a file); ClueDiff doesn't follow it",
        path.display()
    )
}

// ---------------------------------------------------------------------------
// Git metadata folders
// ---------------------------------------------------------------------------

/// A folder of git metadata (a git folder, a folder inside one, or a
/// worktree's top folder for its `.git`), for reading what it holds.
///
/// It is a held handle ([`Folder`]): opened one path part at a time from
/// the top of its disk without following a link, and every folder and file
/// below it relative to the handle above it, again without following one
/// (Unix: `openat` with `O_NOFOLLOW`; Windows: `NtCreateFile` relative to
/// the handle, a symlink, junction or mount point opened as itself and
/// refused, see `disk.rs`). A `.git`, a folder above it or a metadata
/// folder that an agent swaps for a link after the repository was found
/// fails instead of leading to files outside the repository (a check by
/// path, then an open by path, would follow a link made in between).
///
/// Every open, lookup, listing and read fails once the current request's
/// deadline has passed (see [`super::request`]), so a walk of the metadata
/// stops in time.
pub(crate) struct MetaFolder {
    folder: Folder,
}

impl MetaFolder {
    /// The folder at `path`, absolute and canonical (so free of links when
    /// it was found). Its parts above are opened for lookups only (search
    /// permission, as a path needs), the folder itself for reading (see
    /// [`Folder::open_for_reading`]).
    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        super::request::check()?;
        let folder = Folder::open_for_reading(path).map_err(|e| e.to_string())?;
        Ok(Self { folder })
    }

    /// The folder at `path` (absolute and canonical), opened for lookups
    /// only, as the folders above it (search permission; see
    /// [`Folder::open_without_links`]): names can be looked up and files read
    /// in it, but it can't be listed. `None` when nothing is there or it
    /// isn't a folder; a link there (made since `path` was found) or another
    /// failure is an error, except where the system reports a link as not a
    /// folder (Linux: `ENOTDIR` for `O_PATH | O_NOFOLLOW | O_DIRECTORY`): it
    /// is then `None` too, and the search goes on to the folder above. Either
    /// way the link is never followed. For finding a repository (see
    /// [`git_folder`]).
    fn for_lookups(path: &Path) -> io::Result<Option<Self>> {
        super::request::check().map_err(|e| io::Error::new(io::ErrorKind::TimedOut, e))?;
        match Folder::open_without_links(path) {
            Ok(folder) => Ok(Some(Self { folder })),
            Err(e) if is_absent(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The path the folder was opened at (for messages, and on Windows to
    /// hand the object folder to git).
    pub(crate) fn path(&self) -> &Path {
        self.folder.path()
    }

    /// What `name` is, without following a link; `None` when nothing is
    /// there.
    pub(crate) fn kind(&self, name: &std::ffi::OsStr) -> Result<Option<Kind>, String> {
        super::request::check()?;
        match self.folder.stat(name) {
            Ok(stat) => Ok(Some(stat.kind)),
            Err(e) if is_absent(&e) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// The real folder `name` in this one; `None` when nothing is there. A
    /// link (symlink, or on Windows a junction or mount point) or a file
    /// there is an error; so is one swapped for a link since it was checked.
    pub(crate) fn folder(&self, name: &std::ffi::OsStr) -> Result<Option<Self>, String> {
        let shown = self.path().join(name);
        match self.kind(name)? {
            None => return Ok(None),
            Some(Kind::Folder) => {}
            Some(_) => return Err(not_a_folder(&shown)),
        }
        #[cfg(test)]
        BEFORE_OPEN.with_borrow_mut(|hook| {
            if let Some(hook) = hook {
                hook(&shown);
            }
        });
        let folder = self.folder.folder(name).map_err(|e| e.to_string())?;
        Ok(Some(Self { folder }))
    }

    /// The content of the regular file `name` (see [`read_small`], never
    /// following a link), or `None` when there is none.
    pub(crate) fn read_small(&self, name: &std::ffi::OsStr) -> io::Result<Option<Vec<u8>>> {
        super::request::check().map_err(|e| io::Error::new(io::ErrorKind::TimedOut, e))?;
        let shown = self.path().join(name);
        match self.folder.open_file(name) {
            Ok(file) => read_opened(file, &shown).map(Some),
            Err(e) if is_absent(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The regular file `name`, opened without following a link or waiting
    /// on a FIFO, and its size; `None` when nothing is there. Anything else
    /// there, or a file with more than one name (see [`one_name`]), is an
    /// error.
    pub(crate) fn open_regular(
        &self,
        name: &std::ffi::OsStr,
    ) -> Result<Option<(fs::File, u64)>, String> {
        super::request::check()?;
        let shown = self.path().join(name);
        match self.kind(name)? {
            None => return Ok(None),
            Some(Kind::File) => {}
            Some(_) => return Err(format!("{}: not a regular file", shown.display())),
        }
        // A file swapped for a link since fails; for a FIFO, the check of
        // the opened file does.
        let file = self.folder.open_file(name).map_err(|e| e.to_string())?;
        checked_regular(file, &shown).map(Some)
    }

    /// The names in the folder, without `.` and `..`; `None` when it holds
    /// more than `at_most` (the listing stops there).
    pub(crate) fn list(&self, at_most: usize) -> Result<Option<Vec<OsString>>, String> {
        super::request::check()?;
        self.folder.list(at_most).map_err(|e| e.to_string())
    }

    /// The handle (Unix).
    #[cfg(unix)]
    fn handle(&self) -> &Folder {
        &self.folder
    }

    /// True when both are the same folder (by disk and file id).
    pub(crate) fn same_as(&self, other: &MetaFolder) -> io::Result<bool> {
        self.folder.same_as(&other.folder)
    }

    /// True when `path`, a pointer an agent may have written, relative to
    /// the canonical folder `base` (already joined to it), leads to this
    /// folder; false when it leads elsewhere or nowhere.
    ///
    /// Walked without following a link and only through the approved
    /// folders, nothing there opened for reading (see
    /// [`Folder::reached_by`]): a symlink (on Windows also a junction or
    /// mount point) on the way means false, though git would follow it.
    pub(crate) fn reached_by(&self, path: &Path, base: &Path) -> io::Result<bool> {
        self.folder.reached_by(path, base)
    }
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/// One config entry, as `git config --list` gives it: the key (section and
/// name in lowercase) and the value (`None` for a bare `key`, which means
/// true).
type Entry = (String, Option<String>);

/// The settings of a repository's config that ClueDiff uses. Nothing else
/// of the config reaches git.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settings {
    /// `core.repositoryformatversion`: 0 or 1.
    pub version: u32,
    /// `sha1` or `sha256` (`extensions.objectFormat`).
    pub object_format: &'static str,
    /// Refs stored as reftable (`extensions.refStorage`).
    pub reftable: bool,
    /// `extensions.worktreeConfig`: each worktree's `config.worktree` counts.
    pub worktree_config: bool,
    /// `core.bare`, if set.
    pub bare: Option<bool>,
    /// `core.worktree` is set: git would take the worktree from it, not from
    /// where `.git` is, so ClueDiff offers no worktree for this git folder.
    pub worktree_moved: bool,
    /// `core.fileMode` (default true).
    pub file_mode: bool,
    /// `core.symlinks` (default true).
    pub symlinks: bool,
    /// `core.precomposeUnicode` (default false).
    pub precompose: bool,
    /// `core.ignoreCase` (default false).
    pub ignore_case: bool,
}

impl Settings {
    /// The settings that apply in the git folder of `location`: the common
    /// config, then that worktree's `config.worktree` if
    /// `extensions.worktreeConfig` is on.
    pub(crate) fn read(location: &Location, deadline: Instant) -> Result<Self, String> {
        let folder = MetaFolder::open(&location.common)?;
        let common = parse_config(&folder, "config", deadline)?;
        Self::from_common(common, location, deadline)
    }

    fn from_common(
        common: Vec<Entry>,
        location: &Location,
        deadline: Instant,
    ) -> Result<Self, String> {
        let last = |entries: &[Entry], key: &str| -> Option<Option<String>> {
            entries
                .iter()
                .rev()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        };
        let version = match last(&common, "core.repositoryformatversion") {
            None => 0,
            Some(v) => match v.as_deref().and_then(parse_git_int) {
                Some(0) => 0,
                Some(1) => 1,
                _ => {
                    return Err(format!(
                        "unsupported repository format version {:?}",
                        v.unwrap_or_default()
                    ));
                }
            },
        };
        let extension = |name: &str| last(&common, &format!("extensions.{name}"));
        let mut object_format = "sha1";
        let mut reftable = false;
        if version == 0 {
            // Git ignores unknown extensions in version 0, but refuses one
            // that only version 1 defines: it would change how the
            // repository is read.
            for (key, _) in &common {
                let Some(name) = key.strip_prefix("extensions.") else {
                    continue;
                };
                if matches!(
                    name,
                    "objectformat"
                        | "compatobjectformat"
                        | "refstorage"
                        | "relativeworktrees"
                        | "noop-v1"
                ) {
                    return Err(format!(
                        "this repository sets the git extension {name:?} but has repository \
                         format version 0; git refuses it too"
                    ));
                }
            }
        }
        if version == 1 {
            // Every extension git knows: an unknown one means a repository
            // ClueDiff can't read correctly (git refuses it too).
            for (key, _) in &common {
                let Some(name) = key.strip_prefix("extensions.") else {
                    continue;
                };
                if !matches!(
                    name,
                    "objectformat"
                        | "refstorage"
                        | "worktreeconfig"
                        | "relativeworktrees"
                        | "partialclone"
                        | "preciousobjects"
                        | "noop"
                        | "noop-v1"
                        // Where submodules keep their git folders (git 2.54),
                        // which ClueDiff never opens.
                        | "submodulepathconfig"
                ) {
                    return Err(format!(
                        "this repository uses the git extension {name:?}, which ClueDiff doesn't support"
                    ));
                }
            }
            object_format = match extension("objectformat") {
                None => "sha1",
                Some(v) => match v.as_deref() {
                    Some("sha1") => "sha1",
                    Some("sha256") => "sha256",
                    _ => return Err(format!("unknown object format {:?}", v.unwrap_or_default())),
                },
            };
            reftable = match extension("refstorage") {
                None => false,
                Some(v) => match v.as_deref() {
                    Some("files") => false,
                    Some("reftable") => true,
                    _ => return Err(format!("unknown ref storage {:?}", v.unwrap_or_default())),
                },
            };
        }
        let worktree_config = match extension("worktreeconfig") {
            Some(v) => parse_bool("extensions.worktreeConfig", v.as_deref())?,
            None => false,
        };
        let mut entries = common;
        if worktree_config {
            // `<git folder>/config.worktree`: the common folder's for the
            // main worktree.
            let git_dir = MetaFolder::open(&location.git_dir)?;
            entries.extend(parse_config(&git_dir, "config.worktree", deadline)?);
        }
        let flag = |key: &str, name: &str, default: bool| match last(&entries, key) {
            Some(v) => parse_bool(name, v.as_deref()),
            None => Ok(default),
        };
        Ok(Self {
            version,
            object_format,
            reftable,
            worktree_config,
            bare: match last(&entries, "core.bare") {
                Some(v) => Some(parse_bool("core.bare", v.as_deref())?),
                None => None,
            },
            worktree_moved: last(&entries, "core.worktree").is_some(),
            file_mode: flag("core.filemode", "core.fileMode", true)?,
            symlinks: flag("core.symlinks", "core.symlinks", true)?,
            precompose: flag("core.precomposeunicode", "core.precomposeUnicode", false)?,
            ignore_case: flag("core.ignorecase", "core.ignoreCase", false)?,
        })
    }

    /// The config of the private git folder: these settings only, the
    /// folder bare (a worktree is always passed explicitly).
    ///
    /// Git also reads two files of the object store that it would otherwise
    /// trust: the multi-pack index, whose pack names git opens relative to
    /// the `pack` folder (so `../x` leads outside), and the commit-graph
    /// (read in place on Windows), which can claim other parents for a
    /// commit. Both are only caches: without them git lists the packs
    /// itself and reads each commit.
    fn private_config(&self) -> String {
        let mut text = format!(
            "[core]\n\trepositoryformatversion = {}\n\tbare = true\n\tignorecase = {}\n\tprecomposeunicode = {}\n\tmultiPackIndex = false\n\tcommitGraph = false\n",
            self.version, self.ignore_case, self.precompose
        );
        if self.version == 1 {
            text += &format!("[extensions]\n\tobjectformat = {}\n", self.object_format);
            if self.reftable {
                text += "\trefstorage = reftable\n";
            }
        }
        text
    }
}

/// A git boolean: `true`/`yes`/`on` or `false`/`no`/`off`/empty, any
/// letter case, or a git integer (see [`parse_git_int`]); a bare key is
/// true.
fn parse_bool(name: &str, value: Option<&str>) -> Result<bool, String> {
    let Some(value) = value else {
        return Ok(true);
    };
    match value.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Ok(true),
        "false" | "no" | "off" | "" => Ok(false),
        other => parse_git_int(other)
            .map(|n| n != 0)
            .ok_or_else(|| format!("bad boolean value for {name}: {value:?}")),
    }
}

/// A config integer read as git reads it (`git_parse_signed`): C's
/// `strtoimax` with base 0 (`0x1f` hex, `017` octal, `+`/`-` sign, leading
/// whitespace), then an optional unit `k`, `m` or `g` (1024, 1024², 1024³),
/// within the range of a C `int`. `None` where git reports an error.
fn parse_git_int(value: &str) -> Option<i64> {
    let text = value.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let (negative, text) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_hexdigit()));
    let (radix, digits) = match hex {
        Some(rest) => (16, rest),
        None if text.starts_with('0') => (8, text),
        None => (10, text),
    };
    let end = digits
        .find(|c: char| !c.is_digit(radix))
        .unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    let (digits, unit) = digits.split_at(end);
    let factor: i128 = match unit {
        "" => 1,
        "k" | "K" => 1 << 10,
        "m" | "M" => 1 << 20,
        "g" | "G" => 1 << 30,
        _ => return None,
    };
    let magnitude = i128::from_str_radix(digits, radix)
        .ok()?
        .checked_mul(factor)?;
    let n = if negative { -magnitude } else { magnitude };
    i32::try_from(n).ok().map(i64::from)
}

/// The entries of the config file `name` in `folder` (none if it doesn't
/// exist). ClueDiff reads the file (never through a symlink, never from a
/// FIFO) and hands its bytes to git's own parser, which never follows its
/// includes here: an `include.path` stays an entry like any other.
fn parse_config(folder: &MetaFolder, name: &str, deadline: Instant) -> Result<Vec<Entry>, String> {
    let path = &folder.path().join(name);
    let bytes = folder
        .read_small(name.as_ref())
        .map_err(|e| format!("{e}"))?
        .unwrap_or_default();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    // No git folder at all: git parses only what it is given.
    let nowhere = private_dir()?.join("no-git-folder");
    let out = Git::new(private_dir()?)
        .env("GIT_DIR", nowhere)
        .args(["config", "--file", "-", "--no-includes", "--list", "-z"])
        .stdin(bytes)
        .deadline(deadline)
        .run()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    // "<key>\n<value>\0", or "<key>\0" for a bare key.
    Ok(out
        .split(|b| *b == 0)
        .filter(|record| !record.is_empty())
        .map(|record| {
            let text = String::from_utf8_lossy(record);
            match text.split_once('\n') {
                Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
                None => (text.into_owned(), None),
            }
        })
        .collect())
}

/// The remotes of the repository at `location`, by name, each with the
/// address git fetches from (the first `url`), in the config's order. Only
/// the repository's own config, as for [`Settings`]: no include is followed.
#[cfg(unfinished)]
pub(crate) fn remotes(
    location: &Location,
    deadline: Instant,
) -> Result<Vec<(String, String)>, String> {
    let folder = MetaFolder::open(&location.common)?;
    let mut remotes: Vec<(String, String)> = Vec::new();
    for (key, value) in parse_config(&folder, "config", deadline)? {
        let name = key
            .strip_prefix("remote.")
            .and_then(|rest| rest.strip_suffix(".url"));
        if let (Some(name), Some(url)) = (name, value)
            && !remotes.iter().any(|(known, _)| known == name)
        {
            remotes.push((name.to_owned(), url));
        }
    }
    Ok(remotes)
}

// ---------------------------------------------------------------------------
// The repository and its private view
// ---------------------------------------------------------------------------

/// A repository as ClueDiff found it: where its git folders are and the
/// settings that apply there.
#[derive(Debug, Clone)]
pub(crate) struct Repo {
    pub location: Location,
    pub settings: Settings,
}

impl Repo {
    /// The repository at `location`.
    pub(crate) fn at(location: Location, deadline: Instant) -> Result<Self, String> {
        let settings = Settings::read(&location, deadline)?;
        Ok(Self { location, settings })
    }

    /// Another worktree of the same repository (same common folder): the
    /// common config isn't read again unless each worktree has its own.
    pub(crate) fn sibling(&self, location: Location, deadline: Instant) -> Result<Self, String> {
        if self.settings.worktree_config {
            return Self::at(location, deadline);
        }
        Ok(Self {
            location,
            settings: self.settings.clone(),
        })
    }
}

/// A private git folder standing in for a repository's (see the module
/// comment). Removed when dropped.
pub(crate) struct View {
    tmp: TempDir,
    /// The private copy of the common folder.
    common: PathBuf,
    /// The private folder git uses as `GIT_DIR`: `common`, or for a linked
    /// worktree a folder of its own pointing to `common`.
    git_dir: PathBuf,
    object_format: &'static str,
    /// Windows: the repository's object folder, which git reads directly.
    #[cfg(not(unix))]
    objects: PathBuf,
    /// Counter for the extra worktree folders of [`View::worktree_dir_for`].
    extra: AtomicUsize,
    /// What copying may still use, shared by every worktree folder added.
    budget: Mutex<Budget>,
    /// An object folder of ClueDiff's own that git also reads, and the
    /// temporary folder holding it (see [`View::also_read`]).
    extra_objects: Option<(PathBuf, Arc<TempDir>)>,
}

impl View {
    /// Builds the private view of `repo`'s git folder, copying within
    /// `budget` (also used by the worktree folders added later).
    pub(crate) fn of(repo: &Repo, mut budget: Budget) -> Result<Self, String> {
        #[cfg(test)]
        VIEWS_BUILT.with(|built| built.set(built.get() + 1));
        let location = &repo.location;
        let settings = &repo.settings;
        let private = private_dir()?;
        outside_repository(&private, location)?;
        let tmp = TempDir::new_in(&private, SNAPSHOT_PREFIX)
            .map_err(|e| format!("temporary folder: {e}"))?;
        let common = tmp.path().join("common");
        create_dir(&common)?;
        write_file(&common.join("config"), settings.private_config().as_bytes())?;
        // Opened once: every file below is read relative to it.
        let git_folder = MetaFolder::open(&location.common)?;
        for name in ["HEAD", "packed-refs", "shallow"] {
            copy_capped(&git_folder, name.as_ref(), &common.join(name), &mut budget)?;
        }
        create_dir(&common.join("info"))?;
        if let Some(info) = git_folder.folder("info".as_ref())? {
            copy_capped(
                &info,
                "exclude".as_ref(),
                &common.join("info").join("exclude"),
                &mut budget,
            )?;
        }
        create_dir(&common.join("refs"))?;
        if let Some(refs) = git_folder.folder("refs".as_ref())? {
            copy_tree(&refs, &common.join("refs"), 0, &mut budget)?;
        }
        // Reflogs, for revisions like `HEAD@{1}` (a reftable keeps them in
        // its tables).
        if let Some(logs) = git_folder.folder("logs".as_ref())? {
            create_dir(&common.join("logs"))?;
            copy_tree(&logs, &common.join("logs"), 0, &mut budget)?;
        }
        if settings.reftable {
            create_dir(&common.join("reftable"))?;
            copy_reftable(&git_folder, &common.join("reftable"), &mut budget)?;
        }
        let objects = objects_folder(&git_folder, &budget)?;
        let folders = object_folders(&objects, &budget)?;
        create_dir(&common.join("objects"))?;
        create_dir(&common.join("objects").join("info"))?;
        #[cfg(unix)]
        link_objects(
            git_folder.handle(),
            &folders,
            &common.join("objects"),
            &mut budget,
        )?;
        #[cfg(not(unix))]
        let (objects, _) = (objects.path().to_path_buf(), folders);

        let view = Self {
            git_dir: common.clone(),
            common,
            object_format: settings.object_format,
            #[cfg(not(unix))]
            objects,
            extra: AtomicUsize::new(0),
            budget: Mutex::new(budget),
            extra_objects: None,
            tmp,
        };
        if location.git_dir == location.common {
            return Ok(view);
        }
        let git_dir = view.worktree_dir(&location.git_dir, settings.reftable, "worktree")?;
        Ok(Self { git_dir, ..view })
    }

    /// The object format of the repository: `sha1` or `sha256`.
    pub(crate) fn object_format(&self) -> &'static str {
        self.object_format
    }

    /// Git in this view, run in its own temporary folder.
    pub(crate) fn git(&self) -> Git {
        self.git_in(self.tmp.path())
    }

    /// Git in this view, run in `dir` (e.g. the private copy of a
    /// worktree's ignore rules, see [`super::ignore`]).
    pub(crate) fn git_in(&self, dir: &Path) -> Git {
        self.git_with(dir, &self.git_dir)
    }

    fn git_with(&self, dir: &Path, git_dir: &Path) -> Git {
        let git = Git::new(dir).env("GIT_DIR", git_dir);
        #[cfg(not(unix))]
        let git = git.env("GIT_OBJECT_DIRECTORY", git_arg(&self.objects));
        match &self.extra_objects {
            Some((objects, _)) => git.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects),
            None => git,
        }
    }

    /// Makes git also read the object folder `objects`, in the temporary
    /// folder `folder`, which is kept as long as this view: a pull request's
    /// downloaded commits (see [`super::pull`]). Only for a view whose sides
    /// are all commits: a worktree side's snapshot takes the same place. An
    /// error if the folder is gone.
    #[cfg(unfinished)]
    pub(crate) fn also_read(
        &mut self,
        objects: &Path,
        folder: &Arc<TempDir>,
    ) -> Result<(), String> {
        folder.mark_in_use().map_err(|_| super::snapshot_gone())?;
        self.extra_objects = Some((objects.to_path_buf(), Arc::clone(folder)));
        Ok(())
    }

    /// The private object folder, for another private git folder to borrow
    /// from. On Unix its git folder is the view's own, with the config
    /// ClueDiff wrote.
    #[cfg(unfinished)]
    pub(crate) fn objects_folder(&self) -> PathBuf {
        self.common.join("objects")
    }

    /// Copies where a shallow clone's history ends into the private git
    /// folder `to`; false when the repository isn't one.
    #[cfg(unfinished)]
    pub(crate) fn copy_shallow(&self, to: &Path) -> Result<bool, String> {
        match fs::copy(self.common.join("shallow"), to.join("shallow")) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("temporary file: {e}")),
        }
    }

    /// The private git folder that stands for the worktree of the repository
    /// whose git folder is `git_dir` (canonical): its own `HEAD`, the same
    /// refs and objects. For the main worktree, the common folder. Use it
    /// with [`View::git_at`].
    pub(crate) fn worktree_dir_for(&self, repo: &Repo, git_dir: &Path) -> Result<PathBuf, String> {
        if git_dir == repo.location.common {
            return Ok(self.common.clone());
        }
        let n = self.extra.fetch_add(1, Ordering::Relaxed);
        self.worktree_dir(git_dir, repo.settings.reftable, &format!("worktree-{n}"))
    }

    /// Git with the private git folder `git_dir` of this view (see
    /// [`View::worktree_dir_for`]).
    pub(crate) fn git_at(&self, git_dir: &Path) -> Git {
        self.git_with(self.tmp.path(), git_dir)
    }

    /// A private folder for the linked worktree whose git folder is `from`:
    /// its `HEAD` (and its own reftable), and a `commondir` pointing to the
    /// private common folder.
    fn worktree_dir(&self, from: &Path, reftable: bool, name: &str) -> Result<PathBuf, String> {
        let mut budget = self
            .budget
            .lock()
            .map_err(|_| "the view's copy budget is unusable".to_owned())?;
        let dir = self.tmp.path().join(name);
        create_dir(&dir)?;
        // Opened once: every file below is read relative to it.
        let from = MetaFolder::open(from)?;
        copy_capped(&from, "HEAD".as_ref(), &dir.join("HEAD"), &mut budget)?;
        create_dir(&dir.join("refs"))?;
        if let Some(logs) = from.folder("logs".as_ref())? {
            create_dir(&dir.join("logs"))?;
            copy_tree(&logs, &dir.join("logs"), 0, &mut budget)?;
        }
        if reftable {
            create_dir(&dir.join("reftable"))?;
            copy_reftable(&from, &dir.join("reftable"), &mut budget)?;
        }
        let mut pointer = path_bytes(&self.common);
        pointer.push(b'\n');
        write_file(&dir.join("commondir"), &pointer)?;
        Ok(dir)
    }

    /// Records that the view is in use (see [`TempDir::mark_in_use`]); an
    /// error if it is gone.
    pub(crate) fn mark_in_use(&self) -> io::Result<()> {
        if let Some((_, folder)) = &self.extra_objects {
            folder.mark_in_use()?;
        }
        self.tmp.mark_in_use()
    }

    /// Copies the regular file `name` of `from` to `to` (a new file) within
    /// the view's copy budget, which the file and its bytes count against:
    /// for metadata a request copies after the view is built (e.g. a
    /// worktree's index). Adds the bytes counted to `charged`, failed or
    /// not, so they can be given back once the copy is removed (see
    /// [`View::give_back`]).
    pub(crate) fn copy_within_budget(
        &self,
        from: &MetaFolder,
        name: &std::ffi::OsStr,
        to: &Path,
        charged: &mut u64,
    ) -> Result<(), String> {
        let mut budget = self
            .budget
            .lock()
            .map_err(|_| "the view's copy budget is unusable".to_owned())?;
        let before = budget.bytes;
        let copied = copy_capped(from, name, to, &mut budget);
        *charged += budget.bytes - before;
        copied
    }

    /// Gives `bytes` back to the copy budget: only for copies of
    /// [`View::copy_within_budget`] that are known to be removed.
    pub(crate) fn give_back(&self, bytes: u64) {
        if let Ok(mut budget) = self.budget.lock() {
            budget.bytes = budget.bytes.saturating_sub(bytes);
        }
    }

    /// True when the view's folder no longer exists.
    pub(crate) fn is_gone(&self) -> bool {
        let gone = |(objects, _): &(PathBuf, _)| !objects.exists();
        !self.git_dir.exists() || self.extra_objects.as_ref().is_some_and(gone)
    }

    /// The bytes copied so far.
    #[cfg(test)]
    pub(crate) fn bytes_used(&self) -> u64 {
        self.budget.lock().unwrap().bytes_used()
    }

    /// The view's own object folder.
    #[cfg(all(test, unix))]
    pub(crate) fn private_objects(&self) -> PathBuf {
        self.common.join("objects")
    }
}

/// How the view reaches the repository's object folders (Unix).
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ObjectLinks {
    /// Private folders holding hard links to the object files: a file the
    /// agent swaps afterwards no longer changes what git reads.
    Files,
    /// Symlinks to the repository's own folders, where hard links can't be
    /// made (another disk, or a file system without them): git reads the
    /// live folders, checked just before (see the README's open points).
    Folders,
}

#[cfg(test)]
thread_local! {
    /// Tests: how many views were started on this thread.
    pub(crate) static VIEWS_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Tests: called on this thread with the path of each metadata folder
    /// [`MetaFolder::folder`] found to be a real folder, just before it is
    /// opened, so a test can swap it in between.
    #[allow(clippy::type_complexity)]
    pub(crate) static BEFORE_OPEN: std::cell::RefCell<Option<Box<dyn FnMut(&Path)>>> =
        const { std::cell::RefCell::new(None) };
    /// Tests: called on this thread with the path of each file
    /// [`copy_capped`] copies, once its size is checked and just before its
    /// bytes are copied, so a test can grow it in between.
    #[allow(clippy::type_complexity)]
    pub(crate) static BEFORE_COPY: std::cell::RefCell<Option<Box<dyn FnMut(&Path)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Tests: records whether ClueDiff opens a watched file to read it, from
/// any thread (the worktree checks run in helper threads). Every function
/// that opens a git metadata file reports the file it opened, by disk and
/// file id, so a test can name a file outside the repository and check
/// that it was never opened, even when the operation fails anyway.
/// ClueDiff's own opens never wait on a FIFO, so a FIFO trap (`Tripwire`
/// in `tests.rs`) can miss them.
///
/// Scope: it sees the opens made through the metadata open boundary,
/// `read_small` and `open_regular` (free functions and `MetaFolder`
/// methods, which report through `read_opened` and `checked_regular`),
/// from any thread. An open made some other way (another reader of the
/// file, or git itself) is not seen: "never opened" only covers those.
#[cfg(all(test, unix))]
pub(crate) mod watch {
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;
    use std::sync::Mutex;

    /// Watched files: disk id, file id, and whether one was opened.
    static WATCHED: Mutex<Vec<(u64, u64, bool)>> = Mutex::new(Vec::new());

    /// One watched file, no longer watched once dropped.
    pub(crate) struct Watched(u64, u64);

    /// Starts watching the file at `path` (not followed if a symlink).
    pub(crate) fn file(path: &Path) -> Watched {
        let meta = std::fs::symlink_metadata(path).unwrap();
        let mut watched = WATCHED.lock().unwrap_or_else(|p| p.into_inner());
        watched.push((meta.dev(), meta.ino(), false));
        Watched(meta.dev(), meta.ino())
    }

    impl Watched {
        /// Whether ClueDiff opened the file since it was watched.
        pub(crate) fn opened(&self) -> bool {
            let watched = WATCHED.lock().unwrap_or_else(|p| p.into_inner());
            watched
                .iter()
                .any(|&(dev, ino, opened)| (dev, ino) == (self.0, self.1) && opened)
        }
    }

    impl Drop for Watched {
        fn drop(&mut self) {
            let mut watched = WATCHED.lock().unwrap_or_else(|p| p.into_inner());
            watched.retain(|&(dev, ino, _)| (dev, ino) != (self.0, self.1));
        }
    }

    /// Records that ClueDiff opened the file `meta` describes.
    pub(super) fn opened(meta: &std::fs::Metadata) {
        let mut watched = WATCHED.lock().unwrap_or_else(|p| p.into_inner());
        for entry in watched.iter_mut() {
            if (entry.0, entry.1) == (meta.dev(), meta.ino()) {
                entry.2 = true;
            }
        }
    }
}

#[cfg(all(test, unix))]
thread_local! {
    /// Tests: views built on this thread act as if hard links were
    /// impossible.
    pub(crate) static NO_HARD_LINKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Gives the view's object folder `to` the repository's object folders
/// `folders` (checked by [`object_folders`]) of `<common>/objects`.
///
/// `git_folder` is the common folder, opened one part at a time from `/`
/// without following a symlink (see [`MetaFolder::open`]), and `objects` is
/// opened relative to it: a `.git`, a folder above it (e.g. the
/// superproject's `.git/modules` of a submodule) or `objects` the agent
/// swapped for a symlink since (to another repository on the same disk, or
/// to one elsewhere to force the folder links) fails instead. An `objects`
/// on another disk than its git folder (something mounted there) is
/// refused too.
///
/// Where hard links can be made, each folder is a private one of hard links
/// to the files the repository's folder holds, made relative to folder
/// handles without following a symlink. Each new name is then checked to be
/// a regular file: it sits in the private folder, which nothing else
/// changes, so this check holds for as long as git reads it. A file the
/// agent swaps between the listing and the link is caught there; one it
/// swaps after it no longer matters.
///
/// Whether hard links are used depends only on the two disks, never on a
/// single file: a file that can't be linked is an error, never a reason to
/// fall back to the live folders (an agent could make one fail on purpose).
#[cfg(unix)]
fn link_objects(
    git_folder: &Folder,
    folders: &[String],
    to: &Path,
    budget: &mut Budget,
) -> Result<ObjectLinks, String> {
    let fail = |e: io::Error| e.to_string();
    let from = git_folder
        .folder(std::ffi::OsStr::new("objects"))
        .map_err(fail)?;
    if from.device().map_err(fail)? != git_folder.device().map_err(fail)? {
        return Err(format!(
            "{}: on another disk than its git folder; ClueDiff doesn't open such repositories",
            from.path().display()
        ));
    }
    let into = Folder::open(to).map_err(fail)?;
    let how = object_links(&from, &into).map_err(fail)?;
    for name in folders {
        match how {
            ObjectLinks::Files => {
                let name = std::ffi::OsStr::new(name);
                let source = from.folder(name).map_err(fail)?;
                let copy = into.create_folder(name).map_err(fail)?;
                let depth = if name == "pack" { 1 } else { 0 };
                link_files(&source, &copy, depth, budget)?;
            }
            ObjectLinks::Folders => {
                let link = to.join(name);
                std::os::unix::fs::symlink(from.path().join(name), &link)
                    .map_err(|e| format!("{}: {e}", link.display()))?;
            }
        }
    }
    Ok(how)
}

/// What decides between hard links and folder links: facts about the two
/// disks only, never about one file.
#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
struct Disks {
    /// Both folders are on one file system (`st_dev`).
    same_device: bool,
    /// The repository's file system's link limit (`_PC_LINK_MAX`).
    link_max: i64,
    /// Linux: both are reached through one mount; `None` where the system
    /// doesn't say.
    same_mount: Option<bool>,
    /// Linux: a file system known to have no hard links (FAT, exFAT).
    no_hard_links: bool,
}

/// Hard links where both folders are on one disk that has them (on Linux,
/// reached through one mount, as far as the system says).
#[cfg(unix)]
fn object_links(from: &Folder, into: &Folder) -> io::Result<ObjectLinks> {
    #[cfg(test)]
    if NO_HARD_LINKS.with(std::cell::Cell::get) {
        return Ok(ObjectLinks::Folders);
    }
    if from.device()? != into.device()? {
        return Ok(ObjectLinks::Folders);
    }
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut disks = Disks {
        same_device: true,
        link_max: from.link_max()?,
        same_mount: None,
        no_hard_links: false,
    };
    #[cfg(target_os = "linux")]
    {
        // A system that refuses the query (some sandboxes block `statx`)
        // says nothing: the disk id decides, and a link that then fails is
        // an error, never the live store.
        if let (Ok(Some(theirs)), Ok(Some(ours))) = (from.mount_id(), into.mount_id()) {
            disks.same_mount = Some(theirs == ours);
        }
        disks.no_hard_links = from.lacks_hard_links()?;
    }
    Ok(choose_links(disks))
}

#[cfg(unix)]
fn choose_links(disks: Disks) -> ObjectLinks {
    let linkable = disks.same_device
        && disks.link_max > 1
        && disks.same_mount != Some(false)
        && !disks.no_hard_links;
    if linkable {
        ObjectLinks::Files
    } else {
        ObjectLinks::Folders
    }
}

/// Hard links in `into` to every file of `from` and, `depth` levels down,
/// of its real folders (see [`link_objects`]), each checked to be a regular
/// file once linked.
///
/// The links give the repository's object files a second name. Object
/// files never go through [`one_name`] (nor [`read_small`] or
/// [`open_regular`], which use it): only git reads them. Keep it so, or
/// these links would make ClueDiff refuse the repository.
#[cfg(unix)]
fn link_files(
    from: &Folder,
    into: &Folder,
    depth: usize,
    budget: &mut Budget,
) -> Result<(), String> {
    let fail = |e: io::Error| e.to_string();
    // At most what the budget still counts: past that it fails anyway.
    let Some(names) = from.list(budget.objects_left()).map_err(fail)? else {
        return Err(budget.too_many_objects(from.path()));
    };
    for name in names {
        let shown = from.path().join(&name);
        budget.object(&shown)?;
        if depth > 0 && from.stat(&name).map_err(fail)?.kind == Kind::Folder {
            // Opened without following: one swapped for a link fails.
            let inner = from.folder(&name).map_err(fail)?;
            let copy = into.create_folder(&name).map_err(fail)?;
            link_files(&inner, &copy, depth - 1, budget)?;
            continue;
        }
        from.link_into(&name, into)
            .map_err(|e| format!("can't give git a hard link to an object file: {e}"))?;
        if into.stat(&name).map_err(fail)?.kind != Kind::File {
            return Err(not_plain(&shown));
        }
    }
    Ok(())
}

/// The error for an entry of the object store that isn't a regular file.
fn not_plain(path: &Path) -> String {
    format!(
        "{}: not a regular file; ClueDiff reads only plain files in the object store",
        path.display()
    )
}

/// Refuses a repository that holds ClueDiff's private folder `private`,
/// e.g. one whose worktree is the home folder (holding `~/.cache`): the
/// agent could change the view, or a snapshot, while git reads it. The
/// repository's folders are its worktree, its git folders and, for a git
/// folder named `.git`, the folder holding it (the main worktree, even when
/// `.git` itself or a linked worktree was opened).
///
/// On Unix `private` is the resolved path [`private_dir`] gives. Its
/// folders are looked up without following a symlink: one found there, or
/// at a repository folder, is a part swapped since (an agent can't win a
/// race by pointing a part elsewhere during the check), and a lookup that
/// fails is an error. Folders are compared by identity (disk and file id),
/// not by path: one folder can have two resolved paths (macOS firmlinks:
/// `/Users/…` and `/System/Volumes/Data/Users/…`).
pub(crate) fn outside_repository(private: &Path, location: &Location) -> Result<(), String> {
    let main_worktree = location
        .common
        .parent()
        .filter(|_| location.common.file_name() == Some(".git".as_ref()));
    let holders = location
        .worktree
        .as_deref()
        .into_iter()
        .chain(main_worktree)
        .chain([location.git_dir.as_path(), location.common.as_path()]);
    #[cfg(unix)]
    let (private, holds) = {
        use std::os::unix::fs::MetadataExt;
        let id = |folder: &Path| -> Result<(u64, u64), String> {
            let meta =
                fs::symlink_metadata(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "{}: changed while being checked; try again",
                    folder.display()
                ));
            }
            Ok((meta.dev(), meta.ino()))
        };
        let above = private.ancestors().map(id).collect::<Result<Vec<_>, _>>()?;
        let holds = move |holder: &Path| id(holder).map(|holder| above.contains(&holder));
        (private.to_path_buf(), holds)
    };
    #[cfg(not(unix))]
    let (private, holds) = {
        let private =
            fs::canonicalize(private).map_err(|e| format!("{}: {e}", private.display()))?;
        let inside = private.clone();
        (private, move |holder: &Path| -> Result<bool, String> {
            Ok(inside.starts_with(holder))
        })
    };
    for holder in holders {
        if holds(holder)? {
            return Err(format!(
                "ClueDiff keeps its private files in {}, inside this repository ({}), \
                 where the agent could change them; ClueDiff doesn't open such repositories \
                 (on Linux, set XDG_CACHE_HOME to a folder outside it)",
                private.display(),
                holder.display()
            ));
        }
    }
    Ok(())
}

/// The repository's object folder in its git folder `git_folder`, checked:
/// a real folder (not a symlink), borrowing no objects from another store.
fn objects_folder(git_folder: &MetaFolder, budget: &Budget) -> Result<MetaFolder, String> {
    let objects = git_folder
        .folder("objects".as_ref())?
        .ok_or_else(|| format!("{}: not found", git_folder.path().join("objects").display()))?;
    // A linked `info` folder could lead to another `alternates` file (on
    // Windows git reads this folder itself).
    let Some(info) = objects.folder("info".as_ref())? else {
        return Ok(objects);
    };
    #[cfg(not(unix))]
    check_plain(&info, 1, budget)?;
    #[cfg(unix)]
    let _ = budget;
    let listed = info
        .read_small("alternates".as_ref())
        .map_err(|e| format!("{e}"))?
        .unwrap_or_default();
    // Git skips only empty lines and lines starting with `#`: any other
    // line, even one of spaces, names a store.
    let borrows = listed
        .split(|b| *b == b'\n')
        .any(|line| !line.is_empty() && line[0] != b'#');
    if borrows {
        return Err("this repository borrows objects from another repository \
             (objects/info/alternates, e.g. after `git clone --shared` or `--reference`); \
             ClueDiff doesn't open such repositories yet"
            .to_owned());
    }
    Ok(objects)
}

/// The repository's object folders (`00`…`ff` and `pack`), checked: each
/// a real folder holding only regular files (and in `pack`, real folders of
/// them, e.g. `multi-pack-index.d`). A link, there or inside, would make
/// git open a file outside the store (a FIFO stalls it, another
/// repository's objects appear). Each is looked up by the exact name git
/// opens, so on a volume that ignores letter case a `Pack` link is found
/// too. On Unix the view then hard-links their files, each checked again
/// once linked (see [`link_objects`]); where it links the folders
/// themselves, or on Windows where git reads them in place, a file swapped
/// for a link after this check is still followed (see the README).
fn object_folders(objects: &MetaFolder, budget: &Budget) -> Result<Vec<String>, String> {
    let names = std::iter::once("pack".to_owned()).chain((0..=255u8).map(|n| format!("{n:02x}")));
    let mut folders = Vec::new();
    for name in names {
        budget.in_time(&objects.path().join(&name))?;
        let Some(folder) = objects.folder(name.as_ref())? else {
            continue;
        };
        let depth = if name == "pack" { 1 } else { 0 };
        check_plain(&folder, depth, budget)?;
        folders.push(name);
    }
    Ok(folders)
}

/// Checks that the folder `dir` holds only regular files and, `depth`
/// levels down, real folders holding the same: no link, no special file.
/// A folder with more entries than the object limit is an error.
fn check_plain(dir: &MetaFolder, depth: usize, budget: &Budget) -> Result<(), String> {
    let Some(names) = dir.list(budget.max_objects)? else {
        return Err(budget.too_many_objects(dir.path()));
    };
    for name in names {
        let path = dir.path().join(&name);
        budget.in_time(&path)?;
        // Not followed: a link is reported as a link.
        match dir.kind(&name)? {
            Some(Kind::File) => continue,
            Some(Kind::Folder) if depth > 0 => {
                if let Some(inner) = dir.folder(&name)? {
                    check_plain(&inner, depth - 1, budget)?;
                }
                continue;
            }
            // Gone since it was listed.
            None => continue,
            Some(_) => {}
        }
        return Err(not_plain(&path));
    }
    Ok(())
}

/// Copies the regular files of the folder `from` into `to` (which exists),
/// folder by folder, within `budget`. Symlinks and special files are left
/// out; a folder swapped for a link since it was listed is an error.
fn copy_tree(
    from: &MetaFolder,
    to: &Path,
    depth: usize,
    budget: &mut Budget,
) -> Result<(), String> {
    let Some(names) = from.list(budget.files_left())? else {
        return Err(format!("{}: too many files to copy", from.path().display()));
    };
    for name in names {
        let source = from.path().join(&name);
        match from.kind(&name)? {
            Some(Kind::Folder) => {
                budget.file(&source)?;
                if depth >= MAX_REF_DEPTH {
                    return Err(format!("{}: refs nested too deep", source.display()));
                }
                create_dir(&to.join(&name))?;
                if let Some(inner) = from.folder(&name)? {
                    copy_tree(&inner, &to.join(&name), depth + 1, budget)?;
                }
            }
            Some(Kind::File) => copy_capped(from, &name, &to.join(&name), budget)?,
            _ => {}
        }
    }
    Ok(())
}

/// Copies the `reftable` folder of the git folder `git_folder`: only the
/// tables its manifest (`tables.list`) names, each a plain table name
/// (`0x…-0x…-….ref`), and a new manifest listing them. Git opens each name
/// relative to the folder, so a name like `../x` would make it open a file
/// outside. A missing folder copies nothing; a linked one is an error.
fn copy_reftable(git_folder: &MetaFolder, to: &Path, budget: &mut Budget) -> Result<(), String> {
    let Some(from) = git_folder.folder("reftable".as_ref())? else {
        return Ok(());
    };
    let manifest = from.path().join("tables.list");
    let listed = from
        .read_small("tables.list".as_ref())
        .map_err(|e| format!("{e}"))?
        .unwrap_or_default();
    let mut kept = Vec::new();
    for name in listed.split(|b| *b == b'\n').filter(|n| !n.is_empty()) {
        let plain = name.strip_suffix(b".ref").is_some_and(|stem| {
            !stem.is_empty() && stem.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-')
        });
        if !plain {
            return Err(format!(
                "{} names {:?}, which is not a reftable table; ClueDiff doesn't read it",
                manifest.display(),
                String::from_utf8_lossy(name)
            ));
        }
        // Plain ASCII, checked above.
        let name = std::str::from_utf8(name).unwrap_or_default();
        copy_capped(&from, name.as_ref(), &to.join(name), budget)?;
        kept.extend_from_slice(name.as_bytes());
        kept.push(b'\n');
    }
    write_file(&to.join("tables.list"), &kept)
}

fn create_dir(path: &Path) -> Result<(), String> {
    fs::create_dir(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(unix)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> Vec<u8> {
    git_text(path).into_bytes()
}

/// `path` as an argument or variable for git: unchanged on Unix; on
/// Windows as git writes it (see [`git_text`]), since git doesn't read the
/// `\\?\` form of a canonical path.
pub(crate) fn git_arg(path: &Path) -> OsString {
    if cfg!(windows) {
        OsString::from(git_text(path))
    } else {
        path.as_os_str().to_owned()
    }
}

/// `path` as git writes a path. On Windows, `fs::canonicalize` returns
/// `\\?\C:\…` and `\\?\UNC\server\share\…`, which git writes `C:/…` and
/// `//server/share/…`.
pub(crate) fn git_text(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        let plain = match text.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
        };
        plain.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    use std::time::Duration;

    /// `link_files` from a folder holding only `make("entry")` into a new
    /// folder.
    fn link_one(make: impl FnOnce(&Path)) -> (TempDir, Result<(), String>) {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let (from, into) = (tmp.path().join("from"), tmp.path().join("into"));
        fs::create_dir(&from).unwrap();
        fs::create_dir(&into).unwrap();
        make(&from.join("entry"));
        let mut budget = Budget::new(Instant::now() + Duration::from_secs(60));
        let (from, into) = (Folder::open(&from).unwrap(), Folder::open(&into).unwrap());
        let linked = link_files(&from, &into, 0, &mut budget);
        (tmp, linked)
    }

    /// A regular file gets a second name in the private folder.
    #[test]
    fn links_a_regular_file() {
        let (tmp, linked) = link_one(|at| fs::write(at, "object").unwrap());
        linked.unwrap();
        let theirs = fs::symlink_metadata(tmp.path().join("from/entry")).unwrap();
        let ours = fs::symlink_metadata(tmp.path().join("into/entry")).unwrap();
        assert_eq!(ours.ino(), theirs.ino());
    }

    /// An entry that is a symlink or a FIFO when it is linked (swapped after
    /// `object_folders` checked it) is caught by the check of the new name.
    #[test]
    fn refuses_a_link_to_anything_but_a_regular_file() {
        let (_tmp, linked) = link_one(|at| std::os::unix::fs::symlink("/etc/hosts", at).unwrap());
        assert!(linked.unwrap_err().contains("not a regular file"));
        let (_tmp, linked) = link_one(|at| {
            use std::os::unix::ffi::OsStrExt;
            let name = std::ffi::CString::new(at.as_os_str().as_bytes()).unwrap();
            // SAFETY: a valid C string.
            assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        });
        assert!(linked.unwrap_err().contains("not a regular file"));
    }

    fn budget() -> Budget {
        Budget::new(Instant::now() + Duration::from_secs(60))
    }

    /// A git folder `<root>/<name>` holding the loose object `ab/cdef` and
    /// a pack folder with a `multi-pack-index.d` folder, and an empty
    /// private object folder `<root>/view-<name>`.
    fn store(root: &Path, name: &str) -> (PathBuf, PathBuf) {
        let common = root.join(name);
        let objects = common.join("objects");
        fs::create_dir_all(objects.join("ab")).unwrap();
        fs::create_dir_all(objects.join("pack/multi-pack-index.d")).unwrap();
        fs::write(objects.join("ab/cdef"), "object").unwrap();
        fs::write(objects.join("pack/multi-pack-index.d/x.midx"), "index").unwrap();
        let view = root.join(format!("view-{name}"));
        fs::create_dir(&view).unwrap();
        (common, view)
    }

    fn folders() -> Vec<String> {
        vec!["ab".to_owned(), "pack".to_owned()]
    }

    /// [`link_objects`] of the object folders of the git folder `common`
    /// into `view`, `common` opened as the view opens it.
    fn link_at(common: &Path, view: &Path) -> Result<ObjectLinks, String> {
        let git_folder = MetaFolder::open(common)?;
        link_objects(git_folder.handle(), &folders(), view, &mut budget())
    }

    /// A git folder swapped for a symlink after it was checked (here, to
    /// another repository's on the same disk) is refused, not followed.
    #[test]
    fn refuses_a_git_folder_swapped_for_a_link() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let (theirs, _) = store(&root, "other");
        let (common, view) = store(&root, "repo");
        let linked = link_at(&common, &view);
        assert_eq!(linked, Ok(ObjectLinks::Files), "sanity");
        let (common, view) = store(&root, "swapped");
        fs::remove_dir_all(&common).unwrap();
        std::os::unix::fs::symlink(&theirs, &common).unwrap();
        let linked = link_at(&common, &view);
        assert!(linked.is_err(), "{linked:?}");
        assert!(!view.join("ab").exists());
    }

    /// The object folder, a fan-out folder or a `pack` folder swapped for a
    /// symlink after `object_folders` checked it is refused, not followed.
    #[test]
    fn refuses_object_folders_swapped_for_links() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let elsewhere = root.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("cdef"), "not an object").unwrap();
        for (n, swapped) in ["objects", "objects/ab", "objects/pack/multi-pack-index.d"]
            .into_iter()
            .enumerate()
        {
            let (common, view) = store(&root, &format!("repo-{n}"));
            let linked = link_at(&common, &view);
            assert_eq!(linked, Ok(ObjectLinks::Files), "sanity");
            let view = root.join(format!("view-again-{n}"));
            fs::create_dir(&view).unwrap();
            fs::remove_dir_all(common.join(swapped)).unwrap();
            std::os::unix::fs::symlink(&elsewhere, common.join(swapped)).unwrap();
            let linked = link_at(&common, &view);
            assert!(linked.is_err(), "{swapped}: {linked:?}");
        }
    }

    /// A folder with more entries than the budget still counts is refused
    /// without listing them all.
    #[test]
    fn stops_listing_at_the_file_limit() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let from = tmp.path().join("from");
        fs::create_dir(&from).unwrap();
        for i in 0..3 {
            fs::write(from.join(i.to_string()), "").unwrap();
        }
        let folder = Folder::open(&from).unwrap();
        assert_eq!(folder.list(3).unwrap().map(|names| names.len()), Some(3));
        assert_eq!(folder.list(2).unwrap(), None);
        let into = |name: &str| {
            fs::create_dir(tmp.path().join(name)).unwrap();
            Folder::open(&tmp.path().join(name)).unwrap()
        };
        let mut small = budget();
        small.max_objects = 2;
        let err = link_files(&folder, &into("small"), 0, &mut small).unwrap_err();
        assert!(
            err.contains("more than 2 object files; run `git gc`"),
            "{err}"
        );
        // Object files have a limit of their own: the refs' doesn't count.
        let mut no_refs_left = budget();
        no_refs_left.max_files = 0;
        link_files(&folder, &into("separate"), 0, &mut no_refs_left).unwrap();
    }

    /// A folder above the git folder swapped for a symlink after the
    /// repository was found (here `meta` of a git folder at `meta/git`, as
    /// for a submodule's in `.git/modules`) is refused, not followed.
    #[test]
    fn refuses_a_folder_above_the_git_folder_swapped_for_a_link() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        // Another repository's real git folder, at `elsewhere/git`.
        fs::create_dir(root.join("elsewhere")).unwrap();
        store(&root.join("elsewhere"), "git");
        fs::create_dir(root.join("meta")).unwrap();
        let (common, view) = store(&root.join("meta"), "git");
        let linked = link_at(&common, &view);
        assert_eq!(linked, Ok(ObjectLinks::Files), "sanity");
        // `meta` swapped for a symlink: `meta/git` is now that real folder.
        fs::rename(root.join("meta"), root.join("meta-old")).unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere"), root.join("meta")).unwrap();
        let view = root.join("view-again");
        fs::create_dir(&view).unwrap();
        let linked = link_at(&common, &view);
        assert!(linked.is_err(), "{linked:?}");
    }

    /// Each fact about the disks can rule out hard links on its own; a
    /// mount the system doesn't report doesn't.
    #[test]
    fn hard_links_need_every_fact_about_the_disks() {
        let linkable = Disks {
            same_device: true,
            link_max: 65_000,
            same_mount: Some(true),
            no_hard_links: false,
        };
        assert_eq!(choose_links(linkable), ObjectLinks::Files);
        let unknown_mount = Disks {
            same_mount: None,
            ..linkable
        };
        assert_eq!(choose_links(unknown_mount), ObjectLinks::Files);
        for disks in [
            Disks {
                same_device: false,
                ..linkable
            },
            Disks {
                link_max: 1,
                ..linkable
            },
            Disks {
                same_mount: Some(false),
                ..linkable
            },
            Disks {
                no_hard_links: true,
                ..linkable
            },
        ] {
            assert_eq!(choose_links(disks), ObjectLinks::Folders, "{disks:?}");
        }
    }

    /// Hard links between folders of one disk; folder links across disks.
    #[test]
    fn hard_links_only_within_one_disk() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let ours = Folder::open(tmp.path()).unwrap();
        assert_eq!(object_links(&ours, &ours).unwrap(), ObjectLinks::Files);
        // `/dev` is a file system of its own on macOS and Linux.
        let elsewhere = Folder::open(Path::new("/dev")).unwrap();
        assert_eq!(
            object_links(&elsewhere, &ours).unwrap(),
            ObjectLinks::Folders
        );
    }

    /// A home folder `<root>/home` with a git folder, a private folder
    /// `home/.cache/cluediff` inside it, and its location.
    fn home_repository(root: &Path) -> (PathBuf, PathBuf, Location) {
        let home = root.join("home");
        let private = home.join(".cache/cluediff");
        fs::create_dir_all(&private).unwrap();
        fs::create_dir(home.join(".git")).unwrap();
        let location = Location {
            worktree: Some(home.clone()),
            git_dir: home.join(".git"),
            common: home.join(".git"),
        };
        (home, private, location)
    }

    /// A repository that holds the private folder is refused, also when its
    /// `.git` was opened directly (no worktree known); one that doesn't is
    /// accepted.
    #[test]
    fn refuses_a_repository_holding_the_private_folder() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let (home, private, location) = home_repository(&root);
        let err = outside_repository(&private, &location).unwrap_err();
        assert!(err.contains("inside this repository"), "{err}");
        let git_folder_only = Location {
            worktree: None,
            ..location
        };
        let err = outside_repository(&private, &git_folder_only).unwrap_err();
        assert!(err.contains(&format!("({})", home.display())), "{err}");
        let elsewhere = root.join("private");
        fs::create_dir(&elsewhere).unwrap();
        outside_repository(&elsewhere, &git_folder_only).unwrap();
        // A repository folder that can't be looked up is an error.
        let gone = Location {
            worktree: Some(root.join("gone")),
            git_dir: root.join("gone/.git"),
            common: root.join("gone/.git"),
        };
        assert!(outside_repository(&elsewhere, &gone).is_err());
    }

    /// A folder of the private folder's path that the agent points outside
    /// the repository while the check runs is refused, not followed (the
    /// path the folder is then used at would lead back inside).
    #[test]
    fn refuses_a_private_folder_path_swapped_during_the_check() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let (home, private, location) = home_repository(&root);
        fs::create_dir_all(root.join("outside/cluediff")).unwrap();
        fs::rename(home.join(".cache"), home.join(".cache-real")).unwrap();
        std::os::unix::fs::symlink(root.join("outside"), home.join(".cache")).unwrap();
        let err = outside_repository(&private, &location).unwrap_err();
        assert!(err.contains("changed while being checked"), "{err}");
    }

    /// The repository named by another spelling of its path, here another
    /// letter case on a disk that ignores it: still found, by identity.
    #[test]
    fn finds_the_repository_under_another_spelling() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let (_, private, _) = home_repository(&root);
        let other = root.join("HOME");
        if !other.exists() {
            return; // A disk that tells letter case apart.
        }
        let spelled = Location {
            worktree: Some(other.clone()),
            git_dir: other.join(".git"),
            common: other.join(".git"),
        };
        let err = outside_repository(&private, &spelled).unwrap_err();
        assert!(err.contains("inside this repository"), "{err}");
    }

    /// A folder on the way to the git folder that can be searched but not
    /// listed (mode 0111) doesn't stop the view, as it doesn't stop git.
    #[test]
    fn walks_through_a_folder_it_cannot_list() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let locked = root.join("locked");
        fs::create_dir(&locked).unwrap();
        let (common, _) = store(&locked, "repo");
        let view = root.join("view");
        fs::create_dir(&view).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o111)).unwrap();
        let linked = link_at(&common, &view);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(linked, Ok(ObjectLinks::Files));
    }
}
