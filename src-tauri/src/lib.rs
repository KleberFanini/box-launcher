use std::sync::Mutex;
use tauri::{
    webview::{NewWindowResponse, WebviewBuilder, WebviewWindowBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, Url, WebviewUrl, Window,
};
#[cfg(target_os = "macos")]
use tauri::TitleBarStyle;
use tauri_plugin_global_shortcut::ShortcutState;
use tauri_plugin_opener::OpenerExt;

// Constante com a URL padrão do jogo, configurável
pub const DEFAULT_URL: &str = "https://pokeafk.io";
pub const SIDEBAR_WIDTH: f64 = 68.0;
pub const NUM_ACCOUNTS: usize = 4;

pub const CHROME_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";

// Flags de linha de comando exclusivas do Windows (Microsoft Edge WebView2 / Chromium)
#[cfg(target_os = "windows")]
pub const BROWSER_ARGS: &str = "--disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --js-flags=\"--max-old-space-size=512\"";// Script injetado nas webviews do jogo para controle de áudio, stealth (disfarce Chrome) e links externos
pub const AUDIO_INIT_SCRIPT: &str = r#"
(function() {
    // === STEALTH / BYPASS ANTI-CHEAT (POKEAFK LAUNCHER DETECTION) ===

    // 1. Defesa ativa contra detecção direcionada do PokeAFK (array xN):
    // O código do pokeafk (main-BY4clMby.js) possui:
    // const xN = ["__pokeafk_set_muted", "__pokeafk_audio_contexts", "__pokeafk_muted"];
    // function bN() { try { return xN.some(s => s in window) } catch { return !1 } }
    // wire(e) { ... e.t === "hello" && bN() ? 1 : void 0 ... ml: 1 }
    // Se bN() retornar true, o cliente envia ml: 1 no WebSocket, fazendo o servidor rejeitar com:
    // "Programas de terceiros não são permitidos. Jogue pelo navegador, em pokeafk.io."
    
    // Removendo qualquer resquício dessas propriedades de window:
    try {
        delete window.__pokeafk_muted;
        delete window.__pokeafk_audio_contexts;
        delete window.__pokeafk_set_muted;
    } catch(e) {}

    // Sobrescrevendo Array.prototype.some para interceptar e neutralizar qualquer teste de xN:
    try {
        const origSome = Array.prototype.some;
        Object.defineProperty(Array.prototype, 'some', {
            value: function(predicate, thisArg) {
                if (Array.isArray(this) && this.length === 3 && this[0] === '__pokeafk_set_muted') {
                    return false;
                }
                return origSome.apply(this, arguments);
            },
            writable: true,
            configurable: true
        });
    } catch(e) {}

    // 2. Ocultar e neutralizar window.chrome.webview (exclusivo do WebView2)
    // Sem adicionar propriedades artificiais (como getter) que façam 'webview' in window.chrome ser true
    if (window.chrome && 'webview' in window.chrome) {
        try {
            delete window.chrome.webview;
        } catch(e) {}
        if ('webview' in window.chrome) {
            try {
                const cleanChrome = {};
                for (const k of Object.getOwnPropertyNames(window.chrome)) {
                    if (k !== 'webview') cleanChrome[k] = window.chrome[k];
                }
                Object.defineProperty(window, 'chrome', {
                    value: cleanChrome,
                    writable: true,
                    configurable: true
                });
            } catch(e) {}
        }
    }

    // 3. Ocultar objetos internos do Tauri nas webviews do jogo sem deixar rastros no operador `in`
    try {
        delete window.__TAURI__;
        delete window.__TAURI_INTERNALS__;
        delete window.__TAURI_METADATA__;
    } catch(e) {}

    // 4. Mascarar navigator.webdriver
    try {
        Object.defineProperty(navigator, 'webdriver', {
            get: () => false,
            configurable: true
        });
    } catch(e) {}

    // 5. Mascarar Client Hints (navigator.userAgentData) para Google Chrome Windows
    if (navigator.userAgentData) {
        try {
            const brands = [
                { brand: 'Chromium', version: '130' },
                { brand: 'Google Chrome', version: '130' },
                { brand: 'Not?A_Brand', version: '99' }
            ];
            Object.defineProperty(navigator, 'userAgentData', {
                get: () => ({
                    brands: brands,
                    mobile: false,
                    platform: 'Windows',
                    getHighEntropyValues: () => Promise.resolve({
                        architecture: 'x86',
                        bitness: '64',
                        brands: brands,
                        fullVersionList: [
                            { brand: 'Chromium', version: '130.0.6723.70' },
                            { brand: 'Google Chrome', version: '130.0.6723.70' },
                            { brand: 'Not?A_Brand', version: '99.0.0.0' }
                        ],
                        mobile: false,
                        model: '',
                        platform: 'Windows',
                        platformVersion: '15.0.0'
                    })
                }),
                configurable: true
            });
        } catch(e) {}
    }

    // 6. Simular plugins de navegador comum se estiver vazio
    try {
        if (!navigator.plugins || navigator.plugins.length === 0) {
            Object.defineProperty(navigator, 'plugins', {
                get: () => [1, 2, 3, 4, 5],
                configurable: true
            });
        }
    } catch(e) {}

    // === CONTROLE DE ÁUDIO VIA POSTMESSAGE (SEM VARIÁVEIS GLOBAIS NO WINDOW) ===
    let isMuted = false;
    const capturedAudioContexts = [];

    const OrigAudioContext = window.AudioContext || window.webkitAudioContext;
    if (OrigAudioContext) {
        window.AudioContext = function(...args) {
            const ctx = new OrigAudioContext(...args);
            capturedAudioContexts.push(ctx);
            if (isMuted) {
                try { ctx.suspend(); } catch(e) {}
            }
            return ctx;
        };
        window.AudioContext.prototype = OrigAudioContext.prototype;
        if (window.webkitAudioContext) {
            window.webkitAudioContext = window.AudioContext;
        }
    }

    const origPlay = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function() {
        if (isMuted) {
            this.muted = true;
        }
        return origPlay.apply(this, arguments);
    };

    window.addEventListener('message', function(e) {
        if (!e.data || e.data.type !== 'POKEBOX_AUDIO_CONTROL') return;
        isMuted = !!e.data.muted;
        document.querySelectorAll('audio, video').forEach(el => {
            el.muted = isMuted;
        });
        capturedAudioContexts.forEach(ctx => {
            try {
                if (isMuted && ctx.state === 'running') {
                    ctx.suspend();
                } else if (!isMuted && ctx.state === 'suspended') {
                    ctx.resume();
                }
            } catch(err) {}
        });
    });

    // === INTERCEPTAÇÃO DE LINKS EXTERNOS / POPUPS (ex: Votação) ===
    function isInternalOrAuth(urlStr) {
        try {
            const parsed = new URL(urlStr, window.location.href);
            const host = parsed.hostname.toLowerCase();
            return host === "pokeafk.io" || host.ends_with(".pokeafk.io") ||
                host.includes("google") || host.includes("youtube") || host.includes("discord") || host.includes("cloudflare") ||
                host.includes("apple") || host.includes("hcaptcha") || host.includes("recaptcha") || host.includes("gstatic");
        } catch(e) {
            return false;
        }
    }

    // Intercepta window.open para desviar popups externos ao navegador do sistema
    const origOpen = window.open;
    window.open = function(url, target, features) {
        if (url && typeof url === 'string') {
            try {
                const parsed = new URL(url, window.location.href);
                if (!isInternalOrAuth(parsed.href)) {
                    // Força target _blank para que o Tauri/WebView2 acione on_new_window e abra no navegador padrão
                    return origOpen.call(window, parsed.href, '_blank', features);
                }
            } catch(e) {}
        }
        return origOpen.apply(window, arguments);
    };

    // Intercepta cliques em links externos (ex: votação TopIdle, redes sociais)
    ['click', 'auxclick'].forEach(function(evtName) {
        document.addEventListener(evtName, function(e) {
            const a = e.target && e.target.closest ? e.target.closest('a') : null;
            if (!a) return;
            const href = a.getAttribute('href') || a.href;
            if (!href || href.startsWith('#') || href.startsWith('javascript:')) return;
            try {
                const parsed = new URL(href, window.location.href);
                if (!isInternalOrAuth(parsed.href)) {
                    // Previne abrir no próprio webview do jogo
                    e.preventDefault();
                    // Invoca abertura com _blank que aciona on_new_window do Tauri
                    window.open(parsed.href, '_blank');
                }
            } catch(err) {}
        }, true);
    });
})();
"#;

pub fn open_in_external_browser(url: &str) {
    let _ = std::process::Command::new("cmd")
        .args(["/c", "start", "", url])
        .spawn();
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct LauncherState {
    pub active_account: usize,
    pub is_grid: bool,
    pub is_muted: bool,
}

impl Default for LauncherState {
    fn default() -> Self {
        Self {
            active_account: 1,
            is_grid: false,
            is_muted: false,
        }
    }
}

pub struct AppState {
    pub state: Mutex<LauncherState>,
}

fn log_debug(msg: &str) {
    use std::io::Write;
    println!("{}", msg);
    eprintln!("{}", msg);
    let log_path = std::env::temp_dir().join("pokeafk_debug.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "{}", msg);
    }
    if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
        let local_path = std::path::PathBuf::from(local_appdata).join("PokeAFKLauncher").join("pokeafk_debug.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&local_path) {
            let _ = writeln!(f, "{}", msg);
        }
    }
}

fn ensure_dir_permissions(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let path_str = dir.to_string_lossy().to_string();
        let _ = std::process::Command::new("icacls")
            .args([&path_str, "/grant", "*S-1-15-2-1:(OI)(CI)F", "/grant", "*S-1-5-32-545:(OI)(CI)F", "/t", "/c"])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .output();
    }
}

