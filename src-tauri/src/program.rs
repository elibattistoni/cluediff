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
    /// never started. Why, to show after "because": the first file or folder
    /// on the way that isn't safe, and what fixes it.
    Unguarded(String),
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

/// Whether a group is the user's own private one, which may write to a
/// folder like the user (CD-425). Only Linux systems make such groups.
#[cfg(target_os = "linux")]
use crate::private_group::is_private;
#[cfg(not(target_os = "linux"))]
fn is_private(_: u32) -> bool {
    false
}

/// Looks for a program at `path` (absolute). The program is started by the
/// real path [`resolve`] checked, not by `path`, so nothing between the two
/// is read again.
pub(crate) fn look(path: &Path) -> Found {
    look_with(path, &is_private)
}

/// [`look`], with `private` in place of [`is_private`].
fn look_with(path: &Path, private: &dyn Fn(u32) -> bool) -> Found {
    // Through every link at once: is there a file at all?
    if !path.is_absolute() || !std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
        return Found::Nothing;
    }
    match resolve(path, private) {
        Ok(real) if may_execute(&real) => Found::Program(real),
        Ok(_) => Found::Nothing,
        Err(found) => found,
    }
}

/// The real path of `path`, if only the user or an administrator can change
/// where it leads. Walks from the root one name at a time and follows each
/// symlink where it stands, in a folder's name as in the file's (installers
/// make `claude` and Homebrew's `git` links), so every folder really passed through, every link
/// and the file itself are checked with [`unguarded`]. A `..` goes back to a
/// folder already checked.
fn resolve(path: &Path, private: &dyn Fn(u32) -> bool) -> Result<PathBuf, Found> {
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
        Ok(meta) => match unguarded(at, &meta, private) {
            Some(why) => Err(Found::Unguarded(why)),
            None => Ok(meta),
        },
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

/// Why someone other than the user or an administrator could change the
/// file, folder or link at `at`, or `None` when nobody could: it is owned by
/// the user or root, and nobody else can write to it. A link's own mode
/// means nothing (its owner decides where it leads, its folder who may
/// replace it). In a folder with the sticky bit (like `/tmp`) only a file's
/// owner can replace it, so such a folder counts, and what it holds is
/// checked by its own owner.
///
/// A group may write when its members are administrators, or when it is the
/// user's own private group (`private`) and only that group can use its
/// permission bits (see [`bits_are_the_groups`]). macOS's lists aren't read (README,
/// "Known limits"), and a volume that ignores ownership is refused apart
/// (see [`without_owners`]).
fn unguarded(at: &Path, meta: &std::fs::Metadata, private: &dyn Fn(u32) -> bool) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let shown = at.display();
    // SAFETY: geteuid has no failure case and touches no memory.
    let me = unsafe { libc::geteuid() };
    if meta.uid() != me && meta.uid() != 0 {
        return Some(format!("{shown} belongs to another user"));
    }
    // A link stands in its folder, whose volume is already checked.
    if meta.file_type().is_symlink() {
        return None;
    }
    if without_owners(at) {
        return Some(format!(
            "{shown} is on a disk that ignores who owns its files"
        ));
    }
    let mode = meta.mode();
    if meta.is_dir() && mode & 0o1000 != 0 {
        return None;
    }
    let others = mode & 0o002 != 0;
    let group = mode & 0o020 != 0
        && !ADMIN_GROUPS.contains(&meta.gid())
        && !(private(meta.gid()) && bits_are_the_groups(at));
    let who = match (group, others) {
        (false, false) => return None,
        (true, false) => "g",
        (false, true) => "o",
        (true, true) => "go",
    };
    let sudo = if meta.uid() == me { "" } else { "sudo " };
    Some(match quoted(at) {
        Some(path) => {
            format!("others may write to {shown}. To stop that, run `{sudo}chmod {who}-w {path}`")
        }
        None => format!("others may write to {shown}"),
    })
}

/// `path` as one word of a shell command, or `None` when it can't be shown
/// as it is (not UTF-8, or with control characters).
fn quoted(path: &Path) -> Option<String> {
    let path = path.to_str().filter(|p| !p.contains(char::is_control))?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+".contains(c);
    Some(if path.chars().all(plain) {
        path.to_owned()
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    })
}

