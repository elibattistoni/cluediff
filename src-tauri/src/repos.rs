//! Repositories the user opened, behind opaque ids: the app's tabs.
//!
//! The page never names a repository by path: `pick_repo` stores the folder
//! the user chose here and hands the page an id, and every git command takes
//! that id. A compromised page can then only read repositories the user
//! opened, never an arbitrary folder.
//!
//! Open repositories are the app's tabs, in order. They are saved in the
//! settings file (`settings.rs`), with the tab shown last, and opened again
//! at the next start (T170): a folder stays approved while its tab is open,
//! across restarts, and closing the tab withdraws it. The page can close a
//! tab, show one, or open a verified worktree of an open repository.
//! Only the folder picker or the system (`open.rs`) adds a new repository.
//!
//! Ids only index folders already approved, so they don't need to be secret
//! or unguessable: a counter is enough.

use crate::settings::{self, Settings};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Opaque handle for an open repository, e.g. `"repo-1"`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RepoId(String);

/// What `pick_repo` returns: the id for later calls, the path for display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PickedRepo {
    pub id: RepoId,
    pub path: String,
}

/// What `open_repos` returns: the tabs in order, and the one shown last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpenRepos {
    pub repos: Vec<PickedRepo>,
    pub shown: Option<RepoId>,
}

/// The open repositories, for the app's lifetime.
#[derive(Default)]
pub struct Repos(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// In the tabs' order.
    open: Vec<(RepoId, PathBuf)>,
    shown: Option<RepoId>,
    next: u64,
    /// The settings file; `None` (in tests) saves nothing.
    settings: Option<PathBuf>,
    /// Folders closed whose close couldn't be saved: the settings file may
    /// still list them. Every later save takes them out too.
    unsaved_closes: Vec<PathBuf>,
}

impl Inner {
    /// Approves `path` as the last tab and returns its id. Opening the same
    /// folder again returns the same id and keeps its place.
    fn add(&mut self, path: PathBuf) -> RepoId {
        if let Some((id, _)) = self.open.iter().find(|(_, p)| *p == path) {
            return id.clone();
        }
        self.next += 1;
        let id = RepoId(format!("repo-{}", self.next));
        self.open.push((id.clone(), path));
        id
    }

    /// Applies one change to the tabs saved in the settings file, as the
    /// file is now: another ClueDiff running at the same time may have
    /// saved its own changes, which a whole list written from this one's
    /// memory would undo (e.g. bring back a tab it closed).
    /// Closes that couldn't be saved before are saved with it.
    fn save(&mut self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let Some(file) = &self.settings else {
            return Ok(());
        };
        let closed = &self.unsaved_closes;
        let saved = settings::update(file, |saved| {
            change(saved);
            for path in closed {
                saved.repos.retain(|open| open != path);
                if saved.shown_repo.as_ref() == Some(path) {
                    saved.shown_repo = None;
                }
            }
        });
        if saved.is_ok() {
            self.unsaved_closes.clear();
        }
        saved
    }

    fn path(&self, id: &RepoId) -> Option<PathBuf> {
        self.open
            .iter()
            .find(|(open, _)| open == id)
            .map(|(_, path)| path.clone())
    }
}

impl Repos {
    /// Opens the tabs saved in `file` (the app's settings file), once at
    /// start, and saves to it from now on. The folders aren't looked at
    /// here: one gone since shows git's error in its tab.
    pub fn load(&self, file: PathBuf) {
        self.restore(settings::load(&file));
        self.lock().settings = Some(file);
    }

    fn restore(&self, saved: Settings) {
        let mut inner = self.lock();
        // Only UTF-8 paths, as `pick` approves (a file changed by hand
        // could hold another).
        for path in saved.repos {
            if path.to_str().is_some() {
                inner.add(path);
            }
        }
        inner.shown = saved.shown_repo.and_then(|shown| {
            inner
                .open
                .iter()
                .find(|(_, path)| *path == shown)
                .map(|(id, _)| id.clone())
        });
    }

    /// The folder behind `id`; an error for an id that isn't open.
    pub fn path(&self, id: &RepoId) -> Result<PathBuf, String> {
        self.lock()
            .path(id)
            .ok_or_else(|| "unknown repository: open it again".to_owned())
    }

    /// The open tabs, in order, and the one shown last.
    pub fn open(&self) -> OpenRepos {
        let inner = self.lock();
        OpenRepos {
            repos: inner
                .open
                .iter()
                .filter_map(|(id, path)| picked(id, path))
                .collect(),
            shown: inner.shown.clone(),
        }
    }

