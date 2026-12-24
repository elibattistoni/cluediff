//! A worktree's files, read through folder handles.
//!
//! An agent may run while ClueDiff reads its worktree, and can swap a folder
//! for a symlink (and back) between two steps. Opening a file by its full
//! path follows such a symlink anywhere on the disk. So ClueDiff opens the
//! worktree folder once, and every folder and file below it relative to a
//! folder it already holds open, without following a link: a part that is a
//! symlink at that moment fails instead of being followed, and a folder
//! moved after it was opened still only lists what it holds.
//!
//! - Unix: `openat` with `O_NOFOLLOW`. Nothing is opened that could block
//!   (`O_NONBLOCK`: a FIFO opens at once, and is then refused for not being a
//!   regular file).
//! - Windows (no such calls in std): `NtCreateFile` with the folder as its
//!   root, `FILE_OPEN_REPARSE_POINT` and `OBJ_DONT_REPARSE`, so a symlink,
//!   junction or mount point opens as itself, never what it points to, and is
//!   then refused for not being a folder or file. Other reparse points (e.g.
//!   OneDrive's cloud files) don't lead elsewhere and are read as they are.
//!   Every handle lets others read, write, rename and delete the entry, so the
//!   agent is never blocked.
//!
//! A hard link is no symlink: a file of the worktree can be another name
//! for a file outside it, which no open can tell apart. So a file with
//! more than one name is never read (see [`Stat::links`]): the comparison
//! leaves it out and the page names it.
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
    /// with exactly one is read.
    pub(super) links: u64,
    id: FileId,
    /// When the entry itself last changed (`ctime`: seconds, nanoseconds):
    /// the system sets it whenever one of its names is added or removed, and
    /// no call lets a program choose it.
    #[cfg(unix)]
    changed: (i64, i64),
}

impl Stat {
    /// True when both describe the same file.
    pub(super) fn same_file(&self, other: &Stat) -> bool {
        self.id == other.id
    }

    /// For a file opened by a name and read from its handle (`self`), then
    /// looked up by that name again (`named`): true when the name was the
    /// file's only one at the moment of the lookup. The count alone doesn't
    /// say whose name it counts: once an agent removes the looked-up name, a
    /// file outside has one name too. But both reads found one name, and
    /// adding or removing a name changes the file's change time: the same
    /// time means none came or went between them, and the lookup, which
    /// found this very file, was between them.
    ///
    /// That holds where each read gives the count and the time of one moment
    /// and every change moves the time (so the clock isn't set back right
    /// then). Elsewhere it only makes the race much harder to win: Linux
    /// doesn't promise the first (`stat(2)`), and some file systems move the
    /// time in steps (see docs/architecture.md).
    #[cfg(unix)]
    fn only_name(&self, named: &Stat) -> bool {
        self.links == 1
            && named.links == 1
            && self.same_file(named)
            && self.changed == named.changed
    }

    /// What the opened `file` is, read from its handle: what was opened,
    /// not what its name leads to now.
    pub(super) fn of_opened(file: &File) -> io::Result<Stat> {
        sys::stat_file(file)
    }
}

/// Which file an entry is: a file opened later must be the same one.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileId {
    dev: u64,
    ino: u64,
}

/// Which file an entry is on Windows: the volume's serial number and the
/// file's id on it (128 bits: ReFS ids don't fit in 64). `legacy` marks
/// the 64-bit ids of a file system without the 128-bit query (FAT), so the
/// two kinds never compare equal.
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileId {
    volume: u64,
    file: [u8; 16],
    legacy: bool,
}

/// A folder as [`Folder::reached_by`] tells folders apart: its disk and
/// file id, and on Linux the id of the mount it is reached through
/// (`None` elsewhere, and before Linux 5.8). A bind mount shares its
/// folder's disk and file id but can show other mounts below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    id: FileId,
    mount: Option<u64>,
}

/// An open folder: a descriptor on Unix, a handle on Windows.
#[cfg(unix)]
type Handle = std::os::fd::OwnedFd;
#[cfg(windows)]
type Handle = std::os::windows::io::OwnedHandle;

/// The message for a file that was swapped or changed between the moment
/// it was listed and the moment it was read.
pub(super) fn changed(path: &Path) -> String {
    format!("{} changed while being read; try again", path.display())
}

/// The message for the file or folder at `path` that couldn't be opened
/// (`e`): the app has as many files open as it may, or else [`changed`].
fn not_opened(path: &Path, e: &io::Error) -> String {
    #[cfg(unix)]
    let too_many = matches!(e.raw_os_error(), Some(libc::EMFILE | libc::ENFILE));
    #[cfg(windows)]
    let too_many =
        e.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_TOO_MANY_OPEN_FILES as i32);
    if too_many {
        return format!("{}: too many files open; try again", path.display());
    }
    changed(path)
}

/// One worktree, opened once (see the module comment). Each lookup, listing
/// and open fails once the current request's deadline has passed (see
/// [`super::request`]), so a long walk or hash stops in time; long reads
/// stop too ([`OpenWorktree::blob_id`]).
pub(super) struct OpenWorktree {
    root: PathBuf,
    fd: Handle,
    /// The folders below the root opened last, outermost first, by name:
    /// files are read in path order, so most need no new open. Holds as
    /// many handles as the deepest path has parts.
    open: Vec<(OsString, Handle)>,
}

impl OpenWorktree {
    /// Opens the worktree folder `root` (canonical, so free of links when it
    /// was checked) one part at a time from the top of its disk, each part
    /// relative to the one above and without following a link: a folder
    /// above the worktree that an agent swaps for a link since fails instead
    /// of leading elsewhere (`sys::open_worktree`).
    pub(super) fn open(root: &Path) -> Result<Self, String> {
        let fail = |e: io::Error| format!("can't open worktree {}: {e}", root.display());
        Ok(Self {
            root: root.to_path_buf(),
            fd: sys::open_worktree(root).map_err(fail)?,
            open: Vec::new(),
        })
    }

    /// The same worktree, for another thread: a copy of the handle this one
    /// opened (`dup`, `DuplicateHandle`), never a new open by path, which
    /// could now lead elsewhere. Its folders below the root are opened again
    /// as needed.
    pub(super) fn try_clone(&self) -> Result<Self, String> {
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

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// The names in folder `dir` (`""` for the worktree itself), without
    /// `.` and `..`; `None` when some part of `dir` isn't a folder (missing,
    /// a file, or a symlink). A folder that can't be listed completely is an
    /// error: its files may still be readable by name.
    pub(super) fn list(&mut self, dir: &Path) -> Result<Option<HashSet<OsString>>, String> {
        Ok(self
            .list_at_most(dir, usize::MAX)?
            .map(|names| names.unwrap_or_default().into_iter().collect()))
    }

    /// [`Self::list`], reading no more than `at_most` names: `Some(None)`
    /// as soon as the folder holds more.
    pub(super) fn list_at_most(
        &mut self,
        dir: &Path,
        at_most: usize,
    ) -> Result<Option<Option<Vec<OsString>>>, String> {
        super::request::check()?;
        let shown = self.root.join(dir);
        let cant = |e: io::Error| format!("can't list folder {}: {e}", shown.display());
        let Some(folder) = self.folder(dir).map_err(cant)? else {
            return Ok(None);
        };
        sys::list(folder, at_most).map(Some).map_err(cant)
    }

    /// Folder `dir` (`""` for the worktree itself), held open; `None` as for
    /// [`Self::list`]. A listing of `dir` right after reads this same handle.
    #[cfg(target_os = "linux")]
    pub(super) fn handle(
        &mut self,
        dir: &Path,
    ) -> Result<Option<std::os::fd::BorrowedFd<'_>>, String> {
        use std::os::fd::AsFd;
        super::request::check()?;
        let shown = self.root.join(dir);
        let folder = self
            .folder(dir)
            .map_err(|e| format!("can't open folder {}: {e}", shown.display()))?;
        Ok(folder.map(|fd| fd.as_fd()))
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
        let Some(folder) = self.folder(dir).map_err(fail)? else {
            return Ok(None);
        };
        match sys::stat_at(folder, name) {
            Ok(stat) => Ok(Some(stat)),
            Err(e) if is_gone(&e) => Ok(None),
            Err(e) => Err(fail(e)),
        }
    }

    /// The target of the symlink at `path`, only if it is still the
    /// symlink `checked` describes (with one name) after it was read; else a
    /// "changed" error. On Unix the name is resolved twice, so an agent that
    /// swaps it for another symlink and back in between can still win (see
    /// docs/known-limits.md); one swap is caught. On Windows the target
    /// is read from a handle that is checked to be that very link first.
    pub(super) fn read_link(&mut self, path: &Path, checked: &Stat) -> Result<PathBuf, String> {
        super::request::check()?;
        let target = self.read_link_once(path, checked)?;
        let again = self.stat(path)?;
        let same = again.is_some_and(|now| {
            now.kind == Kind::Symlink && now.links == 1 && now.same_file(checked)
        });
        if checked.kind != Kind::Symlink || checked.links != 1 || !same {
            return Err(changed(&self.root.join(path)));
        }
        Ok(target)
    }