/// Identificador determinístico de 16 bytes para isolar o armazenamento de dados (cookies, localStorage, IndexedDB)
/// de cada conta no WKWebView do macOS (WKWebsiteDataStore para macOS 14+).
pub fn get_account_data_store_id(account: usize) -> [u8; 16] {
    let mut id = [0u8; 16];
    let tag = format!("PokeBox_Conta_{}", account);
    let bytes = tag.as_bytes();
    let len = bytes.len().min(15);
    id[..len].copy_from_slice(&bytes[..len]);
    id[15] = account as u8;
    id
}

static LAST_OPENED_URL: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);

/// Abre URLs externas no navegador padrão do sistema com fallback nativo garantido e debounce
pub fn open_external_url(app: &AppHandle, url_str: &str) {
    if url_str.is_empty() || url_str.starts_with("about:") || url_str.starts_with("javascript:") {
        return;
    }

    // Debounce: evita abrir abas duplicadas se múltiplos eventos dispararem para a mesma URL em menos de 800ms
    {
        if let Ok(mut last) = LAST_OPENED_URL.lock() {
            let now = std::time::Instant::now();
            if let Some((ref last_url, ref last_time)) = *last {
                if last_url == url_str && now.duration_since(*last_time).as_millis() < 800 {
                    log_debug(&format!("[PokeBox] Ignorando abertura duplicada (debounce) para: {}", url_str));
                    return;
                }
            }
            *last = Some((url_str.to_string(), now));
        }
    }

    log_debug(&format!("[PokeBox] Solicitando abertura de URL externa: {}", url_str));
    let opener_result = app.opener().open_url(url_str, None::<&str>);
    if let Err(e) = opener_result {
        log_debug(&format!("[PokeBox] Opener plugin retornou ({:?}), executando fallback nativo do SO...", e));

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let res = std::process::Command::new("rundll32")
                .args(["url.dll,FileProtocolHandler", url_str])
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .spawn();
            if res.is_err() {
                let _ = std::process::Command::new("cmd")
                    .args(["/c", "start", "", url_str])
                    .creation_flags(0x08000000)
                    .spawn();
            }
        }

        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open")
                .arg(url_str)
                .spawn();
        }

        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(url_str)
                .spawn();
        }
    }
}

