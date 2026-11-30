fn main() {
    // List every app command here. Tauri then generates an `allow-<command>`
    // permission for each one, and a window can call a command only if a
    // capability in `capabilities/` grants that permission.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["git_version"])),
    )
    .expect("failed to run tauri-build");
}
