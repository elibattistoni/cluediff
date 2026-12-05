//! A worktree's files, read through folder handles.
//!
//! An agent may run while ClueDiff reads its worktree, and can swap a folder
//! for a symlink (and back) between two steps. Opening a file by its full
//! path follows such a symlink anywhere on the disk. So on Unix ClueDiff
//! opens the worktree folder once, and every folder and file below it
//! relative to a folder it already holds open (`openat` with `O_NOFOLLOW`):
//! a part that is a symlink at that moment fails instead of being followed,
//! and a folder moved after it was opened still only lists what it holds.
//! Nothing is opened that could block (`O_NONBLOCK`: a FIFO opens at once,
//! and is then refused for not being a regular file).
//!
//! A hard link is no symlink: a file of the worktree can be another name
//! for a file outside it, which no open can tell apart. So a file with
//! more than one name is never read (see [`Stat::links`]): the comparison
//! leaves it out and the page names it.
//!
//! Windows has no such calls in std: there every part is checked not to be
//! a symlink right before it is used, a file is opened without following a
//! reparse point, and the file opened must still be inside the worktree.
//!
//! Paths given to [`OpenWorktree`] are relative to the worktree, spelled as its
//! folders list them (see `on_disk` in the parent module), and made only of
//! plain names.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

/// What a worktree entry is, without following a symlink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    File,
    Symlink,
    Folder,
    /// A FIFO, socket or device: never read.
    Other,
}

/// A worktree entry as it was found.
#[derive(Clone, Debug)]
pub(super) struct Stat {
    pub(super) kind: Kind,
    pub(super) len: u64,
    /// The owner's execute bit, the one git looks at (never set on Windows).
    pub(super) executable: bool,
    /// How many names (hard links) the entry has. Only a file or symlink
    /// with exactly one is read. Always 1 on Windows, where std can't tell (a known
    /// limit).
    pub(super) links: u64,
    id: FileId,
}

impl Stat {
    /// True when both describe the same file.
    pub(super) fn same_file(&self, other: &Stat) -> bool {
        self.id == other.id
    }
}

/// Which file an entry is: a file opened later must be the same one.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileId {
    dev: u64,
    ino: u64,
}

/// Without file ids in std on Windows: what is available.
#[cfg(not(unix))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileId {
    len: u64,
    modified: Option<std::time::SystemTime>,
}

/// The message for a file that was swapped or changed between the moment
/// it was listed and the moment it was read.
pub(super) fn changed(path: &Path) -> String {
    format!("{} changed while being read; try again", path.display())
}

/// The message for the file or folder at `path` that couldn't be opened
/// (`e`): the app has as many files open as it may, or else [`changed`].
fn not_opened(path: &Path, e: &io::Error) -> String {
    #[cfg(unix)]
    if matches!(e.raw_os_error(), Some(libc::EMFILE | libc::ENFILE)) {
        return format!("{}: too many files open; try again", path.display());
    }
    let _ = e;
    changed(path)
}

/// One worktree, opened once (see the module comment). Each lookup, listing
/// and open fails once the current request's deadline has passed (see
/// [`super::request`]), so a long walk or hash stops in time; long reads
/// stop too ([`OpenWorktree::blob_id`]).
pub(super) struct OpenWorktree {
    root: PathBuf,
    #[cfg(unix)]
    fd: std::os::fd::OwnedFd,
    /// The folders below the root opened last, outermost first, by name:
    /// files are read in path order, so most need no new open. Holds as
    /// many handles as the deepest path has parts.
    #[cfg(unix)]
    open: Vec<(OsString, std::os::fd::OwnedFd)>,
}

impl OpenWorktree {
    /// Opens the worktree folder `root` (canonical).
    pub(super) fn open(root: &Path) -> Result<Self, String> {
        let fail = |e: io::Error| format!("can't open worktree {}: {e}", root.display());
        #[cfg(unix)]
        {
            Ok(Self {
                root: root.to_path_buf(),
                fd: sys::open_root(root).map_err(fail)?,
                open: Vec::new(),
            })
        }
        #[cfg(not(unix))]
        {
            let meta = std::fs::symlink_metadata(root).map_err(fail)?;
            if !meta.is_dir() {
                return Err(format!("{} is not a folder", root.display()));
            }
            Ok(Self {
                root: root.to_path_buf(),
            })
        }
    }

