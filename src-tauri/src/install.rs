//! "Use with Claude Code / Codex" (Notion CD-399): installs the `cluediff` command
//! from the app, as VS Code installs `code`.
//!
//! The script ships inside the app (`Contents/Resources/cluediff`, from
//! `scripts/cluediff`). Installing links it into [`LINK`]: `/usr/local/bin`
//! is in `/etc/paths` on every Mac, so every shell and Claude Code's button
//! find it, which `~/.local/bin` isn't. A link, not a copy: an app update
//! updates the command too.
//!
//! - Only a link to a ClueDiff app's own script is ever replaced or
//!   removed; any other file at [`LINK`] is left alone and named.
//! - Only from the app in an Applications folder, the copies the script
//!   itself opens: not from a test build, nor from a copy macOS runs from
//!   a random folder (App Translocation, for a downloaded app not moved).
//! - The app never runs anything as an administrator. Where the user may
//!   write to the folder (Homebrew on Intel Macs gives it to them), its
//!   button makes the link. Otherwise the panel shows a [`Terminal`] line
//!   with `sudo`, which the user pastes into Terminal: Terminal asks for the
//!   password, ClueDiff never sees it. macOS's own password prompt for apps
//!   (`osascript … with administrator privileges`) was tried and dropped
//!   (CD-399, 12 Dec 2026): it warns "Apple could not verify this script is
//!   free of malware", which would put users off.

use serde::Serialize;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Where the command is installed.
pub const LINK: &str = "/usr/local/bin/cluediff";

/// The script's place inside any ClueDiff app.
const SCRIPT_IN_APP: &str = "ClueDiff.app/Contents/Resources/cluediff";

/// What is at [`LINK`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CommandState {
    /// Nothing.
    Missing,
    /// A link to this app's script.
    Installed,
    /// A link to the script of another ClueDiff app (e.g. one moved or a
    /// test build): installing replaces it.
    OtherApp { target: String },
    /// Something else, never touched.
    Taken,
}

/// What [`LINK`] is, for the script at `script`.
pub fn state(link: &Path, script: &Path) -> CommandState {
    let Ok(meta) = std::fs::symlink_metadata(link) else {
        return CommandState::Missing;
    };
    if !meta.file_type().is_symlink() {
        return CommandState::Taken;
    }
    match std::fs::read_link(link) {
        Ok(target) if target == script => CommandState::Installed,
        Ok(target) if is_app_script(&target) => CommandState::OtherApp {
            target: target.display().to_string(),
        },
        _ => CommandState::Taken,
    }
}

/// Whether `target` is the script inside a ClueDiff app.
pub(crate) fn is_app_script(target: &Path) -> bool {
    target.is_absolute() && target.ends_with(SCRIPT_IN_APP)
}

/// Whether the app with these `Contents/Resources` is in an Applications folder.
pub fn in_applications(resources: &Path, home: Option<&Path>) -> bool {
    let script = resources.join("cluediff");
    let mut places = vec![PathBuf::from("/Applications").join(SCRIPT_IN_APP)];
    if let Some(home) = home.filter(|home| home.is_absolute()) {
        places.push(home.join("Applications").join(SCRIPT_IN_APP));
    }
    places.contains(&script)
}

/// The script of the app running, if it runs from an Applications folder
/// (see the module): `resources` is its `Contents/Resources`.
pub fn app_script(resources: &Path, home: Option<&Path>) -> Result<PathBuf, String> {
    let script = resources.join("cluediff");
    if !in_applications(resources, home) {
        Err(
            "Move ClueDiff to your Applications folder and open it from there, then install \
             the command."
                .to_owned(),
        )
    } else if !script.is_file() {
        Err(
            "ClueDiff's command is missing from this app. Download ClueDiff again and replace \
             the app."
                .to_owned(),
        )
    } else {
        Ok(script)
    }
}

/// Whether the user may make and remove [`LINK`] without a password: its
/// folder exists and they may write to it.
pub fn can_write(link: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Some(folder) = link.parent() else {
        return false;
    };
    let Ok(folder) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `folder` is a valid C string that lives through the call.
    unsafe { libc::access(folder.as_ptr(), libc::W_OK) == 0 }
}