    fn read_link_once(&mut self, path: &Path, checked: &Stat) -> Result<PathBuf, String> {
        let shown = self.root.join(path);
        let fail = |e: io::Error| format!("{}: {e}", shown.display());
        let (dir, name) = split(path).ok_or_else(|| fail(io::ErrorKind::NotFound.into()))?;
        let folder = self
            .folder(dir)
            .map_err(fail)?
            .ok_or_else(|| fail(io::ErrorKind::NotFound.into()))?;
        match sys::read_link_at(folder, name, checked) {
            Ok(Some(target)) => Ok(PathBuf::from(target)),
            Ok(None) => Err(changed(&shown)),
            Err(e) => Err(fail(e)),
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
        let folder = match self.folder(dir) {
            Ok(Some(folder)) => folder,
            Ok(None) => return Err(changed()),
            Err(e) => return Err(not_opened(&shown, &e)),
        };
        let file = sys::open_file_at(folder, name).map_err(|e| not_opened(&shown, &e))?;
        // Checked on the handle itself: what was opened, not what the name
        // leads to now.
        let opened = sys::stat_file(&file).map_err(|_| changed())?;
        if opened.kind != Kind::File
            || !opened.same_file(checked)
            || opened.links != 1
            || checked.kind != Kind::File
            || checked.links != 1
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
    fn folder(&mut self, dir: &Path) -> io::Result<Option<&Handle>> {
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
}

/// How often [`Folder::open_file`] opens a file that keeps being replaced or
/// changed before it gives up.
#[cfg(unix)]
const OPEN_TRIES: usize = 10;

#[cfg(test)]
thread_local! {
    /// Tests: called on this thread with the path of each file
    /// [`Folder::open_file`] opened, just before it reads what it opened, so
    /// a test can remove or replace the name in between.
    #[allow(clippy::type_complexity)]
    pub(crate) static AFTER_OPEN: std::cell::RefCell<Option<Box<dyn FnMut(&Path)>>> =
        const { std::cell::RefCell::new(None) };
}

/// A folder held open, for work relative to it: each name in it is looked
/// up at the moment it is used, without following a link, so a part
/// swapped for a link fails instead of leading elsewhere, and a folder
/// moved after it was opened still only reaches what it holds. Unix:
/// `openat` with `O_NOFOLLOW`; Windows: `NtCreateFile` relative to the
/// handle, a link opened as itself and refused (see the module comment).
/// Used for every git metadata folder ClueDiff reads (see `MetaFolder` in
/// `view.rs`), and on Unix also for the object store it links and for a
/// submodule's git folder (see `submodule.rs`).
pub(super) struct Folder {
    path: PathBuf,
    fd: Handle,
}

impl Folder {
    /// Opens the folder at the absolute path `path` one part at a time from
    /// the top of its disk, each part relative to the one above and following
    /// no link on the way: for a path found free of them (canonical), a part
    /// swapped for one since fails instead of leading elsewhere. The handles
    /// need only search permission, as a path does, so the folder they give
    /// is for looking up names in it (e.g. with [`Folder::folder`]), not for
    /// listing it. The top of the disk itself opens too.
    ///
    /// Unix: from `/`, `x` permission. Windows: from the root folder of its
    /// volume (`\\?\C:\`, `\\?\UNC\server\share\`), with traverse,
    /// read-attributes and synchronize rights, a symlink, junction or mount
    /// point opened as itself and refused.
    pub(super) fn open_without_links(path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        return Self::walk(path, drop);
        #[cfg(windows)]
        Ok(Self {
            path: path.to_path_buf(),
            fd: sys::open_for_lookups(path).map_err(|e| with_path(path, e))?,
        })
    }

    /// Opens the folder at the absolute path `path` for reading what it
    /// holds, the folders above it for lookups only, each part without
    /// following a link (see [`Folder::open_without_links`]). On Windows a
    /// volume's root folder (`\\?\E:\`) opens too: a repository can sit
    /// there (a USB drive, a mounted disk image).
    pub(super) fn open_for_reading(path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(with_path(path, io::ErrorKind::InvalidInput.into()));
            };
            Self::open_without_links(parent)?.folder(name)
        }
        #[cfg(windows)]
        Ok(Self {
            path: path.to_path_buf(),
            fd: sys::open_worktree(path).map_err(|e| with_path(path, e))?,
        })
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

    /// The entry `name`, opened for reading without following a symlink or
    /// waiting on a FIFO, and what it is, read from the handle: check that it
    /// is a regular file with one name.
    ///
    /// Unix: that one name is then `name` in this folder, not another one
    /// outside it whose link here was removed after the open (see
    /// [`Stat::only_name`]). A file replaced or changed meanwhile (git
    /// renames a new one into place, which leaves the opened one no name) is
    /// opened again, a few times, until the current request's deadline.
    pub(super) fn open_file(&self, name: &std::ffi::OsStr) -> io::Result<(File, Stat)> {
        #[cfg(unix)]
        {
            let path = self.path.join(name);
            let in_time =
                || super::request::check().map_err(|e| io::Error::new(io::ErrorKind::TimedOut, e));
            for _ in 0..OPEN_TRIES {
                let (file, opened) = self.open_once(name)?;
                if opened.kind != Kind::File || opened.links > 1 {
                    return Ok((file, opened));
                }
                in_time()?;
                let named = sys::stat_at(&self.fd, name);
                in_time()?;
                match named {
                    Ok(named) if opened.only_name(&named) => return Ok((file, opened)),
                    // Gone: the next open says so, or finds a new file.
                    Err(e) if !is_gone(&e) => return Err(with_path(&path, e)),
                    _ => {}
                }
            }
            Err(io::Error::other(changed(&path)))
        }
        #[cfg(windows)]
        self.open_once(name)
    }

    /// The entry `name`, opened, and what it is. Only a failed open can say
    /// `NotFound`, which callers take as no such file: an opened file that
    /// can't be read (Windows: its name was marked for deletion since) is
    /// another error.
    fn open_once(&self, name: &std::ffi::OsStr) -> io::Result<(File, Stat)> {
        let fail = |e| with_path(&self.path.join(name), e);
        let file = sys::open_file_at(&self.fd, name).map_err(fail)?;
        #[cfg(test)]
        AFTER_OPEN.with_borrow_mut(|hook| {
            if let Some(hook) = hook {
                hook(&self.path.join(name));
            }
        });
        #[cfg(all(test, unix))]
        super::view::watch::opened(&file.metadata()?);
        let stat = Stat::of_opened(&file).map_err(|e| io::Error::other(fail(e)))?;
        Ok((file, stat))
    }

    /// True when both handles are the same folder (disk and file id).
    pub(super) fn same_as(&self, other: &Folder) -> io::Result<bool> {
        Ok(self.id()? == other.id()?)
    }

    fn id(&self) -> io::Result<FileId> {
        #[cfg(unix)]
        {
            let file = File::from(self.fd.try_clone()?);
            Ok(FileId::of(&file.metadata()?))
        }
        #[cfg(windows)]
        sys::folder_id(&self.fd)
    }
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

    /// [`Folder::open_without_links`], handing `each` every folder above the
    /// last one, `/` included, once the folder below it is open.
    fn walk(path: &Path, mut each: impl FnMut(Self)) -> io::Result<Self> {
        let refused = || with_path(path, io::ErrorKind::InvalidInput.into());
        let mut parts = path.components();
        if parts.next() != Some(Component::RootDir) {
            return Err(refused());
        }
        let mut folder = Self::open(Path::new("/"))?;
        for part in parts {
            let Component::Normal(name) = part else {
                return Err(refused());
            };
            let path = folder.path.join(name);
            let fd = sys::search_folder_at(&folder.fd, name).map_err(|e| with_path(&path, e))?;
            each(std::mem::replace(&mut folder, Self { path, fd }));
        }
        Ok(folder)
    }

    /// `/`, then each folder below it down to the absolute path `path`, all
    /// held open, each opened as [`Folder::open_without_links`] opens them.
    fn chain(path: &Path) -> io::Result<Vec<Self>> {
        let mut chain = Vec::new();
        let last = Self::walk(path, |folder| chain.push(folder))?;
        chain.push(last);
        Ok(chain)
    }

    /// Creates the folder `name` inside this one (mode 0700) and opens it.
    pub(super) fn create_folder(&self, name: &std::ffi::OsStr) -> io::Result<Self> {
        let path = self.path.join(name);
        sys::create_folder_at(&self.fd, name).map_err(|e| with_path(&path, e))?;
        self.folder(name)
    }

    /// The regular file `name` in this folder, opened without following a
    /// symlink or waiting on a FIFO. Anything else is an error, and so is a
    /// file with more than one name (it can be another name for a file
    /// outside the folder).
    pub(super) fn open_regular_file(&self, name: &std::ffi::OsStr) -> io::Result<File> {
        let (file, stat) = self.open_file(name)?;
        if stat.kind != Kind::File || stat.links != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{}: not a regular file with one name",
                    self.path.join(name).display()
                ),
            ));
        }
        Ok(file)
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

#[cfg(windows)]
impl Folder {
    /// The root folder of the volume the absolute path `path` is on
    /// (`\\?\C:\`, `\\?\UNC\server\share\`), then each folder below it down
    /// to `path`, all held open, each opened as
    /// [`Folder::open_without_links`] opens them.
    fn chain(path: &Path) -> io::Result<Vec<Self>> {
        let (volume, names) = sys::volume_and_names(path).map_err(|e| with_path(path, e))?;
        let fd = sys::open_volume(&volume).map_err(|e| with_path(&volume, e))?;
        let mut chain = vec![Self { path: volume, fd }];
        for name in names {
            let above = chain.last().expect("the volume's root folder");
            let path = above.path.join(name);
            let fd = sys::search_folder_at(&above.fd, name).map_err(|e| with_path(&path, e))?;
            chain.push(Self { path, fd });
        }
        Ok(chain)
    }
}

impl Folder {
    /// Where this folder is, as [`Folder::reached_by`] compares folders.
    fn place(&self) -> io::Result<Place> {
        #[cfg(target_os = "linux")]
        let mount = sys::mount_id(&self.fd).map_err(|e| with_path(&self.path, e))?;
        #[cfg(not(target_os = "linux"))]
        let mount = None;
        Ok(Place {
            id: self.id()?,
            mount,
        })
    }

    /// What `name` in this folder is and where, looked up without following
    /// a link (Linux: nor mounting an automount): the raw error, for
    /// [`Folder::reached_by`] to sort.
    fn look_up(&self, name: &std::ffi::OsStr) -> io::Result<(Kind, Place)> {
        #[cfg(target_os = "linux")]
        {
            let (kind, id, mount) = sys::look_up_at(&self.fd, name)?;
            Ok((kind, Place { id, mount }))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let found = sys::stat_at(&self.fd, name)?;
            Ok((
                found.kind,
                Place {
                    id: found.id,
                    mount: None,
                },
            ))
        }
    }