    /// The same worktree, for another thread: a copy of the handle this one
    /// opened (on Unix, `dup`), never a new open by path, which could now
    /// lead elsewhere. Its folders below the root are opened again as
    /// needed.
    pub(super) fn try_clone(&self) -> Result<Self, String> {
        #[cfg(unix)]
        {
            let fd = self
                .fd
                .try_clone()
                .map_err(|e| format!("can't open worktree {}: {e}", self.root.display()))?;
            Ok(Self {
                root: self.root.clone(),
                fd,
                open: Vec::new(),
            })
        }
        #[cfg(not(unix))]
        {
            Ok(Self {
                root: self.root.clone(),
            })
        }
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// The names in folder `dir` (`""` for the worktree itself), without
    /// `.` and `..`; `None` when some part of `dir` isn't a folder (missing,
    /// a file, or a symlink). A folder that can't be listed completely is an
    /// error: its files may still be readable by name.
    pub(super) fn list(&mut self, dir: &Path) -> Result<Option<HashSet<OsString>>, String> {
        super::request::check()?;
        let shown = self.root.join(dir);
        let cant = |e: io::Error| format!("can't list folder {}: {e}", shown.display());
        #[cfg(unix)]
        {
            let Some(folder) = self.folder(dir).map_err(cant)? else {
                return Ok(None);
            };
            match sys::list(folder, usize::MAX) {
                Ok(names) => Ok(Some(names.unwrap_or_default().into_iter().collect())),
                Err(e) => Err(cant(e)),
            }
        }
        #[cfg(not(unix))]
        {
            let Some(folder) = self.folder(dir).map_err(cant)? else {
                return Ok(None);
            };
            let entries = match std::fs::read_dir(&folder) {
                Ok(entries) => entries,
                Err(e) if is_gone(&e) => return Ok(None),
                Err(e) => return Err(cant(e)),
            };
            entries
                .map(|entry| entry.map(|e| e.file_name()).map_err(cant))
                .collect::<Result<_, _>>()
                .map(Some)
        }
    }

    /// What is at `path`, without following a symlink; `None` when nothing
    /// is there, or a part of its folder isn't a folder.
    pub(super) fn stat(&mut self, path: &Path) -> Result<Option<Stat>, String> {
        super::request::check()?;
        let shown = self.root.join(path);
        let fail = |e: io::Error| format!("{}: {e}", shown.display());
        let Some((dir, name)) = split(path) else {
            return Ok(None);
        };
        #[cfg(unix)]
        {
            let Some(folder) = self.folder(dir).map_err(fail)? else {
                return Ok(None);
            };
            match sys::stat_at(folder, name) {
                Ok(stat) => Ok(Some(stat)),
                Err(e) if is_gone(&e) => Ok(None),
                Err(e) => Err(fail(e)),
            }
        }
        #[cfg(not(unix))]
        {
            let Some(folder) = self.folder(dir).map_err(fail)? else {
                return Ok(None);
            };
            match std::fs::symlink_metadata(folder.join(name)) {
                Ok(meta) => Ok(Some(Stat::of(&meta))),
                Err(e) if is_gone(&e) => Ok(None),
                Err(e) => Err(fail(e)),
            }
        }
    }

    /// The target of the symlink at `path`, only if it is still the
    /// symlink `checked` describes (with one name) after it was read; else a
    /// "changed" error. The name is resolved twice, so an agent that swaps
    /// it for another symlink and back in between can still win (see the
    /// README's known limits); one swap is caught.
    pub(super) fn read_link(&mut self, path: &Path, checked: &Stat) -> Result<PathBuf, String> {
        super::request::check()?;
        let target = self.read_link_once(path)?;
        let again = self.stat(path)?;
        let same = again.is_some_and(|now| {
            now.kind == Kind::Symlink && now.links == 1 && now.same_file(checked)
        });
        if checked.kind != Kind::Symlink || checked.links != 1 || !same {
            return Err(changed(&self.root.join(path)));
        }
        Ok(target)
    }

    fn read_link_once(&mut self, path: &Path) -> Result<PathBuf, String> {
        let shown = self.root.join(path);
        let fail = |e: io::Error| format!("{}: {e}", shown.display());
        let (dir, name) = split(path).ok_or_else(|| fail(io::ErrorKind::NotFound.into()))?;
        #[cfg(unix)]
        {
            let folder = self
                .folder(dir)
                .map_err(fail)?
                .ok_or_else(|| fail(io::ErrorKind::NotFound.into()))?;
            sys::read_link_at(folder, name)
                .map(PathBuf::from)
                .map_err(fail)
        }
        #[cfg(not(unix))]
        {
            let folder = self
                .folder(dir)
                .map_err(fail)?
                .ok_or_else(|| fail(io::ErrorKind::NotFound.into()))?;
            std::fs::read_link(folder.join(name)).map_err(fail)
        }
    }

    /// The regular file at `path`, opened, only if it is still the file
    /// `checked` describes (when it was listed) and has one name only; else
    /// a "changed" error.
    pub(super) fn open_file(&mut self, path: &Path, checked: &Stat) -> Result<File, String> {
        super::request::check()?;
        let shown = self.root.join(path);
        let changed = || changed(&shown);
        let (dir, name) = split(path).ok_or_else(changed)?;
        #[cfg(unix)]
        let file = {
            let folder = match self.folder(dir) {
                Ok(Some(folder)) => folder,
                Ok(None) => return Err(changed()),
                Err(e) => return Err(not_opened(&shown, &e)),
            };
            sys::open_file_at(folder, name).map_err(|e| not_opened(&shown, &e))?
        };
        #[cfg(not(unix))]
        let file = {
            use std::os::windows::fs::OpenOptionsExt;
            // Opens a symlink or junction itself, never what it points to.
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            let folder = self.folder(dir).ok().flatten().ok_or_else(changed)?;
            let full = folder.join(name);
            let file = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&full)
                .map_err(|_| changed())?;
            // A parent folder swapped for a link would put the file elsewhere.
            let canonical = std::fs::canonicalize(&full).map_err(|_| changed())?;
            if !canonical.starts_with(&self.root) {
                return Err(changed());
            }
            file
        };
        let opened = file.metadata().map_err(|_| changed())?;
        if !opened.is_file()
            || FileId::of(&opened) != checked.id
            || checked.kind != Kind::File
            || checked.links != 1
            || links(&opened) != 1
        {
            return Err(changed());
        }
        Ok(file)
    }

