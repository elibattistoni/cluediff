//! Opt-in "Open with" for local Codex projects. Append just the new
//! table, preserving every existing byte including comments. Validate
//! both versions with a TOML parser. Never return config text in errors.
use crate::settings;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::fs;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Both the panel and Turn on target the default profile only. The ChatGPT
/// app can have a different CODEX_HOME from ClueDiff (docs/codex-opening.md).
pub fn home() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    eligible_home(home, || {
        crate::ask::agent::Agent::find(crate::AgentKind::Codex).is_ok()
    })
}

fn eligible_home(home: PathBuf, has_cli: impl FnOnce() -> bool) -> Option<PathBuf> {
    if !home.is_absolute() {
        return None;
    }
    // Only a missing folder needs the CLI as evidence for first-time setup.
    // Leave unsafe or unreadable paths to read(), which explains the block.
    match fs::symlink_metadata(home.join(".codex")) {
        Err(e) if e.kind() == ErrorKind::NotFound && !has_cli() => None,
        _ => Some(home),
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Status {
    Enabled,
    Available { launcher: String },
    Blocked { error: String },
}

const CONFLICT: &str = "Can't add ClueDiff without changing an existing setting. Check desktop.custom_file_handlers.cluediff in ~/.codex/config.toml. Nothing changed.";
const OTHER_APP: &str = "Open with points to another copy of ClueDiff. To switch, remove only the [desktop.custom_file_handlers.cluediff] table from ~/.codex/config.toml and reopen setup.";
const PARENT: &str = "ClueDiff can't extend the existing desktop or desktop.custom_file_handlers settings in ~/.codex/config.toml. Check their table format. Nothing changed.";
const UNSAFE: &str = "Can't safely edit ~/.codex/config.toml. Check the folder, file and permissions. ClueDiff leaves links alone.";

fn read(folder: &Path) -> Result<Option<String>, String> {
    match fs::symlink_metadata(folder) {
        Ok(m) if !m.is_dir() => return Err(UNSAFE.into()),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(UNSAFE.into()),
        _ => {}
    }
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(folder.join("config.toml"))
    {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        result => result.map_err(|_| UNSAFE)?,
    };
    let meta = file.metadata().map_err(|_| UNSAFE)?;
    if !meta.is_file() || meta.nlink() != 1 || meta.permissions().readonly() {
        return Err(UNSAFE.into());
    }
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut text = String::new();
    if file
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|_| UNSAFE)?
        > LIMIT as usize
    {
        return Err(UNSAFE.into());
    }
    Ok(Some(text))
}

/// None means the same handler is already configured.
fn updated(original: &str, script: &str) -> Result<Option<String>, String> {
    let config: toml::Table = toml::from_str(original)
        .map_err(|_| "Can't parse ~/.codex/config.toml. Fix the TOML before enabling Open with.")?;
    if let Some(found) = config
        .get("desktop")
        .and_then(|d| d.get("custom_file_handlers"))
        .and_then(|h| h.get("cluediff"))
    {
        let entry = found.as_table().ok_or(CONFLICT)?;
        let command = entry
            .get("command")
            .and_then(|v| v.as_str())
            .ok_or(CONFLICT)?;
        if command != script && crate::install::is_app_script(Path::new(command)) {
            return Err(OTHER_APP.into());
        }
        // The bundled PNG can change between releases. Ignore its bytes,
        // but never assume extra fields (e.g. args or input) are harmless.
        if command == script
            && entry.len() == 3
            && entry.get("label").and_then(|v| v.as_str()) == Some("ClueDiff")
            && entry
                .get("icon")
                .and_then(|v| v.as_str())
                .is_some_and(|icon| icon.starts_with("data:image/png;base64,"))
        {
            return Ok(None);
        }
        return Err(CONFLICT.into());
    }
    let icon = format!(
        "data:image/png;base64,{}",
        STANDARD.encode(include_bytes!("../icons/32x32.png"))
    );
    let handler = toml::toml! {
        label = "ClueDiff"
        command = (script)
        icon = (icon)
    };
    let entry = toml::to_string(&handler).map_err(|_| UNSAFE)?;
    let next = format!("{original}\n[desktop.custom_file_handlers.cluediff]\n{entry}");
    // An inline table can't be extended. An array of tables would put
    // the entry under the wrong parent. In either case leave it alone.
    let parsed: toml::Table = toml::from_str(&next).map_err(|_| PARENT)?;
    if parsed
        .get("desktop")
        .and_then(|d| d.get("custom_file_handlers"))
        .and_then(|h| h.get("cluediff"))
        .and_then(|v| v.as_table())
        != Some(&handler)
    {
        return Err(PARENT.into());
    }
    Ok(Some(next))
}

pub fn status(home: &Path, script: &Path) -> Result<Status, String> {
    let original = read(&home.join(".codex"))?.unwrap_or_default();
    let launcher = script.to_str().ok_or(UNSAFE)?;
    Ok(if updated(&original, launcher)?.is_some() {
        Status::Available {
            launcher: launcher.into(),
        }
    } else {
        Status::Enabled
    })
}

pub fn enable(home: &Path, script: &Path) -> Result<(), String> {
    let folder = home.join(".codex");
    let file = folder.join("config.toml");
    let original = read(&folder)?;
    let Some(next) = updated(
        original.as_deref().unwrap_or_default(),
        script.to_str().ok_or(UNSAFE)?,
    )?
    else {
        return Ok(());
    };
    settings::save_checked(&file, next.as_bytes(), || {
        if read(&folder).ok().as_ref() != Some(&original) {
            return Err(std::io::Error::other("Codex settings changed. Try again."));
        }
        Ok(())
    })
    .map_err(|e| format!("Couldn't save ~/.codex/config.toml: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;

    #[test]
    fn the_chatgpt_app_needs_no_cli_or_existing_config_file() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-handler").unwrap();
        let home = dir.path();
        fs::create_dir(home.join(".codex")).unwrap();
        let found = eligible_home(home.into(), || panic!("unexpected CLI lookup")).unwrap();
        let script = Path::new("/app");
        assert!(matches!(
            status(&found, script),
            Ok(Status::Available { .. })
        ));
        assert!(!home.join(".codex/config.toml").exists());
        enable(&found, script).unwrap();
        assert!(matches!(status(&found, script), Ok(Status::Enabled)));
    }

    #[test]
    fn only_a_cli_install_can_start_without_a_profile_folder() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-handler").unwrap();
        let home = dir.path();
        assert_eq!(eligible_home(home.into(), || false), None);
        assert!(!home.join(".codex").exists());
        assert_eq!(eligible_home(home.into(), || true).as_deref(), Some(home));
        assert_eq!(eligible_home("relative".into(), || true), None);
    }

    #[test]
    fn keeps_other_handlers_comments_and_quoted_paths() {
        let before = "# user text\n[desktop.custom_file_handlers.other]\nlabel = 'Other' # keep\n";
        let path = "/Users/Jo \"Doe\"/Applications/ClueDiff.app/Contents/Resources/cluediff";
        let after = updated(before, path).unwrap().unwrap();
        assert!(after.starts_with(before));
        let table: toml::Table = toml::from_str(&after).unwrap();
        let entry = &table["desktop"]["custom_file_handlers"]["cluediff"];
        assert_eq!(entry["command"].as_str(), Some(path));
        assert!(
            entry["icon"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,iVBOR")
        );
        assert_eq!(updated(&after, path), Ok(None));
        assert!(updated(&after, "/different").is_err());
    }

    #[test]
    fn an_older_png_is_fine_but_changed_arguments_are_not() {
        let png = STANDARD.encode(include_bytes!("../icons/128x128.png"));
        let old = format!(
            "[desktop.custom_file_handlers.cluediff]\nlabel = 'ClueDiff'\ncommand = '/app'\nicon = 'data:image/png;base64,{png}'\n"
        );
        assert_eq!(updated(&old, "/app"), Ok(None));
        for extra in ["args = ['--other']", "input = 'json_argument'"] {
            assert_eq!(
                updated(&format!("{old}{extra}"), "/app"),
                Err(CONFLICT.into())
            );
        }
    }

    #[test]
    fn distinguishes_another_app_from_unrelated_commands() {
        let path = "/Applications/ClueDiff.app/Contents/Resources/cluediff";
        let other = updated("", path).unwrap().unwrap();
        assert_eq!(
            updated(&other, &format!("/Users/Jo{path}")),
            Err(OTHER_APP.into())
        );
        let custom = updated("", "/custom").unwrap().unwrap();
        assert_eq!(updated(&custom, path), Err(CONFLICT.into()));
    }

    #[test]
    fn points_to_the_parent_when_no_cluediff_entry_exists() {
        for original in [
            "desktop = { other = true }",
            "[desktop]\ncustom_file_handlers = { other = {} }",
            "[[desktop.custom_file_handlers]]",
            "[[desktop]]",
        ] {
            assert_eq!(updated(original, "/app"), Err(PARENT.into()), "{original}");
        }
        assert!(!PARENT.contains("custom_file_handlers.cluediff"));
    }

    #[test]
    fn never_overwrites_a_conflict_or_reports_config_contents() {
        for original in [
            "invalid = secret",
            "desktop = { secret = true }",
            "[[desktop]]\nsecret = true",
            "[desktop.custom_file_handlers.cluediff]\ncommand = 'secret'",
        ] {
            assert!(!updated(original, "/app").unwrap_err().contains("secret"));
        }
    }

    #[test]
    fn creates_a_private_config_once_and_refuses_links() {
        use std::os::unix::fs::symlink;
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-handler").unwrap();
        let home = dir.path();
        let file = home.join(".codex/config.toml");
        let script = Path::new("/app");
        assert!(matches!(status(home, script), Ok(Status::Available { .. })));
        assert!(!file.exists());
        enable(home, script).unwrap();
        let meta = fs::metadata(&file).unwrap();
        assert_eq!(meta.mode() & 0o077, 0);
        enable(home, script).unwrap();
        assert!(matches!(status(home, script), Ok(Status::Enabled)));
        assert_eq!(meta.ino(), fs::metadata(&file).unwrap().ino());
        fs::rename(&file, home.join("other")).unwrap();
        symlink(home.join("other"), &file).unwrap();
        assert!(enable(home, script).is_err());
        assert!(file.is_symlink());
        symlink(home, home.join(".codex/.codex")).unwrap();
        assert!(enable(&home.join(".codex"), script).is_err());
    }
}