    /// True when the absolute path `path`, which an agent may have written
    /// (a worktree's `gitdir:`, a `commondir`), leads to this folder; false
    /// when it leads elsewhere or can't be followed as below. Nothing at
    /// `path` is opened but for its attributes, and no link on it is
    /// followed (a symlink; on Windows also a junction or mount point).
    ///
    /// The walk stays on the approved paths: the canonical folder `base` the
    /// pointer is relative to (the worktree, or the folder holding
    /// `commondir`), this folder (opened at its canonical path), and the
    /// folders above each, up to the top of their disk (`/`; on Windows the
    /// volume's root folder), all opened first, for lookups only (see
    /// [`Folder::open_without_links`]), and held open. Each part is looked
    /// up in the approved folder walked so far, without following a link
    /// (Unix: `fstatat`, on Linux `statx`, not following a symlink; Windows:
    /// opened as itself for its attributes), and must be a folder that is
    /// one of the approved folders, by disk and file id and on Linux also
    /// by mount (a bind mount of a folder shares its ids but can show other
    /// mounts below it): the walk goes on in that approved folder's own
    /// handle, so no part is ever opened to go on, and one swapped since
    /// its lookup is never opened. It stops (false) at the first part off
    /// them: a link anywhere, even one leading to this very folder (git
    /// would follow it; ClueDiff refuses), or a folder off the approved
    /// paths, which is never opened nor looked into, where that alone can
    /// have effects (an automount such as `/net/<host>/…` mounts a share, a
    /// hung network mount blocks the check). The lookup itself can still
    /// mount a trigger an administrator set up right inside an approved
    /// folder (a macOS direct automount map entry); Linux asks it not to.
    /// Parts are compared by id, not by name, so a name that differs only
    /// in case on a case-insensitive disk still matches. A part is never
    /// matched to the top of the disk: the walk only starts there or
    /// returns there by `..` (on Windows, where FAT gives a volume's root
    /// folder no id, `0`, never compared by id at all).
    ///
    /// `.` is skipped, and `..` goes back to the folder walked before (at
    /// the top of the disk it stays there). On Unix only when the system's
    /// own parent of the folder reached, looked up as `..` in its held
    /// handle (`..` is never a link, and the lookup needs search permission
    /// in it, as git's needs), is that folder: so where the system takes
    /// `..` and where the walk goes back always agree, and a pointer where
    /// they would differ means false (a macOS firmlink reached by its
    /// `/System/Volumes/Data` spelling, an HFS+ folder hard link). Windows
    /// takes `..` by its text, as Windows itself does; the part before it
    /// was checked to be a real folder (git resolves a junction there
    /// first, which is refused here). Taking `..` by its text from any part
    /// would not do: `a/link/..` is `a` as text but the link target's
    /// parent for git. Relative pointers (`gitdir:
    /// ../repo/.git/worktrees/x`, as `worktree.useRelativePaths` writes it)
    /// keep working: joined to their base without dropping any part (see
    /// `walked_pointer` in `view.rs`), each part before a `..` is checked
    /// too.
    ///
    /// Git writes these pointers from the real paths, which always stay on
    /// the approved ones, unless it was given another spelling of the same
    /// folder as an explicit `--git-dir` (macOS: `/System/Volumes/Data/…`):
    /// that one is refused (see docs/known-limits.md). Before Linux
    /// 5.8 the system doesn't give a mount id: two mounts of one folder
    /// (bind mounts) are then told apart by nothing, so the walk can go on
    /// in the other one. That can read a name through the other mount,
    /// which differs only where other mounts sit below one of them, and it
    /// can refuse a valid `..` when the two mounts sit in different folders
    /// (the system's parent then isn't the folder walked before).
    ///
    /// Windows: the pointer's volume must be this folder's, by name (`C:`
    /// is `\\?\C:`; a share's server and name ignore case), before anything
    /// is opened: another drive letter, even one mapped to the same share
    /// or made with `subst`, means false, and its root is never opened (a
    /// mapped drive would connect to its server). Only the approved folders
    /// on that volume take part (`base`'s too when it is on it). A name
    /// Windows would read differently from the system's own lookup (a short
    /// `8.3` name of another entry, trailing dots or spaces, `a:b` naming a
    /// stream) isn't found, so false.
    pub(super) fn reached_by(&self, path: &Path, base: &Path) -> io::Result<bool> {
        let mut parts = path.components();
        // Whether an approved path is on the pointer's volume, by name.
        #[cfg(unix)]
        let on_volume = {
            if parts.next() != Some(Component::RootDir) {
                return Ok(false);
            }
            |_: &Path| true
        };
        #[cfg(windows)]
        let on_volume = {
            let (Some(Component::Prefix(prefix)), Some(Component::RootDir)) =
                (parts.next(), parts.next())
            else {
                return Ok(false);
            };
            move |path: &Path| same_volume(prefix.kind(), path)
        };
        // This folder must be on the pointer's volume.
        if !on_volume(&self.path) {
            return Ok(false);
        }
        // Only the approved folders on the pointer's volume: a folder of the
        // other approved path's volume never matches, even with the same ids
        // (a cloned disk keeps its volume serial).
        let mut top = None;
        let mut approved = Vec::new();
        for path in [base, self.path.as_path()] {
            if !on_volume(path) {
                continue;
            }
            let mut chain = Self::chain(path)?.into_iter();
            top = top.or(chain.next());
            for folder in chain {
                approved.push((folder.place()?, folder));
            }
        }
        let top = top.expect("this folder's own volume");
        // `None`: this folder is the top of its disk.
        let target = if is_top(&self.path) {
            None
        } else {
            Some(self.place()?)
        };
        // Unix: where the top of the disk is, for a `..` back to it.
        #[cfg(unix)]
        let top_place = top.place()?;
        // The folders walked so far, from the top of the disk (no id), as
        // the path spells them and as the approved folder held open.
        let mut folders: Vec<(PathBuf, &Folder, Option<Place>)> =
            vec![(top.path.clone(), &top, None)];
        for part in parts {
            let name = match part {
                Component::CurDir => continue,
                // At the top of the disk, `..` stays there.
                Component::ParentDir if folders.len() == 1 => continue,
                Component::ParentDir => std::ffi::OsStr::new(".."),
                Component::Normal(name) => name,
                Component::RootDir | Component::Prefix(_) => return Ok(false),
            };
            let (above, folder, _) = folders.last().expect("the top of the disk stays");
            // Windows takes `..` by its text: back to the folder walked
            // before.
            #[cfg(windows)]
            if name == ".." {
                folders.pop();
                continue;
            }
            let path = above.join(name);
            // Looked up without following a link (Unix: `..` too, which
            // is never one); nothing is ever opened by its name to go on.
            let found = folder.look_up(name);
            #[cfg(test)]
            walked(&path);
            let (kind, place) = match found {
                Ok(found) => found,
                Err(e) if is_gone(&e) => return Ok(false),
                // Not one plain name (`a:b`, a NUL): never a folder there.
                Err(e) if e.kind() == io::ErrorKind::InvalidInput => return Ok(false),
                Err(e) => return Err(with_path(&path, e)),
            };
            if kind != Kind::Folder {
                return Ok(false);
            }
            // Unix: `..` goes back to the folder walked before only if the
            // system's own parent is that folder.
            #[cfg(unix)]
            if name == ".." {
                let (_, _, before) = folders[folders.len() - 2];
                if place != before.unwrap_or(top_place) {
                    return Ok(false);
                }
                folders.pop();
                continue;
            }
            let Some((place, next)) = approved.iter().find(|(id, _)| *id == place) else {
                return Ok(false);
            };
            folders.push((path, next, Some(*place)));
        }
        let (_, _, reached) = folders.last().expect("the top of the disk stays");
        Ok(match (reached, target) {
            (Some(reached), Some(target)) => *reached == target,
            // Back at the top of this folder's disk, which this folder is.
            (None, None) => true,
            _ => false,
        })
    }
}

/// True when the absolute path `path` is the top of its disk: `/`, or on
/// Windows a volume's root folder (`\\?\C:\`, `\\?\UNC\server\share\`).
fn is_top(path: &Path) -> bool {
    #[cfg(unix)]
    return path.parent().is_none();
    #[cfg(windows)]
    matches!(sys::volume_and_names(path), Ok((_, names)) if names.is_empty())
}