    /// At most `cap + 1` bytes of the regular file at `path` (see
    /// [`open_file`](Self::open_file)).
    pub(super) fn read(
        &mut self,
        path: &Path,
        checked: &Stat,
        cap: u64,
    ) -> Result<Vec<u8>, String> {
        let file = self.open_file(path, checked)?;
        let mut bytes = Vec::new();
        file.take(cap + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{}: {e}", self.root.join(path).display()))?;
        Ok(bytes)
    }

    /// Git's object id (in object format `format`) for the regular file at
    /// `path`, read from the file opened by [`open_file`](Self::open_file).
    pub(super) fn blob_id(
        &mut self,
        path: &Path,
        checked: &Stat,
        format: &str,
    ) -> Result<String, String> {
        let file = self.open_file(path, checked)?;
        let len = file
            .metadata()
            .map_err(|_| changed(&self.root.join(path)))?
            .len();
        let mut file = super::request::Timed::new(file);
        blob_id(format, len, &mut file).map_err(|e| match e.kind() {
            io::ErrorKind::InvalidData => changed(&self.root.join(path)),
            _ => format!("{}: {e}", self.root.join(path).display()),
        })
    }

    /// The open handle of folder `dir`, opened part by part from the
    /// worktree, each part without following a symlink; `None` when a part
    /// isn't a folder.
    #[cfg(unix)]
    fn folder(&mut self, dir: &Path) -> io::Result<Option<&std::os::fd::OwnedFd>> {
        let mut names = Vec::new();
        for component in dir.components() {
            let Component::Normal(name) = component else {
                return Ok(None);
            };
            names.push(name);
        }
        let kept = self
            .open
            .iter()
            .zip(&names)
            .take_while(|((open, _), name)| open == *name)
            .count();
        self.open.truncate(kept);
        for name in &names[kept..] {
            let parent = self.open.last().map_or(&self.fd, |(_, fd)| fd);
            match sys::open_folder_at(parent, name) {
                Ok(fd) => self.open.push((name.to_os_string(), fd)),
                Err(e) if is_gone(&e) => {
                    return Ok(None);
                }
                Err(e) => return Err(e),
            }
        }
        Ok(Some(self.open.last().map_or(&self.fd, |(_, fd)| fd)))
    }

    /// The path of folder `dir`, once each of its parts was checked to be a
    /// folder, not a symlink or junction; `None` when a part isn't one.
    #[cfg(not(unix))]
    fn folder(&mut self, dir: &Path) -> io::Result<Option<PathBuf>> {
        let mut path = self.root.clone();
        for component in dir.components() {
            let Component::Normal(name) = component else {
                return Ok(None);
            };
            path.push(name);
            match std::fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
                Ok(_) => return Ok(None),
                Err(e) if is_gone(&e) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        Ok(Some(path))
    }
}

/// A folder held open, for work relative to it (Unix): each name in it is
/// looked up at the moment it is used, without following a symlink, so a
/// part swapped for a symlink fails instead of leading elsewhere, and a
/// folder moved after it was opened still only reaches what it holds. Used
/// for every git metadata folder ClueDiff reads (see `MetaFolder` in
/// `view.rs`), for the object store it links, and for a submodule's git
/// folder (see `submodule.rs`).
#[cfg(unix)]
pub(super) struct Folder {
    path: PathBuf,
    fd: std::os::fd::OwnedFd,
}

#[cfg(unix)]
impl Folder {
    /// Opens the folder at `path`, whose last part must be a real folder
    /// (not a symlink); the parts above it are followed, so `path` should be
    /// canonical or private.
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            path: path.to_path_buf(),
            fd: sys::open_root(path).map_err(|e| with_path(path, e))?,
        })
    }

    /// Opens the folder at the absolute path `path` one part at a time from
    /// `/`, following no symlink on the way: for a path found free of them
    /// (canonical), a part swapped for one since fails instead of leading
    /// elsewhere. The handles need only search permission (`x`), as a path
    /// does, so the folder they give is for looking up names in it (e.g.
    /// with [`Folder::folder`]), not for listing it.
    pub(super) fn open_without_links(path: &Path) -> io::Result<Self> {
        Self::walk(path, |_| Ok(()))
    }

    /// [`Folder::open_without_links`], calling `each` with every folder on
    /// the way, `/` and the last one included.
    fn walk(path: &Path, mut each: impl FnMut(&Folder) -> io::Result<()>) -> io::Result<Self> {
        use std::path::Component;
        let refused = || with_path(path, io::ErrorKind::InvalidInput.into());
        let mut parts = path.components();
        if parts.next() != Some(Component::RootDir) {
            return Err(refused());
        }
        let mut folder = Self::open(Path::new("/"))?;
        each(&folder)?;
        for part in parts {
            let Component::Normal(name) = part else {
                return Err(refused());
            };
            let path = folder.path.join(name);
            let fd = sys::search_folder_at(&folder.fd, name).map_err(|e| with_path(&path, e))?;
            folder = Self { path, fd };
            each(&folder)?;
        }
        Ok(folder)
    }

    /// True when the absolute path `path`, which an agent may have written
    /// (a worktree's `gitdir:`, a `commondir`), leads to this folder; false
    /// when it leads elsewhere or can't be followed as below. Nothing at
    /// `path` is opened for reading, and no symlink on it is followed.
    ///
    /// The path is walked as the system walks it, one part at a time from
    /// `/`, with each folder opened for lookups relative to the one before
    /// and without following a symlink: a symlink anywhere on the path means
    /// false, even one leading to this very folder (git would follow it;
    /// ClueDiff refuses). `.` is skipped, and `..` is the parent of the
    /// folder reached so far, opened relative to its handle (`..` is never
    /// a symlink): the physical parent, as the system takes it. With no
    /// symlink on the way, that is also where git's own resolution of the
    /// path ends, so relative pointers (`gitdir: ../repo/.git/worktrees/x`,
    /// as `worktree.useRelativePaths` writes it, joined to its `base`) keep
    /// working. Taking `..` lexically instead would not do: `a/link/..` is
    /// `a` as text but the link target's parent for git. The parts are
    /// compared by disk and file id, not by name, so a name that differs
    /// only in case on a case-insensitive disk still matches.
    ///
    /// The walk stays on the approved paths: the canonical folder `base`
    /// the pointer is relative to (the worktree, or the folder holding
    /// `commondir`), this folder (opened at its canonical path), and the
    /// folders above each. Each part is looked up (`fstatat`, not followed)
    /// before it is opened, and only a folder whose disk and file id is one
    /// of those is opened (then checked to be that same folder, in case it
    /// was swapped in between). It stops (false) at the first part off
    /// them, so names are only ever looked up in those folders, and a
    /// folder the agent named is never opened nor looked into, where that
    /// alone can have effects (an automount such as `/net/<host>/…` mounts a
    /// share, a hung network mount blocks the check). Git writes these
    /// pointers from the real paths, which always stay on them, unless it
    /// was given another spelling of the same folder as an explicit
    /// `--git-dir` (macOS: `/System/Volumes/Data/…`): that one is refused
    /// (see the README's worktree point).
    pub(super) fn reached_by(&self, path: &Path, base: &Path) -> io::Result<bool> {
        use std::path::Component;
        let mut approved = Vec::new();
        for path in [base, self.path.as_path()] {
            Self::walk(path, |folder| {
                approved.push(folder.id()?);
                Ok(())
            })?;
        }
        let mut parts = path.components();
        if parts.next() != Some(Component::RootDir) {
            return Ok(false);
        }
        let mut folder = Self::open(Path::new("/"))?;
        for part in parts {
            let name = match part {
                Component::CurDir => continue,
                Component::ParentDir => std::ffi::OsStr::new(".."),
                Component::Normal(name) => name,
                Component::RootDir | Component::Prefix(_) => return Ok(false),
            };
            let path = folder.path.join(name);
            // Looked up first, without following a symlink: only an approved
            // folder is ever opened.
            #[cfg(test)]
            walked(Step::Look, &path);
            let found = match sys::stat_at(&folder.fd, name) {
                Ok(found) => found,
                Err(e) if is_gone(&e) => return Ok(false),
                Err(e) => return Err(with_path(&path, e)),
            };
            if found.kind != Kind::Folder || !approved.contains(&found.id) {
                return Ok(false);
            }
            #[cfg(test)]
            walked(Step::Open, &path);
            folder = match sys::search_folder_at(&folder.fd, name) {
                Ok(fd) => Self { path, fd },
                // Swapped since for nothing, a symlink or not a folder.
                Err(e) if is_gone(&e) => return Ok(false),
                Err(e) => return Err(with_path(&path, e)),
            };
            // Swapped since for another folder.
            if folder.id()? != found.id {
                return Ok(false);
            }
        }
        Ok(folder.id()? == self.id()?)
    }

    /// The path the folder was opened at (for messages).
    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// The folder `name` inside this one, opened without following a symlink.
    pub(super) fn folder(&self, name: &std::ffi::OsStr) -> io::Result<Self> {
        let path = self.path.join(name);
        let fd = sys::open_folder_at(&self.fd, name).map_err(|e| with_path(&path, e))?;
        Ok(Self { path, fd })
    }

    /// Creates the folder `name` inside this one (mode 0700) and opens it.
    pub(super) fn create_folder(&self, name: &std::ffi::OsStr) -> io::Result<Self> {
        let path = self.path.join(name);
        sys::create_folder_at(&self.fd, name).map_err(|e| with_path(&path, e))?;
        self.folder(name)
    }

    /// The names in the folder, without `.` and `..`; `None` when it holds
    /// more than `at_most` (the listing stops there, so a folder of millions
    /// of entries never fills memory).
    pub(super) fn list(&self, at_most: usize) -> io::Result<Option<Vec<OsString>>> {
        sys::list(&self.fd, at_most).map_err(|e| with_path(&self.path, e))
    }

    /// What `name` is, without following a symlink.
    pub(super) fn stat(&self, name: &std::ffi::OsStr) -> io::Result<Stat> {
        sys::stat_at(&self.fd, name).map_err(|e| with_path(&self.path.join(name), e))
    }

    /// The regular file `name` in this folder, opened without following a
    /// symlink or waiting on a FIFO. Anything else is an error, and so is a
    /// file with more than one name (it can be another name for a file
    /// outside the folder).
    pub(super) fn open_regular_file(&self, name: &std::ffi::OsStr) -> io::Result<File> {
        let path = self.path.join(name);
        let file = sys::open_file_at(&self.fd, name).map_err(|e| with_path(&path, e))?;
        let meta = file.metadata().map_err(|e| with_path(&path, e))?;
        if !meta.is_file() || links(&meta) != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: not a regular file with one name", path.display()),
            ));
        }
        Ok(file)
    }

    /// The entry `name`, opened for reading without following a symlink or
    /// waiting on a FIFO: check what it is on the handle.
    pub(super) fn open_file(&self, name: &std::ffi::OsStr) -> io::Result<File> {
        sys::open_file_at(&self.fd, name).map_err(|e| with_path(&self.path.join(name), e))
    }

    /// True when both handles are the same folder (disk and file id).
    pub(super) fn same_as(&self, other: &Folder) -> io::Result<bool> {
        Ok(self.id()? == other.id()?)
    }

    fn id(&self) -> io::Result<FileId> {
        let file = File::from(self.fd.try_clone()?);
        Ok(FileId::of(&file.metadata()?))
    }

    /// Gives the entry `name` of this folder a second name, the same, in
    /// `into` (a hard link). A symlink there is linked itself, never
    /// followed (`linkat` without `AT_SYMLINK_FOLLOW`): check what the new
    /// name is with [`Folder::stat`] on `into`, which nothing else changes.
    pub(super) fn link_into(&self, name: &std::ffi::OsStr, into: &Folder) -> io::Result<()> {
        sys::link_at(&self.fd, name, &into.fd).map_err(|e| with_path(&self.path.join(name), e))
    }

    /// The id of the disk (file system) the folder is on.
    pub(super) fn device(&self) -> io::Result<u64> {
        sys::device(&self.fd).map_err(|e| with_path(&self.path, e))
    }

    /// How many names a file on this folder's file system may have: 1 or
    /// less where there are no hard links (e.g. exFAT, FAT).
    pub(super) fn link_max(&self) -> io::Result<i64> {
        sys::link_max(&self.fd).map_err(|e| with_path(&self.path, e))
    }

    /// Linux: the id of the mount the folder is reached through, `None`
    /// where the system doesn't say (before Linux 5.8). Hard links never
    /// cross two mounts, even of one file system (a bind mount, as in many
    /// dev containers), which the disk id alone doesn't show.
    #[cfg(target_os = "linux")]
    pub(super) fn mount_id(&self) -> io::Result<Option<u64>> {
        sys::mount_id(&self.fd).map_err(|e| with_path(&self.path, e))
    }

    /// Linux: true when the folder's file system has no hard links though
    /// the system reports a link limit for it (FAT, exFAT: glibc gives a
    /// default for file systems it doesn't know).
    #[cfg(target_os = "linux")]
    pub(super) fn lacks_hard_links(&self) -> io::Result<bool> {
        sys::lacks_hard_links(&self.fd).map_err(|e| with_path(&self.path, e))
    }
}

