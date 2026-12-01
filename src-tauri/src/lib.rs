mod git;

use git::{Branch, ChangedFile, Commit, FileContents, Side, Worktree};
use std::path::PathBuf;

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

/// Asks the user to pick a repository folder with the system's folder
/// picker. `None` when the user cancels.
///
/// The page can't choose the dialog's options or starting folder: it only
/// gets back the path the user picked.
#[tauri::command]
async fn pick_repo(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    let Some(folder) = rfd::AsyncFileDialog::new()
        .set_title("Open a git repository")
        .set_parent(&window)
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    let path = real_path(folder.path().to_path_buf());
    path.to_str()
        .map(|path| Some(path.to_owned()))
        .ok_or_else(|| "the folder's path is not valid UTF-8".to_owned())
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