/// Valida se uma URL pertence ao PokeAFK ou a provedores de autenticação OAuth autorizados.
/// Retorna `true` para manter a navegação dentro da Webview do jogo.
/// Retorna `false` para redirecionar links externos ao navegador padrão do sistema operacional.
fn is_allowed_game_navigation(url: &Url) -> bool {
    let scheme = url.scheme();
    // Permite esquemas internos comuns da Webview
    if matches!(scheme, "about" | "data" | "blob" | "javascript") {
        return true;
    }

    if scheme != "http" && scheme != "https" {
        return false;
    }

    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_lowercase();

    // 1. Domínio principal do PokeAFK e subdomínios
    if host == "pokeafk.io" || host.ends_with(".pokeafk.io") {
        return true;
    }
    if let Ok(default_url_parsed) = Url::parse(DEFAULT_URL) {
        if let Some(def_host) = default_url_parsed.host_str() {
            let def_host = def_host.to_lowercase();
            if host == def_host || host.ends_with(&format!(".{}", def_host)) {
                return true;
            }
        }
    }

    // 2. Provedores de Autenticação / OAuth (Google, Discord, Apple) e serviços essenciais (Cloudflare, Captchas)
    // Discord: mantém autorização OAuth no jogo, mas convites externos (/invite/ ou discord.gg) abrem no navegador do SO
    if host == "discord.gg" || host.ends_with(".discord.gg") || (host.contains("discord.") && url.path().contains("/invite/")) {
        return false;
    }
    if host == "discord.com" || host.ends_with(".discord.com")
        || host == "discordapp.com" || host.ends_with(".discordapp.com")
    {
        return true;
    }

    // Google e YouTube (accounts.youtube.com é usado no handshake SetSID da sessão Google OAuth)
    if host == "google.com" || host.ends_with(".google.com")
        || host == "youtube.com" || host.ends_with(".youtube.com")
        || host == "googleapis.com" || host.ends_with(".googleapis.com")
        || host == "googleusercontent.com" || host.ends_with(".googleusercontent.com")
        || host == "gstatic.com" || host.ends_with(".gstatic.com")
        || host == "doubleclick.net" || host.ends_with(".doubleclick.net")
        || host.contains(".google.")
        || host.starts_with("accounts.google.")
    {
        return true;
    }

    // Apple ID
    if host == "apple.com" || host.ends_with(".apple.com")
        || host == "icloud.com" || host.ends_with(".icloud.com")
    {
        return true;
    }

    // Cloudflare / Bot Protection / Captchas
    if host == "cloudflare.com" || host.ends_with(".cloudflare.com")
        || host == "hcaptcha.com" || host.ends_with(".hcaptcha.com")
        || host == "recaptcha.net" || host.ends_with(".recaptcha.net")
    {
        return true;
    }

    false
}