/// Tests: a step of [`Folder::reached_by`]'s walk.
#[cfg(all(test, unix))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// A name looked up, not followed.
    Look,
    /// A folder opened, just before the open.
    Open,
}

#[cfg(all(test, unix))]
thread_local! {
    /// Tests: called on this thread with each step of
    /// [`Folder::reached_by`]'s walk.
    #[allow(clippy::type_complexity)]
    static WALKED: std::cell::RefCell<Option<Box<dyn FnMut(Step, &Path)>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(all(test, unix))]
fn walked(step: Step, path: &Path) {
    WALKED.with_borrow_mut(|hook| {
        if let Some(hook) = hook {
            hook(step, path);
        }
    });
}

/// `e`, with `path` in its message.
#[cfg(unix)]
fn with_path(path: &Path, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

/// Git's id for a blob of `len` bytes read from `content`, in object format
/// `format` (`sha1` or `sha256`): the hash of `blob <len>\0` and the bytes.
/// An `InvalidData` error when `content` doesn't hold exactly `len` bytes
/// (a file that changed while being read).
///
/// SHA-1 detects collision attacks, as git's own SHA-1 does: content
/// crafted to share its id with other content (which would then look
/// unchanged) is an error, never an id.
pub(super) fn blob_id(format: &str, len: u64, content: &mut impl Read) -> io::Result<String> {
    object_id("blob", format, len, content)
}

/// Git's id for an object of type `kind` (`blob` or `tree`), as
/// [`blob_id`] computes it for a blob.
pub(super) fn object_id(
    kind: &str,
    format: &str,
    len: u64,
    content: &mut impl Read,
) -> io::Result<String> {
    let header = format!("{kind} {len}\0");
    let hash = match format {
        "sha256" => {
            use sha2::Digest;
            let mut hasher = sha2::Sha256::new();
            hasher.update(header.as_bytes());
            read_exactly(len, content, |chunk| hasher.update(chunk))?;
            hasher.finalize().to_vec()
        }
        _ => {
            use sha1_checked::Digest;
            let mut hasher = sha1_checked::Sha1::new();
            Digest::update(&mut hasher, header.as_bytes());
            read_exactly(len, content, |chunk| Digest::update(&mut hasher, chunk))?;
            let result = hasher.try_finalize();
            if result.has_collision() {
                return Err(io::Error::other(
                    "looks like part of a SHA-1 collision attack; not compared",
                ));
            }
            result.hash().to_vec()
        }
    };
    Ok(hash.iter().map(|b| format!("{b:02x}")).collect())
}

/// The hash of `bytes` in object format `format`, as git checks a pack's
/// last bytes against it.
pub(super) fn checksum(format: &str, bytes: &[u8]) -> Vec<u8> {
    match format {
        "sha256" => {
            use sha2::Digest;
            sha2::Sha256::digest(bytes).to_vec()
        }
        _ => {
            use sha1_checked::Digest;
            sha1_checked::Sha1::digest(bytes).to_vec()
        }
    }
}

/// Feeds exactly `len` bytes of `content` to `consume`; `InvalidData` when
/// it holds fewer or more.
fn read_exactly(
    len: u64,
    content: &mut impl Read,
    mut consume: impl FnMut(&[u8]),
) -> io::Result<()> {
    let mut buf = vec![0; 64 * 1024];
    let mut read = 0u64;
    let mut limited = content.take(len.saturating_add(1));
    loop {
        let n = match limited.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        consume(&buf[..n]);
        read += n as u64;
    }
    if read != len {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

/// How many names (hard links) the opened file has; 1 on Windows (see
/// [`Stat::links`]).
fn links(meta: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.nlink()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        1
    }
}

/// `path` as its folder and its name; `None` for an empty or unusual path.
fn split(path: &Path) -> Option<(&Path, &std::ffi::OsStr)> {
    match path.components().next_back()? {
        Component::Normal(name) => Some((path.parent().unwrap_or(Path::new("")), name)),
        _ => None,
    }
}

/// Nothing there, or a part of the path isn't a folder (or, with
/// `O_NOFOLLOW`, is a symlink): as if the path didn't exist.
fn is_gone(e: &io::Error) -> bool {
    if matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    ) {
        return true;
    }
    #[cfg(unix)]
    {
        // A symlink opened with `O_NOFOLLOW` (FreeBSD: `EMLINK`).
        matches!(
            e.raw_os_error(),
            Some(libc::ELOOP | libc::ENOTDIR | libc::EMLINK)
        )
    }
    #[cfg(not(unix))]
    {
        false
    }
}

impl FileId {
    #[cfg(unix)]
    fn of(meta: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
        }
    }

    #[cfg(not(unix))]
    fn of(meta: &std::fs::Metadata) -> Self {
        Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        }
    }
}