    /// Approves a folder the user picked, as the tab shown (a new one goes
    /// last), and saves the tabs. Only UTF-8 paths for now: the page shows
    /// the path, and git's other paths are sent to it as text too.
    ///
    /// A failed save doesn't stop the tab from opening: it is just not
    /// remembered.
    pub fn pick(&self, path: &Path) -> Result<PickedRepo, String> {
        self.pick_from(None, path)
    }

    /// A worktree checked by the caller must still have an open source
    /// tab when added. Check and add under the same lock as close.
    pub fn pick_from(&self, source: Option<&RepoId>, path: &Path) -> Result<PickedRepo, String> {
        let display = path
            .to_str()
            .ok_or_else(|| "the folder's path is not valid UTF-8".to_owned())?
            .to_owned();
        let mut inner = self.lock();
        if source.is_some_and(|id| inner.path(id).is_none()) {
            return Err("The repository was closed.".to_owned());
        }
        let id = inner.add(path.to_path_buf());
        inner.shown = Some(id.clone());
        let picked = path.to_path_buf();
        // Opened again: no longer a close to save.
        inner.unsaved_closes.retain(|closed| *closed != picked);
        let _ = inner.save(|saved| {
            if !saved.repos.contains(&picked) {
                saved.repos.push(picked.clone());
            }
            saved.shown_repo = Some(picked);
        });
        Ok(PickedRepo { id, path: display })
    }

    /// Closes the tab `id`: its folder is no longer approved, and later
    /// calls with `id` fail, even if the save fails. An id that isn't open
    /// is ignored. The error says the save failed: the tab would then open
    /// again at the next start, approved, so the page tells the user. Every
    /// later save tries again; `Ok` means no close is left unsaved.
    pub fn close(&self, id: &RepoId) -> Result<(), String> {
        let mut inner = self.lock();
        let Some(closed) = inner.path(id) else {
            return Ok(());
        };
        inner.open.retain(|(open, _)| open != id);
        if inner.shown.as_ref() == Some(id) {
            inner.shown = None;
        }
        if !inner.unsaved_closes.contains(&closed) {
            inner.unsaved_closes.push(closed);
        }
        // The close itself is one of the unsaved closes `save` takes out.
        inner.save(|_| {})
    }

    /// Remembers `id` as the tab shown, for the next start. An id that
    /// isn't open is ignored, as is a failed save (the next start then shows
    /// another tab).
    pub fn show(&self, id: &RepoId) {
        let mut inner = self.lock();
        let Some(shown) = inner.path(id) else {
            return;
        };
        if inner.shown.as_ref() == Some(id) {
            return;
        }
        inner.shown = Some(id.clone());
        let _ = inner.save(|saved| {
            // Not a tab another ClueDiff closed meanwhile.
            if saved.repos.contains(&shown) {
                saved.shown_repo = Some(shown);
            }
        });
    }