/// The lines to paste into Terminal where the user may not write to the
/// folder, each one shell command; `None` where it doesn't apply (no install
/// over a link already there: it's removed first, then installed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Terminal {
    pub install: Option<String>,
    pub remove: Option<String>,
}

/// The [`Terminal`] lines for what is at `link` now.
pub fn terminal(link: &Path, script: &Path) -> Terminal {
    match state(link, script) {
        CommandState::Missing => terminal_lines(link, script, None),
        CommandState::Installed => terminal_lines(link, script, Some(script)),
        CommandState::OtherApp { target } => terminal_lines(link, script, Some(Path::new(&target))),
        CommandState::Taken => Terminal {
            install: None,
            remove: None,
        },
    }
}

/// The [`Terminal`] lines; `current`: the ClueDiff script `link` points to,
/// if it's there.
///
/// Each line checks `link` again when it runs, not only when the panel drew
/// it: between the copy and the paste something else may take the name.
/// Installing names the folder, not the link: `ln` then adds the script's
/// name (the link's own, see the test) and fails on anything already there,
/// a folder included, never writing into it. Removing removes only the exact
/// link the panel saw. Neither overwrites anything (no `-f`).
fn terminal_lines(link: &Path, script: &Path, current: Option<&Path>) -> Terminal {
    let folder = link.parent().unwrap_or(Path::new("/"));
    let quoted = sh_quote(link);
    Terminal {
        install: current.is_none().then(|| {
            format!(
                "sudo mkdir -p {} && sudo ln -s {} {}",
                sh_quote(folder),
                sh_quote(script),
                sh_quote(&folder.join(""))
            )
        }),
        remove: current.map(|target| {
            format!(
                "[ \"$(readlink {quoted})\" = {} ] && sudo rm {quoted}",
                sh_quote(target)
            )
        }),
    }
}

/// Installs the command: links `script` at `link`. `Ok` once it's
/// installed, also if it already was.
pub fn install(link: &Path, script: &Path) -> Result<(), String> {
    let replace = match state(link, script) {
        CommandState::Installed => return Ok(()),
        CommandState::Taken => return Err(taken(link)),
        CommandState::Missing => false,
        CommandState::OtherApp { .. } => true,
    };
    let tried = if replace {
        replace_link(link, script)
    } else {
        std::os::unix::fs::symlink(script, link)
    };
    match tried {
        Ok(()) => {}
        Err(e) if needs_password(&e) => return Err(password(link)),
        Err(e) => return Err(format!("Couldn't install {}: {e}", link.display())),
    }
    match state(link, script) {
        CommandState::Installed => Ok(()),
        _ => Err(format!(
            "{} isn't the ClueDiff command after installing.",
            link.display()
        )),
    }
}

/// Removes the command, only if it's a link to a ClueDiff app's script.
pub fn remove(link: &Path, script: &Path) -> Result<(), String> {
    match state(link, script) {
        CommandState::Missing => return Ok(()),
        CommandState::Taken => return Err(taken(link)),
        CommandState::Installed | CommandState::OtherApp { .. } => {}
    }
    match std::fs::remove_file(link) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) if needs_password(&e) => return Err(password(link)),
        Err(e) => return Err(format!("Couldn't remove {}: {e}", link.display())),
    }
    match state(link, script) {
        CommandState::Missing => Ok(()),
        _ => Err(format!("{} is still there.", link.display())),
    }
}

fn taken(link: &Path) -> String {
    format!(
        "{} is already there and isn't ClueDiff's: ClueDiff leaves it as it is.",
        link.display()
    )
}

/// Whether it needs an administrator: the user may not write to the
/// folder, or it doesn't exist (`/usr/local/bin` on a new Apple silicon Mac).
fn needs_password(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::NotFound)
}

fn password(link: &Path) -> String {
    format!(
        "ClueDiff can't change {} without your password: use the Terminal line instead.",
        link.parent().unwrap_or(Path::new("/")).display()
    )
}

