//! Opt-in "Open with" for local Codex projects. Append just the new
//! table, preserving every existing byte including comments. Validate
//! both versions with a TOML parser. Never return config text in errors.
use crate::settings;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::fs;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Status {
    Enabled,
    Available { launcher: String },
    Blocked { error: String },
}

const CONFLICT: &str = "Can't add ClueDiff without changing an existing setting. Check desktop.custom_file_handlers.cluediff in ~/.codex/config.toml. Nothing changed.";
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
    let icon = format!(
        "data:image/png;base64,{}",
        STANDARD.encode(include_bytes!("../icons/32x32.png"))
    );
    let handler = toml::toml! {
        label = "ClueDiff"
        command = (script)
        icon = (icon)
    };
    if let Some(found) = config
        .get("desktop")
        .and_then(|d| d.get("custom_file_handlers"))
        .and_then(|h| h.get("cluediff"))
    {
        if found.as_table() == Some(&handler) {
            return Ok(None);
        }
        return Err(CONFLICT.into());
    }
    let entry = toml::to_string(&handler).map_err(|_| UNSAFE)?;
    let next = format!("{original}\n[desktop.custom_file_handlers.cluediff]\n{entry}");
    // An inline table can't be extended. An array of tables would put
    // the entry under the wrong parent. In either case leave it alone.
    let parsed: toml::Table = toml::from_str(&next).map_err(|_| CONFLICT)?;
    if parsed
        .get("desktop")
        .and_then(|d| d.get("custom_file_handlers"))
        .and_then(|h| h.get("cluediff"))
        .and_then(|v| v.as_table())
        != Some(&handler)
    {
        return Err(CONFLICT.into());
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
