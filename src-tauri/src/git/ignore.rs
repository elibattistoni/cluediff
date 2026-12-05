//! Ignore rules, read from private copies.
//!
//! `git check-ignore` opens each folder's `.gitignore` by path, below the
//! folder it runs in. Run in the live worktree, an agent that swaps a
//! parent folder for a symlink between ClueDiff's walk and git's open makes
//! git read a `.gitignore` outside the worktree (git's no-follow open
//! covers only the last part of the path), and a FIFO named `.gitignore`
//! blocks git until its deadline. So git never reads the worktree's rules:
//! [`Rules`] keeps a private folder tree that mirrors the worktree's
//! folders, the untracked walk (`untracked` in `git.rs`) copies each
//! folder's `.gitignore` into it through ClueDiff's folder handles before
//! git is asked about that folder's entries, and `check-ignore` runs with
//! the mirror as its worktree. A folder asked about is a folder in the
//! mirror too, so rules that match only folders (`build/`) still apply.
//! The other inputs:
//!
//! - `info/exclude`: the view's copy (see [`super::view`]).
//! - The user's own `core.excludesFile`, from the global or system config,
//!   never the repository's (by default `$XDG_CONFIG_HOME/git/ignore` or
//!   `~/.config/git/ignore`): copied too, and named with `-c`, so git opens
//!   no ignore file outside ClueDiff's private folders. It is the user's
//!   own file, so a symlink is followed (dotfile managers link it), but it
//!   is opened without blocking and must be a regular file. A relative
//!   path, or one inside the compared worktree, is read from the worktree
//!   like a `.gitignore` (see [`read_user_rules`]).
//! - In a sparse checkout, a folder's `.gitignore` that isn't on disk is
//!   read from the index, as git does (a skip-worktree entry only): the
//!   blob is read from the repository and hashed again, so other bytes
//!   under its id fail the comparison.
//!
//! As git does, a `.gitignore` that is a symlink is not read (git opens it
//! without following one, warns and reads no rules, not even the index's
//! copy). Unlike git, a `.gitignore` that is a FIFO, socket, device or
//! folder, has more than one name (a hard link can lead outside the
//! worktree), or is larger than [`MAX_FILE_SIZE`] fails the comparison: git
//! would block, read a file from outside, or read it all. On a disk that
//! ignores letter case, git's open of `.gitignore` also finds `.GitIgnore`,
//! so that entry counts too. Two folders whose names the private folder's
//! disk can't keep apart (`A` and `a` from a case-sensitive worktree, in a
//! private folder that ignores case) fail the comparison: their rules would
//! mix. So does a file asked about that lands on a folder there (`BUILD`
//! next to `build`): git would take it for the folder. Git runs with an
//! empty object folder of its own: matching rules needs no objects.

use super::disk::{Kind, OpenWorktree};
use super::runner::Git;
use super::view::{View, git_arg};
use super::{
    Answer, Lookups, MAX_FILE_SIZE, SNAPSHOT_TIMEOUT, Tracked, disk_path, is_safe_relative, label,
    listing, output_line, parse_batch, path_bytes, same_entry, split_nul,
};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

/// The name of a folder's ignore file.
const GITIGNORE: &str = ".gitignore";

/// Most bytes of ignore rules copied for one worktree (its `.gitignore`
/// files and the user's excludes file; the view budgets `info/exclude`), so
/// an agent can't fill the private folder with them. Real worktrees use a
/// few KiB.
const MAX_RULES_BYTES: u64 = 64 * 1024 * 1024;

/// Most folders in one mirror, so an agent can't fill the private folder's
/// disk with them. `rust-lang/rust` has about 50,000.
const MAX_MIRROR_FOLDERS: usize = 1_000_000;

