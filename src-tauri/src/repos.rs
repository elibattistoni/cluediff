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
//! What the user approves is the folder the path leads to at that moment, so
//! a tab also keeps the folder's real path (every link followed), saved with
//! it. Each request follows the path again ([`Repos::folder`]) and fails if
//! it leads elsewhere: the folder, or one above it, was swapped for a link
//! (CD-377). The real path, not the disk's id for the folder: that one
//! changes when a worktree is removed and made again at the same path, and a
//! disk can get another number at the next start.
//!
//! Ids only index folders already approved, so they don't need to be secret
//! or unguessable: a counter is enough.

use crate::git;
use crate::settings::{self, Settings};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The error for an id that isn't open (any more).
pub(crate) const CLOSED: &str = "unknown repository: open it again";

/// Why a folder that leads to another one than the user opened isn't read
/// (after its path).
pub(crate) const LEADS_ELSEWHERE: &str =
    "this folder now leads somewhere else; open it again to read what is there";

/// Opaque handle for an open repository, e.g. `"repo-1"`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RepoId(String);

/// What `pick_repo` returns: the id for later calls, the path for display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PickedRepo {
    pub id: RepoId,
    pub path: String,
    /// The tab whose place this one takes, no longer open: the same path,
    /// when it led to another folder. All that is kept or still running for
    /// the old id is about that folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces: Option<RepoId>,
}

/// What `open_repos` returns: the tabs in order, and the one shown last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpenRepos {
    pub repos: Vec<PickedRepo>,
    pub shown: Option<RepoId>,
}

/// A folder to open as a tab, or the one of an open tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// As picked: what the tab shows. It can lead through links.
    path: PathBuf,
    /// Where `path` leads, every link followed: what is read.
    real: PathBuf,
}

impl Folder {
    /// The folder at `path`, as it is now. Looks at the disk: call it in a
    /// request (see `git::detached`).
    pub fn find(path: PathBuf) -> Result<Self, String> {
        let real = real_path(&path)?;
        Ok(Self { path, real })
    }

    /// The folder at `path`, which the caller found to lead to `real`.
    pub fn found(path: PathBuf, real: PathBuf) -> Self {
        Self { path, real }
    }

    /// The path to read the folder by.
    pub fn real(&self) -> &Path {
        &self.real
    }
}

/// Where `path` leads now, every link followed.
fn real_path(path: &Path) -> Result<PathBuf, String> {
    let real = git::look_at(path, |path| std::fs::canonicalize(path))?;
    utf8(&real)?;
    Ok(real)
}

/// `path` as text. Only UTF-8 paths for now: the page shows them, the
/// settings file holds them, and git's other paths are sent as text too.
fn utf8(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| "the folder's path is not valid UTF-8".to_owned())
}

/// What the page asks about a tab's folder when it can't read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FolderState {
    /// It leads where it did: reading it says what is wrong.
    Here,
    /// Nothing is there any more.
    Gone,
    /// It leads to another folder than the one the user opened.
    Elsewhere,
}

/// The open repositories, for the app's lifetime. A clone is the same list.
#[derive(Clone, Default)]
pub struct Repos(Arc<Mutex<Inner>>);

struct Tab {
    id: RepoId,
    /// As picked (see [`Folder`]).
    path: PathBuf,
    /// Where it led when the user opened it. `None` for a tab saved by a
    /// ClueDiff that didn't keep it, until the first request.
    real: Option<PathBuf>,
}

#[derive(Default)]
struct Inner {
    /// In the tabs' order.
    open: Vec<Tab>,
    shown: Option<RepoId>,
    next: u64,
    /// The settings file; `None` (in tests) saves nothing.
    settings: Option<PathBuf>,
    /// Folders closed whose close couldn't be saved: the settings file may
    /// still list them. Every later change to the tabs takes them out too.
    unsaved_closes: Vec<PathBuf>,
}

