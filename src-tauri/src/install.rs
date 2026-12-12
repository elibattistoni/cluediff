//! "Use with Claude Code" (Notion CD-399): installs the `cluediff` command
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
fn is_app_script(target: &Path) -> bool {
    target.is_absolute() && target.ends_with(SCRIPT_IN_APP)
}

/// The script of the app running, if it runs from an Applications folder
/// (see the module): `resources` is its `Contents/Resources`.
pub fn app_script(resources: &Path, home: Option<&Path>) -> Result<PathBuf, String> {
    let script = resources.join("cluediff");
    let mut places = vec![PathBuf::from("/Applications").join(SCRIPT_IN_APP)];
    if let Some(home) = home.filter(|home| home.is_absolute()) {
        places.push(home.join("Applications").join(SCRIPT_IN_APP));
    }
    if places.contains(&script) && script.is_file() {
        Ok(script)
    } else {
        Err(
            "Move ClueDiff to your Applications folder and open it from there, then install \
             the command."
                .to_owned(),
        )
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
/// folder, each one shell command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Terminal {
    pub install: String,
    pub remove: String,
}

/// The [`Terminal`] lines for linking `script` at `link`.
pub fn terminal(link: &Path, script: &Path) -> Terminal {
    let replace = matches!(state(link, script), CommandState::OtherApp { .. });
    terminal_lines(link, script, replace)
}

/// The [`Terminal`] lines; `replace`: over a link to another app's script.
fn terminal_lines(link: &Path, script: &Path, replace: bool) -> Terminal {
    let folder = link.parent().unwrap_or(Path::new("/"));
    // `-fh` replaces the link, without entering it if it points to a folder.
    let ln = if replace { "ln -sfh" } else { "ln -s" };
    Terminal {
        install: format!(
            "sudo mkdir -p {} && sudo {ln} {} {}",
            sh_quote(folder),
            sh_quote(script),
            sh_quote(link)
        ),
        remove: format!("sudo rm {}", sh_quote(link)),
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
/// beside it, renamed over it.
fn replace_link(link: &Path, script: &Path) -> std::io::Result<()> {
    let name = link.file_name().ok_or(ErrorKind::InvalidInput)?;
    let mut new_name = std::ffi::OsString::from(".");
    new_name.push(name);
    new_name.push(".cluediff-new");
    let new = link.with_file_name(new_name);
    // A leftover from a run that stopped halfway.
    match std::fs::remove_file(&new) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    std::os::unix::fs::symlink(script, &new)?;
    std::fs::rename(&new, link).inspect_err(|_| {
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
        assert!(!root.join("bin/.cluediff.cluediff-new").exists());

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

    #[test]
    fn installs_only_from_an_applications_folder() {
        let (_dir, root) = folders();
        let resources = root.join("a/ClueDiff.app/Contents/Resources");
        let error = app_script(&resources, Some(&root)).unwrap_err();
        assert!(error.contains("Applications folder"), "{error}");
        let home_apps = root.join("Applications/ClueDiff.app/Contents/Resources");
        fs::create_dir_all(&home_apps).unwrap();
        assert!(
            app_script(&home_apps, Some(&root)).is_err(),
            "no script yet"
        );
        fs::write(home_apps.join("cluediff"), "#!/bin/sh\n").unwrap();
        assert_eq!(
            app_script(&home_apps, Some(&root)),
            Ok(home_apps.join("cluediff"))
        );
        assert!(app_script(&home_apps, None).is_err());
    }

    #[test]
    fn the_terminal_lines_quote_every_path() {
        let lines = terminal_lines(
            Path::new(LINK),
            Path::new("/Users/o'neil/Applications/ClueDiff.app/Contents/Resources/cluediff"),
            false,
        );
        assert_eq!(
            lines.install,
            "sudo mkdir -p '/usr/local/bin' && sudo ln -s \
             '/Users/o'\\''neil/Applications/ClueDiff.app/Contents/Resources/cluediff' \
             '/usr/local/bin/cluediff'"
        );
        assert_eq!(lines.remove, "sudo rm '/usr/local/bin/cluediff'");
    }

    #[test]
    fn the_terminal_line_replaces_another_apps_link() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        symlink(script(&root, "b"), &link).unwrap();
        let lines = terminal(&link, &script(&root, "a"));
        assert!(lines.install.contains("sudo ln -sfh "), "{}", lines.install);
    }
}