/// The ignore rules of one worktree, as private copies (see the module
/// comment).
pub(super) struct Rules {
    /// The folder holding every copy below.
    base: PathBuf,
    /// The mirror: the worktree's folders asked about, each with its rules
    /// as `.gitignore`.
    mirror: PathBuf,
    /// The copy of the user's `core.excludesFile` (empty without one).
    excludes: PathBuf,
    /// A file that never exists, for `GIT_INDEX_FILE`.
    no_index: PathBuf,
    /// An empty object folder: matching rules needs no objects, so git
    /// never opens the repository's (on Windows, the view's object folder
    /// is the repository's own).
    no_objects: PathBuf,
    /// The index's skip-worktree `.gitignore` files: blob id by the git
    /// path of their folder (`""` for the top).
    sparse: HashMap<Vec<u8>, String>,
    /// The compared worktree's `core.precomposeUnicode`.
    precompose: bool,
    /// The compared worktree's `core.ignoreCase`.
    ignore_case: bool,
    /// Bytes of rules copied so far.
    copied: u64,
    /// Folders in the mirror so far.
    folders: usize,
}

/// The copies are only needed while the worktree is walked, and deleting
/// the mirror takes a while on a large worktree (one folder per worktree
/// folder: about 360 ms for `rust-lang/rust`). So they are deleted on a
/// thread of their own once the rules are dropped, rather than with the
/// snapshot folder, which quitting deletes on the main thread. What a quit
/// cuts short goes with the snapshot folder.
impl Drop for Rules {
    fn drop(&mut self) {
        super::temp::remove_in_background(std::mem::take(&mut self.base));
    }
}

impl Rules {
    /// The rules of the worktree `disk` holds open, with the settings of
    /// `settings`, its index's entries `tracked`, and the user's own
    /// excludes file; the copies go in `private` (a snapshot's private
    /// folder). Folders' rules are added by [`read_folder`](Self::read_folder).
    pub(super) fn new(
        view: &View,
        settings: &super::view::Settings,
        disk: &mut OpenWorktree,
        tracked: &[Tracked],
        private: &Path,
    ) -> Result<Self, String> {
        let base = private.join("ignore");
        let mirror = base.join("worktree");
        let no_objects = base.join("objects");
        for folder in [&base, &mirror, &no_objects] {
            fs::create_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        }
        let sparse = tracked
            .iter()
            .filter(|entry| entry.skip_worktree && entry.mode != "160000")
            .filter_map(|entry| {
                let folder = match entry.path.strip_suffix(GITIGNORE.as_bytes())? {
                    [] => &[][..],
                    [folder @ .., b'/'] => folder,
                    _ => return None,
                };
                Some((folder.to_vec(), entry.oid.clone()))
            })
            .collect();
        let mut rules = Self {
            base: base.clone(),
            mirror,
            excludes: base.join("excludes"),
            no_index: base.join("no-index"),
            no_objects,
            sparse,
            precompose: settings.precompose,
            ignore_case: settings.ignore_case,
            copied: 0,
            folders: 0,
        };
        let user = match user_excludes(view, &rules.no_objects)? {
            Some(path) => read_user_rules(disk, &path)?,
            None => None,
        };
        let user = user.unwrap_or_default();
        rules.count(user.len() as u64)?;
        write_new(&rules.excludes, &user)?;
        Ok(rules)
    }

