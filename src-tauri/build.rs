/// Every app command. Tauri generates an `allow-<command>` permission for
/// each one, and a window can call a command only if a capability in
/// `capabilities/` grants that permission.
const COMMANDS: &[&str] = &[
    "git_info",
    "choose_git",
    "use_automatic_git",
    "list_branches",
    "list_commits",
    "branch_base",
    "merged_branches",
    "list_worktrees",
    "folder_state",
    "review_worktree",
    "change_count",
    "changed_files",
    "file_contents",
    "line_counts",
    "folder_entries",
    "unchanged_file",
    "comparison_kept",
    "ask_agents",
    "choose_ask_agent",
    "ask_why",
    "stop_ask",
    "pick_repo",
    "open_repos",
    "close_repo",
    "show_repo",
    "listen_opens",
    "watch_sides",
    "listen_menu",
    "open_guide",
    "use_with_agents",
    "plugin_status",
    "install_command",
    "remove_command",
    "install_plugin",
    "enable_codex_handler",
    "pull_requests",
    "pull_commits",
    "pull_files",
    "open_pull_request",
];

/// Whether features still being built are in this build (T291): as
/// `CLUEDIFF_UNFINISHED` says (`1` or `0`), else only in a debug build, so
/// a release build never has them by accident. `vite.config.ts` decides the
/// same for the page; see docs/build.md, "Unfinished features".
fn unfinished() -> bool {
    println!("cargo:rerun-if-env-changed=CLUEDIFF_UNFINISHED");
    match std::env::var("CLUEDIFF_UNFINISHED").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        Err(std::env::VarError::NotPresent) | Ok("") => {
            std::env::var("PROFILE").as_deref() == Ok("debug")
        }
        _ => panic!("CLUEDIFF_UNFINISHED must be 1 or 0"),
    }
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(unfinished)");
    println!("cargo:rerun-if-changed=capabilities");
    let capabilities = if unfinished() {
        println!("cargo:rustc-cfg=unfinished");
        "./capabilities/*.json"
    } else {
        "./capabilities/default.json"
    };
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .capabilities_path_pattern(capabilities)
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
