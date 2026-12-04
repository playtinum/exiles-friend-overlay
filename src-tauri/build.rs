fn main() {
    // App commands get `allow-<command>` permissions, so each window's
    // capability grants only the commands it needs.
    let attributes = tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_view_model",
            "get_set_level_info",
            "save_level",
            "close_set_level",
        ]),
    );
    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}