/// True when the group's permission bits of the file or folder at `path`
/// stand for that group, as this computer knows it, and for nobody else.
/// On a network disk the server decides who is in the group. With an access
/// control list the bits also stand for the users and groups it names.
#[cfg(target_os = "linux")]
fn bits_are_the_groups(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    on_local_disk(&path) && !has_access_list(&path)
}

/// Asked only about a private group's folder, which only Linux has.
#[cfg(not(target_os = "linux"))]
fn bits_are_the_groups(_: &Path) -> bool {
    false
}

/// File systems of a disk of this computer (or of its memory), by the type
/// `statfs` gives (`man 2 statfs`): ext2 to ext4, Btrfs, XFS, F2FS,
/// bcachefs, ZFS, tmpfs. Any other may be a network's, or have rules of its
/// own.
#[cfg(target_os = "linux")]
const LOCAL_DISKS: &[u32] = &[
    0xef53,
    0x9123_683e,
    0x5846_5342,
    0xf2f5_2010,
    0xca45_1a4e,
    0x2fc1_2fc1,
    0x0102_1994,
];

/// True when `path` is on one of [`LOCAL_DISKS`]; false when that can't be
/// told.
#[cfg(target_os = "linux")]
fn on_local_disk(path: &std::ffi::CStr) -> bool {
    // SAFETY: an all-zero statfs is valid; statfs only writes into it.
    let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: plain system call with a valid string and a valid pointer.
    let asked = unsafe { libc::statfs(path.as_ptr(), &mut disk) } == 0;
    // The types are 32-bit numbers in a field that is wider on some systems.
    asked && LOCAL_DISKS.contains(&(disk.f_type as u32))
}