/// Aplica o layout atual (Modo 1 Conta ou Modo Grid 2x2) ajustando bounds e visibilidade
pub fn apply_layout(window: &Window, state: &LauncherState) {
    let Ok(inner_size) = window.inner_size() else { return };
    let Ok(scale_factor) = window.scale_factor() else { return };
    let logical_size = inner_size.to_logical::<f64>(scale_factor);
    let win_w = logical_size.width;
    let win_h = logical_size.height;

    let content_w = (win_w - SIDEBAR_WIDTH).max(100.0);
    let content_h = win_h.max(100.0);

    if state.is_grid {
        // Modo Grid 2x2: Divide a área útil em 4 quadrantes iguais
        let half_w = (content_w / 2.0).floor();
        let half_h = (content_h / 2.0).floor();
        let rem_w = content_w - half_w;
        let rem_h = content_h - half_h;

        let grid_bounds = [
            // C1: Top-Left
            (SIDEBAR_WIDTH, 0.0, half_w, half_h),
            // C2: Top-Right
            (SIDEBAR_WIDTH + half_w, 0.0, rem_w, half_h),
            // C3: Bottom-Left
            (SIDEBAR_WIDTH, half_h, half_w, rem_h),
            // C4: Bottom-Right
            (SIDEBAR_WIDTH + half_w, half_h, rem_w, rem_h),
        ];

        for i in 1..=NUM_ACCOUNTS {
            let label = format!("conta_{}", i);
            if let Some(wv) = window.get_webview(&label) {
                let (x, y, w, h) = grid_bounds[i - 1];
                let _ = wv.set_bounds(Rect {
                    position: LogicalPosition::new(x, y).into(),
                    size: LogicalSize::new(w, h).into(),
                });
                let _ = wv.show();
            }
        }
    } else {
        // Modo Individual: Apenas a conta ativa é exibida na área útil
        for i in 1..=NUM_ACCOUNTS {
            let label = format!("conta_{}", i);
            if let Some(wv) = window.get_webview(&label) {
                if i == state.active_account {
                    let _ = wv.set_bounds(Rect {
                        position: LogicalPosition::new(SIDEBAR_WIDTH, 0.0).into(),
                        size: LogicalSize::new(content_w, content_h).into(),
                    });
                    let _ = wv.show();
                    let _ = wv.set_focus();
                } else {
                    #[cfg(target_os = "macos")]
                    {
                        // No macOS, ocultar a webview (hide()) faz o WKWebView suspender a execução de timers JS.
                        // Mantendo a webview com bounds deslocados para fora da tela (off-screen),
                        // o jogo permanece ativo farmando em segundo plano sem interrupção.
                        let _ = wv.set_bounds(Rect {
                            position: LogicalPosition::new(-20000.0, -20000.0).into(),
                            size: LogicalSize::new(100.0, 100.0).into(),
                        });
                        let _ = wv.show();
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let _ = wv.hide();
                    }
                }
            }
        }
    }
}

