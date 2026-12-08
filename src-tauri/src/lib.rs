pub mod app_core;
pub mod error;
pub mod tools;

use tauri::Manager;

use crate::app_core::settings::{load_from, SettingsState, SETTINGS_FILE};
use crate::tools::proxy::ProxyState;
use crate::tools::request_repeater::RepeaterState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .setup(|app| {
            let dir = match app.path().app_config_dir() {
                Ok(dir) => dir,
                Err(e) => {
                    let fallback = std::env::temp_dir().join("web-debug-toolbox");
                    eprintln!(
                        "warning: could not resolve the app config dir ({e}); using {}",
                        fallback.display()
                    );
                    fallback
                }
            };
            app.manage(ProxyState::new(dir.clone()));
            let path = dir.join(SETTINGS_FILE);
            let settings = load_from(&path);
            app.manage(SettingsState::new(settings, path));
            if let Some(window) = app.get_webview_window("main") {
                app_core::window::place_and_show(&window);
            }
            Ok(())
        })
        .manage(RepeaterState::default())
        .invoke_handler(tauri::generate_handler![
            app_core::settings::settings_get,
            app_core::settings::settings_set,
            tools::request_repeater::repeater_run,
            tools::request_repeater::repeater_cancel,
            tools::request_repeater::repeater_fetch_stylesheets,
            tools::proxy::proxy_status,
            tools::proxy::proxy_start,
            tools::proxy::proxy_stop,
            tools::proxy::proxy_attach,
            tools::proxy::proxy_set_scope,
            tools::proxy::proxy_open_browser,
            tools::swapper::swapper_send,
            tools::android_apk::android_tools,
            tools::android_apk::android_devices,
            tools::android_apk::android_pair,
            tools::android_apk::android_connect,
            tools::android_apk::android_disconnect,
            tools::android_apk::android_packages,
            tools::android_apk::android_pull,
            tools::android_apk::android_decompile,
            tools::android_apk::android_decompiled,
            tools::android_apk::android_rebuild,
            tools::android_apk::android_install,
            tools::android_apk::android_open_vscode,
            tools::android_apk::android_reveal,
            tools::secret_scanner::secret_scanner_scan,
            // @commands-end
        ])
        .run(tauri::generate_context!());

    if let Err(e) = result {
        eprintln!("error while running the Tauri application: {e}");
        std::process::exit(1);
    }
}