    /// A panic while the lock was held can't leave the list half-written
    /// (every change is one push, retain or assignment), so a poisoned lock
    /// is still usable.
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Whether nothing is at `path` any more. Only the system saying so counts:
/// a folder that can't be looked at (e.g. no permission) isn't gone, and
/// reading it says why.
pub fn folder_gone(path: &Path) -> bool {
    matches!(std::fs::metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// A tab as the page gets it; `None` for a path that isn't UTF-8 (never
/// approved, see `restore`).
fn picked(id: &RepoId, path: &Path) -> Option<PickedRepo> {
    Some(PickedRepo {
        id: id.clone(),
        path: path.to_str()?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;

    fn add(repos: &Repos, path: &str) -> RepoId {
        repos.lock().add(PathBuf::from(path))
    }

    #[test]
    fn a_folder_is_gone_only_when_nothing_is_there() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-repos").unwrap();
        let folder = dir.path().join("worktree");
        std::fs::create_dir(&folder).unwrap();
        assert!(!folder_gone(&folder));
        std::fs::remove_dir(&folder).unwrap();
        assert!(folder_gone(&folder));
    }

    #[test]
    fn returns_the_picked_folder_for_its_id() {
        let repos = Repos::default();
        let a = add(&repos, "/work/a");
        let b = add(&repos, "/work/b");
        assert_ne!(a, b);
        assert_eq!(repos.path(&a).unwrap(), PathBuf::from("/work/a"));
        assert_eq!(repos.path(&b).unwrap(), PathBuf::from("/work/b"));
    }

    #[test]
    fn gives_the_same_folder_the_same_id() {
        let repos = Repos::default();
        let first = add(&repos, "/work/a");
        assert_eq!(add(&repos, "/work/a"), first);
    }

    #[test]
    fn rejects_ids_it_never_issued() {
        let repos = Repos::default();
        add(&repos, "/work/a");
        for forged in ["repo-2", "repo-0", "", "/work/a", "/etc"] {
            let err = repos.path(&RepoId(forged.to_owned())).unwrap_err();
            assert!(err.contains("unknown repository"), "{forged}: {err}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_non_utf8_folder_without_approving_it() {
        use std::os::unix::ffi::OsStrExt;
        let repos = Repos::default();
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/work/\xff"));
        assert!(repos.pick(path).unwrap_err().contains("UTF-8"));
        assert!(repos.lock().open.is_empty());
    }

    #[test]
    fn serializes_the_id_as_a_plain_string() {
        let picked = Repos::default().pick(Path::new("/work/a")).unwrap();
        assert_eq!(
            serde_json::to_string(&picked).unwrap(),
            r#"{"id":"repo-1","path":"/work/a"}"#
        );
        let id: RepoId = serde_json::from_str(r#""repo-1""#).unwrap();
        assert_eq!(id, picked.id);
    }

    #[test]
    fn a_review_after_the_source_tab_closed_cannot_add_a_tab() {
        let repos = Repos::default();
        let source = repos.pick(Path::new("/work/a")).unwrap();
        let target = Path::new("/work/b");
        let picked = repos.pick_from(Some(&source.id), target).unwrap();
        assert_eq!(repos.pick(target).unwrap(), picked);
        repos.close(&source.id).unwrap();
        assert!(
            repos
                .pick_from(Some(&source.id), Path::new("/work/c"))
                .is_err()
        );
        assert_eq!(repos.open().repos, [picked]);
    }

    #[test]
    fn a_closed_tab_is_no_longer_approved() {
        let repos = Repos::default();
        let a = repos.pick(Path::new("/work/a")).unwrap().id;
        let b = repos.pick(Path::new("/work/b")).unwrap().id;
        repos.close(&a).unwrap();
        assert!(repos.path(&a).unwrap_err().contains("unknown repository"));
        assert_eq!(repos.path(&b).unwrap(), PathBuf::from("/work/b"));
        // Opened again, it is a new tab with a new id, at the end.
        let again = repos.pick(Path::new("/work/a")).unwrap().id;
        assert_ne!(again, a);
        let order: Vec<RepoId> = repos.open().repos.into_iter().map(|r| r.id).collect();
        assert_eq!(order, [b, again]);
        // Closing an id that isn't open changes nothing.
        repos.close(&RepoId("repo-99".to_owned())).unwrap();
        assert_eq!(repos.open().repos.len(), 2);
    }

    #[test]
    fn the_shown_tab_follows_picks_and_shows() {
        let repos = Repos::default();
        let a = repos.pick(Path::new("/work/a")).unwrap().id;
        let b = repos.pick(Path::new("/work/b")).unwrap().id;
        assert_eq!(repos.open().shown, Some(b.clone()));
        repos.show(&a);
        assert_eq!(repos.open().shown, Some(a.clone()));
        // Picking an open folder again shows its tab, in its place.
        repos.pick(Path::new("/work/b")).unwrap();
        assert_eq!(repos.open().shown, Some(b.clone()));
        assert_eq!(repos.open().repos[0].id, a);
        // An id that isn't open is never the shown one.
        repos.show(&RepoId("repo-99".to_owned()));
        assert_eq!(repos.open().shown, Some(b.clone()));
        repos.close(&b).unwrap();
        assert_eq!(repos.open().shown, None);
    }

    #[test]
    fn tabs_are_saved_and_opened_again_at_the_next_start() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-repos").unwrap();
        let file = dir.path().join(settings::FILE_NAME);
        settings::update(&file, |s| s.git = Some(PathBuf::from("/usr/bin/git"))).unwrap();

        let first = Repos::default();
        first.load(file.clone());
        assert_eq!(first.open().repos, []);
        let a = first.pick(Path::new("/work/a")).unwrap().id;
        let b = first.pick(Path::new("/work/b")).unwrap().id;
        first.pick(Path::new("/work/c")).unwrap();
        first.show(&a);
        first.close(&b).unwrap();

        let saved = settings::load(&file);
        assert_eq!(
            saved.repos,
            [PathBuf::from("/work/a"), PathBuf::from("/work/c")]
        );
        assert_eq!(saved.shown_repo, Some(PathBuf::from("/work/a")));
        // The choice of git is kept.
        assert_eq!(saved.git, Some(PathBuf::from("/usr/bin/git")));

        let next = Repos::default();
        next.load(file);
        let open = next.open();
        let paths: Vec<&str> = open.repos.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["/work/a", "/work/c"]);
        assert_eq!(open.shown, Some(open.repos[0].id.clone()));
        assert_eq!(
            next.path(&open.repos[1].id).unwrap(),
            PathBuf::from("/work/c")
        );
    }

    /// Two ClueDiffs running at once: each change applies to the file as it
    /// is, so a tab one closed never comes back through the other's save.
    #[test]
    fn a_tab_closed_by_one_app_is_not_saved_back_by_another() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-repos").unwrap();
        let file = dir.path().join(settings::FILE_NAME);
        let first = Repos::default();
        first.load(file.clone());
        first.pick(Path::new("/work/a")).unwrap();
        let b = first.pick(Path::new("/work/b")).unwrap().id;

        let second = Repos::default();
        second.load(file.clone());
        let in_second = second.open().repos;
        first.close(&b).unwrap();
        // The second still shows both: it shows a tab, then opens another.
        second.show(&in_second[0].id);
        second.show(&in_second[1].id);
        second.pick(Path::new("/work/c")).unwrap();

        let saved = settings::load(&file);
        assert_eq!(
            saved.repos,
            [PathBuf::from("/work/a"), PathBuf::from("/work/c")]
        );
        assert_eq!(saved.shown_repo, Some(PathBuf::from("/work/c")));
    }

    #[test]
    fn a_close_that_cant_be_saved_says_so_and_still_withdraws_the_folder() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-repos").unwrap();
        // The settings folder is a file: nothing can be saved there.
        let blocked = dir.path().join("config");
        std::fs::write(&blocked, "not a folder").unwrap();
        let repos = Repos::default();
        repos.load(blocked.join(settings::FILE_NAME));
        let a = repos.pick(Path::new("/work/a")).unwrap().id;
        let err = repos.close(&a).unwrap_err();
        assert!(err.contains("couldn't save"), "{err}");
        assert!(repos.path(&a).is_err());
        assert_eq!(repos.open().repos, []);
    }

    /// A close that couldn't be saved is saved with the next close (or any
    /// later save), and a folder opened again is no longer taken out.
    #[test]
    fn a_close_that_couldnt_be_saved_is_saved_later() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-repos").unwrap();
        let config = dir.path().join("config");
        let file = config.join(settings::FILE_NAME);
        let repos = Repos::default();
        repos.load(file.clone());
        let a = repos.pick(Path::new("/work/a")).unwrap().id;
        let b = repos.pick(Path::new("/work/b")).unwrap().id;
        repos.pick(Path::new("/work/c")).unwrap();
        // The config folder can't be written for a while: a file in its way.
        let away = dir.path().join("config-away");
        std::fs::rename(&config, &away).unwrap();
        std::fs::write(&config, "in the way").unwrap();
        assert!(repos.close(&a).is_err());
        std::fs::remove_file(&config).unwrap();
        std::fs::rename(&away, &config).unwrap();
        repos.close(&b).unwrap();
        assert_eq!(settings::load(&file).repos, [PathBuf::from("/work/c")]);

        // Closed unsaved, then opened again: it stays saved.
        let away = dir.path().join("config-away");
        std::fs::rename(&config, &away).unwrap();
        std::fs::write(&config, "in the way").unwrap();
        let c = repos.open().repos[0].id.clone();
        assert!(repos.close(&c).is_err());
        std::fs::remove_file(&config).unwrap();
        std::fs::rename(&away, &config).unwrap();
        repos.pick(Path::new("/work/c")).unwrap();
        assert_eq!(settings::load(&file).repos, [PathBuf::from("/work/c")]);
    }

    #[test]
    fn a_saved_list_changed_by_hand_opens_each_folder_once() {
        let repos = Repos::default();
        repos.restore(Settings {
            repos: vec![
                PathBuf::from("/work/a"),
                PathBuf::from("/work/a"),
                PathBuf::from("/work/b"),
            ],
            shown_repo: Some(PathBuf::from("/work/elsewhere")),
            ..Settings::default()
        });
        let open = repos.open();
        assert_eq!(open.repos.len(), 2);
        // A shown folder that isn't a tab shows none.
        assert_eq!(open.shown, None);
    }
}