pub fn switch_account_internal(app: &AppHandle, account: usize) {
    if account < 1 || account > NUM_ACCOUNTS {
        return;
    }
    let app_state = app.state::<AppState>();
    let current_state = {
        let mut st = app_state.state.lock().unwrap();
        st.active_account = account;
        st.is_grid = false;
        st.clone()
    };

    if let Some(win) = app.get_window("main") {
        apply_layout(&win, &current_state);
    }
    let _ = app.emit("state-changed", &current_state);
}

pub fn toggle_grid_internal(app: &AppHandle) {
    let app_state = app.state::<AppState>();
    let current_state = {
        let mut st = app_state.state.lock().unwrap();
        st.is_grid = !st.is_grid;
        st.clone()
    };

    if let Some(win) = app.get_window("main") {
        apply_layout(&win, &current_state);
    }
    let _ = app.emit("state-changed", &current_state);
}

pub fn toggle_mute_internal(app: &AppHandle) {
    let app_state = app.state::<AppState>();
    let (is_muted, current_state) = {
        let mut st = app_state.state.lock().unwrap();
        st.is_muted = !st.is_muted;
        (st.is_muted, st.clone())
    };

    let script = format!("window.postMessage({{ type: 'POKEBOX_AUDIO_CONTROL', muted: {} }}, '*');", is_muted);
    if let Some(win) = app.get_window("main") {
        for i in 1..=NUM_ACCOUNTS {
            let label = format!("conta_{}", i);
            if let Some(wv) = win.get_webview(&label) {
                let _ = wv.eval(&script);
            }
        }
    }

    let _ = app.emit("state-changed", &current_state);
}

pub fn reload_active_internal(app: &AppHandle) {
    let app_state = app.state::<AppState>();
    let current_state = app_state.state.lock().unwrap().clone();

    if let Some(win) = app.get_window("main") {
        if current_state.is_grid {
            for i in 1..=NUM_ACCOUNTS {
                let label = format!("conta_{}", i);
                if let Some(wv) = win.get_webview(&label) {
                    let _ = wv.reload();
                }
            }
        } else {
            let label = format!("conta_{}", current_state.active_account);
            if let Some(wv) = win.get_webview(&label) {
                let _ = wv.reload();
            }
        }
    }
}

