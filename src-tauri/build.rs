fn main() {
    // Register the app's own commands so capabilities can grant them
    // explicitly (the Wiki webview only gets `allow-request-hunt`).
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "get_catalog",
                "get_state",
                "get_hunts",
                "clear_hunts",
                "start_hunt",
                "stop_hunt",
                "set_hunting_ready",
                "set_view",
                "set_sidebar",
                "toggle_fullscreen",
                "open_external",
                "set_modal",
                "wiki_action",
                "open_data_folder",
                "request_hunt",
                "get_settings",
                "get_settings_info",
                "save_settings",
                "get_version",
                "check_update",
                "install_update",
                "get_routes",
                "start_recording",
                "get_recording",
                "stop_recording",
                "save_recording",
                "cancel_recording",
                "delete_route",
                "select_route",
                "save_log",
                "test_webhook",
            ]),
        ),
    )
    .expect("failed to run tauri-build");
}