    /// Adds folder `git` (as git stores the path; asked about next) to the
    /// mirror, so rules for folders only (`build/`) match it.
    pub(super) fn add_folder(&mut self, git: &[u8]) -> Result<(), String> {
        self.folders += 1;
        if self.folders > MAX_MIRROR_FOLDERS {
            return Err(format!(
                "more than {MAX_MIRROR_FOLDERS} folders to check against ignore rules"
            ));
        }
        // A name the mirror can't hold is never opened in the worktree
        // either (see `disk_path`).
        let Some(path) = self.mirror_path(git) else {
            return Ok(());
        };
        match fs::create_dir(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(mixed(git)),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Checks that file or symlink `git` (asked about next) doesn't land on
    /// a folder of the mirror, as `BUILD` does next to a folder `build` in a
    /// mirror that ignores letter case: git would take it for that folder,
    /// and rules for folders only would hide it.
    pub(super) fn check_file(&self, git: &[u8]) -> Result<(), String> {
        let Some(path) = self.mirror_path(git) else {
            return Ok(()); // Never read (see `add_folder`).
        };
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_dir() => Err(mixed(git)),
            _ => Ok(()),
        }
    }

    /// Copies the rules of the worktree folder `native` (git's path `git`,
    /// already in the mirror) into the mirror: its `.gitignore`, or in a
    /// sparse checkout the index's, as git reads them (see the module
    /// comment). Call it before asking about the folder's entries.
    pub(super) fn read_folder(
        &mut self,
        view: &View,
        disk: &mut OpenWorktree,
        lookups: &mut Lookups,
        native: &Path,
        git: &[u8],
    ) -> Result<(), String> {
        let content = match gitignore_on_disk(disk, lookups, native)? {
            Found::File(content) => Some(content),
            Found::Symlink => None,
            Found::Missing => match self.sparse.get(git) {
                Some(oid) => Some(verified_blob(view, oid, git)?),
                None => None,
            },
        };
        let Some(content) = content.filter(|c| !c.is_empty()) else {
            return Ok(());
        };
        self.count(content.len() as u64)?;
        let Some(folder) = self.mirror_path(git) else {
            return Ok(()); // Never opened (see `add_folder`).
        };
        let path = folder.join(GITIGNORE);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => file
                .write_all(&content)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(mixed(git)),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Which of `paths` (as git stores them; each in a folder whose rules
    /// were read, and each folder among them added) the rules ignore, as
    /// `git check-ignore` says, run with the mirror as its worktree: the
    /// copied `.gitignore` files, the view's copy of `info/exclude` and the
    /// copy of the user's excludes file.
    ///
    /// `--no-index`: every path asked about is untracked, and git otherwise
    /// skips the rules for a path that matches a tracked file as a pattern
    /// (`a*` matches a tracked `ab`), so an ignored file would be listed.
    /// Git reads no index at all; `GIT_INDEX_FILE` names a file that never
    /// exists, so even a git that did would never read the repository's.
    /// The view's config holds the opened worktree's settings; names are
    /// matched with the compared worktree's own (`config.worktree` can
    /// differ). Each path is sent as `./<path>`: git reads a path that
    /// starts with `:` as a pattern with options (`:/foo` would ask about
    /// `foo`), and `check-ignore` refuses literal paths
    /// (`GIT_LITERAL_PATHSPECS`, which the runner sets for every other
    /// call), so this call turns it off. It answers with the paths as sent.
    pub(super) fn ignored(
        &self,
        view: &View,
        paths: &[Vec<u8>],
    ) -> Result<HashSet<Vec<u8>>, String> {
        let mut stdin = Vec::new();
        for path in paths {
            stdin.extend_from_slice(b"./");
            stdin.extend_from_slice(path);
            stdin.push(0);
        }
        #[cfg(test)]
        BEFORE_CHECK.with_borrow_mut(|hook| {
            if let Some(hook) = hook {
                hook(paths);
            }
        });
        let mut excludes = OsString::from("core.excludesFile=");
        excludes.push(git_arg(&self.excludes));
        let out = view
            .git_in(&self.mirror)
            .env("GIT_WORK_TREE", git_arg(&self.mirror))
            .env("GIT_INDEX_FILE", &self.no_index)
            .env("GIT_OBJECT_DIRECTORY", git_arg(&self.no_objects))
            .env("GIT_LITERAL_PATHSPECS", "0")
            .arg("-c")
            .arg(format!("core.precomposeUnicode={}", self.precompose))
            .arg("-c")
            .arg(format!("core.ignoreCase={}", self.ignore_case))
            .arg("-c")
            .arg(excludes)
            .args(["check-ignore", "--no-index", "--stdin", "-z"])
            .stdin(stdin)
            .timeout(SNAPSHOT_TIMEOUT)
            // 1: none of the paths is ignored.
            .success_codes(&[0, 1])
            .run()?;
        split_nul(&out)
            .map(|path| {
                path.strip_prefix(b"./")
                    .map(<[u8]>::to_vec)
                    .ok_or_else(|| format!("unexpected git check-ignore output: {:?}", label(path)))
            })
            .collect()
    }

    /// Where path `git` goes in the mirror: `None` for a name the mirror
    /// can't hold (on Windows, e.g. `notes.txt.`).
    fn mirror_path(&self, git: &[u8]) -> Option<PathBuf> {
        disk_path(git).map(|relative| self.mirror.join(relative))
    }

    /// Counts `bytes` more of copied rules, within [`MAX_RULES_BYTES`].
    fn count(&mut self, bytes: u64) -> Result<(), String> {
        self.copied += bytes;
        if self.copied > MAX_RULES_BYTES {
            return Err(format!(
                "ignore rules: more than {} MiB in all",
                MAX_RULES_BYTES / 1024 / 1024
            ));
        }
        Ok(())
    }
}

/// Tests: see [`BEFORE_CHECK`].
#[cfg(test)]
type CheckHook = Box<dyn FnMut(&[Vec<u8>])>;

#[cfg(test)]
thread_local! {
    /// Tests: when set, called with the paths of every `check-ignore` call
    /// this thread makes, just before git runs.
    pub(super) static BEFORE_CHECK: std::cell::RefCell<Option<CheckHook>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// Tests: when set, the user's global config file and home folders this
    /// thread's comparisons use, instead of the user's own.
    pub(super) static TEST_USER: std::cell::RefCell<Option<TestUser>> =
        const { std::cell::RefCell::new(None) };
}

/// See [`TEST_USER`].
#[cfg(test)]
#[derive(Clone)]
pub(super) struct TestUser {
    /// `GIT_CONFIG_GLOBAL`.
    pub(super) global_config: PathBuf,
    /// `HOME`.
    pub(super) home: Option<OsString>,
    /// `XDG_CONFIG_HOME`.
    pub(super) xdg_config_home: Option<OsString>,
}

/// The error for two folders that land on one folder of the mirror.
fn mixed(git: &[u8]) -> String {
    format!(
        "{:?}: another name in its folder differs only in letter case (or Unicode \
         form), and ClueDiff's private folder can't keep them apart to check ignore rules",
        label(git)
    )
}

/// The value of an environment variable for git: the user's own, or in a
/// test the one [`TEST_USER`] sets.
fn user_var(name: &str) -> Option<OsString> {
    #[cfg(test)]
    if let Some(user) = TEST_USER.with_borrow(Clone::clone) {
        return match name {
            "HOME" => user.home,
            "XDG_CONFIG_HOME" => user.xdg_config_home,
            _ => std::env::var_os(name),
        };
    }
    std::env::var_os(name)
}

/// Git in `view` as the user's config sees it (see [`user_var`]).
fn user_git(view: &View) -> Git {
    let git = view.git();
    #[cfg(test)]
    if let Some(user) = TEST_USER.with_borrow(Clone::clone) {
        let mut git = git.env("GIT_CONFIG_GLOBAL", &user.global_config);
        for (name, value) in [
            ("HOME", user.home),
            ("XDG_CONFIG_HOME", user.xdg_config_home),
        ] {
            // An empty value stands for an unset one.
            git = git.env(name, value.unwrap_or_default());
        }
        return git;
    }
    git
}

/// The path of the user's own `core.excludesFile`, as git finds it (as
/// bytes): the global or system config's (the view's config never sets
/// it), with `~` expanded, else git's default: `$XDG_CONFIG_HOME/git/ignore`
/// when that variable isn't empty, or `~/.config/git/ignore`, expanded by
/// git itself (Git for Windows finds a home folder without `HOME`; elsewhere
/// git can't expand `~` without it, and has no default file either). `None`
/// when there is none, or the setting is empty (git then reads no file
/// either). Git runs with the empty object folder `no_objects`.
fn user_excludes(view: &View, no_objects: &Path) -> Result<Option<Vec<u8>>, String> {
    let xdg = user_var("XDG_CONFIG_HOME").filter(|v| !v.is_empty());
    let mut args = vec!["config", "-z", "--type=path"];
    if xdg.is_none() && (cfg!(windows) || user_var("HOME").is_some()) {
        args.extend(["--default", "~/.config/git/ignore"]);
    }
    args.extend(["--get", "core.excludesFile"]);
    let out = user_git(view)
        .env("GIT_OBJECT_DIRECTORY", git_arg(no_objects))
        .args(args)
        // 1: not set, and no default.
        .success_codes(&[0, 1])
        .run()?;
    // "<value>\0" (the last one, if several); set but empty: no file.
    if !out.is_empty() {
        let value = out.strip_suffix(b"\0").unwrap_or(&out);
        return Ok((!value.is_empty()).then(|| value.to_vec()));
    }
    Ok(xdg.map(|config| path_bytes(&PathBuf::from(config).join("git").join("ignore"))))
}

/// The user's own ignore rules from `raw` (see [`user_excludes`]), read as
/// git reads them: `None` when git would read none.
///
/// - A path ending in `/` (or on Windows `\\`) names a folder: git reads no
///   rules. So does one ending in `/.`, except on Windows, which drops that
///   part.
/// - A relative path is relative to the worktree (git runs at its top), so
///   it is read like a worktree file (see [`read_worktree_file`]); a
///   leading `./` is allowed, `..` is not.
/// - An absolute path that leads into the compared worktree is read the
///   same way (see [`below_worktree`]): the agent controls that file and the
///   folders above it, and a symlink there could lead anywhere.
/// - Any other path is the user's own: read following symlinks (see
///   [`read_user_file`]).
fn read_user_rules(disk: &mut OpenWorktree, raw: &[u8]) -> Result<Option<Vec<u8>>, String> {
    // Windows drops a final `.` part (`rules\\.` opens `rules`); elsewhere
    // it names the folder `rules`, as a final separator does everywhere.
    let raw = match raw.strip_suffix(b"/.").or_else(|| raw.strip_suffix(b"\\.")) {
        Some(file) if cfg!(windows) => file,
        _ => raw,
    };
    if raw.ends_with(b"/") || raw.ends_with(b"/.") || (cfg!(windows) && raw.ends_with(b"\\")) {
        return Ok(None);
    }
    let Some(path) = super::disk_path_any(raw) else {
        return Ok(None);
    };
    let in_worktree = if path.is_absolute() {
        below_worktree(&path, disk.root())
    } else {
        Some(
            path.components()
                .filter(|c| *c != Component::CurDir)
                .collect(),
        )
    };
    match in_worktree {
        Some(relative) if is_safe_relative(&relative) => {
            match read_worktree_file(disk, &relative)? {
                Found::File(content) => Ok(Some(content)),
                Found::Missing | Found::Symlink => Ok(None),
            }
        }
        // The worktree itself, or a `..` outside it.
        Some(_) => Ok(None),
        None => read_user_file(&path),
    }
}

/// The part of the absolute path `path` inside the worktree `root`
/// (canonical), if it leads there: its folders are resolved from the top,
/// and the first one that resolves to `root` or into it starts the part.
/// So any spelling of the worktree's path counts (letter case, a firmlink,
/// `\\?\` on Windows, a symlink of the user's to it), and nothing below
/// the worktree's top is resolved here. One gap: a symlink of the user's
/// into a worktree folder that the agent has since swapped for a symlink
/// resolves outside, and isn't caught (see the README's known limits).
fn below_worktree(path: &Path, root: &Path) -> Option<PathBuf> {
    let ancestors: Vec<&Path> = path.ancestors().collect();
    for ancestor in ancestors.into_iter().rev() {
        // Missing: so is the file, which git then skips too.
        let resolved = fs::canonicalize(ancestor).ok()?;
        if let Ok(inside) = resolved.strip_prefix(root) {
            return Some(inside.join(path.strip_prefix(ancestor).ok()?));
        }
    }
    None
}

/// The user's own excludes file at `path` (absolute), following symlinks:
/// `None` when it can't be opened (git skips it too). Opened without
/// blocking; anything but a regular file of at most [`MAX_FILE_SIZE`] bytes
/// fails.
fn read_user_file(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let Ok(file) = options.open(path) else {
        return Ok(None);
    };
    let fail = |e: io::Error| format!("{}: {e}", path.display());
    let meta = file.metadata().map_err(fail)?;
    if !meta.is_file() {
        return Err(format!(
            "{}: core.excludesFile is not a regular file",
            path.display()
        ));
    }
    read_capped(file, path).map(Some)
}

/// A worktree file of rules, as [`read_worktree_file`] found it.
enum Found {
    /// Nothing there.
    Missing,
    /// A symlink: git opens rules without following one, warns and reads
    /// none (not even the index's copy in a sparse checkout).
    Symlink,
    /// A regular file, read.
    File(Vec<u8>),
}

/// The worktree's `.gitignore` in folder `native`, read through `disk` (see
/// [`read_worktree_file`]). On a disk that ignores letter case, the entry
/// git's open finds (`.GitIgnore`) counts.
fn gitignore_on_disk(
    disk: &mut OpenWorktree,
    lookups: &mut Lookups,
    native: &Path,
) -> Result<Found, String> {
    let Some(names) = listing(disk, &mut lookups.listings, native)? else {
        return Ok(Found::Missing); // Gone, or swapped for a symlink.
    };
    let name = if names.contains(OsStr::new(GITIGNORE)) {
        Some(OsString::from(GITIGNORE))
    } else {
        let others: Vec<OsString> = names
            .iter()
            .filter(|name| name.eq_ignore_ascii_case(GITIGNORE))
            .cloned()
            .collect();
        others
            .into_iter()
            .find(|name| same_entry(disk, &native.join(GITIGNORE), &native.join(name)))
    };
    match name {
        Some(name) => read_worktree_file(disk, &native.join(name)),
        None => Ok(Found::Missing),
    }
}

/// The worktree file at `path` (spelled as its folders list it), read
/// through `disk`, or what is there instead. Anything else but nothing, a
/// symlink, or a regular file with one name and at most [`MAX_FILE_SIZE`]
/// bytes fails.
fn read_worktree_file(disk: &mut OpenWorktree, path: &Path) -> Result<Found, String> {
    let shown = disk.root().join(path).display().to_string();
    let Some(stat) = disk.stat(path)? else {
        return Ok(Found::Missing);
    };
    match stat.kind {
        Kind::Symlink => Ok(Found::Symlink),
        Kind::File if stat.links != 1 => Err(format!(
            "{shown}: has more than one name (a hard link), so its ignore rules aren't read"
        )),
        Kind::File => {
            let content = disk.read(path, &stat, MAX_FILE_SIZE)?;
            if content.len() as u64 > MAX_FILE_SIZE {
                return Err(too_large(&shown));
            }
            Ok(Found::File(content))
        }
        Kind::Folder | Kind::Other => Err(format!(
            "{shown}: not a regular file, so its ignore rules can't be read"
        )),
    }
}

/// All of `file`, at most [`MAX_FILE_SIZE`] bytes.
fn read_capped(file: fs::File, path: &Path) -> Result<Vec<u8>, String> {
    let mut content = Vec::new();
    file.take(MAX_FILE_SIZE + 1)
        .read_to_end(&mut content)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if content.len() as u64 > MAX_FILE_SIZE {
        return Err(too_large(&path.display().to_string()));
    }
    Ok(content)
}

fn too_large(shown: &str) -> String {
    format!(
        "{shown}: ignore rules larger than {} MiB",
        MAX_FILE_SIZE / 1024 / 1024
    )
}

/// The index's `.gitignore` of folder `git`, blob `oid`, read from the
/// repository through `view` and hashed again: git doesn't check that an
/// object's content matches its id, so other bytes under that id fail.
fn verified_blob(view: &View, oid: &str, git: &[u8]) -> Result<Vec<u8>, String> {
    let mut shown = git.to_vec();
    if !shown.is_empty() {
        shown.push(b'/');
    }
    shown.extend_from_slice(GITIGNORE.as_bytes());
    let invalid = || format!("{:?}: the index's copy can't be read", label(&shown));
    let out = view
        .git()
        .args(["cat-file", "--batch"])
        .stdin(format!("{oid}\n").into_bytes())
        .max_output(MAX_FILE_SIZE as usize + 256)
        .run()?;
    let Answer::Blob(content) = parse_batch(&out, oid) else {
        return Err(invalid());
    };
    let hashed = view
        .git()
        .args(["hash-object", "--no-filters", "--stdin"])
        .stdin(content.clone())
        .run()?;
    if output_line(&hashed) != oid {
        return Err(invalid());
    }
    Ok(content)
}

/// Writes `content` to the new file `path`.
fn write_new(path: &Path, content: &[u8]) -> Result<(), String> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(content))
        .map_err(|e| format!("{}: {e}", path.display()))
}
