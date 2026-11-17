#![windows_subsystem = "console"]

use std::io::Write;
use tauri::{
    webview::{WebviewBuilder, WebviewWindowBuilder},
    LogicalPosition, LogicalSize, WebviewUrl,
};

fn log(msg: &str) {
    println!("{}", msg);
    let log_path = std::env::temp_dir().join("test_wv_file.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "{}", msg);
    }
}

fn main() {
    log("[test_wv] main iniciado!");
    let default_webview_path = std::path::Path::new("C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application\\157.0.4341.46");
    if default_webview_path.exists() {
        std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", default_webview_path);
        log(&format!("[test_wv] WEBVIEW2_BROWSER_EXECUTABLE_FOLDER: {:?}", default_webview_path));
    }
    let flags = "--disable-gpu --no-sandbox --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";
    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", flags);

    let shortcuts_plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_shortcuts(["ctrl+1", "ctrl+2", "ctrl+3", "ctrl+4", "ctrl+g"])
        .unwrap_or_default()
        .build();

    log("[test_wv] Iniciando tauri builder...");
    tauri::Builder::default()
        .plugin(shortcuts_plugin)
        .setup(move |app| {
            log("[test_wv] Setup chamado! Tentando criar WebviewWindow principal com label 'main'...");
            use tauri::Manager;
            let data_dir = app.path().app_local_data_dir().unwrap().join("profiles").join("ui");
            let _ = std::fs::create_dir_all(&data_dir);
            log(&format!("data_dir: {:?}", data_dir));

            let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("PokeAFK Multi-Launcher")
                .inner_size(1280.0, 800.0)
                .min_inner_size(960.0, 600.0)
                .data_directory(data_dir)
                .additional_browser_args(flags)
                .build();

            match win {
                Ok(w) => {
                    log("[test_wv] Sucesso ao criar WebviewWindow principal!");
                    let window = w.as_ref().window();
                    let child_data = std::env::temp_dir().join("test_child_profile");
                    let _ = std::fs::create_dir_all(&child_data);

                    let child_builder = WebviewBuilder::new("test_child", WebviewUrl::External("https://pokeafk.io".parse().unwrap()))
                        .data_directory(child_data)
                        .additional_browser_args(flags);

                    log("[test_wv] Tentando adicionar child webview...");
                    match window.add_child(child_builder, LogicalPosition::new(68.0, 0.0), LogicalSize::new(800.0, 600.0)) {
                        Ok(_) => log("[test_wv] Sucesso ao adicionar child webview! Mantendo aplicação aberta..."),
                        Err(e) => log(&format!("[test_wv] Erro ao adicionar child: {:?}", e)),
                    }
                }
                Err(e) => log(&format!("[test_wv] Erro ao criar WebviewWindow: {:?}", e)),
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap();
}
