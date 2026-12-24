//! The user's settings: `settings.json` in the app's config folder
//! (`~/Library/Application Support/dev.cluediff.desktop` on macOS). Only
//! the app writes it; a file that is missing or can't be read means the
//! defaults.

use crate::ask::AgentKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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
    /// The repositories open as tabs, in the tabs' order, as picked (see
    /// `repos.rs`).
    pub(crate) repos: Vec<PathBuf>,
    /// Where each of `repos` led when the user opened it, every link
    /// followed (see `repos.rs`). Apart from `repos`, which an older ClueDiff
    /// reads too: it drops this when it saves, and the next start of this one
    /// then takes where they lead at that moment.
    pub(crate) real_folders: BTreeMap<PathBuf, PathBuf>,
    /// The tab shown last: one of `repos`.
    pub(crate) shown_repo: Option<PathBuf>,
    /// The agent "ask why" asks when both are installed (see `ask.rs`).
    /// One this version doesn't know (from a later ClueDiff) reads as none,
    /// so the other settings still load.
    #[serde(deserialize_with = "known_agent")]
    pub(crate) ask_agent: Option<AgentKind>,
}

/// An agent's name, or `None` for one this version doesn't know.
fn known_agent<'de, D: serde::Deserializer<'de>>(names: D) -> Result<Option<AgentKind>, D::Error> {
    let name = Option::<serde_json::Value>::deserialize(names)?;
    Ok(name.and_then(|name| serde_json::from_value(name).ok()))
}

/// The settings in `file`, or the defaults when it is missing or can't be
/// read.
pub(crate) fn load(file: &Path) -> Settings {
    fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Reads the settings in `file`, applies `change` and saves them, one
/// update at a time: the choice of git and the open tabs are saved by
/// different parts of the app, and neither may undo the other's. One at a
/// time across apps too: two ClueDiffs running at once take turns through a
/// lock on `settings.json.lock` next to the file, so neither saves over a
/// change the other made between its read and its write.
pub(crate) fn update(file: &Path, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
    static UPDATING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // Nothing is held in the lock: a panic can't leave it half-changed.
    let _one_at_a_time = UPDATING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _across_apps =
        lock_between_apps(file).map_err(|e| format!("couldn't save the settings: {e}"))?;
    let mut settings = load(file);
    change(&mut settings);
    save(file, &settings)
}

/// Saves `now` as where the open repository `path` leads (see
/// [`Settings::real_folders`]), unless `file` already says where: returns
/// what it says then. If it can't be saved, what the file says still counts
/// (it is replaced whole, so it can be read without the lock).
pub(crate) fn keep_real_folder(file: &Path, path: &Path, now: PathBuf) -> PathBuf {
    let mut kept = None;
    let saved = update(file, |saved| {
        if saved.repos.iter().any(|open| open == path) {
            let real = saved.real_folders.entry(path.to_owned());
            kept = Some(real.or_insert_with(|| now.clone()).clone());
        }
    });
    if saved.is_err() {
        kept = load(file).real_folders.remove(path);
    }
    kept.unwrap_or(now)
}

/// Takes the lock that two ClueDiffs share for `file` (see `update`); it
/// is let go when the returned file is dropped, or the app ends. The lock
/// file holds nothing, and is never followed if it is a link (on Unix).
pub(crate) fn lock_between_apps(file: &Path) -> std::io::Result<fs::File> {
    let folder = file.parent().ok_or(std::io::ErrorKind::NotFound)?;
    private_folder().create(folder)?;
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".lock");
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let lock = options.open(folder.join(name))?;
    lock.lock()?;
    Ok(lock)
}

/// Writes `settings` to `file`, creating its folder if needed (only the user
/// may read or change a folder ClueDiff creates, on Unix: on Linux the
/// config folder can be set elsewhere with `XDG_CONFIG_HOME`). Written to a
/// new file next to it first, then moved into place, so a crash never
/// leaves half a file. That file has a random name and must not exist yet
/// (`create_new`): a file or link already at that name is never written
/// through, and two ClueDiff windows saving at once can't mix their files.
pub(crate) fn save(file: &Path, settings: &Settings) -> Result<(), String> {
    let failed = |e: &dyn std::fmt::Display| format!("couldn't save the settings: {e}");
    let json = serde_json::to_vec_pretty(settings).map_err(|e| failed(&e))?;
    save_checked(file, &json, || Ok(())).map_err(|e| failed(&e))
}

