fn main() {
    // List every app command here. Tauri then generates an `allow-<command>`
    // permission for each one, and a window can call a command only if a
    // capability in `capabilities/` grants that permission.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "git_info",
            "choose_git",
            "use_automatic_git",
            "list_branches",
            "list_commits",
            "branch_base",
            "merged_branches",
            "list_worktrees",
            "changed_files",
            "file_contents",
            "line_counts",
            "folder_entries",
            "unchanged_file",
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
            "install_command",
            "remove_command",
            "install_plugin",
            "enable_codex_handler",
        ]),
    ))
    .expect("failed to run tauri-build");
}
