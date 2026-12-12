fn main() {
    #[cfg(target_os = "windows")]
    {
        use std::path::PathBuf;
        let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let res_path = manifest_dir.join("icon.res");
        let ico_path = manifest_dir.join("icon.ico");
        println!("cargo:rerun-if-changed={}", ico_path.display());
        println!("cargo:rerun-if-changed={}", res_path.display());

        let res_is_fresh = match (std::fs::metadata(&res_path), std::fs::metadata(&ico_path)) {
            (Ok(rm), Ok(im)) => match (rm.modified(), im.modified()) {
                (Ok(rt), Ok(it)) => rt >= it,
                _ => true,
            },
            (Ok(_), Err(_)) => true,
            _ => false,
        };

        if res_path.exists() && res_is_fresh {
            println!("cargo:rustc-link-arg={}", res_path.display());
        } else if std::env::var("TARGET").map_or(false, |t| t.contains("windows")) {
            let mut res = winres::WindowsResource::new();
            res.set_icon("icon.ico")
                .set("FileDescription", "PokeAFK Multi-Launcher - Iniciador Oficial")
                .set("ProductName", "PokeAFK Multi-Launcher")
                .set("OriginalFilename", "PokeAFK_Iniciador.exe")
                .set("CompanyName", "PokeAFK")
                .set("LegalCopyright", "Copyright (C) 2026 PokeAFK")
                .set("ProductVersion", "1.0.0.0")
                .set("FileVersion", "1.0.0.0");
            let _ = res.compile();
        }
    }
}
