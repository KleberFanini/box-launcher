fn main() {
    tauri_build::build();

    #[cfg(target_os = "windows")]
    {
        if let Ok(out_dir) = std::env::var("OUT_DIR") {
            let out_path = std::path::PathBuf::from(&out_dir);
            if let Some(target_dir) = out_path.ancestors().nth(3) {
                let dest = target_dir.join("WebView2Loader.dll");
                if !dest.exists() {
                    let cargo_home = std::env::var("CARGO_HOME").unwrap_or_else(|_| {
                        let up = std::env::var("USERPROFILE").unwrap_or_default();
                        format!("{}\\.cargo", up)
                    });
                    let reg = std::path::PathBuf::from(cargo_home).join("registry").join("src");
                    if let Ok(entries) = std::fs::read_dir(reg) {
                        for e in entries.flatten() {
                            if let Ok(sub) = std::fs::read_dir(e.path()) {
                                for s in sub.flatten() {
                                    let name = s.file_name().to_string_lossy().to_string();
                                    if name.starts_with("webview2-com-sys") {
                                        let src_dll = s.path().join("x64").join("WebView2Loader.dll");
                                        if src_dll.exists() {
                                            let _ = std::fs::copy(&src_dll, &dest);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
