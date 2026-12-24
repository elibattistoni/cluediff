//! "Open in ClueDiff": folders and files another program asks the app to
//! open, e.g. the `cluediff` command (`scripts/cluediff`, Notion CD-384).
//!
//! On macOS the request comes from the system, as when a file is dropped on
//! the app's Dock icon: `open -a ClueDiff <path>` starts the app if needed
//! and sends it the path (`RunEvent::Opened`). Only a program running on
//! this computer as the user can ask. There is deliberately no `cluediff://`
//! link: any website could use one to open a folder.
//!
//! The path's worktree opens as a tab, like a folder the user picked (see
//! `repos.rs`); the page hears about it through a channel, and can't ask
//! for a path itself.

// Only macOS sends requests so far (Linux: Notion T310).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use crate::git;
use crate::repos::{Folder, PickedRepo, Repos};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Most paths opened by one request (e.g. many folders dropped on the Dock
/// icon): the others are left out.
#[cfg(target_os = "macos")]
const MAX_PATHS: usize = 10;

/// What the page hears about one path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Opened {
    /// Its worktree is the tab shown. `file`: the path was a file, with
    /// this id in a comparison (see `git::file_id`), changed or not.
    Repo {
        repo: PickedRepo,
        file: Option<String>,
    },
    /// It couldn't be opened.
    Failed { error: String },
}

/// Tells the page about a path; `false` when the page is gone.
type Tell = Box<dyn Fn(Opened) -> bool + Send>;

/// The page's listener, and what it hasn't heard yet: the request that
/// starts the app comes before its page is there.
#[derive(Default)]
pub struct Opens(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    tell: Option<Tell>,
    waiting: Vec<Opened>,
}

impl Opens {
    /// `tell` hears of every path from now on, first of those waiting. It
    /// replaces the last listener (the page was reloaded).
    pub fn listen(&self, tell: impl Fn(Opened) -> bool + Send + 'static) {
        let mut inner = self.lock();
        inner.tell = Some(Box::new(tell));
        for opened in std::mem::take(&mut inner.waiting) {
            inner.deliver(opened);
        }
    }

    /// Tells the page, now or once it listens.
    pub fn tell(&self, opened: Opened) {
        self.lock().deliver(opened);
    }

    /// A panic while the lock was held leaves the lists usable.
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Inner {
    fn deliver(&mut self, opened: Opened) {
        let heard = self.tell.as_ref().is_some_and(|tell| tell(opened.clone()));
        if !heard {
            self.tell = None;
            self.waiting.push(opened);
        }
    }
}

/// Opens the paths the system sent. The disk is read on a thread of its own:
/// this runs on the main one. The system brings the app to the front itself
/// (unless asked not to, `open -g`), but leaves a minimized window so.
#[cfg(target_os = "macos")]
pub fn on_opened(app: &tauri::AppHandle, urls: &[tauri::Url]) {
    use tauri::Manager;
    let paths: Vec<PathBuf> = urls
        .iter()
        .filter_map(|url| url.to_file_path().ok())
        .take(MAX_PATHS)
        .collect();
    let app = app.clone();
    std::thread::spawn(move || {
        for path in paths {
            let opened = open(&app.state::<Repos>(), &path);
            if let Opened::Repo { repo, .. } = &opened
                && let Some(old) = &repo.replaces
            {
                crate::forget(&app, old);
            }
            app.state::<Opens>().tell(opened);
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
        }
    });
}

/// Opens the worktree that holds `path` as the tab shown.
fn open(repos: &Repos, path: &Path) -> Opened {
    let opened = find(path).and_then(|(root, file)| {
        Ok(Opened::Repo {
            // `find` followed every link.
            repo: repos.pick(Folder::found(root.clone(), root))?,
            file,
        })
    });
    opened.unwrap_or_else(|error| Opened::Failed { error })
}

/// The worktree that holds `path` (the nearest folder with a `.git`), and
/// the file's id when `path` isn't a folder. Symlinks on the way are
/// resolved, so one worktree is one tab; a file that is itself a symlink
/// stays the link, as git sees it.
fn find(path: &Path) -> Result<(PathBuf, Option<String>), String> {
    let cant = |why: String| format!("{}: {why}", path.display());
    let canonical = |path: &Path| std::fs::canonicalize(path).map_err(|e| cant(e.to_string()));
    let (folder, name) = if path.is_dir() {
        (canonical(path)?, None)
    } else {
        std::fs::symlink_metadata(path).map_err(|e| cant(e.to_string()))?;
        match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => (canonical(parent)?, Some(name)),
            _ => return Err(cant("not a file or folder".to_owned())),
        }
    };
    let root = folder
        .ancestors()
        .find(|dir| std::fs::symlink_metadata(dir.join(".git")).is_ok())
        .ok_or_else(|| cant("not in a git repository".to_owned()))?;
    let file = name.and_then(|name| {
        let file = folder.join(name);
        file.strip_prefix(root).ok().map(id_of)
    });
    Ok((root.to_path_buf(), file))
}