/// Replaces the link at `link` with one to `script` in one step: a new link
/// beside it, renamed over it. The new link's name carries this process's
/// id, and anything already at that name is left alone: making the link then
/// fails. Just before the rename, `link` must still be a link to a ClueDiff
/// app's script; otherwise nothing is replaced.
fn replace_link(link: &Path, script: &Path) -> std::io::Result<()> {
    let name = link.file_name().ok_or(ErrorKind::InvalidInput)?;
    let mut new_name = std::ffi::OsString::from(".");
    new_name.push(name);
    new_name.push(format!(".cluediff-new-{}", std::process::id()));
    let new = link.with_file_name(new_name);
    std::os::unix::fs::symlink(script, &new)?;
    let still_ours = matches!(
        state(link, script),
        CommandState::Installed | CommandState::OtherApp { .. }
    );
    let replaced = if still_ours {
        std::fs::rename(&new, link)
    } else {
        Err(std::io::Error::new(
            ErrorKind::AlreadyExists,
            "it changed and isn't a ClueDiff link any more",
        ))
    };
    replaced.inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })
}

/// A path as one word for `sh`.
fn sh_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// A folder with two apps' scripts and an empty `bin`.
    fn folders() -> (TempDir, PathBuf) {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-install").unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        for app in ["a", "b"] {
            let resources = root.join(app).join("ClueDiff.app/Contents/Resources");
            fs::create_dir_all(&resources).unwrap();
            fs::write(resources.join("cluediff"), "#!/bin/sh\n").unwrap();
        }
        fs::create_dir_all(root.join("bin")).unwrap();
        (dir, root)
    }

    fn script(root: &Path, app: &str) -> PathBuf {
        root.join(app).join(SCRIPT_IN_APP)
    }

    #[test]
    fn reads_what_is_at_the_link() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        let mine = script(&root, "a");
        assert_eq!(state(&link, &mine), CommandState::Missing);
        symlink(&mine, &link).unwrap();
        assert_eq!(state(&link, &mine), CommandState::Installed);
        let other = script(&root, "b");
        assert_eq!(
            state(&link, &other),
            CommandState::OtherApp {
                target: mine.display().to_string()
            }
        );
        fs::remove_file(&link).unwrap();
        symlink(root.join("elsewhere/cluediff"), &link).unwrap();
        assert_eq!(state(&link, &mine), CommandState::Taken);
        fs::remove_file(&link).unwrap();
        fs::write(&link, "someone else's").unwrap();
        assert_eq!(state(&link, &mine), CommandState::Taken);
    }

    #[test]
    fn a_relative_link_is_not_an_apps_script() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        symlink("../a/ClueDiff.app/Contents/Resources/cluediff", &link).unwrap();
        assert_eq!(state(&link, &script(&root, "a")), CommandState::Taken);
    }

    #[test]
    fn installs_and_removes_a_link_where_the_user_may_write() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        let mine = script(&root, "a");
        install(&link, &mine).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), mine);
        // Again: nothing to do.
        install(&link, &mine).unwrap();
        remove(&link, &mine).unwrap();
        assert_eq!(state(&link, &mine), CommandState::Missing);
        remove(&link, &mine).unwrap();
    }

    #[test]
    fn replaces_another_apps_link_but_nothing_else() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        let mine = script(&root, "a");
        symlink(script(&root, "b"), &link).unwrap();
        install(&link, &mine).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), mine);
        let leftovers: Vec<_> = fs::read_dir(root.join("bin"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(leftovers, ["cluediff"]);

        fs::remove_file(&link).unwrap();
        fs::write(&link, "someone else's").unwrap();
        let error = install(&link, &mine).unwrap_err();
        assert!(error.contains("isn't ClueDiff's"), "{error}");
        let error = remove(&link, &mine).unwrap_err();
        assert!(error.contains("isn't ClueDiff's"), "{error}");
        assert_eq!(fs::read_to_string(&link).unwrap(), "someone else's");
    }

    #[test]
    fn says_to_use_terminal_when_the_user_may_not_write() {
        let (_dir, root) = folders();
        let bin = root.join("bin");
        let link = bin.join("cluediff");
        let mine = script(&root, "a");
        assert!(can_write(&link));
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o555)).unwrap();
        assert!(!can_write(&link));
        let error = install(&link, &mine).unwrap_err();
        assert!(error.contains("Terminal line"), "{error}");
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&mine, &link).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o555)).unwrap();
        let error = remove(&link, &mine).unwrap_err();
        assert!(error.contains("Terminal line"), "{error}");
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(state(&link, &mine), CommandState::Installed);
    }

    #[test]
    fn a_missing_folder_needs_terminal_too() {
        let (_dir, root) = folders();
        let link = root.join("missing/bin/cluediff");
        assert!(!can_write(&link));
        let error = install(&link, &script(&root, "a")).unwrap_err();
        assert!(error.contains("Terminal line"), "{error}");
    }

    /// The launcher, run through the link: it opens the app the link points
    /// into, not the copy in `/Applications` that it would look at first.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_command_opens_the_app_its_link_points_into() {
        let (_dir, root) = folders();
        let resources = root.join("Applications/ClueDiff.app/Contents/Resources");
        fs::create_dir_all(&resources).unwrap();
        let script = resources.join("cluediff");
        let launcher = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/cluediff");
        crate::testing::write_script(&script, &fs::read_to_string(launcher).unwrap());
        let link = root.join("bin/cluediff");
        symlink(&script, &link).unwrap();
        // A fake `open` that says what it was asked to open.
        let fake = root.join("fake");
        fs::create_dir_all(&fake).unwrap();
        crate::testing::write_script(
            &fake.join("open"),
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$SEEN\"\n",
        );
        let worktree = root.join("worktree");
        fs::create_dir_all(worktree.join(".git")).unwrap();
        let seen = root.join("seen");
        let status = std::process::Command::new(&link)
            .arg(&worktree)
            .env_clear()
            .env("HOME", root.join("elsewhere"))
            .env("PATH", format!("{}:/usr/bin:/bin", fake.display()))
            .env("SEEN", &seen)
            .status()
            .unwrap();
        assert!(status.success());
        let asked = fs::read_to_string(&seen).unwrap();
        assert_eq!(
            asked.lines().collect::<Vec<_>>(),
            [
                "-a",
                &root.join("Applications/ClueDiff.app").display().to_string(),
                &worktree.display().to_string()
            ]
        );
    }

    #[test]
    fn installs_only_from_an_applications_folder() {
        let (_dir, root) = folders();
        let resources = root.join("a/ClueDiff.app/Contents/Resources");
        let error = app_script(&resources, Some(&root)).unwrap_err();
        assert!(error.contains("Applications folder"), "{error}");
        let home_apps = root.join("Applications/ClueDiff.app/Contents/Resources");
        fs::create_dir_all(&home_apps).unwrap();
        // In place but without its script: moving the app wouldn't help.
        let error = app_script(&home_apps, Some(&root)).unwrap_err();
        assert!(error.contains("missing from this app"), "{error}");
        assert!(in_applications(&home_apps, Some(&root)));
        assert!(!in_applications(&resources, Some(&root)));
        fs::write(home_apps.join("cluediff"), "#!/bin/sh\n").unwrap();
        assert_eq!(
            app_script(&home_apps, Some(&root)),
            Ok(home_apps.join("cluediff"))
        );
        assert!(app_script(&home_apps, None).is_err());
    }

    #[test]
    fn the_terminal_lines_quote_every_path() {
        let script =
            Path::new("/Users/o'neil/Applications/ClueDiff.app/Contents/Resources/cluediff");
        let lines = terminal_lines(Path::new(LINK), script, None);
        assert_eq!(
            lines.install.as_deref(),
            Some(
                "sudo mkdir -p '/usr/local/bin' && sudo ln -s \
                 '/Users/o'\\''neil/Applications/ClueDiff.app/Contents/Resources/cluediff' \
                 '/usr/local/bin/'"
            )
        );
        assert_eq!(lines.remove, None);
        let lines = terminal_lines(Path::new(LINK), script, Some(script));
        assert_eq!(lines.install, None);
        assert_eq!(
            lines.remove.as_deref(),
            Some(
                "[ \"$(readlink '/usr/local/bin/cluediff')\" = \
                 '/Users/o'\\''neil/Applications/ClueDiff.app/Contents/Resources/cluediff' ] \
                 && sudo rm '/usr/local/bin/cluediff'"
            )
        );
    }

    #[test]
    fn installing_by_the_folder_gives_the_links_own_name() {
        assert_eq!(
            Path::new(LINK).file_name(),
            Path::new(SCRIPT_IN_APP).file_name()
        );
    }

    #[test]
    fn the_terminal_lines_follow_whats_at_the_link() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        let (mine, other) = (script(&root, "a"), script(&root, "b"));
        let lines = terminal(&link, &mine);
        assert!(lines.install.is_some() && lines.remove.is_none());
        symlink(&mine, &link).unwrap();
        let lines = terminal(&link, &mine);
        assert!(lines.install.is_none());
        assert!(lines.remove.unwrap().contains(&mine.display().to_string()));
        // Another copy's link: removed first (with its own target), then installed.
        let lines = terminal(&link, &other);
        assert!(lines.install.is_none());
        assert!(lines.remove.unwrap().contains(&mine.display().to_string()));
        fs::remove_file(&link).unwrap();
        fs::write(&link, "someone else's").unwrap();
        assert_eq!(
            terminal(&link, &mine),
            Terminal {
                install: None,
                remove: None
            }
        );
    }

    /// Runs a Terminal line as written, without `sudo`.
    fn run_line(line: &str) -> bool {
        std::process::Command::new("/bin/sh")
            .args(["-c", &line.replace("sudo ", "")])
            .status()
            .unwrap()
            .success()
    }

    #[test]
    fn the_install_line_never_writes_over_or_into_what_took_the_name() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        let mine = script(&root, "a");
        let line = terminal_lines(&link, &mine, None).install.unwrap();
        // A folder, a link to one, someone else's link: all stay as they are.
        fs::create_dir(&link).unwrap();
        assert!(!run_line(&line));
        assert_eq!(fs::read_dir(&link).unwrap().count(), 0);
        fs::remove_dir(&link).unwrap();
        let folder = root.join("folder");
        fs::create_dir(&folder).unwrap();
        symlink(&folder, &link).unwrap();
        assert!(!run_line(&line));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_file(&link).unwrap();
        symlink(root.join("elsewhere"), &link).unwrap();
        assert!(!run_line(&line));
        assert_eq!(fs::read_link(&link).unwrap(), root.join("elsewhere"));
        // Nothing there: it installs.
        fs::remove_file(&link).unwrap();
        assert!(run_line(&line));
        assert_eq!(state(&link, &mine), CommandState::Installed);
    }

    #[test]
    fn the_remove_line_removes_only_the_link_the_panel_saw() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        let mine = script(&root, "a");
        let line = terminal_lines(&link, &mine, Some(&mine)).remove.unwrap();
        // Since then: someone else's link, or a file.
        symlink(root.join("elsewhere"), &link).unwrap();
        assert!(!run_line(&line));
        assert_eq!(fs::read_link(&link).unwrap(), root.join("elsewhere"));
        fs::remove_file(&link).unwrap();
        fs::write(&link, "someone else's").unwrap();
        assert!(!run_line(&line));
        assert_eq!(fs::read_to_string(&link).unwrap(), "someone else's");
        // Still ClueDiff's link: removed.
        fs::remove_file(&link).unwrap();
        symlink(&mine, &link).unwrap();
        assert!(run_line(&line));
        assert_eq!(state(&link, &mine), CommandState::Missing);
    }

    #[test]
    fn replacing_leaves_a_file_at_the_new_links_name_alone() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        symlink(script(&root, "b"), &link).unwrap();
        let new = root.join(format!("bin/.cluediff.cluediff-new-{}", std::process::id()));
        fs::write(&new, "someone else's").unwrap();
        assert!(install(&link, &script(&root, "a")).is_err());
        assert_eq!(fs::read_to_string(&new).unwrap(), "someone else's");
        assert_eq!(fs::read_link(&link).unwrap(), script(&root, "b"));
    }
}
