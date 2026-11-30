mod git;

/// Version of the `git` command the app uses. First narrow command; the
/// comparison commands come with the git core (R0.1).
///
/// Async, with git in `spawn_blocking`: a command without `async` runs on the
/// main thread, so a stalled git would freeze the window.
#[tauri::command]
async fn git_version() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(git::version)
        .await
        .map_err(|e| format!("git task failed: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![git_version])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