/// The id of the file at `path`, relative to its worktree.
fn id_of(path: &Path) -> String {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    };
    #[cfg(not(unix))]
    let bytes = path.to_string_lossy().replace('\\', "/").into_bytes();
    git::file_id(None, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;
    use std::fs;
    use std::sync::Arc;

    fn failed(error: &str) -> Opened {
        Opened::Failed {
            error: error.to_owned(),
        }
    }

    /// A folder with a repository `repo`, its worktree `wt` (whose `.git` is
    /// a file) and a folder `plain` outside both.
    fn folders() -> (TempDir, PathBuf) {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-open").unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(root.join("repo/.git")).unwrap();
        fs::create_dir_all(root.join("repo/src")).unwrap();
        fs::create_dir_all(root.join("wt/src")).unwrap();
        fs::create_dir_all(root.join("plain")).unwrap();
        fs::write(root.join("wt/.git"), "gitdir: ../repo/.git/worktrees/wt").unwrap();
        fs::write(root.join("wt/src/a.ts"), "").unwrap();
        fs::write(root.join("plain/a.ts"), "").unwrap();
        (dir, root)
    }

    #[test]
    fn finds_the_worktree_of_a_folder() {
        let (_dir, root) = folders();
        assert_eq!(find(&root.join("repo")), Ok((root.join("repo"), None)));
        assert_eq!(find(&root.join("repo/src")), Ok((root.join("repo"), None)));
        assert_eq!(find(&root.join("wt/src")), Ok((root.join("wt"), None)));
    }

    #[test]
    fn finds_the_worktree_and_the_id_of_a_file() {
        let (_dir, root) = folders();
        assert_eq!(
            find(&root.join("wt/src/a.ts")),
            Ok((root.join("wt"), Some("src/a.ts".to_owned())))
        );
    }

    #[test]
    fn refuses_a_path_outside_a_repository_or_gone() {
        let (_dir, root) = folders();
        for path in ["plain", "plain/a.ts"] {
            let error = find(&root.join(path)).unwrap_err();
            assert!(error.contains("not in a git repository"), "{error}");
            assert!(error.contains(path), "{error}");
        }
        assert!(find(&root.join("wt/src/gone.ts")).is_err());
    }

    /// The same worktree through a link to it is the same tab; a file that
    /// is a link stays itself, not the file it points to.
    #[cfg(unix)]
    #[test]
    fn resolves_links_to_folders_but_not_a_file_that_is_a_link() {
        use std::os::unix::fs::symlink;
        let (_dir, root) = folders();
        symlink(root.join("wt"), root.join("link")).unwrap();
        symlink(root.join("plain/a.ts"), root.join("wt/out.ts")).unwrap();
        assert_eq!(
            find(&root.join("link/src/a.ts")),
            Ok((root.join("wt"), Some("src/a.ts".to_owned())))
        );
        assert_eq!(
            find(&root.join("wt/out.ts")),
            Ok((root.join("wt"), Some("out.ts".to_owned())))
        );
    }

    #[test]
    fn opens_the_worktree_as_the_tab_shown_once() {
        let (_dir, root) = folders();
        let repos = Repos::default();
        let Opened::Repo { repo: first, file } = open(&repos, &root.join("wt/src/a.ts")) else {
            panic!("not opened");
        };
        assert_eq!(file.as_deref(), Some("src/a.ts"));
        open(&repos, &root.join("repo"));
        // Again, from its folder: the same tab, shown.
        let again = open(&repos, &root.join("wt"));
        assert_eq!(
            again,
            Opened::Repo {
                repo: first.clone(),
                file: None
            }
        );
        assert_eq!(repos.open().repos.len(), 2);
        assert_eq!(repos.open().shown, Some(first.id));
    }

    #[test]
    fn a_path_that_cant_be_opened_opens_no_tab() {
        let (_dir, root) = folders();
        let repos = Repos::default();
        assert!(matches!(
            open(&repos, &root.join("plain")),
            Opened::Failed { .. }
        ));
        assert_eq!(repos.open().repos, []);
    }

    /// Records what it is told; `gone` while the page isn't there.
    fn listener(
        heard: &Arc<Mutex<Vec<Opened>>>,
        gone: bool,
    ) -> impl Fn(Opened) -> bool + Send + 'static {
        let heard = heard.clone();
        move |opened| {
            if !gone {
                heard.lock().unwrap().push(opened);
            }
            !gone
        }
    }

    #[test]
    fn a_request_from_before_the_page_listens_waits_for_it() {
        let opens = Opens::default();
        let heard = Arc::default();
        opens.tell(failed("1"));
        opens.tell(failed("2"));
        opens.listen(listener(&heard, false));
        opens.tell(failed("3"));
        assert_eq!(
            *heard.lock().unwrap(),
            [failed("1"), failed("2"), failed("3")]
        );
    }

    #[test]
    fn a_request_to_a_page_that_is_gone_waits_for_the_next_one() {
        let opens = Opens::default();
        let heard = Arc::default();
        opens.listen(listener(&heard, true));
        opens.tell(failed("1"));
        opens.listen(listener(&heard, false));
        assert_eq!(*heard.lock().unwrap(), [failed("1")]);
    }

    #[test]
    fn tells_the_page_as_tagged_objects() {
        assert_eq!(
            serde_json::to_value(failed("no")).unwrap(),
            serde_json::json!({ "kind": "failed", "error": "no" })
        );
        let repo = Repos::default()
            .pick(Folder::found("/work/a".into(), "/work/a".into()))
            .unwrap();
        assert_eq!(
            serde_json::to_value(Opened::Repo { repo, file: None }).unwrap(),
            serde_json::json!({
                "kind": "repo",
                "repo": { "id": "repo-1", "path": "/work/a" },
                "file": null
            })
        );
    }
}
