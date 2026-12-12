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
//! - Without a password when the user may write to the folder (Homebrew
//!   on Intel Macs gives it to them); otherwise macOS's own password prompt
//!   (`osascript … with administrator privileges`), the command and the
//!   paths passed as arguments, never put inside the script's text.

use serde::Serialize;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Where the command is installed.
pub const LINK: &str = "/usr/local/bin/cluediff";

/// The script's place inside any ClueDiff app.
const SCRIPT_IN_APP: &str = "ClueDiff.app/Contents/Resources/cluediff";

/// The error of a password prompt the user cancelled: nothing to show.
pub const CANCELLED: &str = "cancelled";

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

/// A change to [`LINK`] that needs an administrator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Privileged {
    /// Link `script` at `link`; `replace`: over a link to another app's script.
    Link {
        script: PathBuf,
        link: PathBuf,
        replace: bool,
    },
    /// Remove the link at `link`.
    Remove { link: PathBuf },
}

/// Installs the command: links `script` at `link`, with `admin` when the
/// user may not write there. `Ok` once it's installed, also if it already was.
pub fn install(
    link: &Path,
    script: &Path,
    admin: impl FnOnce(Privileged) -> Result<(), String>,
) -> Result<(), String> {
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
        Err(e) if needs_admin(&e) => admin(Privileged::Link {
            script: script.to_owned(),
            link: link.to_owned(),
            replace,
        })?,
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
pub fn remove(
    link: &Path,
    script: &Path,
    admin: impl FnOnce(Privileged) -> Result<(), String>,
) -> Result<(), String> {
    match state(link, script) {
        CommandState::Missing => return Ok(()),
        CommandState::Taken => return Err(taken(link)),
        CommandState::Installed | CommandState::OtherApp { .. } => {}
    }
    match std::fs::remove_file(link) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) if needs_admin(&e) => admin(Privileged::Remove {
            link: link.to_owned(),
        })?,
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

/// Whether trying again as an administrator may work: the user may not
/// write to the folder, or it doesn't exist (`/usr/local/bin` on a new
/// Apple silicon Mac).
fn needs_admin(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::NotFound)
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

/// The shell command an administrator runs, and the password prompt's text.
fn privileged_command(change: &Privileged) -> (String, String) {
    match change {
        Privileged::Link {
            script,
            link,
            replace,
        } => {
            let folder = link.parent().unwrap_or(Path::new("/"));
            // `-h`: a link to a folder at `link` is replaced, not entered.
            let ln = if *replace {
                "/bin/ln -sfh"
            } else {
                "/bin/ln -s"
            };
            (
                format!(
                    "/bin/mkdir -p {} && {ln} {} {}",
                    sh_quote(folder),
                    sh_quote(script),
                    sh_quote(link)
                ),
                format!(
                    "ClueDiff wants to install the cluediff command in {}.",
                    folder.display()
                ),
            )
        }
        Privileged::Remove { link } => (
            // Only a link: if a file took its place meanwhile, it stays.
            format!("[ -L {0} ] && /bin/rm -f {0}", sh_quote(link)),
            format!("ClueDiff wants to remove the cluediff command from {}.", {
                link.parent().unwrap_or(Path::new("/")).display()
            }),
        ),
    }
}

/// The AppleScript run by `osascript`: the command and the prompt are its
/// arguments, so neither is ever read as AppleScript.
const ADMIN_SCRIPT: &[&str] = &[
    "on run argv",
    "do shell script (item 1 of argv) with prompt (item 2 of argv) with administrator privileges",
    "end run",
];

/// Makes `change` with macOS's password prompt.
#[cfg(target_os = "macos")]
pub fn as_admin(change: Privileged) -> Result<(), String> {
    let (command, prompt) = privileged_command(&change);
    let mut osascript = std::process::Command::new("/usr/bin/osascript");
    for line in ADMIN_SCRIPT {
        osascript.arg("-e").arg(line);
    }
    let out = osascript
        .arg(command)
        .arg(prompt)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Couldn't ask for the administrator password: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    // AppleScript's "User canceled." (-128).
    if stderr.contains("(-128)") {
        return Err(CANCELLED.to_owned());
    }
    Err(format!(
        "The change as administrator failed: {}",
        stderr.trim()
    ))
}

#[cfg(not(target_os = "macos"))]
pub fn as_admin(_: Privileged) -> Result<(), String> {
    Err("Installing the command is only available on macOS for now.".to_owned())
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

    fn no_admin(change: Privileged) -> Result<(), String> {
        panic!("asked for an administrator: {change:?}")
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
        install(&link, &mine, no_admin).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), mine);
        // Again: nothing to do.
        install(&link, &mine, no_admin).unwrap();
        remove(&link, &mine, no_admin).unwrap();
        assert_eq!(state(&link, &mine), CommandState::Missing);
        remove(&link, &mine, no_admin).unwrap();
    }

    #[test]
    fn replaces_another_apps_link_but_nothing_else() {
        let (_dir, root) = folders();
        let link = root.join("bin/cluediff");
        let mine = script(&root, "a");
        symlink(script(&root, "b"), &link).unwrap();
        install(&link, &mine, no_admin).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), mine);
        assert!(!root.join("bin/.cluediff.cluediff-new").exists());

        fs::remove_file(&link).unwrap();
        fs::write(&link, "someone else's").unwrap();
        let error = install(&link, &mine, no_admin).unwrap_err();
        assert!(error.contains("isn't ClueDiff's"), "{error}");
        let error = remove(&link, &mine, no_admin).unwrap_err();
        assert!(error.contains("isn't ClueDiff's"), "{error}");
        assert_eq!(fs::read_to_string(&link).unwrap(), "someone else's");
    }

    #[test]
    fn asks_an_administrator_when_the_user_may_not_write() {
        let (_dir, root) = folders();
        let bin = root.join("bin");
        let link = bin.join("cluediff");
        let mine = script(&root, "a");
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o555)).unwrap();
        let mut asked = None;
        let error = install(&link, &mine, |change| {
            asked = Some(change);
            Err(CANCELLED.to_owned())
        })
        .unwrap_err();
        assert_eq!(error, CANCELLED);
        assert_eq!(
            asked,
            Some(Privileged::Link {
                script: mine.clone(),
                link: link.clone(),
                replace: false
            })
        );
        // The administrator did it: then it's checked again.
        let made = install(&link, &mine, |_| {
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
            symlink(&mine, &link).map_err(|e| e.to_string())
        });
        assert_eq!(made, Ok(()));
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn asks_an_administrator_when_the_folder_is_missing() {
        let (_dir, root) = folders();
        let link = root.join("missing/bin/cluediff");
        let mut asked = false;
        let error = install(&link, &script(&root, "a"), |_| {
            asked = true;
            Ok(())
        })
        .unwrap_err();
        assert!(asked);
        // The fake administrator made nothing: that's said.
        assert!(error.contains("isn't the ClueDiff command"), "{error}");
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
    fn the_administrators_command_quotes_every_path() {
        let (command, prompt) = privileged_command(&Privileged::Link {
            script: PathBuf::from(
                "/Users/o'neil/Applications/ClueDiff.app/Contents/Resources/cluediff",
            ),
            link: PathBuf::from(LINK),
            replace: false,
        });
        assert_eq!(
            command,
            "/bin/mkdir -p '/usr/local/bin' && /bin/ln -s \
             '/Users/o'\\''neil/Applications/ClueDiff.app/Contents/Resources/cluediff' \
             '/usr/local/bin/cluediff'"
        );
        assert!(prompt.contains("/usr/local/bin"), "{prompt}");
        let (command, _) = privileged_command(&Privileged::Remove {
            link: PathBuf::from(LINK),
        });
        assert_eq!(
            command,
            "[ -L '/usr/local/bin/cluediff' ] && /bin/rm -f '/usr/local/bin/cluediff'"
        );
    }
}
