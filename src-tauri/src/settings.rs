//! The user's settings: `settings.json` in the app's config folder
//! (`~/Library/Application Support/dev.cluediff.desktop` on macOS). Only
//! the app writes it; a file that is missing or can't be read means the
//! defaults.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Name of the settings file in the app's config folder.
pub(crate) const FILE_NAME: &str = "settings.json";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Settings {
    /// The git the user chose, as picked (e.g. `/opt/homebrew/bin/git`,
    /// a link that follows upgrades); `None`: ClueDiff looks for one.
    pub(crate) git: Option<PathBuf>,
}

/// The settings in `file`, or the defaults when it is missing or can't be
/// read.
pub(crate) fn load(file: &Path) -> Settings {
    fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Writes `settings` to `file`, creating its folder if needed. Written to a
/// new file next to it first, then moved into place, so a crash never
/// leaves half a file.
pub(crate) fn save(file: &Path, settings: &Settings) -> Result<(), String> {
    let failed = |e: &dyn std::fmt::Display| format!("couldn't save the settings: {e}");
    let folder = file.parent().ok_or_else(|| failed(&"no folder"))?;
    fs::create_dir_all(folder).map_err(|e| failed(&e))?;
    let json = serde_json::to_vec_pretty(settings).map_err(|e| failed(&e))?;
    let mut next = file.as_os_str().to_owned();
    next.push(".new");
    fs::write(&next, json).map_err(|e| failed(&e))?;
    fs::rename(&next, file).map_err(|e| failed(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;

    #[test]
    fn settings_are_kept_and_a_bad_file_means_the_defaults() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-settings").unwrap();
        let file = dir.path().join("config").join(FILE_NAME);
        assert_eq!(load(&file), Settings::default());

        let chosen = Settings {
            git: Some(PathBuf::from("/opt/homebrew/bin/git")),
        };
        save(&file, &chosen).unwrap();
        assert_eq!(load(&file), chosen);
        save(&file, &Settings::default()).unwrap();
        assert_eq!(load(&file), Settings::default());

        fs::write(&file, "not json").unwrap();
        assert_eq!(load(&file), Settings::default());
        // A setting this version doesn't know is ignored.
        fs::write(&file, r#"{"git": "/usr/bin/git", "later": 1}"#).unwrap();
        assert_eq!(load(&file).git, Some(PathBuf::from("/usr/bin/git")));
    }
}