impl Inner {
    /// Approves `path`, which leads to `real`, as the last tab and returns
    /// its id. Opening the same path again keeps its place, and its id if it
    /// leads to the same folder. If not, the tab gets a new id, so nothing
    /// asked for the folder before is taken for this one: returns the old id
    /// too.
    fn add(&mut self, path: PathBuf, real: Option<PathBuf>) -> (RepoId, Option<RepoId>) {
        let next = RepoId(format!("repo-{}", self.next + 1));
        if let Some(tab) = self.open.iter_mut().find(|tab| tab.path == path) {
            if tab.real.is_none() || tab.real == real {
                tab.real = real;
                return (tab.id.clone(), None);
            }
            self.next += 1;
            tab.real = real;
            let old = std::mem::replace(&mut tab.id, next.clone());
            return (next, Some(old));
        }
        self.next += 1;
        self.open.push(Tab {
            id: next.clone(),
            path,
            real,
        });
        (next, None)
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
            let repos = &saved.repos;
            saved.real_folders.retain(|path, _| repos.contains(path));
        });
        if saved.is_ok() {
            self.unsaved_closes.clear();
        }
        saved
    }

    fn tab(&self, id: &RepoId) -> Option<&Tab> {
        self.open.iter().find(|tab| tab.id == *id)
    }
}

