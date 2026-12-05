fn main() {
    // App commands get `allow-<command>` permissions, so each window's
    // capability grants only the commands it needs.
    let attributes = tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_overlay_window",
            "get_settings",
            "set_module_enabled",
            "set_hotkey",
            "select_character",
            "save_level",
            "timer_action",
            "assign_run",
            "delete_run",
            "delete_unfinished_runs",
            "close_settings",
        ]),
    );
    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}
