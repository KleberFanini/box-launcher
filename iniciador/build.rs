fn main() {
    if std::env::var("TARGET").map_or(false, |t| t.contains("windows")) {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icon.ico")
            .set("FileDescription", "PokeAFK Multi-Launcher - Iniciador Oficial")
            .set("ProductName", "PokeAFK Multi-Launcher")
            .set("OriginalFilename", "PokeAFK_Iniciador.exe")
            .set("CompanyName", "PokeAFK")
            .set("LegalCopyright", "Copyright (C) 2026 PokeAFK")
            .set("ProductVersion", "1.0.0.0")
            .set("FileVersion", "1.0.0.0");
        if let Err(e) = res.compile() {
            eprintln!("Aviso: Falha ao compilar recursos do Windows: {}", e);
        }
    }
}
