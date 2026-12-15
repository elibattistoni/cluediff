//! Which programs ClueDiff may start: only one that nobody else on the
//! computer could replace. Used for `claude` ([`crate::ask`]) and `git`
//! ([`crate::git`]): each looks in its own places, and [`look`] decides
//! whether what it finds there may run, and by which real path.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What [`look`] finds at a place where a program may be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found {
    /// A file the user may execute and that only the user or an
    /// administrator can replace: its real path, with no symlink left in it.
    Program(PathBuf),
    /// No file the user may execute.
    Nothing,
    /// A file, but one that someone else on this computer could replace:
    /// never started.
    Unguarded,
}

/// Most symlinks followed on the way from a place to its file.
const MAX_LINKS: usize = 16;

/// Groups whose members administer the computer (they can become root): a
/// folder they can write to is still guarded. Homebrew's `bin` is writable
/// by macOS's `admin` group (80).
#[cfg(target_os = "macos")]
const ADMIN_GROUPS: &[u32] = &[0, 80];
#[cfg(all(unix, not(target_os = "macos")))]
const ADMIN_GROUPS: &[u32] = &[0];

/// Looks for a program at `path` (absolute). The program is started by the
/// real path [`resolve`] checked, not by `path`, so nothing between the two
/// is read again.
pub(crate) fn look(path: &Path) -> Found {
    // Through every link at once: is there a file at all?
    if !path.is_absolute() || !std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
        return Found::Nothing;
    }
    match resolve(path) {
        Ok(real) if may_execute(&real) => Found::Program(real),
        Ok(_) => Found::Nothing,
        Err(found) => found,
    }
}

/// The real path of `path`, if only the user or an administrator can change
/// where it leads. Walks from the root one name at a time and follows each
/// symlink where it stands, in a folder's name as in the file's (installers
/// make `claude` and Homebrew's `git` links), so every folder really passed through, every link
/// and the file itself are checked with [`guarded`]. A `..` goes back to a
/// folder already checked.
fn resolve(path: &Path) -> Result<PathBuf, Found> {
    use std::path::Component;
    // The names still to walk, the next one last.
    fn push(todo: &mut Vec<OsString>, path: &Path) {
        for part in path.components().rev() {
            match part {
                Component::Normal(name) => todo.push(name.to_owned()),
                Component::ParentDir => todo.push("..".into()),
                Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
            }
        }
    }
    let checked = |at: &Path| match std::fs::symlink_metadata(at) {
        // A link stands in its folder, whose volume is already checked.
        Ok(meta) if guarded(&meta) && (meta.file_type().is_symlink() || !without_owners(at)) => {
            Ok(meta)
        }
        Ok(_) => Err(Found::Unguarded),
        Err(_) => Err(Found::Nothing),
    };

    let mut real = PathBuf::from("/");
    checked(&real)?;
    let mut todo = Vec::new();
    push(&mut todo, path);
    let mut links = 0;
    while let Some(name) = todo.pop() {
        if name == ".." {
            real.pop();
            continue;
        }
        let next = real.join(&name);
        let meta = checked(&next)?;
        if !meta.file_type().is_symlink() {
            // Only the last name may be a file: the system wouldn't go
            // through one either, not even to come back with `..`.
            if !todo.is_empty() && !meta.is_dir() {
                return Err(Found::Nothing);
            }
            real = next;
            continue;
        }
        links += 1;
        if links > MAX_LINKS {
            return Err(Found::Nothing);
        }
        let target = std::fs::read_link(&next).map_err(|_| Found::Nothing)?;
        // A relative target starts at the link's folder, where `real` is.
        if target.is_absolute() {
            real = PathBuf::from("/");
        }
        push(&mut todo, &target);
    }
    Ok(real)
}

/// True when only the user or an administrator can change the file, folder
/// or link `meta` is of: it is owned by the user or root, and nobody else
/// can write to it. A link's own mode means nothing (its owner decides
/// where it leads, its folder who may replace it). In a folder with the
/// sticky bit (like `/tmp`) only a file's owner can replace it, so such a
/// folder counts, and what it holds is checked by its own owner. Only
/// owners and permission bits are read: access control lists are not
/// (README, "Known limits"), and a volume that ignores ownership is
/// refused apart (see [`without_owners`]).
fn guarded(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no failure case and touches no memory.
    let me = unsafe { libc::geteuid() };
    let mode = meta.mode();
    let sticky = meta.is_dir() && mode & 0o1000 != 0;
    let others_write =
        mode & 0o002 != 0 || (mode & 0o020 != 0 && !ADMIN_GROUPS.contains(&meta.gid()));
    (meta.uid() == me || meta.uid() == 0)
        && (meta.file_type().is_symlink() || sticky || !others_write)
}

