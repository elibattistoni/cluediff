mod git;

/// Version of the `git` command the app uses. First narrow command; the
/// comparison commands come with the git core (R0.1).
#[tauri::command]
fn git_version() -> Result<String, String> {
    git::version()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![git_version])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
