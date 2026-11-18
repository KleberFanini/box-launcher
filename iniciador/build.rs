fn main() {
    #[cfg(target_os = "windows")]
    {
        use std::path::PathBuf;
        let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let res_path = manifest_dir.join("icon.res");
        if res_path.exists() {
            println!("cargo:rustc-link-arg={}", res_path.display());
            println!("cargo:rerun-if-changed={}", res_path.display());
        }
    }
}