/// True when the volume `path` is on tells every user that each file is
/// their own (macOS's "Ignore ownership on this volume", usual on external
/// disks) and can be written to: there an owner says nothing about who can
/// change a file. Also true when the volume can't be asked.
#[cfg(target_os = "macos")]
fn without_owners(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    // SAFETY: an all-zero statfs is valid; statfs only writes into it.
    let mut volume: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: plain system call with a valid string and a valid pointer.
    if unsafe { libc::statfs(path.as_ptr(), &mut volume) } != 0 {
        return true;
    }
    ignores_ownership(volume.f_flags)
}

/// Only macOS has such volumes.
#[cfg(all(unix, not(target_os = "macos")))]
fn without_owners(_: &Path) -> bool {
    false
}

/// [`without_owners`], from a volume's mount flags.
#[cfg(target_os = "macos")]
fn ignores_ownership(flags: u32) -> bool {
    flags & libc::MNT_IGNORE_OWNERSHIP as u32 != 0 && flags & libc::MNT_RDONLY as u32 == 0
}

/// True when the system lets the user execute the file at `path`: an
/// execute bit for somebody else (a root-only program, say) doesn't count.
fn may_execute(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: plain system call with a valid, NUL-terminated string.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// A folder with a program in it, `program`.
    struct Fake {
        dir: TempDir,
        program: PathBuf,
    }

    fn fake() -> Fake {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-fake-program").unwrap();
        fs::create_dir(dir.path().join("seen")).unwrap();
        let program = dir.path().join("claude");
        crate::testing::write_script(&program, "#!/bin/sh\nexit 0\n");
        Fake { dir, program }
    }

    fn mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap()
    }

    /// What `look` gives for a program it accepts: its real path.
    fn program(path: &Path) -> Found {
        Found::Program(fs::canonicalize(path).unwrap())
    }

    #[test]
    fn a_program_is_a_file_the_user_may_execute() {
        let fake = fake();
        let claude = &fake.program;
        assert_eq!(look(claude), program(claude));
        assert_eq!(look(fake.dir.path()), Found::Nothing);
        assert_eq!(look(&fake.dir.path().join("seen/none")), Found::Nothing);
        assert_eq!(look(Path::new("claude")), Found::Nothing);
        let plain = fake.dir.path().join("plain");
        fs::write(&plain, "text").unwrap();
        // Whatever the umask: writable by the group, it would be `Unguarded`.
        mode(&plain, 0o644);
        assert_eq!(look(&plain), Found::Nothing);
        // Executable for others only: not for the user who owns it
        // (root may execute it all the same).
        mode(claude, 0o611);
        // SAFETY: geteuid has no failure case and touches no memory.
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(look(claude), Found::Nothing);
        }
    }

    #[test]
    fn a_file_is_not_a_folder_on_the_way() {
        let fake = fake();
        let claude = &fake.program;
        assert_eq!(resolve(claude), Ok(fs::canonicalize(claude).unwrap()));
        // Through the file and back: the system refuses that path too.
        assert_eq!(resolve(&claude.join("../claude")), Err(Found::Nothing));
        assert_eq!(resolve(&claude.join("..")), Err(Found::Nothing));
        assert_eq!(look(&claude.join("../claude")), Found::Nothing);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_volume_that_ignores_ownership_is_not_trusted() {
        let ignore = libc::MNT_IGNORE_OWNERSHIP as u32;
        let read_only = libc::MNT_RDONLY as u32;
        assert!(ignores_ownership(ignore));
        assert!(ignores_ownership(ignore | libc::MNT_NOSUID as u32));
        // Nobody can change a file on a volume that can't be written to.
        assert!(!ignores_ownership(ignore | read_only));
        assert!(!ignores_ownership(0));
        assert!(!ignores_ownership(libc::MNT_NOSUID as u32));

        // The startup volume and the one with the temporary folder keep
        // their owners; a volume that can't be asked is not trusted.
        let fake = fake();
        assert!(!without_owners(Path::new("/")));
        assert!(!without_owners(&fake.program));
        assert!(without_owners(&fake.dir.path().join("missing")));
    }

    #[test]
    fn a_program_others_could_replace_is_not_used() {
        use std::os::unix::fs::{MetadataExt, symlink};
        let fake = fake();
        let claude = &fake.program;

        // Through a link, relative or absolute, as installers make it:
        // the program is the file the link leads to.
        let links = fake.dir.path().join("links");
        fs::create_dir(&links).unwrap();
        mode(&links, 0o755);
        symlink("../claude", links.join("relative")).unwrap();
        symlink(claude, links.join("absolute")).unwrap();
        assert_eq!(look(&links.join("relative")), program(claude));
        assert_eq!(look(&links.join("absolute")), program(claude));

        // A folder anyone can write to: the program in it, and a link
        // to that program from a folder that is fine.
        let shared = fake.dir.path().join("shared");
        fs::create_dir(&shared).unwrap();
        let copy = shared.join("claude");
        fs::copy(claude, &copy).unwrap();
        mode(&copy, 0o755);
        symlink(&copy, links.join("to-shared")).unwrap();
        mode(&shared, 0o755);
        assert_eq!(look(&copy), program(&copy));
        mode(&shared, 0o777);
        assert_eq!(look(&copy), Found::Unguarded);
        assert_eq!(look(&links.join("to-shared")), Found::Unguarded);
        // With the sticky bit (like /tmp) only its owner can replace it.
        mode(&shared, 0o1777);
        assert_eq!(look(&copy), program(&copy));
        // Writable by a group that doesn't administer the computer.
        if !ADMIN_GROUPS.contains(&fs::metadata(&shared).unwrap().gid()) {
            mode(&shared, 0o775);
            assert_eq!(look(&copy), Found::Unguarded);
        }
        mode(&shared, 0o755);

        // A file anyone can write to.
        mode(&copy, 0o757);
        assert_eq!(look(&copy), Found::Unguarded);
        assert_eq!(look(&links.join("to-shared")), Found::Unguarded);
        mode(&copy, 0o755);
        assert_eq!(look(&links.join("to-shared")), program(&copy));

        // A link that leads nowhere, or back to itself.
        symlink("missing", links.join("dangling")).unwrap();
        symlink("loop", links.join("loop")).unwrap();
        assert_eq!(look(&links.join("dangling")), Found::Nothing);
        assert_eq!(look(&links.join("loop")), Found::Nothing);
    }

    #[test]
    fn a_folder_that_is_a_link_is_followed_to_where_it_leads() {
        use std::os::unix::fs::symlink;
        let fake = fake();
        let links = fake.dir.path().join("links");
        fs::create_dir(&links).unwrap();
        mode(&links, 0o755);

        // `links/bin` is a link to the folder `shared`.
        let shared = fake.dir.path().join("shared");
        fs::create_dir(&shared).unwrap();
        let copy = shared.join("claude");
        fs::copy(&fake.program, &copy).unwrap();
        mode(&copy, 0o755);
        mode(&shared, 0o755);
        symlink("../shared", links.join("bin")).unwrap();
        let through = links.join("bin/claude");
        assert_eq!(look(&through), program(&copy));
        // The link is the user's, the folder it leads to is anyone's.
        mode(&shared, 0o777);
        assert_eq!(look(&through), Found::Unguarded);
        mode(&shared, 0o755);

        // A fine folder inside one that anyone can write to (and so can
        // swap for another), reached through a link and through `..`.
        let open = fake.dir.path().join("open");
        let inner = open.join("inner");
        fs::create_dir_all(&inner).unwrap();
        mode(&inner, 0o755);
        fs::copy(&fake.program, inner.join("claude")).unwrap();
        mode(&inner.join("claude"), 0o755);
        symlink("../open/inner", links.join("deep")).unwrap();
        mode(&open, 0o755);
        assert_eq!(
            look(&links.join("deep/claude")),
            program(&inner.join("claude"))
        );
        let around = shared.join("../open/inner/claude");
        assert_eq!(look(&around), program(&inner.join("claude")));
        mode(&open, 0o777);
        assert_eq!(look(&links.join("deep/claude")), Found::Unguarded);
        assert_eq!(look(&around), Found::Unguarded);
        mode(&open, 0o755);

        // A link in the target that goes back up with `..`.
        symlink("../../claude", inner.join("back")).unwrap();
        assert_eq!(look(&links.join("deep/back")), program(&fake.program));
    }
}
