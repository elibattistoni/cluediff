mod git;

use git::{Branch, ChangedFile, Commit, FileContents, Side, Worktree};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

/// Default number of commits returned by `list_commits`.
const DEFAULT_COMMIT_LIMIT: u32 = 100;

/// Runs git work off the main thread.
///
/// Every command is async, with git in `spawn_blocking`: a command without
/// `async` runs on the main thread, so a stalled git would freeze the window.
async fn blocking<T, F>(work: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("git task failed: {e}"))?
}

/// Version of the `git` command the app uses.
#[tauri::command]
async fn git_version() -> Result<String, String> {
    blocking(git::version).await
}

/// Local and remote-tracking branches of the repository at `repo`.
#[tauri::command]
async fn list_branches(repo: PathBuf) -> Result<Vec<Branch>, String> {
    blocking(move || git::list_branches(&repo)).await
}

/// Recent commits reachable from `rev`, newest first.
#[tauri::command]
async fn list_commits(
    repo: PathBuf,
    rev: String,
    limit: Option<u32>,
) -> Result<Vec<Commit>, String> {
    let limit = limit.unwrap_or(DEFAULT_COMMIT_LIMIT);
    blocking(move || git::list_commits(&repo, &rev, limit)).await
}

/// Worktrees of the repository, main worktree first.
#[tauri::command]
async fn list_worktrees(repo: PathBuf) -> Result<Vec<Worktree>, String> {
    blocking(move || git::list_worktrees(&repo)).await
}

/// Files that differ between A and B.
#[tauri::command]
async fn changed_files(repo: PathBuf, a: Side, b: Side) -> Result<Vec<ChangedFile>, String> {
    blocking(move || git::changed_files(&repo, &a, &b)).await
}

/// Old (A) and new (B) content of one changed file.
#[tauri::command]
async fn file_contents(
    repo: PathBuf,
    a: Side,
    b: Side,
    path: String,
    old_path: Option<String>,
) -> Result<FileContents, String> {
    blocking(move || git::file_contents(&repo, &a, &b, &path, old_path.as_deref())).await
}

/// The folder picker's result, once the user closes it.
type FolderPicker = Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>>;

/// Asks the user to pick a repository folder with the system's folder
/// picker. `None` when the user cancels or the window is gone.
///
/// The page can't choose the dialog's options or starting folder: it only
/// gets back the path the user picked.
#[tauri::command]
async fn pick_repo(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    let Some(picker) = start_folder_picker(window).await? else {
        return Ok(None);
    };
    let Some(folder) = picker.await else {
        return Ok(None);
    };
    let path = real_path(folder.path().to_path_buf());
    path.to_str()
        .map(|path| Some(path.to_owned()))
        .ok_or_else(|| "the folder's path is not valid UTF-8".to_owned())
}

/// Creates the folder picker on the main thread and returns it, to be awaited
/// anywhere. `None` when the window is no longer open.
///
/// rfd reads the parent window as soon as the picker is created (on macOS it
/// asks the window's view for its `NSWindow`, and panics if there is none).
/// AppKit allows that only on the main thread, and commands run on Tauri's
/// worker threads. On the main thread the window can't close at the same
/// time, so checking that it is still visible first is reliable.
async fn start_folder_picker(window: tauri::WebviewWindow) -> Result<Option<FolderPicker>, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let parent = window.clone();
    window
        .run_on_main_thread(move || {
            let picker = matches!(parent.is_visible(), Ok(true)).then(|| {
                Box::pin(
                    rfd::AsyncFileDialog::new()
                        .set_title("Open a git repository")
                        .set_parent(&parent)
                        .pick_folder(),
                ) as FolderPicker
            });
            // The receiver is waiting below; if it's gone, there is no one to tell.
            let _ = sender.send(picker);
        })
        .map_err(|e| format!("couldn't open the folder picker: {e}"))?;
    // Waiting for the main thread is short, but blocking: off the async workers.
    tauri::async_runtime::spawn_blocking(move || receiver.recv())
        .await
        .map_err(|e| format!("couldn't open the folder picker: {e}"))?
        .map_err(|_| "the folder picker didn't start".to_owned())
}

/// The picked folder with symlinks resolved, as git lists worktrees (e.g.
/// `/private/tmp/x` for `/tmp/x` on macOS), so the UI can find which
/// worktree was opened. Unchanged when it can't be resolved. Not on Windows,
/// where `canonicalize` returns `\\?\` paths that git doesn't use.
fn real_path(path: PathBuf) -> PathBuf {
    if cfg!(windows) {
        return path;
    }
    std::fs::canonicalize(&path).unwrap_or(path)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Leftover snapshot folders from a crash; in the background so the
    // window doesn't wait for it.
    std::thread::spawn(git::remove_stale_snapshots);

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            git_version,
            list_branches,
            list_commits,
            list_worktrees,
            changed_files,
            file_contents,
            pick_repo,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(all(test, unix))]
mod tests {
    use super::real_path;

    #[test]
    fn real_path_resolves_symlinks_and_keeps_unresolvable_paths() {
        let base = std::env::temp_dir().join(format!("whylens-real-path-{}", std::process::id()));
        let real = base.join("repo");
        let link = base.join("link");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let resolved = real_path(link.clone());
        assert_eq!(resolved, std::fs::canonicalize(&real).unwrap());
        assert_ne!(resolved, link);

        let missing = base.join("missing");
        assert_eq!(real_path(missing.clone()), missing);

        std::fs::remove_dir_all(&base).unwrap();
    }
}