/// Windows: true when `prefix` names the volume whose root folder is at
/// `root`, both spelled as paths spell it: the same drive letter (`C:`,
/// `\\?\C:`), or the same server and share (`\\server\share`,
/// `\\?\UNC\server\share`), ignoring case. Anything else (a device or
/// volume GUID path) is never the same.
#[cfg(windows)]
fn same_volume(prefix: std::path::Prefix<'_>, root: &Path) -> bool {
    use std::path::Prefix::{Disk, UNC, VerbatimDisk, VerbatimUNC};
    let Some(Component::Prefix(other)) = root.components().next() else {
        return false;
    };
    match (prefix, other.kind()) {
        (Disk(a) | VerbatimDisk(a), Disk(b) | VerbatimDisk(b)) => a.eq_ignore_ascii_case(&b),
        (
            UNC(server, share) | VerbatimUNC(server, share),
            UNC(other, its) | VerbatimUNC(other, its),
        ) => server.eq_ignore_ascii_case(other) && share.eq_ignore_ascii_case(its),
        _ => false,
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: called on this thread with each name [`Folder::reached_by`]'s
    /// walk looks up (it opens nothing else), just after its lookup.
    #[allow(clippy::type_complexity)]
    static WALKED: std::cell::RefCell<Option<Box<dyn FnMut(&Path)>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn walked(path: &Path) {
    WALKED.with_borrow_mut(|hook| {
        if let Some(hook) = hook {
            hook(path);
        }
    });
}

/// `e`, with `path` in its message. Its kind is kept, which callers use to
/// tell "nothing there" (`NotFound`) from a failure; the system's code is
/// not. So on Windows, where Rust also calls a share or drive that doesn't
/// answer `NotFound` (`ERROR_BAD_NETPATH`, `ERROR_BAD_NET_NAME`,
/// `ERROR_INVALID_DRIVE`, …), only the codes for a missing entry keep that
/// kind: a share that drops in the middle of a read is an error, never a
/// missing config or ref.
fn with_path(path: &Path, e: io::Error) -> io::Error {
    #[cfg(unix)]
    let kind = e.kind();
    #[cfg(windows)]
    let kind = {
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
        let missing =
            |code: i32| [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].contains(&(code as u32));
        match e.raw_os_error() {
            Some(code) if e.kind() == io::ErrorKind::NotFound && !missing(code) => {
                io::ErrorKind::Other
            }
            _ => e.kind(),
        }
    };
    io::Error::new(kind, format!("{}: {e}", path.display()))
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

/// `path` as its folder and its name; `None` for an empty or unusual path.
fn split(path: &Path) -> Option<(&Path, &std::ffi::OsStr)> {
    match path.components().next_back()? {
        Component::Normal(name) => Some((path.parent().unwrap_or(Path::new("")), name)),
        _ => None,
    }
}

/// Nothing there, or a part of the path isn't a folder (or, opened without
/// following a link, is a symlink or junction): as if the path didn't exist.
fn is_gone(e: &io::Error) -> bool {
    #[cfg(unix)]
    {
        matches!(
            e.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        ) || matches!(
            // A symlink opened with `O_NOFOLLOW` (FreeBSD: `EMLINK`).
            e.raw_os_error(),
            Some(libc::ELOOP | libc::ENOTDIR | libc::EMLINK)
        )
    }
    // Only the codes for these cases: a drive or network share that stops
    // answering (`ERROR_BAD_NETPATH`, which std also calls `NotFound`) is an
    // error, not a folder of deleted files.
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{
            ERROR_DIRECTORY, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_STOPPED_ON_SYMLINK,
        };
        e.raw_os_error().is_some_and(|code| {
            [
                ERROR_FILE_NOT_FOUND,
                ERROR_PATH_NOT_FOUND,
                // Not a folder (`STATUS_NOT_A_DIRECTORY`, `sys::folder_only`).
                ERROR_DIRECTORY,
                // A link opened as itself and refused (`sys::folder_only`).
                ERROR_STOPPED_ON_SYMLINK,
            ]
            .contains(&(code as u32))
        })
    }
}

#[cfg(unix)]
impl FileId {
    fn of(meta: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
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

    /// A folder opened for lookups only: search permission is enough.
    #[cfg(target_os = "macos")]
    const SEARCH: libc::c_int = libc::O_SEARCH | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    #[cfg(target_os = "linux")]
    const SEARCH: libc::c_int =
        libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    const SEARCH: libc::c_int = FOLDER;

    pub(super) fn open_root(path: &Path) -> io::Result<OwnedFd> {
        let path = c_name(path.as_os_str())?;
        // The worktree path is canonical, so none of its parts was a
        // symlink when it was checked. Its last part is the worktree
        // itself, which an agent can swap for a symlink since: refused.
        // SAFETY: a valid C string; the result is checked.
        owned(unsafe { libc::open(path.as_ptr(), FOLDER) })
    }

    /// The folder at the absolute path `path`, opened one part at a time
    /// from `/` without following a symlink: `/` and the folders above it
    /// for lookups only ([`search_folder_at`]: no right to list them is
    /// needed), itself for listing.
    pub(super) fn open_worktree(path: &Path) -> io::Result<OwnedFd> {
        use std::path::Component;
        let mut parts = path.components();
        if parts.next() != Some(Component::RootDir) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let names = parts
            .map(|part| match part {
                Component::Normal(name) => Ok(name),
                _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
            })
            .collect::<io::Result<Vec<_>>>()?;
        let Some((last, above)) = names.split_last() else {
            return open_root(Path::new("/"));
        };
        // SAFETY: a valid C string; the result is checked.
        let mut folder = owned(unsafe { libc::open(c"/".as_ptr(), SEARCH) })?;
        for name in above {
            folder = search_folder_at(&folder, name)?;
        }
        open_folder_at(&folder, last)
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

    /// Linux: what `name` in `parent` is (not followed if a symlink, and
    /// never mounting an automount), its disk and file id, and the id of
    /// the mount it is reached through (`None` before Linux 5.8), all from
    /// one `statx`, so they describe the same entry.
    #[cfg(target_os = "linux")]
    pub(super) fn look_up_at(
        parent: &OwnedFd,
        name: &OsStr,
    ) -> io::Result<(Kind, FileId, Option<u64>)> {
        let name = c_name(name)?;
        let mut st = MaybeUninit::<libc::statx>::uninit();
        // SAFETY: an open descriptor, a valid C string and room for the
        // result, which is only read on success.
        let st = unsafe {
            if libc::statx(
                parent.as_raw_fd(),
                name.as_ptr(),
                libc::AT_SYMLINK_NOFOLLOW | libc::AT_NO_AUTOMOUNT,
                libc::STATX_TYPE | libc::STATX_INO | libc::STATX_MNT_ID,
                st.as_mut_ptr(),
            ) != 0
            {
                return Err(io::Error::last_os_error());
            }
            st.assume_init()
        };
        let basic = libc::STATX_TYPE | libc::STATX_INO;
        if st.stx_mask & basic != basic {
            return Err(io::Error::other("no file type or id from statx"));
        }
        let kind = match libc::mode_t::from(st.stx_mode) & libc::S_IFMT {
            libc::S_IFREG => Kind::File,
            libc::S_IFLNK => Kind::Symlink,
            libc::S_IFDIR => Kind::Folder,
            _ => Kind::Other,
        };
        let id = FileId {
            dev: libc::makedev(st.stx_dev_major, st.stx_dev_minor),
            ino: st.stx_ino,
        };
        let mount = (st.stx_mask & libc::STATX_MNT_ID != 0).then_some(st.stx_mnt_id);
        Ok((kind, id, mount))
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
        Ok(of_stat(&st))
    }

    /// What the open `file` is.
    pub(super) fn stat_file(file: &File) -> io::Result<Stat> {
        let mut st = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: an open descriptor and room for the result, which is only
        // read on success.
        let st = unsafe {
            if libc::fstat(file.as_raw_fd(), st.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error());
            }
            st.assume_init()
        };
        Ok(of_stat(&st))
    }

    #[allow(clippy::unnecessary_cast)] // The field types differ by system.
    fn of_stat(st: &libc::stat) -> Stat {
        let kind = match st.st_mode & libc::S_IFMT {
            libc::S_IFREG => Kind::File,
            libc::S_IFLNK => Kind::Symlink,
            libc::S_IFDIR => Kind::Folder,
            _ => Kind::Other,
        };
        Stat {
            kind,
            len: st.st_size as u64,
            executable: st.st_mode & 0o100 != 0,
            links: st.st_nlink as u64,
            id: FileId {
                dev: st.st_dev as u64,
                ino: st.st_ino as u64,
            },
            changed: (st.st_ctime as i64, st.st_ctime_nsec as i64),
        }
    }

    /// The target of the symlink `name` in `parent`; always `Some`: a
    /// symlink can't be opened here, so [`OpenWorktree::read_link`] checks
    /// it is `expected` by name, after reading.
    pub(super) fn read_link_at(
        parent: &OwnedFd,
        name: &OsStr,
        expected: &Stat,
    ) -> io::Result<Option<OsString>> {
        let _ = expected;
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
                return Ok(Some(OsString::from_vec(buf)));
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

/// The system calls behind [`OpenWorktree`] on Windows, which std lacks
/// (std itself uses the same ones to remove a folder tree safely). Every
/// open is relative to a folder handle, by one plain name, and opens a link
/// as itself (`FILE_OPEN_REPARSE_POINT`, `OBJ_DONT_REPARSE`); what was
/// opened is then checked on its handle.
#[cfg(windows)]
mod sys {
    use super::{FileId, Kind, Stat};
    use std::ffi::{OsStr, OsString};
    use std::fs::File;
    use std::io;
    use std::mem::{MaybeUninit, size_of};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::io::{
        AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle, RawHandle,
    };
    use std::path::{Component, Path, PathBuf};
    use std::ptr;
    use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
    use windows_sys::Wdk::Storage::FileSystem::{
        FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_REPARSE_POINT,
        FILE_SYNCHRONOUS_IO_NONALERT, NtCreateFile, SYMLINK_FLAG_RELATIVE,
    };
    use windows_sys::Win32::Foundation::{
        ERROR_DIRECTORY, ERROR_FILE_NOT_FOUND, ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER,
        ERROR_NO_MORE_FILES, ERROR_NOT_SUPPORTED, ERROR_STOPPED_ON_SYMLINK, INVALID_HANDLE_VALUE,
        NTSTATUS, OBJ_DONT_REPARSE, RtlNtStatusToDosError, STATUS_DELETE_PENDING,
        STATUS_REPARSE_POINT_ENCOUNTERED, UNICODE_STRING,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_FULL_DIR_INFO, FILE_ID_INFO, FILE_INFO_BY_HANDLE_CLASS,
        FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_DELETE,
        FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO, FILE_TRAVERSE,
        FileAttributeTagInfo, FileFullDirectoryInfo, FileFullDirectoryRestartInfo, FileIdInfo,
        FileStandardInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        GetFinalPathNameByHandleW, GetFullPathNameW, MAXIMUM_REPARSE_DATA_BUFFER_SIZE,
        OPEN_EXISTING, SYNCHRONIZE, VOLUME_NAME_NONE,
    };
    use windows_sys::Win32::System::IO::{DeviceIoControl, IO_STATUS_BLOCK};
    use windows_sys::Win32::System::Ioctl::FSCTL_GET_REPARSE_POINT;
    use windows_sys::Win32::System::SystemServices::{
        IO_REPARSE_TAG_AF_UNIX, IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK,
    };

    /// Others may still read, write, rename and delete what ClueDiff holds
    /// open: the agent is never blocked, and a folder renamed while open
    /// still lists only what it holds (as on Unix).
    const SHARE_ALL: FILE_SHARE_MODE = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

    /// Rights on a folder: list it, look up names in it, read what it is.
    const FOLDER_ACCESS: u32 =
        FILE_LIST_DIRECTORY | FILE_TRAVERSE | FILE_READ_ATTRIBUTES | SYNCHRONIZE;

    /// Rights on a folder above the worktree: look up names in it, read what
    /// it is (no listing: its owner may not allow that).
    const ABOVE_ACCESS: u32 = FILE_TRAVERSE | FILE_READ_ATTRIBUTES | SYNCHRONIZE;

    /// The bit of a reparse tag that marks a link to another name (symlink,
    /// junction, mount point): `IsReparseTagNameSurrogate`, as std's
    /// `is_symlink` reads it.
    const NAME_SURROGATE: u32 = 0x2000_0000;

    fn last_error() -> io::Error {
        io::Error::last_os_error()
    }

    fn not_found() -> io::Error {
        io::Error::from_raw_os_error(ERROR_FILE_NOT_FOUND as i32)
    }

    fn refused_link() -> io::Error {
        io::Error::from_raw_os_error(ERROR_STOPPED_ON_SYMLINK as i32)
    }

    /// An `NTSTATUS` as the Win32 error it stands for. A link met while
    /// opening (`OBJ_DONT_REPARSE`) is a refused link; a file being deleted
    /// is gone.
    fn nt_error(status: NTSTATUS) -> io::Error {
        match status {
            STATUS_REPARSE_POINT_ENCOUNTERED => refused_link(),
            STATUS_DELETE_PENDING => not_found(),
            // SAFETY: a plain conversion of a status code.
            _ => io::Error::from_raw_os_error(unsafe { RtlNtStatusToDosError(status) } as i32),
        }
    }

    /// `name` as UTF-16, only if it is one plain name: not empty, `.` or
    /// `..`, without a separator, and without `:`, which would name a stream
    /// of the file (`a:b`) instead of the file.
    fn plain_name(name: &OsStr) -> io::Result<Vec<u16>> {
        let wide: Vec<u16> = name.encode_wide().collect();
        let dot = u16::from(b'.');
        let plain = !wide.is_empty()
            && wide != [dot]
            && wide != [dot, dot]
            && !wide.iter().any(|&c| {
                c == 0 || c == u16::from(b'\\') || c == u16::from(b'/') || c == u16::from(b':')
            });
        if !plain {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(wide)
    }

    /// Opens `name` in the folder `parent` with `access`, as itself if it is a
    /// link (`FILE_OPEN_REPARSE_POINT`), failing if a link would be followed
    /// on the way (`OBJ_DONT_REPARSE`, Windows 10 1607 and later).
    fn open_at(
        parent: &OwnedHandle,
        name: &OsStr,
        access: u32,
        options: u32,
    ) -> io::Result<OwnedHandle> {
        let mut wide = plain_name(name)?;
        let bytes = u16::try_from(wide.len() * 2)
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let name = UNICODE_STRING {
            Length: bytes,
            MaximumLength: bytes,
            Buffer: wide.as_mut_ptr(),
        };
        let object = OBJECT_ATTRIBUTES {
            Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: parent.as_raw_handle(),
            ObjectName: &name,
            Attributes: OBJ_DONT_REPARSE,
            SecurityDescriptor: ptr::null(),
            SecurityQualityOfService: ptr::null(),
        };
        let mut handle: RawHandle = ptr::null_mut();
        // SAFETY: all zeroes is a valid status block; it is only written.
        let mut status_block: IO_STATUS_BLOCK = unsafe { std::mem::zeroed() };
        // SAFETY: `object` points to a name and an open folder handle that
        // outlive the call; the new handle is only used on success.
        let status = unsafe {
            NtCreateFile(
                &mut handle,
                access,
                &object,
                &mut status_block,
                ptr::null(),
                0,
                SHARE_ALL,
                FILE_OPEN,
                options | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
                ptr::null(),
                0,
            )
        };
        if status < 0 {
            return Err(nt_error(status));
        }
        // SAFETY: a new handle that nothing else owns.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        if short_name_shaped(&wide) && !long_name_is(handle.as_handle(), &wide)? {
            // Opened through another entry's 8.3 short name: the entry
            // named so is gone.
            return Err(not_found());
        }
        Ok(handle)
    }

    /// True when `name` can be a short name Windows made for another entry
    /// (`ABCDEF~1.TXT` for `abcdefgh.txt`), which a lookup by name also
    /// finds: an 8.3 shape (at most 8 characters, then at most a dot and 3)
    /// with a `~`, which every short name Windows makes holds. Setting one
    /// without it needs admin rights (`SetFileShortNameW`), and an agent
    /// with those can read any file itself.
    pub(super) fn short_name_shaped(name: &[u16]) -> bool {
        let dot = u16::from(b'.');
        if !name.contains(&u16::from(b'~')) {
            return false;
        }
        let (base, ext) = match name.iter().position(|&c| c == dot) {
            Some(at) => (&name[..at], &name[at + 1..]),
            None => (name, &[][..]),
        };
        (1..=8).contains(&base.len()) && ext.len() <= 3 && !ext.contains(&dot)
    }

    /// True when the long name of the entry `handle` opened is exactly
    /// `name` (as normalized by the system, `FILE_NAME_NORMALIZED`).
    fn long_name_is(handle: BorrowedHandle<'_>, name: &[u16]) -> io::Result<bool> {
        let mut buffer = vec![0u16; 1024];
        loop {
            // SAFETY: an open handle and a buffer of that many UTF-16 units.
            let len = unsafe {
                GetFinalPathNameByHandleW(
                    handle.as_raw_handle(),
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    VOLUME_NAME_NONE,
                )
            } as usize;
            if len == 0 {
                return Err(last_error());
            }
            if len < buffer.len() {
                let path = &buffer[..len];
                let sep = u16::from(b'\\');
                let last = path.rsplit(|&c| c == sep).next().unwrap_or(path);
                return Ok(last == name);
            }
            // Too small: `len` is the room needed.
            buffer.resize(len + 1, 0);
        }
    }

    /// `handle`, only if it is a folder, not a link (a link opened as itself
    /// is refused with `ERROR_STOPPED_ON_SYMLINK`, which `is_gone` takes as
    /// nothing there).
    fn folder_only(handle: OwnedHandle) -> io::Result<OwnedHandle> {
        // SAFETY: the struct with the class that fills it.
        let tag =
            unsafe { info::<FILE_ATTRIBUTE_TAG_INFO>(handle.as_handle(), FileAttributeTagInfo)? };
        if tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            && tag.ReparseTag & NAME_SURROGATE != 0
        {
            return Err(refused_link());
        }
        if tag.FileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
            return Err(io::Error::from_raw_os_error(ERROR_DIRECTORY as i32));
        }
        Ok(handle)
    }

    /// The folder at `path` with `access`: see [`open_worktree`].
    fn open_root(path: &Path, access: u32) -> io::Result<OwnedHandle> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        if wide[..wide.len() - 1].contains(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // The parts above the last are followed: see `open_worktree`. The
        // last is opened as itself, and refused if it is a link.
        // SAFETY: a NUL-terminated UTF-16 path; the result is checked.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                access,
                SHARE_ALL,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(last_error());
        }
        // SAFETY: a new handle that nothing else owns.
        folder_only(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    /// The folder at the absolute path `path`, opened one part at a time
    /// from the root folder of its volume (`\\?\C:\`,
    /// `\\?\UNC\server\share\`), each relative to the one above and
    /// never following a link: the folders above it for lookups only, itself
    /// for listing.
    pub(super) fn open_worktree(path: &Path) -> io::Result<OwnedHandle> {
        let (volume, names) = volume_and_names(path)?;
        let Some((last, above)) = names.split_last() else {
            return open_root(&volume, FOLDER_ACCESS);
        };
        open_folder_at(&walk(&volume, above)?, last)
    }

    /// The folder at the absolute path `path`, opened as [`open_worktree`]
    /// opens the folders above a worktree: one part at a time from the root
    /// folder of its volume, never following a link, for lookups only (no
    /// listing). The volume's root folder opens too.
    pub(super) fn open_for_lookups(path: &Path) -> io::Result<OwnedHandle> {
        let (volume, names) = volume_and_names(path)?;
        walk(&volume, &names)
    }

    /// `path` as the root folder of its volume and the names below it; an
    /// error for a path that isn't absolute or holds `.` or `..`.
    pub(super) fn volume_and_names(path: &Path) -> io::Result<(PathBuf, Vec<&OsStr>)> {
        let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
        let mut parts = path.components();
        let Some(Component::Prefix(prefix)) = parts.next() else {
            return Err(invalid());
        };
        if parts.next() != Some(Component::RootDir) {
            return Err(invalid());
        }
        let mut volume = PathBuf::from(prefix.as_os_str());
        volume.push(Component::RootDir);
        let names = parts
            .map(|part| match part {
                Component::Normal(name) => Ok(name),
                _ => Err(invalid()),
            })
            .collect::<io::Result<Vec<_>>>()?;
        Ok((volume, names))
    }

    /// The folder `names` lead to from the root folder `volume`, each opened
    /// relative to the one before for lookups only, never following a link.
    fn walk(volume: &Path, names: &[&OsStr]) -> io::Result<OwnedHandle> {
        let mut folder = open_volume(volume)?;
        for name in names {
            folder = search_folder_at(&folder, name)?;
        }
        Ok(folder)
    }

    /// The root folder `volume` (`\\?\C:\`, `\\?\UNC\server\share\`), for
    /// lookups only: no right to list it is needed, only to look in it.
    pub(super) fn open_volume(volume: &Path) -> io::Result<OwnedHandle> {
        open_root(volume, ABOVE_ACCESS)
    }

    /// The folder `name` in `parent`, for lookups only (no listing), never
    /// following a link: one there is opened as itself and refused.
    pub(super) fn search_folder_at(parent: &OwnedHandle, name: &OsStr) -> io::Result<OwnedHandle> {
        open_at(parent, name, ABOVE_ACCESS, FILE_DIRECTORY_FILE).and_then(folder_only)
    }

    /// The volume serial number and file id of the open `folder`.
    pub(super) fn folder_id(folder: &OwnedHandle) -> io::Result<FileId> {
        file_id(folder.as_handle())
    }

    pub(super) fn open_folder_at(parent: &OwnedHandle, name: &OsStr) -> io::Result<OwnedHandle> {
        open_at(parent, name, FOLDER_ACCESS, FILE_DIRECTORY_FILE).and_then(folder_only)
    }

    /// The entry `name` in `parent` opened for reading, not followed if a
    /// link and never a folder: check what it is with [`stat_file`].
    pub(super) fn open_file_at(parent: &OwnedHandle, name: &OsStr) -> io::Result<File> {
        open_at(
            parent,
            name,
            FILE_READ_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            FILE_NON_DIRECTORY_FILE,
        )
        .map(File::from)
    }

    /// What `name` in `parent` is, not followed if a link. Opening for
    /// attributes only never conflicts with how others opened it.
    pub(super) fn stat_at(parent: &OwnedHandle, name: &OsStr) -> io::Result<Stat> {
        let handle = open_at(parent, name, FILE_READ_ATTRIBUTES | SYNCHRONIZE, 0)?;
        stat_handle(handle.as_handle())
    }

    /// What the open `file` is.
    pub(super) fn stat_file(file: &File) -> io::Result<Stat> {
        stat_handle(file.as_handle())
    }

    /// One `T` of information about `handle`.
    ///
    /// # Safety
    ///
    /// `T` must be the struct that `class` fills.
    unsafe fn info<T>(
        handle: BorrowedHandle<'_>,
        class: FILE_INFO_BY_HANDLE_CLASS,
    ) -> io::Result<T> {
        let mut out = MaybeUninit::<T>::uninit();
        // SAFETY: an open handle and room for one `T`, which the caller
        // guarantees `class` fills; read only on success.
        unsafe {
            if GetFileInformationByHandleEx(
                handle.as_raw_handle(),
                class,
                out.as_mut_ptr().cast(),
                size_of::<T>() as u32,
            ) == 0
            {
                return Err(last_error());
            }
            Ok(out.assume_init())
        }
    }

    fn stat_handle(handle: BorrowedHandle<'_>) -> io::Result<Stat> {
        // SAFETY: each struct with the class that fills it.
        let (tag, standard) = unsafe {
            (
                info::<FILE_ATTRIBUTE_TAG_INFO>(handle, FileAttributeTagInfo)?,
                info::<FILE_STANDARD_INFO>(handle, FileStandardInfo)?,
            )
        };
        // A name being deleted is gone, as when it is opened
        // (`STATUS_DELETE_PENDING`). Its link no longer counts in
        // `NumberOfLinks`: a hard link whose other name is outside could
        // pass for a file with one name.
        if standard.DeletePending {
            return Err(not_found());
        }
        let reparse = tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
        let kind = if reparse && tag.ReparseTag & NAME_SURROGATE != 0 {
            Kind::Symlink
        } else if reparse && tag.ReparseTag == IO_REPARSE_TAG_AF_UNIX {
            Kind::Other
        } else if standard.Directory {
            Kind::Folder
        } else {
            Kind::File
        };
        Ok(Stat {
            kind,
            len: u64::try_from(standard.EndOfFile).unwrap_or(0),
            executable: false,
            links: u64::from(standard.NumberOfLinks),
            id: file_id(handle)?,
        })
    }

    /// The volume serial number and file id; only where the file system
    /// doesn't answer the 128-bit query or has no 128-bit id for the file
    /// (FAT, older SMB servers), the 64-bit ones, marked as such: on FAT
    /// they name a folder entry's place and can come back for another file,
    /// but FAT has no links of any kind. Any other failure is an error.
    fn file_id(handle: BorrowedHandle<'_>) -> io::Result<FileId> {
        // SAFETY: the struct with the class that fills it.
        match unsafe { info::<FILE_ID_INFO>(handle, FileIdInfo) } {
            // All zeroes: the file system has no such id for it.
            Ok(id) if id.FileId.Identifier == [0; 16] => {}
            Ok(id) => {
                return Ok(FileId {
                    volume: id.VolumeSerialNumber,
                    file: id.FileId.Identifier,
                    legacy: false,
                });
            }
            Err(e)
                if e.raw_os_error().is_some_and(|code| {
                    [
                        ERROR_INVALID_PARAMETER,
                        ERROR_INVALID_FUNCTION,
                        ERROR_NOT_SUPPORTED,
                    ]
                    .contains(&(code as u32))
                }) => {}
            Err(e) => return Err(e),
        }
        let mut out = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
        // SAFETY: an open handle and room for the result, read only on
        // success.
        let out = unsafe {
            if GetFileInformationByHandle(handle.as_raw_handle(), out.as_mut_ptr()) == 0 {
                return Err(last_error());
            }
            out.assume_init()
        };
        let index = (u64::from(out.nFileIndexHigh) << 32) | u64::from(out.nFileIndexLow);
        // 0: no id; all ones: ReFS's id doesn't fit in 64 bits. Neither
        // tells files apart.
        if index == 0 || index == u64::MAX {
            return Err(io::Error::other("the file system gives no file id"));
        }
        let mut file = [0; 16];
        file[..8].copy_from_slice(&index.to_le_bytes());
        Ok(FileId {
            volume: u64::from(out.dwVolumeSerialNumber),
            file,
            legacy: true,
        })
    }

    /// `words` as the bytes they hold (a buffer of `u64` is 8-byte aligned,
    /// as the system's records need).
    fn bytes(words: &[u64]) -> &[u8] {
        // SAFETY: the same memory, any byte pattern is a valid `u8`, and
        // the length is in bytes.
        unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), words.len() * 8) }
    }

    fn bad_record() -> io::Error {
        io::ErrorKind::InvalidData.into()
    }

    /// `bytes[at..at + len]`, if it is there.
    fn range(bytes: &[u8], at: usize, len: usize) -> io::Result<&[u8]> {
        at.checked_add(len)
            .and_then(|end| bytes.get(at..end))
            .ok_or_else(bad_record)
    }

    fn u16_at(bytes: &[u8], at: usize) -> io::Result<u16> {
        range(bytes, at, 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32_at(bytes: &[u8], at: usize) -> io::Result<u32> {
        range(bytes, at, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// UTF-16 text of `len` bytes at `at`, both even.
    fn wide_at(bytes: &[u8], at: usize, len: usize) -> io::Result<Vec<u16>> {
        range(bytes, at, len)
            .ok()
            .filter(|_| at.is_multiple_of(2) && len.is_multiple_of(2))
            .map(|b| {
                b.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&c| u16::from_le_bytes(c))
                    .collect()
            })
            .ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    /// The names in the open folder `folder`, without `.` and `..`; `None`
    /// as soon as there are more than `at_most`. Each listing starts from
    /// the top (`FileFullDirectoryRestartInfo`): a held folder is listed
    /// again on each call.
    pub(super) fn list(folder: &OwnedHandle, at_most: usize) -> io::Result<Option<Vec<OsString>>> {
        let name_at = std::mem::offset_of!(FILE_FULL_DIR_INFO, FileName);
        let length_at = std::mem::offset_of!(FILE_FULL_DIR_INFO, FileNameLength);
        let mut buffer = vec![0u64; 8 * 1024];
        let mut class = FileFullDirectoryRestartInfo;
        let mut names = Vec::new();
        loop {
            // Cleared, so a record can never read what an earlier batch left.
            buffer.fill(0);
            // SAFETY: an open folder handle and a buffer of that many bytes.
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    folder.as_raw_handle(),
                    class,
                    buffer.as_mut_ptr().cast(),
                    (buffer.len() * 8) as u32,
                )
            };
            if ok == 0 {
                let e = last_error();
                return match e.raw_os_error() {
                    Some(code) if code == ERROR_NO_MORE_FILES as i32 => Ok(Some(names)),
                    _ => Err(e),
                };
            }
            class = FileFullDirectoryInfo;
            let all = bytes(&buffer);
            let mut at = 0;
            loop {
                // Each record must hold its own name; the next one starts
                // after it (`next`, 0 for the last).
                let next = u32_at(all, at)? as usize;
                if next != 0 && next < name_at {
                    return Err(bad_record());
                }
                let record = match next {
                    0 => all.get(at..).ok_or_else(bad_record)?,
                    _ => range(all, at, next)?,
                };
                let len = u32_at(record, length_at)? as usize;
                let name = wide_at(record, name_at, len)?;
                let dot = u16::from(b'.');
                if name != [dot] && name != [dot, dot] {
                    if names.len() == at_most {
                        return Ok(None);
                    }
                    names.push(OsString::from_wide(&name));
                }
                if next == 0 {
                    break;
                }
                at = at.checked_add(next).ok_or_else(bad_record)?;
            }
        }
    }

    /// The target of the symlink or junction `name` in `parent`, read from
    /// the link itself (`FSCTL_GET_REPARSE_POINT`), as std's `read_link`
    /// gives it; `None` when what that name opens is not the link `expected`
    /// (with one name), checked on the very handle the target is read from.
    pub(super) fn read_link_at(
        parent: &OwnedHandle,
        name: &OsStr,
        expected: &Stat,
    ) -> io::Result<Option<OsString>> {
        let link = open_at(parent, name, FILE_READ_ATTRIBUTES | SYNCHRONIZE, 0)?;
        let found = stat_handle(link.as_handle())?;
        if found.kind != Kind::Symlink || found.links != 1 || !found.same_file(expected) {
            return Ok(None);
        }
        let mut buffer = vec![0u64; MAXIMUM_REPARSE_DATA_BUFFER_SIZE as usize / 8];
        let mut returned = 0u32;
        // SAFETY: an open handle and an output buffer of that many bytes;
        // `returned` says how many were written.
        let ok = unsafe {
            DeviceIoControl(
                link.as_raw_handle(),
                FSCTL_GET_REPARSE_POINT,
                ptr::null(),
                0,
                buffer.as_mut_ptr().cast(),
                MAXIMUM_REPARSE_DATA_BUFFER_SIZE,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(last_error());
        }
        let data = bytes(&buffer)
            .get(..returned as usize)
            .ok_or_else(bad_record)?;
        // `REPARSE_DATA_BUFFER`: the tag, the length of the data after this
        // 8-byte header, then the names' offsets and lengths, (for a
        // symlink) its flags, and the names. An agent can write a junction's
        // data itself, so every offset is checked to stay in it.
        let declared = usize::from(u16_at(data, 4)?);
        let data = range(data, 0, 8 + declared)?;
        let (names_at, relative) = match u32_at(data, 0)? {
            IO_REPARSE_TAG_SYMLINK => (20, u32_at(data, 16)? & SYMLINK_FLAG_RELATIVE != 0),
            IO_REPARSE_TAG_MOUNT_POINT => (16, false),
            _ => return Err(io::Error::other("not a symlink or junction")),
        };
        let offset = usize::from(u16_at(data, 8)?);
        let len = usize::from(u16_at(data, 10)?);
        let names = data.get(names_at..).ok_or_else(bad_record)?;
        let target = wide_at(names, offset, len)?;
        Ok(Some(OsString::from_wide(&user_path(target, relative)?)))
    }

    /// A link's target as std's `read_link` gives it: an absolute target's
    /// `\??\` becomes `\\?\`, which is then dropped from `\\?\C:\…` and
    /// `\\?\UNC\…` (as `\\…`) only when the path is at most 260 characters
    /// (with its NUL) and `GetFullPathNameW` leaves it as it is. A volume
    /// path (`\\?\Volume{…}\`) or a long one keeps its prefix.
    fn user_path(mut target: Vec<u16>, relative: bool) -> io::Result<Vec<u16>> {
        let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        if relative || !target.starts_with(&wide(r"\??\")) {
            return Ok(target);
        }
        target[1] = u16::from(b'\\');
        if target.len() + 1 > 260 {
            return Ok(target);
        }
        let shorter = if target.starts_with(&wide(r"\\?\UNC\")) {
            [wide(r"\\").as_slice(), &target[8..]].concat()
        } else if target.len() >= 7 && target[5] == u16::from(b':') && target[6] == u16::from(b'\\')
        {
            target[4..].to_vec()
        } else {
            return Ok(target);
        };
        Ok(if full_path(&shorter)? == shorter {
            shorter
        } else {
            target
        })
    }

    /// `path` made absolute and normalized by `GetFullPathNameW`.
    fn full_path(path: &[u16]) -> io::Result<Vec<u16>> {
        let mut input = path.to_vec();
        input.push(0);
        let mut buffer = vec![0u16; 300];
        loop {
            // SAFETY: a NUL-terminated input and a buffer of that many
            // UTF-16 units; no file part is asked for.
            let len = unsafe {
                GetFullPathNameW(
                    input.as_ptr(),
                    buffer.len() as u32,
                    buffer.as_mut_ptr(),
                    ptr::null_mut(),
                )
            } as usize;
            if len == 0 {
                return Err(last_error());
            }
            if len < buffer.len() {
                buffer.truncate(len);
                return Ok(buffer);
            }
            buffer.resize(len, 0);
        }
    }
}

/// Windows: what only the handle-level calls show.
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use crate::git::temp::TempDir;
    use std::ffi::OsStr;
    use std::fs;
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;

    /// A junction at `link` to the folder `target` (no admin rights needed).
    fn junction(target: &Path, link: &Path) {
        let plain = |path: &Path| {
            let text = path.to_str().unwrap();
            text.strip_prefix(r"\\?\").unwrap_or(text).to_owned()
        };
        let out = Command::new("cmd")
            .args(["/C", "mklink", "/J", &plain(link), &plain(target)])
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink failed");
    }

    /// A link's target is read only through a handle that is the link
    /// expected: another link under that name gives `None`, before its
    /// target is read (review of PR #48).
    #[test]
    fn a_link_is_read_only_through_the_handle_expected() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let base = fs::canonicalize(tmp.path()).unwrap();
        let dir = base.join("worktree");
        for folder in [&dir, &base.join("first"), &base.join("second")] {
            fs::create_dir_all(folder).unwrap();
        }
        junction(&base.join("first"), &dir.join("a"));
        junction(&base.join("second"), &dir.join("b"));
        let root = sys::open_worktree(&dir).unwrap();
        let a = sys::stat_at(&root, OsStr::new("a")).unwrap();
        let b = sys::stat_at(&root, OsStr::new("b")).unwrap();
        assert_eq!((a.kind, b.kind), (Kind::Symlink, Kind::Symlink));
        assert!(!a.same_file(&b));
        assert!(
            sys::read_link_at(&root, OsStr::new("a"), &a)
                .unwrap()
                .is_some()
        );
        assert_eq!(sys::read_link_at(&root, OsStr::new("b"), &a).unwrap(), None);
    }

    /// A file whose opened name is then marked for deletion (the old,
    /// non-POSIX way, which leaves the name in place until the last handle
    /// closes) is gone: that link no longer counts in `NumberOfLinks`, so a
    /// hard link whose other name is outside would pass for a file with one
    /// name (T296, Codex review of PR #56).
    #[test]
    fn a_name_marked_for_deletion_is_gone() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            DELETE, FILE_DISPOSITION_INFO, FileDispositionInfo, SetFileInformationByHandle,
        };
        let tmp = TempDir::new("cluediff-test").unwrap();
        let base = fs::canonicalize(tmp.path()).unwrap();
        let dir = base.join("inside");
        fs::create_dir(&dir).unwrap();
        fs::write(base.join("outside.txt"), "OUTSIDE\n").unwrap();
        fs::hard_link(base.join("outside.txt"), dir.join("HEAD")).unwrap();
        let root = sys::open_worktree(&dir).unwrap();
        let opened = sys::open_file_at(&root, OsStr::new("HEAD")).unwrap();
        assert_eq!(Stat::of_opened(&opened).unwrap().links, 2);

        // Read, write and delete: others may do anything meanwhile.
        let agent = fs::OpenOptions::new()
            .access_mode(DELETE)
            .share_mode(7)
            .open(dir.join("HEAD"))
            .unwrap();
        let delete = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: an open handle with delete access, and the struct the
        // class takes, which outlives the call.
        let ok = unsafe {
            SetFileInformationByHandle(
                agent.as_raw_handle(),
                FileDispositionInfo,
                (&delete as *const FILE_DISPOSITION_INFO).cast(),
                std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        };
        assert_ne!(ok, 0, "setup: mark for deletion");
        let err = Stat::of_opened(&opened).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound, "{err}");
    }

    /// Which names are checked for being another entry's short name: an
    /// 8.3 shape with a `~`, as every short name Windows makes.
    #[test]
    fn short_name_shapes() {
        let shaped = |name: &str| {
            let wide: Vec<u16> = OsStr::new(name).encode_wide().collect();
            sys::short_name_shaped(&wide)
        };
        for name in ["ABCDEF~1.TXT", "abcdef~1.txt", "LONGFO~1", "A~1.C"] {
            assert!(shaped(name), "{name}");
        }
        for name in [
            "a.txt",
            "README.md",
            "ABCDEFGHI~1.TXT",
            "ABC~1.TEXT",
            "A~1.B.C",
        ] {
            assert!(!shaped(name), "{name}");
        }
    }

    /// `path` as git writes it in a pointer: without the `\\?\` prefix
    /// (`C:/…`; `//server/share/…` for `\\?\UNC\…`), with `/`.
    fn written(path: &Path) -> String {
        let text = path.to_str().unwrap();
        let plain = match text.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => text.strip_prefix(r"\\?\").unwrap_or(text).to_owned(),
        };
        plain.replace('\\', "/")
    }

    /// A canonical temp folder holding the worktree `wt`, the record
    /// `repo\x` and `off`, a folder off both paths, with `off\x`.
    fn sample() -> (TempDir, PathBuf) {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        for dir in ["wt", r"repo\x", r"off\x"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        (tmp, root)
    }

    /// `record.reached_by(pointer, base)`, with every name its walk looks up
    /// (it opens nothing else).
    fn walk(record: &Folder, pointer: impl AsRef<Path>, base: &Path) -> (bool, Vec<PathBuf>) {
        let steps = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = steps.clone();
        WALKED.set(Some(Box::new(move |path| {
            seen.borrow_mut().push(path.to_path_buf());
        })));
        let reached = record.reached_by(pointer.as_ref(), base);
        WALKED.set(None);
        let steps = steps.borrow().clone();
        (reached.unwrap(), steps)
    }

    /// True when the walk stopped at `stop`: looked up, and nothing looked
    /// up inside it.
    fn stopped_at(steps: &[PathBuf], stop: &Path) -> bool {
        steps.iter().any(|path| path == stop)
            && !steps
                .iter()
                .any(|path| path.starts_with(stop) && path != stop)
    }

    /// The record is reached by its path as git writes it (`C:/…`), with a
    /// lower-case drive letter, in another case, and through `..` from an
    /// approved folder. A pointer through a folder off the approved paths
    /// (`off/..`) stops at that folder, though Windows reads `off/..` as
    /// `.` by its text: names are only looked up in approved folders.
    #[test]
    fn a_pointer_walk_never_opens_a_folder_off_the_approved_paths() {
        let (_tmp, root) = sample();
        let path = root.join("repo").join("x");
        let record = Folder::open_for_reading(&path).unwrap();
        let base = root.join("wt");
        let pointer = written(&path);
        let lower = format!("{}{}", pointer[..1].to_lowercase(), &pointer[1..]);
        for reaching in [
            pointer.clone(),
            lower,
            pointer.to_uppercase(),
            format!("{}/../repo/./x", written(&base)),
        ] {
            let (reached, steps) = walk(&record, &reaching, &base);
            assert!(reached, "{reaching}: {steps:?}");
        }
        let (_, steps) = walk(&record, &pointer, &base);
        assert!(steps.contains(&path), "{steps:?}");

        let off = root.join("off");
        // Absolute, and relative as `walked_pointer` in `view.rs` joins it to
        // its `\\?\` base, `..` kept.
        for pointer in [
            format!("{}/../repo/x", written(&off)),
            format!(r"{}\..\off\..\repo\x", base.display()),
        ] {
            let (reached, steps) = walk(&record, &pointer, &base);
            assert!(!reached, "{pointer}");
            assert!(stopped_at(&steps, &off), "{pointer}: {steps:?}");
        }
    }

    /// Which prefixes name the same volume: a drive letter in any case and
    /// with or without `\\?\`, and a share's server and name, ignoring
    /// ASCII case, with or without `\\?\UNC\`. Nothing else, and never two
    /// different ones.
    #[test]
    fn same_volume_names() {
        let same = |pointer: &str, root: &str| {
            let Some(Component::Prefix(prefix)) = Path::new(pointer).components().next() else {
                panic!("{pointer}: no prefix");
            };
            same_volume(prefix.kind(), Path::new(root))
        };
        for (pointer, root) in [
            (r"C:\x", r"\\?\C:\"),
            (r"c:/x", r"\\?\C:\"),
            (r"\\?\C:\x", r"C:\"),
            (r"\\server\share\x", r"\\?\UNC\server\share\"),
            (r"\\SERVER\Share\x", r"\\?\UNC\server\share\"),
            (r"\\?\UNC\server\share\x", r"\\server\share\"),
        ] {
            assert!(same(pointer, root), "{pointer} on {root}");
        }
        for (pointer, root) in [
            (r"D:\x", r"\\?\C:\"),
            (r"\\server\other\x", r"\\?\UNC\server\share\"),
            (r"\\other\share\x", r"\\?\UNC\server\share\"),
            (r"C:\x", r"\\?\UNC\localhost\C$\"),
            (r"\\?\Volume{0}\x", r"\\?\Volume{0}\"),
            (r"\\.\C:\x", r"\\?\C:\"),
        ] {
            assert!(!same(pointer, root), "{pointer} on {root}");
        }
    }

    /// A junction on the way is never followed, even one leading to the
    /// record itself, though git follows it: the walk stops at it.
    #[test]
    fn a_pointer_walk_never_follows_a_junction() {
        let (_tmp, root) = sample();
        let path = root.join("repo").join("x");
        let record = Folder::open_for_reading(&path).unwrap();
        let (link, direct) = (root.join("link"), root.join("direct"));
        junction(&root.join("repo"), &link);
        junction(&path, &direct);
        assert_eq!(
            fs::canonicalize(link.join("x")).unwrap(),
            path,
            "sanity: the junction leads to the record"
        );
        for (pointer, stop) in [
            (format!("{}/x", written(&link)), &link),
            (written(&direct), &direct),
        ] {
            let (reached, steps) = walk(&record, &pointer, &root.join("wt"));
            assert!(!reached, "{pointer}");
            assert!(stopped_at(&steps, stop), "{pointer}: {steps:?}");
        }
    }

    /// A pointer whose volume is neither the base's nor the record's is
    /// false before anything is looked up or opened: another drive letter
    /// is never touched. So are a path without a root folder (`C:repo`,
    /// relative to that drive's current folder) and a name that is a
    /// stream (`x:s`).
    #[test]
    fn a_pointer_on_another_volume_is_never_walked() {
        let (_tmp, root) = sample();
        let path = root.join("repo").join("x");
        let record = Folder::open_for_reading(&path).unwrap();
        let base = root.join("wt");
        let pointer = written(&path);
        let drive = pointer.as_bytes()[0];
        let other = (b'A'..=b'Z')
            .rev()
            .find(|letter| !letter.eq_ignore_ascii_case(&drive))
            .unwrap();
        for refused in [
            format!("{}{}", other as char, &pointer[1..]),
            format!("{}:repo/x", drive as char),
        ] {
            let (reached, steps) = walk(&record, &refused, &base);
            assert!(!reached, "{refused}");
            assert!(steps.is_empty(), "{refused}: {steps:?}");
        }
        let (reached, _) = walk(&record, format!("{pointer}:s"), &base);
        assert!(!reached);
    }

    /// The same walk on a share (`\\?\UNC\server\share\…`, here the
    /// computer's own admin share, as for a repository on a network
    /// drive): a relative pointer joined to its base with `..` kept (as
    /// `walked_pointer` in `view.rs` joins it) is reached, a folder off the
    /// approved paths or a junction stops the walk, and the same folders by
    /// their drive letter are another volume's name, so false.
    #[test]
    fn a_pointer_walk_on_a_share() {
        let (_tmp, root) = sample();
        let local = written(&root);
        let (drive, rest) = local.split_once(':').unwrap();
        let share = PathBuf::from(format!(
            r"\\?\UNC\localhost\{drive}${}",
            rest.replace('/', r"\")
        ));
        let record = Folder::open_for_reading(&share.join("repo").join("x")).unwrap();
        let base = share.join("wt");
        junction(&root.join("repo"), &root.join("link"));

        let (reached, steps) = walk(&record, format!(r"{}\..\repo\x", base.display()), &base);
        assert!(reached, "{steps:?}");
        let off = share.join("off");
        let (reached, steps) = walk(
            &record,
            format!(r"{}\..\off\..\repo\x", base.display()),
            &base,
        );
        assert!(!reached);
        assert!(stopped_at(&steps, &off), "{steps:?}");
        let link = share.join("link");
        let (reached, steps) = walk(&record, link.join("x"), &base);
        assert!(!reached);
        assert!(stopped_at(&steps, &link), "{steps:?}");
        let (reached, steps) = walk(&record, format!("{local}/repo/x"), &base);
        assert!(!reached);
        assert!(steps.is_empty(), "{steps:?}");
    }

    /// A pointer that goes back up to its volume's root folder by `..`
    /// reaches that root, never compared by file id (FAT gives a root none),
    /// and only when the target is that root: a folder's own target isn't
    /// reached there, and `..` at the root stays there.
    #[test]
    fn a_pointer_walk_back_to_the_volume_root() {
        let (_tmp, root) = sample();
        let base = root.join("wt");
        let (volume, names) = sys::volume_and_names(&base).unwrap();
        let up = format!(r"{}{}", base.display(), r"\..".repeat(names.len() + 2));
        let top = Folder::open_for_reading(&volume).unwrap();
        let (reached, steps) = walk(&top, &up, &base);
        assert!(reached, "{up}: {steps:?}");
        let record = Folder::open_for_reading(&root.join("repo").join("x")).unwrap();
        let (reached, _) = walk(&record, &up, &base);
        assert!(!reached, "{up}");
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

    /// A file outside that gets a name in the folder only for the moment it
    /// is looked up has one name before and after, but not the same change
    /// time: that name isn't taken for its only one (T363).
    #[test]
    fn a_name_there_only_when_looked_up_is_not_the_only_one() {
        let tmp = TempDir::new("cluediff-test").unwrap();
        let (outside, name) = (tmp.path().join("outside"), tmp.path().join("HEAD"));
        fs::write(&outside, "OUTSIDE\n").unwrap();
        fs::hard_link(&outside, &name).unwrap();
        let file = File::open(&name).unwrap();
        fs::remove_file(&name).unwrap();
        let opened = Stat::of_opened(&file).unwrap();
        assert!(opened.only_name(&Stat::of_opened(&file).unwrap()));

        // Longer than the largest step change times move in (HFS+: 1 s).
        std::thread::sleep(std::time::Duration::from_millis(1100));
        fs::hard_link(&outside, &name).unwrap();
        fs::remove_file(&name).unwrap();
        let named = Stat::of_opened(&file).unwrap();
        assert_eq!((opened.links, named.links), (1, 1));
        assert!(opened.same_file(&named));
        assert!(!opened.only_name(&named));
    }

    /// `record.reached_by(pointer, base)`, with every name its walk looks up
    /// (it opens nothing else), calling `also` with each just after its
    /// lookup.
    fn walk(
        record: &Folder,
        pointer: &Path,
        base: &Path,
        mut also: impl FnMut(&Path) + 'static,
    ) -> (bool, Vec<PathBuf>) {
        let steps = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = steps.clone();
        WALKED.set(Some(Box::new(move |path| {
            seen.borrow_mut().push(path.to_path_buf());
            also(path);
        })));
        let reached = record.reached_by(pointer, base);
        WALKED.set(None);
        let steps = steps.borrow().clone();
        (reached.unwrap(), steps)
    }

    /// True when the walk stopped at `stop`: looked up, and nothing looked
    /// up inside it.
    fn stopped_at(steps: &[PathBuf], stop: &Path) -> bool {
        steps.iter().any(|path| path == stop)
            && !steps
                .iter()
                .any(|path| path.starts_with(stop) && path != stop)
    }

    /// The record is reached by its own path and through `..` from an
    /// approved folder, `..` at `/` staying there. A pointer through a
    /// folder off the approved paths (`off/..`) stops at that folder: it is
    /// looked up, and nothing is looked up inside it.
    #[test]
    fn a_pointer_walk_never_looks_into_a_folder_off_the_approved_paths() {
        let (_tmp, root) = sample();
        let record = Folder::open(&root.join("repo/x")).unwrap();
        let (base, off) = (root.join("wt"), root.join("off"));
        let above = Path::new("/../..");
        for reaching in [
            root.join("repo/x"),
            root.join("repo/./x/../x"),
            base.join("../repo/x"),
            above.join(root.strip_prefix("/").unwrap()).join("repo/x"),
        ] {
            let (reached, steps) = walk(&record, &reaching, &base, |_| {});
            assert!(reached, "{}: {steps:?}", reaching.display());
        }

        for pointer in [off.join("../repo/x"), base.join("../off/../repo/x")] {
            let (reached, steps) = walk(&record, &pointer, &base, |_| {});
            assert!(!reached, "{}", pointer.display());
            assert!(stopped_at(&steps, &off), "{}: {steps:?}", pointer.display());
        }
    }

    /// A symlink on the way is never followed, even one leading to the
    /// record itself, though git follows it: the walk stops at it.
    #[test]
    fn a_pointer_walk_never_follows_a_symlink() {
        let (_tmp, root) = sample();
        let record = Folder::open(&root.join("repo/x")).unwrap();
        let (link, direct) = (root.join("link"), root.join("direct"));
        std::os::unix::fs::symlink(root.join("repo"), &link).unwrap();
        std::os::unix::fs::symlink(root.join("repo/x"), &direct).unwrap();
        for (pointer, stop) in [(link.join("x"), &link), (direct.clone(), &direct)] {
            let (reached, steps) = walk(&record, &pointer, &root.join("wt"), |_| {});
            assert!(!reached, "{}", pointer.display());
            assert!(stopped_at(&steps, stop), "{}: {steps:?}", pointer.display());
        }
    }

    /// An approved folder swapped for another just after its lookup is
    /// never opened: the walk goes on in the approved folder it held open,
    /// which still holds the record. Reopening `repo` by its name, as the
    /// walk once did, would have found the folder swapped in, whose `x`
    /// isn't the record.
    #[test]
    fn a_pointer_walk_goes_on_in_the_folder_it_looked_up() {
        let (_tmp, root) = sample();
        let record = Folder::open(&root.join("repo/x")).unwrap();
        let repo = root.join("repo");
        let swapped = repo.clone();
        let (reached, steps) = walk(&record, &repo.join("x"), &root.join("wt"), move |path| {
            if path == swapped {
                fs::rename(&swapped, swapped.with_file_name("moved")).unwrap();
                fs::create_dir_all(swapped.join("x")).unwrap();
            }
        });
        assert!(reached, "{steps:?}");
        assert!(root.join("moved/x").is_dir() && repo.join("x").is_dir());
    }

    /// `..` all the way up from the record to `/` and back down reaches it:
    /// each `..` is the system's own parent of the folder walked, across
    /// whatever mounts and (macOS) firmlinks the temp folder's path has.
    #[test]
    fn a_pointer_walk_up_to_the_top_and_back() {
        let (_tmp, root) = sample();
        let path = root.join("repo/x");
        let record = Folder::open(&path).unwrap();
        let up = "..".to_owned() + &"/..".repeat(path.components().count() - 2);
        let pointer = path.join(up).join(path.strip_prefix("/").unwrap());
        let (reached, steps) = walk(&record, &pointer, &root.join("wt"), |_| {});
        assert!(reached, "{}: {steps:?}", pointer.display());
    }

    /// `..` is looked up in the folder walked, which needs search
    /// permission in it, as git's own walk does: without it, an error,
    /// never a step back taken on trust. (Linux holds a folder it can't
    /// search, with `O_PATH`, so only there it is the `..` that fails; on
    /// macOS the folder isn't opened at all.)
    #[test]
    fn a_pointer_walk_needs_search_permission_for_dot_dot() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, root) = sample();
        let record = Folder::open(&root.join("repo/x")).unwrap();
        let locked = root.join("repo/x");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        // Root, or a process allowed to bypass folder permissions (Linux
        // `CAP_DAC_OVERRIDE`, `CAP_DAC_READ_SEARCH`), still searches it.
        if fs::metadata(locked.join(".")).is_ok() {
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        let reached = record.reached_by(&locked.join("../x"), &root.join("wt"));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let e = reached.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied, "{e}");
    }

    /// macOS: `..` from a folder reached through the Data volume's spelling
    /// of a firmlink (`/System/Volumes/Data/private`, which is `/private`)
    /// is the firmlink's own parent `/`, not the folder walked before: the
    /// pointer is refused, though the same path without the `..` is
    /// reached.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_pointer_walk_refuses_dot_dot_where_the_system_goes_elsewhere() {
        let (_tmp, root) = sample();
        let Ok(rest) = root.strip_prefix("/private") else {
            return; // Not the usual temp folder: nothing to check.
        };
        let data = Path::new("/System/Volumes/Data/private");
        let record = Folder::open(&root.join("repo/x")).unwrap();
        let base = data.join(rest).join("wt");
        let direct = data.join(rest).join("repo/x");
        let (reached, steps) = walk(&record, &direct, &base, |_| {});
        assert!(reached, "{}: {steps:?}", direct.display());
        let back = data.join("../private").join(rest).join("repo/x");
        let (reached, steps) = walk(&record, &back, &base, |_| {});
        assert!(!reached, "{}: {steps:?}", back.display());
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