#[cfg(not(unix))]
impl Stat {
    fn of(meta: &std::fs::Metadata) -> Self {
        let kind = if meta.file_type().is_symlink() {
            Kind::Symlink
        } else if meta.is_file() {
            Kind::File
        } else if meta.is_dir() {
            Kind::Folder
        } else {
            Kind::Other
        };
        Self {
            kind,
            len: meta.len(),
            executable: false,
            links: 1,
            id: FileId::of(meta),
        }
    }
}

/// The system calls behind [`OpenWorktree`] on Unix.
#[cfg(unix)]
mod sys {
    use super::{FileId, Kind, Stat};
    use std::ffi::{CStr, CString, OsStr, OsString};
    use std::fs::File;
    use std::io;
    use std::mem::MaybeUninit;
    use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    fn c_name(name: &OsStr) -> io::Result<CString> {
        CString::new(name.as_bytes()).map_err(|_| io::ErrorKind::InvalidInput.into())
    }

    fn owned(fd: libc::c_int) -> io::Result<OwnedFd> {
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a new descriptor that nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    const FOLDER: libc::c_int =
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;

    pub(super) fn open_root(path: &Path) -> io::Result<OwnedFd> {
        let path = c_name(path.as_os_str())?;
        // The worktree path is canonical, so none of its parts was a
        // symlink when it was checked. Its last part is the worktree
        // itself, which an agent can swap for a symlink since: refused.
        // SAFETY: a valid C string; the result is checked.
        owned(unsafe { libc::open(path.as_ptr(), FOLDER) })
    }

    pub(super) fn open_folder_at(parent: &OwnedFd, name: &OsStr) -> io::Result<OwnedFd> {
        let name = c_name(name)?;
        // SAFETY: an open descriptor and a valid C string; checked.
        owned(unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), FOLDER) })
    }

    /// The folder `name` in `parent`, not followed if a symlink, opened for
    /// lookups only: search permission is enough (`O_SEARCH` on macOS,
    /// `O_PATH` on Linux; elsewhere read permission is needed).
    pub(super) fn search_folder_at(parent: &OwnedFd, name: &OsStr) -> io::Result<OwnedFd> {
        #[cfg(target_os = "macos")]
        const SEARCH: libc::c_int = libc::O_SEARCH | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        #[cfg(target_os = "linux")]
        const SEARCH: libc::c_int =
            libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        const SEARCH: libc::c_int = FOLDER;
        let name = c_name(name)?;
        // SAFETY: an open descriptor and a valid C string; checked.
        let fd = owned(unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), SEARCH) })?;
        // `O_PATH` with `O_NOFOLLOW` can give a handle on a symlink itself:
        // only a folder is accepted.
        let mut st = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: an open descriptor and room for the result, which is only
        // read on success.
        let mode = unsafe {
            if libc::fstat(fd.as_raw_fd(), st.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error());
            }
            st.assume_init().st_mode
        };
        if mode & libc::S_IFMT != libc::S_IFDIR {
            return Err(io::Error::from_raw_os_error(libc::ENOTDIR));
        }
        Ok(fd)
    }

    pub(super) fn open_file_at(parent: &OwnedFd, name: &OsStr) -> io::Result<File> {
        let name = c_name(name)?;
        let flags =
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC;
        // SAFETY: an open descriptor and a valid C string; checked.
        owned(unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags) }).map(File::from)
    }

    pub(super) fn create_folder_at(parent: &OwnedFd, name: &OsStr) -> io::Result<()> {
        let name = c_name(name)?;
        // SAFETY: an open descriptor and a valid C string; checked.
        if unsafe { libc::mkdirat(parent.as_raw_fd(), name.as_ptr(), 0o700) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// A hard link `into/name` to `from/name`. Flags 0: a symlink is
    /// linked itself, never followed (POSIX `linkat`).
    pub(super) fn link_at(from: &OwnedFd, name: &OsStr, into: &OwnedFd) -> io::Result<()> {
        let name = c_name(name)?;
        // SAFETY: open descriptors and a valid C string; checked.
        let done = unsafe {
            libc::linkat(
                from.as_raw_fd(),
                name.as_ptr(),
                into.as_raw_fd(),
                name.as_ptr(),
                0,
            )
        };
        if done != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[allow(clippy::unnecessary_cast)] // The field type differs by system.
    pub(super) fn device(folder: &OwnedFd) -> io::Result<u64> {
        let mut st = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: an open descriptor and room for the result, which is only
        // read on success.
        unsafe {
            if libc::fstat(folder.as_raw_fd(), st.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(st.assume_init().st_dev as u64)
        }
    }

    #[allow(clippy::useless_conversion)] // `c_long` is 32 bits on some systems.
    pub(super) fn link_max(folder: &OwnedFd) -> io::Result<i64> {
        set_errno(0);
        // SAFETY: an open descriptor.
        let max = unsafe { libc::fpathconf(folder.as_raw_fd(), libc::_PC_LINK_MAX) };
        if max < 0 {
            let e = io::Error::last_os_error();
            // -1 with errno untouched: no limit.
            return match e.raw_os_error() {
                Some(0) => Ok(i64::MAX),
                _ => Err(e),
            };
        }
        Ok(i64::from(max))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn mount_id(folder: &OwnedFd) -> io::Result<Option<u64>> {
        let mut st = MaybeUninit::<libc::statx>::uninit();
        // SAFETY: an open descriptor, an empty C string (the descriptor
        // itself, with `AT_EMPTY_PATH`) and room for the result, which is
        // only read on success.
        let st = unsafe {
            if libc::statx(
                folder.as_raw_fd(),
                c"".as_ptr(),
                libc::AT_EMPTY_PATH | libc::AT_SYMLINK_NOFOLLOW,
                libc::STATX_MNT_ID,
                st.as_mut_ptr(),
            ) != 0
            {
                return Err(io::Error::last_os_error());
            }
            st.assume_init()
        };
        Ok((st.stx_mask & libc::STATX_MNT_ID != 0).then_some(st.stx_mnt_id))
    }

    #[cfg(target_os = "linux")]
    #[allow(clippy::unnecessary_cast)] // The field type differs by system.
    pub(super) fn lacks_hard_links(folder: &OwnedFd) -> io::Result<bool> {
        /// `MSDOS_SUPER_MAGIC` (FAT) and `EXFAT_SUPER_MAGIC`, from
        /// `linux/magic.h`.
        const NO_HARD_LINKS: [u64; 2] = [0x4d44, 0x2011_bab0];
        let mut st = MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: an open descriptor and room for the result, which is only
        // read on success.
        let st = unsafe {
            if libc::fstatfs(folder.as_raw_fd(), st.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error());
            }
            st.assume_init()
        };
        Ok(NO_HARD_LINKS.contains(&(st.f_type as u64)))
    }

    #[allow(clippy::unnecessary_cast)] // The field types differ by system.
    pub(super) fn stat_at(parent: &OwnedFd, name: &OsStr) -> io::Result<Stat> {
        let name = c_name(name)?;
        let mut st = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: an open descriptor, a valid C string and room for the
        // result, which is only read on success.
        let st = unsafe {
            if libc::fstatat(
                parent.as_raw_fd(),
                name.as_ptr(),
                st.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            ) != 0
            {
                return Err(io::Error::last_os_error());
            }
            st.assume_init()
        };
        let kind = match st.st_mode & libc::S_IFMT {
            libc::S_IFREG => Kind::File,
            libc::S_IFLNK => Kind::Symlink,
            libc::S_IFDIR => Kind::Folder,
            _ => Kind::Other,
        };
        Ok(Stat {
            kind,
            len: st.st_size as u64,
            executable: st.st_mode & 0o100 != 0,
            links: st.st_nlink as u64,
            id: FileId {
                dev: st.st_dev as u64,
                ino: st.st_ino as u64,
            },
        })
    }

    pub(super) fn read_link_at(parent: &OwnedFd, name: &OsStr) -> io::Result<OsString> {
        let name = c_name(name)?;
        let mut buf: Vec<u8> = Vec::with_capacity(256);
        loop {
            // SAFETY: an open descriptor, a valid C string and a buffer of
            // `capacity` bytes; at most that many are written.
            let n = unsafe {
                libc::readlinkat(
                    parent.as_raw_fd(),
                    name.as_ptr(),
                    buf.as_mut_ptr().cast(),
                    buf.capacity(),
                )
            };
            if n < 0 {
                return Err(io::Error::last_os_error());
            }
            let n = n as usize;
            if n < buf.capacity() {
                // SAFETY: `readlinkat` wrote `n` bytes.
                unsafe { buf.set_len(n) };
                return Ok(OsString::from_vec(buf));
            }
            // Possibly cut: try again with more room.
            buf.reserve(buf.capacity() * 2);
        }
    }

    /// The names in the open folder `folder`, without `.` and `..`; `None`
    /// as soon as there are more than `at_most`.
    pub(super) fn list(folder: &OwnedFd, at_most: usize) -> io::Result<Option<Vec<OsString>>> {
        // `fdopendir` takes over the descriptor it is given: a copy, so the
        // folder stays open for `openat`. The copy shares the read
        // position, so the listing starts with a rewind.
        // SAFETY: an open descriptor; checked.
        let copy = owned(unsafe { libc::fcntl(folder.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) })?;
        let raw = copy.into_raw_fd();
        // SAFETY: `raw` is open and owned here.
        let dir = unsafe { libc::fdopendir(raw) };
        if dir.is_null() {
            let e = io::Error::last_os_error();
            // SAFETY: `fdopendir` failed, so `raw` is still ours to close.
            unsafe { libc::close(raw) };
            return Err(e);
        }
        struct Dir(*mut libc::DIR);
        impl Drop for Dir {
            fn drop(&mut self) {
                // SAFETY: opened by `fdopendir`, closed once.
                unsafe { libc::closedir(self.0) };
            }
        }
        let dir = Dir(dir);
        // SAFETY: an open directory stream.
        unsafe { libc::rewinddir(dir.0) };
        let mut names = Vec::new();
        loop {
            set_errno(0);
            // SAFETY: an open directory stream; the entry is read before
            // the next call.
            let entry = unsafe { libc::readdir(dir.0) };
            if entry.is_null() {
                let e = io::Error::last_os_error();
                return match e.raw_os_error() {
                    Some(0) => Ok(Some(names)),
                    _ => Err(e),
                };
            }
            // SAFETY: `d_name` is a NUL-terminated name inside the entry.
            let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) }.to_bytes();
            if name != b"." && name != b".." {
                if names.len() == at_most {
                    return Ok(None);
                }
                names.push(OsString::from_vec(name.to_vec()));
            }
        }
    }

    fn set_errno(value: libc::c_int) {
        // SAFETY: the calling thread's errno.
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
        unsafe {
            *libc::__error() = value;
        }
        // SAFETY: the calling thread's errno.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        unsafe {
            *libc::__errno_location() = value;
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::git::temp::TempDir;
    use std::fs;

    /// A canonical temp folder holding the worktree `wt`, the record
    /// `repo/x` and `off`, a folder off both paths, with `off/x`.
    fn sample() -> (TempDir, PathBuf) {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        for dir in ["wt", "repo/x", "off/x"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        (tmp, root)
    }

    /// `record.reached_by(pointer, base)`, with every step of its walk.
    fn walk(
        record: &Folder,
        pointer: &Path,
        base: &Path,
        mut also: impl FnMut(Step, &Path) + 'static,
    ) -> (bool, Vec<(Step, PathBuf)>) {
        let steps = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = steps.clone();
        WALKED.set(Some(Box::new(move |step, path| {
            seen.borrow_mut().push((step, path.to_path_buf()));
            also(step, path);
        })));
        let reached = record.reached_by(pointer, base);
        WALKED.set(None);
        let steps = steps.borrow().clone();
        (reached.unwrap(), steps)
    }

    /// A pointer through a folder off the approved paths (`off/..`) stops
    /// at that folder: it is looked up, never opened, and nothing is looked
    /// up inside it. The same record by its own path is reached.
    #[test]
    fn a_pointer_walk_never_opens_a_folder_off_the_approved_paths() {
        let (_tmp, root) = sample();
        let record = Folder::open(&root.join("repo/x")).unwrap();
        let (base, off) = (root.join("wt"), root.join("off"));
        let (reached, steps) = walk(&record, &off.join("../repo/x"), &base, |_, _| {});
        assert!(!reached);
        assert!(steps.contains(&(Step::Look, off.clone())), "{steps:?}");
        assert!(!steps.contains(&(Step::Open, off.clone())), "{steps:?}");
        assert!(
            !steps
                .iter()
                .any(|(_, path)| path.starts_with(off.join("..")))
        );

        let (reached, steps) = walk(&record, &root.join("repo/x"), &base, |_, _| {});
        assert!(reached, "{steps:?}");
        assert!(steps.contains(&(Step::Open, root.join("repo/x"))));
    }

    /// An approved folder swapped for another between its lookup and its
    /// open is caught on the opened handle: nothing is looked up inside the
    /// folder swapped in.
    #[test]
    fn a_pointer_walk_stops_at_a_folder_swapped_after_its_lookup() {
        let (_tmp, root) = sample();
        let record = Folder::open(&root.join("repo/x")).unwrap();
        let repo = root.join("repo");
        let swapped = repo.clone();
        let (reached, steps) = walk(
            &record,
            &repo.join("x"),
            &root.join("wt"),
            move |step, path| {
                if (step, path) == (Step::Open, swapped.as_path()) {
                    fs::rename(&swapped, swapped.with_file_name("moved")).unwrap();
                    fs::create_dir_all(swapped.join("x")).unwrap();
                }
            },
        );
        assert!(!reached);
        assert!(!steps.contains(&(Step::Look, repo.join("x"))), "{steps:?}");
    }

    /// A file or folder the app can't open because it holds as many files
    /// as it may is said so, not reported as changed.
    #[test]
    fn too_many_open_files_is_not_a_change() {
        let path = Path::new("/wt/a/b.txt");
        for code in [libc::EMFILE, libc::ENFILE] {
            let e = io::Error::from_raw_os_error(code);
            assert_eq!(
                not_opened(path, &e),
                "/wt/a/b.txt: too many files open; try again"
            );
        }
        let gone = io::Error::from_raw_os_error(libc::ENOENT);
        assert_eq!(not_opened(path, &gone), changed(path));
    }
}