pub fn create_game_views(app: &AppHandle) -> Result<(), String> {
    log_debug("[PokeBox] create_game_views iniciado");
    let window = app.get_window("main").ok_or("Janela principal não encontrada")?;

    let inner_size = window.inner_size().map_err(|e| e.to_string())?;
    let scale_factor = window.scale_factor().map_err(|e| e.to_string())?;
    let logical_size = inner_size.to_logical::<f64>(scale_factor);
    let width = logical_size.width;
    let height = logical_size.height;
    let content_w = (width - SIDEBAR_WIDTH).max(100.0);

    let app_data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| {
        std::env::temp_dir().join("pokeafk_launcher_data")
    });
    let _ = std::fs::create_dir_all(&app_data_dir);
    log_debug(&format!("[PokeBox] app_data_dir: {:?}", app_data_dir));

    for i in 1..=NUM_ACCOUNTS {
        let label = format!("conta_{}", i);
        if window.get_webview(&label).is_some() {
            log_debug(&format!("[PokeBox] Webview {} já existe", label));
            continue;
        }

        let profile_dir = app_data_dir.join("profiles").join(&label);
        ensure_dir_permissions(&profile_dir);
        log_debug(&format!("[PokeBox] Criando webview {} em {:?}", label, profile_dir));

        let game_url = WebviewUrl::External(DEFAULT_URL.parse().expect("Invalid DEFAULT_URL"));

        let label_win = label.clone();
        let label_nav = label.clone();
        let app_handle_new_win = app.clone();
        let app_handle_nav = app.clone();

        let mut webview_builder = WebviewBuilder::new(&label, game_url)
            .user_agent(CHROME_USER_AGENT)
            .initialization_script(AUDIO_INIT_SCRIPT);

        // Isolamento de sessão no Windows (diretório isolado para WebView2)
        #[cfg(target_os = "windows")]
        {
            webview_builder = webview_builder
                .data_directory(profile_dir)
                .additional_browser_args(BROWSER_ARGS);
        }

        // Isolamento de sessão no macOS (WKWebsiteDataStore com identificador único de 16 bytes para WKWebView)
        #[cfg(target_os = "macos")]
        {
            webview_builder = webview_builder
                .data_directory(profile_dir)
                .data_store_identifier(get_account_data_store_id(i));
        }

        // Outros sistemas operacionais
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            webview_builder = webview_builder.data_directory(profile_dir);
        }

        let webview_builder = webview_builder
            .on_new_window(move |url, _features| {
                let url_str = url.as_str().to_string();
                log_debug(&format!("[PokeBox Webview {}] on_new_window interceptado: {}", label_win, url_str));
                open_external_url(&app_handle_new_win, &url_str);
                NewWindowResponse::Deny
            })
            .on_navigation(move |url| {
                let url_str = url.as_str().to_string();
                log_debug(&format!("[PokeBox Webview {}] on_navigation recebido: {}", label_nav, url_str));
                if is_allowed_game_navigation(url) {
                    true
                } else {
                    log_debug(&format!("[PokeBox Webview {}] on_navigation bloqueou e desviou link externo: {}", label_nav, url_str));
                    open_external_url(&app_handle_nav, &url_str);
                    false
                }
            });

        log_debug(&format!("[PokeBox] Chamando window.add_child para {}", label));
        let child_wv = window.add_child(
            webview_builder,
            LogicalPosition::new(SIDEBAR_WIDTH, 0.0),
            LogicalSize::new(content_w, height),
        ).map_err(|e| {
            let err_msg = format!("Erro ao acoplar webview {}: {:?}", label, e);
            log_debug(&err_msg);
            err_msg
        })?;

        if i != 1 {
            #[cfg(target_os = "macos")]
            {
                // No macOS, manter off-screen em vez de hide() garante que o WKWebView não suspenda o jogo
                let _ = child_wv.set_bounds(Rect {
                    position: LogicalPosition::new(-20000.0, -20000.0).into(),
                    size: LogicalSize::new(100.0, 100.0).into(),
                });
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = child_wv.hide();
            }
        }
        log_debug(&format!("[PokeBox] Webview {} acoplada com sucesso!", label));
    }

    log_debug("[PokeBox] Todas as 4 contas inicializadas com sucesso!");
    Ok(())
}

// Comandos Tauri invocáveis pelo frontend
#[tauri::command]
fn init_game_views(app: AppHandle) -> Result<(), String> {
    create_game_views(&app)
}

#[tauri::command]
fn switch_account(app: AppHandle, account: usize) {
    switch_account_internal(&app, account);
}

#[tauri::command]
fn toggle_grid(app: AppHandle) {
    toggle_grid_internal(&app);
}

#[tauri::command]
fn toggle_mute(app: AppHandle) {
    toggle_mute_internal(&app);
}

#[tauri::command]
fn reload_active(app: AppHandle) {
    reload_active_internal(&app);
}