/// For settings shared with another program, recheck the original
/// immediately before replacing it.
pub(crate) fn save_checked(
    file: &Path,
    bytes: &[u8],
    check: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<()> {
    private_folder().create(
        file.parent()
            .ok_or(std::io::Error::other("no settings folder"))?,
    )?;
    replace_through(file, &new_file_name(file), bytes, check)
}

/// Writes `bytes` to a new file at `next`, then renames it to `file`. If
/// that fails after `next` was created, `next` is removed; a file that was
/// already at `next` (the create is refused) is never touched.
fn replace_through(
    file: &Path,
    next: &Path,
    bytes: &[u8],
    check: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<()> {
    let new = open_new(next)?;
    let written = write_all_to(new, bytes)
        .and_then(|()| check())
        .and_then(|()| fs::rename(next, file));
    if written.is_err() {
        let _ = fs::remove_file(next);
    }
    written
}

/// Creates a folder and those above it that are missing, each one private
/// to the user on Unix. A folder that exists is left as it is.
fn private_folder() -> fs::DirBuilder {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
}

/// `<file>.<random>.new`, next to `file`.
fn new_file_name(file: &Path) -> PathBuf {
    // `RandomState` is seeded from the OS's random generator.
    use std::hash::BuildHasher;
    let random = std::collections::hash_map::RandomState::new().hash_one(0u8);
    let mut name = file.as_os_str().to_owned();
    name.push(format!(".{random:016x}.new"));
    PathBuf::from(name)
}

/// A new file at `path`, which must not exist yet, readable only by the
/// user on Unix.
fn open_new(path: &Path) -> std::io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn write_all_to(mut file: fs::File, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;

    #[test]
    fn a_concurrent_edit_keeps_the_other_writers_settings() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-settings").unwrap();
        let file = dir.path().join("config.toml");
        fs::write(&file, "original").unwrap();
        let result = save_checked(&file, b"ours", || {
            fs::write(&file, "theirs")?;
            Err(std::io::Error::other("changed"))
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), "theirs");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// Another app holding the lock (here another handle on the lock file,
    /// which `flock` and `LockFileEx` treat alike): an update waits for it.
    #[test]
    fn an_update_waits_for_another_app_holding_the_lock() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-settings").unwrap();
        let file = dir.path().join("config").join(FILE_NAME);
        let other = lock_between_apps(&file).unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        let saving = file.clone();
        let updater = std::thread::spawn(move || {
            update(&saving, |s| s.git = Some(PathBuf::from("/usr/bin/git"))).unwrap();
            done.send(()).unwrap();
        });
        let waited = std::time::Duration::from_millis(200);
        assert!(
            finished.recv_timeout(waited).is_err(),
            "saved under another app's lock"
        );
        drop(other);
        finished
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        updater.join().unwrap();
        assert_eq!(load(&file).git, Some(PathBuf::from("/usr/bin/git")));
    }

    #[test]
    fn settings_are_kept_and_a_bad_file_means_the_defaults() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-settings").unwrap();
        let file = dir.path().join("config").join(FILE_NAME);
        assert_eq!(load(&file), Settings::default());

        let chosen = Settings {
            git: Some(PathBuf::from("/opt/homebrew/bin/git")),
            ..Settings::default()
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
        // So is an agent it doesn't know, and the rest still loads.
        fs::write(&file, r#"{"git": "/usr/bin/git", "askAgent": "later"}"#).unwrap();
        assert_eq!(load(&file).git, Some(PathBuf::from("/usr/bin/git")));
        assert_eq!(load(&file).ask_agent, None);
        fs::write(&file, r#"{"askAgent": "codex"}"#).unwrap();
        assert_eq!(load(&file).ask_agent, Some(AgentKind::Codex));
    }

    #[test]
    fn an_update_keeps_the_other_settings() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-settings").unwrap();
        let file = dir.path().join(FILE_NAME);
        update(&file, |s| s.git = Some(PathBuf::from("/usr/bin/git"))).unwrap();
        update(&file, |s| {
            s.repos = vec![PathBuf::from("/work/a"), PathBuf::from("/work/b")];
            s.shown_repo = Some(PathBuf::from("/work/b"));
        })
        .unwrap();
        update(&file, |s| s.git = None).unwrap();
        let saved = load(&file);
        assert_eq!(saved.git, None);
        assert_eq!(
            saved.repos,
            [PathBuf::from("/work/a"), PathBuf::from("/work/b")]
        );
        assert_eq!(saved.shown_repo, Some(PathBuf::from("/work/b")));
        // Saved as the app's other names are: camelCase.
        let json = fs::read_to_string(&file).unwrap();
        assert!(json.contains("\"shownRepo\""), "{json}");
    }

    #[cfg(unix)]
    #[test]
    fn a_save_writes_through_no_link_and_leaves_no_file_behind() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-settings").unwrap();
        let file = dir.path().join(FILE_NAME);
        // A link where the old code wrote its new file: left alone.
        let elsewhere = dir.path().join("elsewhere");
        fs::write(&elsewhere, "untouched").unwrap();
        std::os::unix::fs::symlink(&elsewhere, dir.path().join("settings.json.new")).unwrap();

        let chosen = Settings {
            git: Some(PathBuf::from("/usr/bin/git")),
            ..Settings::default()
        };
        save(&file, &chosen).unwrap();
        assert_eq!(load(&file), chosen);
        assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "untouched");
        let mut names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["elsewhere", "settings.json", "settings.json.new"]);
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o600);
        // A folder the save creates is private too.
        let nested = dir.path().join("config/cluediff").join(FILE_NAME);
        save(&nested, &chosen).unwrap();
        assert_eq!(mode(nested.parent().unwrap()), 0o700);
        assert_eq!(mode(&dir.path().join("config")), 0o700);
        assert_ne!(new_file_name(&file), new_file_name(&file));
    }

    #[test]
    fn a_file_already_at_the_new_name_is_left_alone() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-settings").unwrap();
        let file = dir.path().join(FILE_NAME);
        let taken = dir.path().join("taken.new");
        fs::write(&taken, "someone else's").unwrap();
        assert!(replace_through(&file, &taken, b"{}", || Ok(())).is_err());
        assert_eq!(fs::read_to_string(&taken).unwrap(), "someone else's");
        assert!(!file.exists());
    }
}