/// True when `path` has a POSIX access control list, or when that can't be
/// told: only "no such attribute" means it has none.
#[cfg(target_os = "linux")]
fn has_access_list(path: &std::ffi::CStr) -> bool {
    // SAFETY: valid, NUL-terminated strings; with size 0 nothing is written.
    let size = unsafe {
        libc::lgetxattr(
            path.as_ptr(),
            c"system.posix_acl_access".as_ptr(),
            std::ptr::null_mut(),
            0,
        )
    };
    size >= 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ENODATA)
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

    /// No group is the user's own private one.
    fn nobodys(_: u32) -> bool {
        false
    }

    /// Whether `look` refuses the program at `path`.
    fn refused(path: &Path) -> bool {
        matches!(look(path), Found::Unguarded(_))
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
        assert_eq!(
            resolve(claude, &nobodys),
            Ok(fs::canonicalize(claude).unwrap())
        );
        // Through the file and back: the system refuses that path too.
        assert_eq!(
            resolve(&claude.join("../claude"), &nobodys),
            Err(Found::Nothing)
        );
        assert_eq!(resolve(&claude.join(".."), &nobodys), Err(Found::Nothing));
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
        assert!(refused(&copy));
        assert!(refused(&links.join("to-shared")));
        // With the sticky bit (like /tmp) only its owner can replace it.
        mode(&shared, 0o1777);
        assert_eq!(look(&copy), program(&copy));
        // Writable by a group that doesn't administer the computer.
        if !ADMIN_GROUPS.contains(&fs::metadata(&shared).unwrap().gid()) {
            mode(&shared, 0o775);
            let found = look_with(&copy, &nobodys);
            assert!(matches!(found, Found::Unguarded(_)), "{found:?}");
        }
        mode(&shared, 0o755);

        // A file anyone can write to.
        mode(&copy, 0o757);
        assert!(refused(&copy));
        assert!(refused(&links.join("to-shared")));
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
        assert!(refused(&through));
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
        assert!(refused(&links.join("deep/claude")));
        assert!(refused(&around));
        mode(&open, 0o755);

        // A link in the target that goes back up with `..`.
        symlink("../../claude", inner.join("back")).unwrap();
        assert_eq!(look(&links.join("deep/back")), program(&fake.program));
    }

    /// `look` with and without the group being the user's private one.
    #[test]
    fn the_users_private_group_may_write() {
        use std::os::unix::fs::MetadataExt;
        let fake = fake();
        let claude = &fake.program;
        let dir = fs::canonicalize(fake.dir.path()).unwrap();
        let group = fs::metadata(&dir).unwrap().gid();
        if ADMIN_GROUPS.contains(&group) {
            return; // May write anyway.
        }
        let own = |gid: u32| gid == group;
        for shared in [&dir, claude] {
            mode(shared, 0o775);
            let found = look_with(claude, &own);
            if cfg!(target_os = "linux") {
                assert_eq!(found, program(claude));
            } else {
                assert!(matches!(found, Found::Unguarded(_)), "{found:?}");
            }
            let found = look_with(claude, &nobodys);
            assert!(matches!(found, Found::Unguarded(_)), "{found:?}");
            // Anyone may write: the group doesn't matter.
            mode(shared, 0o777);
            let found = look_with(claude, &own);
            assert!(matches!(found, Found::Unguarded(_)), "{found:?}");
            mode(shared, 0o755);
        }
    }

    /// Gives user 12345 write access to the folder through an access
    /// control list. The mode then shows it as the group's.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_access_list_is_not_the_private_group() {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::MetadataExt;
        let fake = fake();
        let dir = &fs::canonicalize(fake.dir.path()).unwrap();
        // Without the list the same folder, with the same mode, is fine.
        mode(dir, 0o775);
        assert_eq!(look_with(&fake.program, &|_| true), program(&fake.program));
        mode(dir, 0o755);
        // linux/posix_acl_xattr.h: version 2, then tag, permissions, id.
        let mut list = 2u32.to_le_bytes().to_vec();
        for (tag, perm, id) in [
            (0x01u16, 7u16, u32::MAX), // the owner
            (0x02, 7, 12345),          // a named user
            (0x04, 5, u32::MAX),       // the group
            (0x10, 7, u32::MAX),       // the most anyone named gets
            (0x20, 5, u32::MAX),       // others
        ] {
            list.extend(tag.to_le_bytes());
            list.extend(perm.to_le_bytes());
            list.extend(id.to_le_bytes());
        }
        let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).unwrap();
        // SAFETY: valid strings, and the list's own length.
        let set = unsafe {
            libc::setxattr(
                path.as_ptr(),
                c"system.posix_acl_access".as_ptr(),
                list.as_ptr().cast(),
                list.len(),
                0,
            )
        };
        if set != 0 {
            let e = std::io::Error::last_os_error();
            assert_eq!(e.raw_os_error(), Some(libc::EOPNOTSUPP), "{e}");
            return; // The temporary folder's file system has no lists.
        }
        assert_eq!(fs::metadata(dir).unwrap().mode() & 0o777, 0o775);
        let Found::Unguarded(why) = look_with(&fake.program, &|_| true) else {
            panic!("not refused");
        };
        let this = format!("others may write to {}.", dir.display());
        assert!(why.starts_with(&this), "{why}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_known_local_disks_count() {
        assert!(on_local_disk(c"/") || on_local_disk(c"/tmp"));
        assert!(!on_local_disk(c"/proc"));
        assert!(!on_local_disk(c"/no such place"));
    }

    #[test]
    fn a_refusal_names_the_folder_and_the_fix() {
        let fake = fake();
        let dir = fs::canonicalize(fake.dir.path()).unwrap();
        let folder = dir.join("Ann's tools");
        fs::create_dir(&folder).unwrap();
        let claude = folder.join("claude");
        fs::copy(&fake.program, &claude).unwrap();
        mode(&claude, 0o755);
        for (bits, who) in [(0o757, "o"), (0o777, "go"), (0o775, "g")] {
            use std::os::unix::fs::MetadataExt;
            if ADMIN_GROUPS.contains(&fs::metadata(&folder).unwrap().gid()) && who != "o" {
                continue;
            }
            mode(&folder, bits);
            let Found::Unguarded(why) = look_with(&claude, &nobodys) else {
                panic!("not refused");
            };
            assert!(why.contains(&folder.display().to_string()), "{why}");
            let (_, command) = why.split_once('`').unwrap();
            let command = command.strip_suffix('`').unwrap();
            assert!(command.starts_with(&format!("chmod {who}-w '")), "{why}");
            // The command works as it stands.
            let ran = std::process::Command::new("/bin/sh")
                .args(["-c", command])
                .status();
            assert!(ran.unwrap().success(), "{command}");
            assert_eq!(look_with(&claude, &nobodys), program(&claude));
        }
        assert_eq!(quoted(Path::new("/a/b-1.2")).unwrap(), "/a/b-1.2");
        assert_eq!(quoted(Path::new("/a\n/b")), None);
    }
}
