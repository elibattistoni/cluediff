//! Repositories the user picked, behind opaque ids.
//!
//! The page never names a repository by path: `pick_repo` stores the folder
//! the user chose here and hands the page an id, and every git command takes
//! that id. A compromised page can then only read repositories the user
//! picked in this run of the app, never an arbitrary folder.
//!
//! Ids only index folders already approved, so they don't need to be secret
//! or unguessable: a counter is enough.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Opaque handle for a picked repository, e.g. `"repo-1"`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RepoId(String);

/// What `pick_repo` returns: the id for later calls, the path for display.
#[derive(Clone, Debug, Serialize)]
pub struct PickedRepo {
    pub id: RepoId,
    pub path: String,
}

/// The picked repositories, for the app's lifetime.
#[derive(Default)]
pub struct Repos(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    by_id: HashMap<RepoId, PathBuf>,
    next: u64,
}

impl Repos {
    /// Approves `path` and returns its id. Picking the same folder again
    /// returns the same id, so picking repeatedly doesn't grow the list.
    fn add(&self, path: PathBuf) -> RepoId {
        let mut inner = self.lock();
        if let Some((id, _)) = inner.by_id.iter().find(|(_, p)| **p == path) {
            return id.clone();
        }
        inner.next += 1;
        let id = RepoId(format!("repo-{}", inner.next));
        inner.by_id.insert(id.clone(), path);
        id
    }

    /// The folder behind `id`; an error for an id this run never issued.
    pub fn path(&self, id: &RepoId) -> Result<PathBuf, String> {
        self.lock()
            .by_id
            .get(id)
            .cloned()
            .ok_or_else(|| "unknown repository: open it again".to_owned())
    }

    /// A panic while the lock was held can't leave the map half-written
    /// (every change is one insert), so a poisoned lock is still usable.
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Repos {
    /// Approves a folder the user picked. Only UTF-8 paths for now: the page
    /// shows the path, and git's other paths are sent to it as text too.
    pub fn pick(&self, path: &Path) -> Result<PickedRepo, String> {
        let display = path
            .to_str()
            .ok_or_else(|| "the folder's path is not valid UTF-8".to_owned())?
            .to_owned();
        let id = self.add(path.to_path_buf());
        Ok(PickedRepo { id, path: display })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_the_picked_folder_for_its_id() {
        let repos = Repos::default();
        let a = repos.add(PathBuf::from("/work/a"));
        let b = repos.add(PathBuf::from("/work/b"));
        assert_ne!(a, b);
        assert_eq!(repos.path(&a).unwrap(), PathBuf::from("/work/a"));
        assert_eq!(repos.path(&b).unwrap(), PathBuf::from("/work/b"));
    }

    #[test]
    fn gives_the_same_folder_the_same_id() {
        let repos = Repos::default();
        let first = repos.add(PathBuf::from("/work/a"));
        assert_eq!(repos.add(PathBuf::from("/work/a")), first);
    }

    #[test]
    fn rejects_ids_it_never_issued() {
        let repos = Repos::default();
        repos.add(PathBuf::from("/work/a"));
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
        assert!(repos.lock().by_id.is_empty());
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
}