impl Repos {
    /// Opens the tabs saved in `file` (the app's settings file), once at
    /// start, and saves to it from now on. The folders aren't looked at
    /// here: a tab whose folder is gone, or leads elsewhere, says so.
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
                let real = saved.real_folders.get(&path).cloned();
                inner.add(path, real);
            }
        }
        inner.shown = saved.shown_repo.and_then(|shown| {
            inner
                .open
                .iter()
                .find(|tab| tab.path == shown)
                .map(|tab| tab.id.clone())
        });
    }

    /// Whether the tab `id` is open.
    pub fn is_open(&self, id: &RepoId) -> bool {
        self.lock().tab(id).is_some()
    }

    /// The folder behind `id`, if its path still leads where it did when the
    /// user opened it; an error if not, or for an id that isn't open. Looks
    /// at the disk: call it in a request (see `git::detached`).
    ///
    /// A tab saved by a ClueDiff that didn't keep the real path gets it
    /// here, once: where it leads now is all there is to go by.
    pub fn folder(&self, id: &RepoId) -> Result<Folder, String> {
        let (path, known) = self.paths(id)?;
        // Without the lock: a drive may not answer.
        let now = real_path(&path)?;
        let real = match known {
            Some(real) => real,
            None => self.keep_real(id, &path, now.clone())?,
        };
        if now != real {
            return Err(format!("{}: {LEADS_ELSEWHERE}", path.display()));
        }
        Ok(Folder { path, real })
    }

    /// Why the folder behind `id` may not be readable. Looks at the disk, as
    /// [`folder`](Self::folder).
    pub fn folder_state(&self, id: &RepoId) -> Result<FolderState, String> {
        let (path, known) = self.paths(id)?;
        Ok(if git::look_at(&path, |path| Ok(folder_gone(path)))? {
            FolderState::Gone
        } else if known.is_some_and(|real| real_path(&path).is_ok_and(|now| now != real)) {
            FolderState::Elsewhere
        } else {
            FolderState::Here
        })
    }

    /// The tab's path, and where it led when the user opened it.
    fn paths(&self, id: &RepoId) -> Result<(PathBuf, Option<PathBuf>), String> {
        let inner = self.lock();
        let tab = inner.tab(id).ok_or(CLOSED)?;
        Ok((tab.path.clone(), tab.real.clone()))
    }

    /// Keeps `now` as the real path of the tab `id`, whose path is `path`,
    /// and saves it, unless another request or a pick just kept one, or
    /// another ClueDiff running at the same time saved one: returns the one
    /// kept. If it can't be saved, the next start does this again.
    ///
    /// The settings are read and written without the tabs' lock: another
    /// ClueDiff can hold theirs, and the other tabs mustn't wait for it.
    fn keep_real(&self, id: &RepoId, path: &Path, now: PathBuf) -> Result<PathBuf, String> {
        let file = self.lock().settings.clone();
        let real = match file {
            Some(file) => settings::keep_real_folder(&file, path, now),
            None => now,
        };
        let mut inner = self.lock();
        let tab = inner.open.iter_mut().find(|tab| tab.id == *id);
        Ok(tab.ok_or(CLOSED)?.real.get_or_insert(real).clone())
    }

    /// The open tabs, in order, and the one shown last.
    pub fn open(&self) -> OpenRepos {
        let inner = self.lock();
        OpenRepos {
            repos: inner
                .open
                .iter()
                .filter_map(|tab| picked(&tab.id, &tab.path))
                .collect(),
            shown: inner.shown.clone(),
        }
    }

    /// Approves a folder the user picked, as the tab shown (a new one goes
    /// last), and saves the tabs.
    ///
    /// A failed save doesn't stop the tab from opening: it is just not
    /// remembered.
    pub fn pick(&self, folder: Folder) -> Result<PickedRepo, String> {
        self.pick_from(None, folder)
    }

    /// A worktree checked by the caller must still have an open source
    /// tab when added. Check and add under the same lock as close.
    pub fn pick_from(&self, source: Option<&RepoId>, folder: Folder) -> Result<PickedRepo, String> {
        let Folder {
            path: picked,
            mut real,
        } = folder;
        let display = utf8(&picked)?.to_owned();
        utf8(&real)?;
        let mut inner = self.lock();
        if source.is_some_and(|id| inner.tab(id).is_none()) {
            return Err("The repository was closed.".to_owned());
        }
        let open = inner.open.iter().find(|tab| tab.path == picked);
        let known = open.and_then(|tab| tab.real.clone());
        // A worktree of `source` shows its open tab as it is: only opening
        // the folder approves another place, maybe since the caller's check.
        if source.is_some() {
            real = known.unwrap_or(real);
        }
        let (id, replaces) = inner.add(picked.clone(), Some(real.clone()));
        inner.shown = Some(id.clone());
        // Opened again: no longer a close to save.
        inner.unsaved_closes.retain(|closed| *closed != picked);
        let _ = inner.save(|saved| {
            if !saved.repos.contains(&picked) {
                saved.repos.push(picked.clone());
            }
            // Nor what another ClueDiff saved for it.
            if source.is_none() || !saved.real_folders.contains_key(&picked) {
                saved.real_folders.insert(picked.clone(), real);
            }
            saved.shown_repo = Some(picked);
        });
        Ok(PickedRepo {
            id,
            path: display,
            replaces,
        })
    }

    /// Closes the tab `id`: its folder is no longer approved, and later
    /// calls with `id` fail, even if the save fails. An id that isn't open
    /// is ignored. The error says the save failed: the tab would then open
    /// again at the next start, approved, so the page tells the user. Every
    /// later save tries again; `Ok` means no close is left unsaved.
    pub fn close(&self, id: &RepoId) -> Result<(), String> {
        let mut inner = self.lock();
        let Some(closed) = inner.tab(id).map(|tab| tab.path.clone()) else {
            return Ok(());
        };
        inner.open.retain(|tab| tab.id != *id);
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
        let Some(shown) = inner.tab(id).map(|tab| tab.path.clone()) else {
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
fn folder_gone(path: &Path) -> bool {
    matches!(std::fs::metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// A tab as the page gets it; `None` for a path that isn't UTF-8 (never
/// approved, see `restore`).
fn picked(id: &RepoId, path: &Path) -> Option<PickedRepo> {
    Some(PickedRepo {
        id: id.clone(),
        path: path.to_str()?.to_owned(),
        replaces: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;

    fn add(repos: &Repos, path: &str) -> RepoId {
        repos.lock().add(PathBuf::from(path), None).0
    }

    /// The folder at `path`, which need not exist, through no link.
    fn folder(path: impl Into<PathBuf>) -> Folder {
        let path = path.into();
        Folder::found(path.clone(), path)
    }

    /// The path of the tab `id`.
    fn path(repos: &Repos, id: &RepoId) -> Result<PathBuf, String> {
        repos.paths(id).map(|(path, _)| path)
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
        assert_eq!(path(&repos, &a).unwrap(), PathBuf::from("/work/a"));
        assert_eq!(path(&repos, &b).unwrap(), PathBuf::from("/work/b"));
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
            let err = path(&repos, &RepoId(forged.to_owned())).unwrap_err();
            assert!(err.contains("unknown repository"), "{forged}: {err}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_non_utf8_folder_without_approving_it() {
        use std::os::unix::ffi::OsStrExt;
        let repos = Repos::default();
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/work/\xff"));
        assert!(repos.pick(folder(path)).unwrap_err().contains("UTF-8"));
        assert!(repos.lock().open.is_empty());
    }

    #[test]
    fn serializes_the_id_as_a_plain_string() {
        let picked = Repos::default().pick(folder("/work/a")).unwrap();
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
        let source = repos.pick(folder("/work/a")).unwrap();
        let target = folder("/work/b");
        let picked = repos.pick_from(Some(&source.id), target.clone()).unwrap();
        assert_eq!(repos.pick(target).unwrap(), picked);
        repos.close(&source.id).unwrap();
        assert!(
            repos
                .pick_from(Some(&source.id), folder("/work/c"))
                .is_err()
        );
        assert_eq!(repos.open().repos, [picked]);
    }

    #[test]
    fn a_closed_tab_is_no_longer_approved() {
        let repos = Repos::default();
        let a = repos.pick(folder("/work/a")).unwrap().id;
        let b = repos.pick(folder("/work/b")).unwrap().id;
        repos.close(&a).unwrap();
        assert!(path(&repos, &a).unwrap_err().contains("unknown repository"));
        assert_eq!(path(&repos, &b).unwrap(), PathBuf::from("/work/b"));
        // Opened again, it is a new tab with a new id, at the end.
        let again = repos.pick(folder("/work/a")).unwrap().id;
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
        let a = repos.pick(folder("/work/a")).unwrap().id;
        let b = repos.pick(folder("/work/b")).unwrap().id;
        assert_eq!(repos.open().shown, Some(b.clone()));
        repos.show(&a);
        assert_eq!(repos.open().shown, Some(a.clone()));
        // Picking an open folder again shows its tab, in its place.
        repos.pick(folder("/work/b")).unwrap();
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
        let a = first.pick(folder("/work/a")).unwrap().id;
        let b = first.pick(folder("/work/b")).unwrap().id;
        first.pick(folder("/work/c")).unwrap();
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
            path(&next, &open.repos[1].id).unwrap(),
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
        first.pick(folder("/work/a")).unwrap();
        let b = first.pick(folder("/work/b")).unwrap().id;

        let second = Repos::default();
        second.load(file.clone());
        let in_second = second.open().repos;
        first.close(&b).unwrap();
        // The second still shows both: it shows a tab, then opens another.
        second.show(&in_second[0].id);
        second.show(&in_second[1].id);
        second.pick(folder("/work/c")).unwrap();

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
        let a = repos.pick(folder("/work/a")).unwrap().id;
        let err = repos.close(&a).unwrap_err();
        assert!(err.contains("couldn't save"), "{err}");
        assert!(path(&repos, &a).is_err());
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
        let a = repos.pick(folder("/work/a")).unwrap().id;
        let b = repos.pick(folder("/work/b")).unwrap().id;
        repos.pick(folder("/work/c")).unwrap();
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
        repos.pick(folder("/work/c")).unwrap();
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

    /// A folder with the folders `work/app` and `other/app`, by its real path.
    #[cfg(unix)]
    fn folders() -> (TempDir, PathBuf) {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-repos").unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for folder in ["work/app", "other/app"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        (dir, root)
    }

    /// Puts a link to `target` in place of the folder at `path`.
    #[cfg(unix)]
    fn swap(path: &Path, target: &Path) {
        std::fs::rename(path, path.with_extension("away")).unwrap();
        std::os::unix::fs::symlink(target, path).unwrap();
    }

    #[cfg(unix)]
    fn assert_elsewhere(repos: &Repos, id: &RepoId) {
        let err = repos.folder(id).unwrap_err();
        assert!(err.contains(LEADS_ELSEWHERE), "{err}");
        assert_eq!(repos.folder_state(id), Ok(FolderState::Elsewhere));
    }

    /// The folder itself, or one above it: in the same run and after a
    /// restart. Opening it again approves where it leads now, in its tab.
    #[cfg(unix)]
    #[test]
    fn a_folder_swapped_for_a_link_must_be_opened_again() {
        for (swapped, target) in [("work/app", "other/app"), ("work", "other")] {
            let (_dir, root) = folders();
            let file = root.join("config").join(settings::FILE_NAME);
            let app = root.join("work/app");
            let repos = Repos::default();
            repos.load(file.clone());
            let id = repos.pick(Folder::find(app.clone()).unwrap()).unwrap().id;
            assert_eq!(repos.folder(&id).unwrap().real(), app);
            assert_eq!(repos.folder_state(&id), Ok(FolderState::Here));

            swap(&root.join(swapped), &root.join(target));
            assert_elsewhere(&repos, &id);
            let next = Repos::default();
            next.load(file.clone());
            let saved = next.open().repos[0].clone();
            assert_eq!(saved.path, app.to_str().unwrap());
            assert_elsewhere(&next, &saved.id);

            let again = next.pick(Folder::find(app.clone()).unwrap()).unwrap();
            // In the same place, with a new id: the old one is no longer open.
            assert_eq!(again.replaces.as_ref(), Some(&saved.id));
            assert!(!next.is_open(&saved.id));
            assert_eq!(next.open().shown, Some(again.id.clone()));
            assert_eq!(next.open().repos.len(), 1);
            // Once more: it stands for the same folder now.
            let same = next.pick(Folder::find(app).unwrap()).unwrap();
            assert_eq!((&same.id, same.replaces), (&again.id, None));
            let other = root.join("other/app");
            assert_eq!(next.folder(&again.id).unwrap().real(), other);
            let after = Repos::default();
            after.load(file);
            let id = after.open().repos[0].id.clone();
            assert_eq!(after.folder(&id).unwrap().real(), other);
        }
    }

    /// A folder picked through a link reads where the link led then.
    #[cfg(unix)]
    #[test]
    fn a_link_that_now_leads_elsewhere_must_be_opened_again() {
        let (_dir, root) = folders();
        let link = root.join("current");
        std::os::unix::fs::symlink(root.join("work/app"), &link).unwrap();
        let repos = Repos::default();
        let id = repos.pick(Folder::find(link.clone()).unwrap()).unwrap().id;
        assert_eq!(repos.folder(&id).unwrap().real(), root.join("work/app"));
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(root.join("other/app"), &link).unwrap();
        assert_elsewhere(&repos, &id);
    }

    /// As a worktree removed and added again: another folder for the disk
    /// (another inode), but nothing leads elsewhere.
    #[cfg(unix)]
    #[test]
    fn a_folder_made_again_at_the_same_path_stays_open() {
        let (_dir, root) = folders();
        let app = root.join("work/app");
        let repos = Repos::default();
        let id = repos.pick(Folder::find(app.clone()).unwrap()).unwrap().id;
        std::fs::rename(&app, root.join("away")).unwrap();
        assert!(repos.folder(&id).is_err());
        assert_eq!(repos.folder_state(&id), Ok(FolderState::Gone));
        std::fs::create_dir(&app).unwrap();
        assert_eq!(repos.folder(&id).unwrap().real(), app);
        assert_eq!(repos.folder_state(&id), Ok(FolderState::Here));
    }

    /// A settings file from before the real paths were kept.
    #[cfg(unix)]
    #[test]
    fn a_tab_saved_without_its_real_path_gets_it_at_the_first_request() {
        let (_dir, root) = folders();
        let app = root.join("work/app");
        let file = root.join(settings::FILE_NAME);
        let old = serde_json::json!({ "repos": [app], "shownRepo": app });
        std::fs::write(&file, old.to_string()).unwrap();
        let repos = Repos::default();
        repos.load(file.clone());
        let id = repos.open().repos[0].id.clone();
        assert_eq!(repos.folder(&id).unwrap().real(), app);
        assert_eq!(settings::load(&file).real_folders[&app], app);

        swap(&app, &root.join("other/app"));
        assert_elsewhere(&repos, &id);
        let next = Repos::default();
        next.load(file);
        assert_elsewhere(&next, &next.open().repos[0].id);
    }

    /// Two ClueDiffs with the same old tab: the first to read it says where
    /// it leads, also for the other.
    #[cfg(unix)]
    #[test]
    fn a_real_path_saved_by_one_app_is_not_replaced_by_another() {
        let (_dir, root) = folders();
        let app = root.join("work/app");
        let file = root.join(settings::FILE_NAME);
        std::fs::write(&file, serde_json::json!({ "repos": [app] }).to_string()).unwrap();
        let (first, second) = (Repos::default(), Repos::default());
        first.load(file.clone());
        second.load(file.clone());
        first.folder(&first.open().repos[0].id).unwrap();
        swap(&app, &root.join("other/app"));
        let id = second.open().repos[0].id.clone();
        assert!(second.folder(&id).unwrap_err().contains(LEADS_ELSEWHERE));
        assert_elsewhere(&second, &id);
        assert_eq!(settings::load(&file).real_folders[&app], app);
    }

    /// The settings can't be saved (a link in place of their lock file), but
    /// what another app saved still counts.
    #[cfg(unix)]
    #[test]
    fn a_saved_real_path_counts_when_the_settings_cant_be_saved() {
        let (_dir, root) = folders();
        let app = root.join("work/app");
        let file = root.join(settings::FILE_NAME);
        let write = |saved: serde_json::Value| std::fs::write(&file, saved.to_string()).unwrap();
        write(serde_json::json!({ "repos": [app] }));
        let repos = Repos::default();
        repos.load(file.clone());
        write(serde_json::json!({ "repos": [app], "realFolders": { app.to_str().unwrap(): app } }));
        let lock = root.join(format!("{}.lock", settings::FILE_NAME));
        std::os::unix::fs::symlink(root.join("elsewhere"), lock).unwrap();
        swap(&app, &root.join("other/app"));
        let id = repos.open().repos[0].id.clone();
        assert!(repos.folder(&id).unwrap_err().contains(LEADS_ELSEWHERE));
    }

    /// The first request of an old tab waits for another app's settings lock;
    /// the other tabs don't.
    #[cfg(unix)]
    #[test]
    fn tabs_dont_wait_while_a_real_path_is_saved() {
        let (_dir, root) = folders();
        let app = root.join("work/app");
        let file = root.join(settings::FILE_NAME);
        std::fs::write(&file, serde_json::json!({ "repos": [app] }).to_string()).unwrap();
        let repos = Repos::default();
        repos.load(file.clone());
        let id = repos.open().repos[0].id.clone();
        let held = settings::lock_between_apps(&file).unwrap();
        let (reading, of) = (repos.clone(), id.clone());
        let reader = std::thread::spawn(move || reading.folder(&of));
        // Time for the reader to reach the lock.
        std::thread::sleep(std::time::Duration::from_millis(200));
        let (done, answer) = std::sync::mpsc::channel();
        let other = repos.clone();
        std::thread::spawn(move || done.send(other.is_open(&id)));
        let in_time = answer.recv_timeout(std::time::Duration::from_secs(5));
        assert!(!reader.is_finished(), "the reader didn't wait");
        drop(held);
        assert_eq!(in_time, Ok(true));
        assert_eq!(reader.join().unwrap().unwrap().real(), app);
    }

    /// A worktree of an open tab, checked before its own tab was opened
    /// again on another folder: that pick stays.
    #[test]
    fn a_review_never_changes_what_an_open_tab_stands_for() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-repos").unwrap();
        let file = dir.path().join(settings::FILE_NAME);
        let (repos, other) = (Repos::default(), Repos::default());
        repos.load(file.clone());
        other.load(file.clone());
        let to = |real: &str| Folder::found("/work/link".into(), real.into());
        let source = repos.pick(folder("/work/a")).unwrap().id;
        let tab = repos.pick(to("/work/new")).unwrap().id;
        let shown = repos.pick_from(Some(&source), to("/work/old")).unwrap();
        assert_eq!((&shown.id, shown.replaces), (&tab, None));
        let (_, real) = repos.paths(&tab).unwrap();
        assert_eq!(real, Some(PathBuf::from("/work/new")));
        // Nor what another ClueDiff, where the user opened it since, saved.
        other.pick(to("/work/newer")).unwrap();
        repos.pick_from(Some(&source), to("/work/old")).unwrap();
        let saved = settings::load(&file).real_folders;
        assert_eq!(saved[Path::new("/work/link")], Path::new("/work/newer"));
    }

    /// The worktree belongs to the repository the tab stood for before.
    #[test]
    fn a_review_from_a_tab_opened_again_elsewhere_adds_no_tab() {
        let repos = Repos::default();
        let to = |real: &str| Folder::found("/work/link".into(), real.into());
        let source = repos.pick(to("/work/old")).unwrap().id;
        repos.pick(to("/work/new")).unwrap();
        assert!(repos.pick_from(Some(&source), folder("/work/b")).is_err());
        assert_eq!(repos.open().repos.len(), 1);
    }

    #[test]
    fn a_closed_tab_leaves_no_real_path_in_the_settings() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-repos").unwrap();
        let file = dir.path().join(settings::FILE_NAME);
        let repos = Repos::default();
        repos.load(file.clone());
        let a = repos.pick(folder("/work/a")).unwrap().id;
        repos.pick(folder("/work/b")).unwrap();
        repos.close(&a).unwrap();
        let saved = settings::load(&file).real_folders;
        assert_eq!(
            saved.into_keys().collect::<Vec<_>>(),
            [Path::new("/work/b")]
        );
    }
}