#[tauri::command]
fn get_launcher_state(app: AppHandle) -> LauncherState {
    let app_state = app.state::<AppState>();
    let current_state = app_state.state.lock().unwrap().clone();
    current_state
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    std::panic::set_hook(Box::new(|info| {
        log_debug(&format!("[PANIC] {:?}", info));
    }));
    log_debug("[lib.rs] run() chamado!");

    log_debug("[lib.rs] Configurando shortcuts_plugin com CmdOrControl...");
    let shortcuts_plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_shortcuts([
            "CmdOrControl+1",
            "CmdOrControl+2",
            "CmdOrControl+3",
            "CmdOrControl+4",
            "CmdOrControl+g",
            "CmdOrControl+r",
        ])
        .unwrap_or_default()
        .with_handler(move |app, shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let text = shortcut.to_string().to_lowercase();
                if text.contains('1') {
                    switch_account_internal(app, 1);
                } else if text.contains('2') {
                    switch_account_internal(app, 2);
                } else if text.contains('3') {
                    switch_account_internal(app, 3);
                } else if text.contains('4') {
                    switch_account_internal(app, 4);
                } else if text.contains('g') {
                    toggle_grid_internal(app);
                } else if text.contains('r') {
                    reload_active_internal(app);
                }
            }
        })
        .build();
    log_debug("[lib.rs] shortcuts_plugin construído!");

    log_debug("[lib.rs] Configurando tauri::Builder...");
    let builder = tauri::Builder::default()
        .plugin(shortcuts_plugin)
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            state: Mutex::new(LauncherState::default()),
        })
        .invoke_handler(tauri::generate_handler![
            init_game_views,
            switch_account,
            toggle_grid,
            toggle_mute,
            reload_active,
            get_launcher_state
        ])
        .setup(|app| {
            log_debug("[PokeBox] Setup iniciado");

            let app_data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| {
                std::env::temp_dir().join("pokeafk_launcher_data")
            });
            let ui_profile = app_data_dir.join("profiles").join("ui");
            ensure_dir_permissions(&ui_profile);

            log_debug(&format!("[PokeBox] Criando WebviewWindow principal em {:?}", ui_profile));
            let app_handle_main_win = app.handle().clone();
            let mut webview_win_builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("PokeBox 4")
                .inner_size(1280.0, 800.0)
                .min_inner_size(960.0, 600.0)
                .user_agent(CHROME_USER_AGENT);

            #[cfg(target_os = "windows")]
            {
                webview_win_builder = webview_win_builder
                    .data_directory(ui_profile)
                    .additional_browser_args(BROWSER_ARGS);
            }

            #[cfg(target_os = "macos")]
            {
                webview_win_builder = webview_win_builder
                    .data_directory(ui_profile)
                    .data_store_identifier([0x50, 0x6F, 0x6B, 0x65, 0x55, 0x49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
                    .title_bar_style(TitleBarStyle::Overlay)
                    .hidden_title(true);
            }

            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            {
                webview_win_builder = webview_win_builder.data_directory(ui_profile);
            }

            log_debug("[PokeBox] Chamando webview_win_builder.build()...");
            let webview_win = webview_win_builder
                .build()
                .map_err(|e| {
                    let err = format!("Falha ao criar janela principal: {:?}", e);
                    log_debug(&err);
                    err
                })?;

            log_debug("[PokeBox] Janela principal criada com sucesso!");
            let window = webview_win.as_ref().window();

            // 1. Listener de Redimensionamento da Janela Principal
            let win_clone = window.clone();
            let app_handle_clone = app.handle().clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::Resized(_) = event {
                    let app_state = app_handle_clone.state::<AppState>();
                    let current_state = app_state.state.lock().unwrap().clone();
                    apply_layout(&win_clone, &current_state);
                }
            });

            // 2. Criação em background das webviews após a inicialização da janela
            let handle_init = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(600));
                log_debug("[PokeBox] Thread de background disparando create_game_views...");
                if let Err(e) = create_game_views(&handle_init) {
                    log_debug(&format!("[PokeBox] Falha ao criar game views: {}", e));
                }
            });

            Ok(())
        });

    log_debug("[lib.rs] Chamando builder.run()...");
    builder
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
