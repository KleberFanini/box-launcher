#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let default_webview_path = std::path::Path::new("C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application\\157.0.4341.46");
    if default_webview_path.exists() {
        std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", default_webview_path);
    }

    let flags = "--disable-gpu --disable-gpu-compositing --disable-direct-composition --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";
    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", flags);

    pokeafk_multi_launcher_lib::run();
}
