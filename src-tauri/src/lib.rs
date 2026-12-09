use std::sync::Mutex;
use tauri::{
    webview::{NewWindowResponse, WebviewBuilder, WebviewWindowBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, Url, WebviewUrl, Window,
};
#[cfg(target_os = "macos")]
use tauri::TitleBarStyle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_opener::OpenerExt;

// Constante com a URL padrão do jogo, configurável
pub const DEFAULT_URL: &str = "https://pokeafk.io";
pub const SIDEBAR_WIDTH_EXPANDED: f64 = 54.0;
pub const SIDEBAR_WIDTH_COLLAPSED: f64 = 20.0;
pub const NUM_ACCOUNTS: usize = 4;

// Flags de linha de comando exclusivas do Windows (Microsoft Edge WebView2 / Chromium)
#[cfg(target_os = "windows")]
pub const BROWSER_ARGS: &str = "--disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --autoplay-policy=no-user-gesture-required --js-flags=\"--max-old-space-size=512\"";

// Script injetado apenas no domínio do jogo para controle de áudio e links externos
pub const AUDIO_INIT_SCRIPT: &str = r#"
(function() {
    // Executa apenas no domínio do jogo para não interferir em iframes de terceiros (ex: Cloudflare Turnstile)
    const host = (window.location && window.location.hostname || '').toLowerCase();
    if (host !== 'pokeafk.io' && !host.endsWith('.pokeafk.io')) {
        return;
    }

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
            const h = parsed.hostname.toLowerCase();
            return h === "pokeafk.io" || h.endsWith(".pokeafk.io") ||
                h.includes("google") || h.includes("youtube") || h.includes("discord") || h.includes("cloudflare") ||
                h.includes("apple") || h.includes("hcaptcha") || h.includes("recaptcha") || h.includes("gstatic");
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
    pub is_twitch: bool,
    pub sidebar_collapsed: bool,
}

impl Default for LauncherState {
    fn default() -> Self {
        Self {
            active_account: 1,
            is_grid: false,
            is_muted: false,
            is_twitch: false,
            sidebar_collapsed: false,
        }
    }
}

pub fn current_sidebar_width(state: &LauncherState) -> f64 {
    if state.sidebar_collapsed {
        SIDEBAR_WIDTH_COLLAPSED
    } else {
        SIDEBAR_WIDTH_EXPANDED
    }
}

#[derive(Clone, Default)]
pub struct TwitchConfig {
    pub channels: Vec<String>,
    pub chat_channels: Vec<String>,
    pub maximized_channel: Option<String>,
    pub eco_mode: bool,
    pub paused_all: bool,
    pub tab_muted: bool,
}

pub struct AppState {
    pub state: Mutex<LauncherState>,
    pub pending_twitch_channel: Mutex<Option<String>>,
    pub twitch_config: Mutex<TwitchConfig>,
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

#[cfg(target_os = "windows")]
fn find_chromium_browser() -> Option<std::path::PathBuf> {
    let local_app = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    let mut candidates = vec![
        std::path::PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        std::path::PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        std::path::PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        std::path::PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
    ];
    if let Some(ref la) = local_app {
        candidates.push(la.join(r"Google\Chrome\Application\chrome.exe"));
        candidates.push(la.join(r"Microsoft\Edge\Application\msedge.exe"));
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Abre o TopIdle em uma janela própria e isolada para cada conta (C1..C4),
/// permitindo login independente pelo Google/Discord em cada conta.
pub fn open_topidle_window(app: &AppHandle, account: usize, url_str: &str) {
    if url_str.is_empty() || url_str.starts_with("about:") || url_str.starts_with("javascript:") {
        return;
    }

    let Ok(parsed_url) = Url::parse(url_str) else {
        open_external_url(app, url_str);
        return;
    };

    if parsed_url.scheme() != "http" && parsed_url.scheme() != "https" {
        open_external_url(app, url_str);
        return;
    }

    // Debounce por conta + URL para evitar abrir janelas duplicadas em menos de 800ms
    let debounce_key = format!("topidle_conta_{}:{}", account, url_str);
    {
        if let Ok(mut last) = LAST_OPENED_URL.lock() {
            let now = std::time::Instant::now();
            if let Some((ref last_key, ref last_time)) = *last {
                if last_key == &debounce_key && now.duration_since(*last_time).as_millis() < 800 {
                    log_debug(&format!("[PokeBox] Ignorando abertura duplicada (debounce): {}", debounce_key));
                    return;
                }
            }
            *last = Some((debounce_key, now));
        }
    }

    let app_handle = app.clone();
    let url_owned = url_str.to_string();
    std::thread::spawn(move || {
        #[cfg(target_os = "windows")]
        {
            if let Some(browser_exe) = find_chromium_browser() {
                let app_data_dir = app_handle.path().app_local_data_dir().unwrap_or_else(|_| {
                    std::env::temp_dir().join("pokeafk_launcher_data")
                });
                let topidle_profile = app_data_dir
                    .join("topidle_profiles")
                    .join(format!("conta_{}", account));
                let _ = std::fs::create_dir_all(&topidle_profile);

                let user_data_arg = format!("--user-data-dir={}", topidle_profile.to_string_lossy());
                let app_arg = format!("--app={}", url_owned);

                log_debug(&format!(
                    "[PokeBox] Abrindo janela TopIdle isolada para Conta {} via {:?} (perfil: {:?})",
                    account, browser_exe, topidle_profile
                ));

                if let Ok(_child) = std::process::Command::new(&browser_exe)
                    .args([
                        &user_data_arg,
                        &app_arg,
                        "--new-window",
                        "--window-size=980,740",
                        "--no-first-run",
                        "--no-default-browser-check",
                    ])
                    .spawn()
                {
                    return;
                }
            }
        }

        open_external_url(&app_handle, &url_owned);
    });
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

fn hide_child_webview(wv: &tauri::Webview) {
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

const MAX_TWITCH_STREAMS: usize = 16;

fn compute_twitch_grid(count: usize) -> (usize, usize) {
    if count <= 1 {
        (1, 1)
    } else if count == 2 {
        (2, 1)
    } else if count <= 4 {
        (2, 2)
    } else if count <= 6 {
        (3, 2)
    } else {
        let cols = (count as f64).sqrt().ceil() as usize;
        let rows = (count + cols - 1) / cols;
        (cols.max(1), rows.max(1))
    }
}

fn twitch_stream_rect(
    index: usize,
    total: usize,
    sidebar_w: f64,
    content_w: f64,
    content_h: f64,
) -> (f64, f64, f64, f64) {
    let (cols, rows) = compute_twitch_grid(total);
    let pad = 6.0;
    let gap = 6.0;
    let topbar_h = 46.0;
    let card_header_h = 26.0;

    let area_x = sidebar_w + pad;
    let area_y = topbar_h + pad;
    let area_w = (content_w - pad * 2.0).max(100.0);
    let area_h = (content_h - topbar_h - pad * 2.0).max(80.0);

    let cell_w = (area_w - gap * (cols.saturating_sub(1) as f64)) / (cols as f64);
    let cell_h = (area_h - gap * (rows.saturating_sub(1) as f64)) / (rows as f64);

    let col = index % cols;
    let row = index / cols;

    let x = area_x + (col as f64) * (cell_w + gap) + 1.0;
    let y = area_y + (row as f64) * (cell_h + gap) + card_header_h + 1.0;
    let w = (cell_w - 2.0).max(40.0);
    let h = (cell_h - card_header_h - 2.0).max(40.0);
    (x, y, w, h)
}

/// Aplica o layout atual (Modo 1 Conta, Grid 2x2 ou Aba Twitch) ajustando bounds e visibilidade
pub fn apply_layout(window: &Window, state: &LauncherState) {
    let Ok(inner_size) = window.inner_size() else { return };
    let Ok(scale_factor) = window.scale_factor() else { return };
    let logical_size = inner_size.to_logical::<f64>(scale_factor);
    let win_w = logical_size.width;
    let win_h = logical_size.height;

    let sidebar_w = current_sidebar_width(state);
    let content_w = (win_w - sidebar_w).max(100.0);
    let content_h = win_h.max(100.0);

    if state.is_twitch {
        // Oculta as contas (mantendo execução em background) e exibe a aba Multi-Twitch
        for i in 1..=NUM_ACCOUNTS {
            let label = format!("conta_{}", i);
            if let Some(wv) = window.get_webview(&label) {
                hide_child_webview(&wv);
            }
        }
        if let Some(twitch_wv) = window.get_webview("twitch_view") {
            let _ = twitch_wv.set_bounds(Rect {
                position: LogicalPosition::new(sidebar_w, 0.0).into(),
                size: LogicalSize::new(content_w, content_h).into(),
            });
            let _ = twitch_wv.show();
        }
        let tw_cfg = window
            .app_handle()
            .state::<AppState>()
            .twitch_config
            .lock()
            .unwrap()
            .clone();
        let active_count = if tw_cfg.paused_all {
            0
        } else {
            tw_cfg.channels.len().min(MAX_TWITCH_STREAMS)
        };
        let maximized_idx = tw_cfg
            .maximized_channel
            .as_ref()
            .and_then(|mc| tw_cfg.channels[..active_count].iter().position(|c| c == mc));

        for idx in 0..MAX_TWITCH_STREAMS {
            let label = format!("twitch_stream_{}", idx);
            let chat_label = format!("twitch_chat_{}", idx);
            if idx < active_count && (maximized_idx.is_none() || maximized_idx == Some(idx)) {
                let (x, y, w, h) = if maximized_idx == Some(idx) {
                    twitch_stream_rect(0, 1, sidebar_w, content_w, content_h)
                } else {
                    twitch_stream_rect(idx, active_count, sidebar_w, content_w, content_h)
                };
                let ch = &tw_cfg.channels[idx];
                let has_chat = tw_cfg.chat_channels.iter().any(|c| c == ch);
                let (player_w, chat_w) = if has_chat {
                    let cw = (w * 0.36).clamp(240.0, 360.0).min(w * 0.55);
                    ((w - cw).max(80.0), cw)
                } else {
                    (w, 0.0)
                };

                if let Some(wv) = window.get_webview(&label) {
                    let _ = wv.set_bounds(Rect {
                        position: LogicalPosition::new(x, y).into(),
                        size: LogicalSize::new(player_w, h).into(),
                    });
                    let _ = wv.show();
                }
                if let Some(cwv) = window.get_webview(&chat_label) {
                    if has_chat {
                        let _ = cwv.set_bounds(Rect {
                            position: LogicalPosition::new(x + player_w, y).into(),
                            size: LogicalSize::new(chat_w, h).into(),
                        });
                        let _ = cwv.show();
                    } else {
                        hide_child_webview(&cwv);
                    }
                }
            } else {
                if let Some(wv) = window.get_webview(&label) {
                    hide_child_webview(&wv);
                }
                if let Some(cwv) = window.get_webview(&chat_label) {
                    hide_child_webview(&cwv);
                }
            }
        }
        return;
    }

    if let Some(twitch_wv) = window.get_webview("twitch_view") {
        hide_child_webview(&twitch_wv);
    }
    for idx in 0..MAX_TWITCH_STREAMS {
        let label = format!("twitch_stream_{}", idx);
        if let Some(wv) = window.get_webview(&label) {
            hide_child_webview(&wv);
        }
        let chat_label = format!("twitch_chat_{}", idx);
        if let Some(cwv) = window.get_webview(&chat_label) {
            hide_child_webview(&cwv);
        }
    }

    if state.is_grid {
        // Modo Grid 2x2: Divide a área útil em 4 quadrantes iguais
        let half_w = (content_w / 2.0).floor();
        let half_h = (content_h / 2.0).floor();
        let rem_w = content_w - half_w;
        let rem_h = content_h - half_h;

        let grid_bounds = [
            // C1: Top-Left
            (sidebar_w, 0.0, half_w, half_h),
            // C2: Top-Right
            (sidebar_w + half_w, 0.0, rem_w, half_h),
            // C3: Bottom-Left
            (sidebar_w, half_h, half_w, rem_h),
            // C4: Bottom-Right
            (sidebar_w + half_w, half_h, rem_w, rem_h),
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
                        position: LogicalPosition::new(sidebar_w, 0.0).into(),
                        size: LogicalSize::new(content_w, content_h).into(),
                    });
                    let _ = wv.show();
                    let _ = wv.set_focus();
                } else {
                    hide_child_webview(&wv);
                }
            }
        }
    }
}

pub fn ensure_twitch_webview(app: &AppHandle, state: &LauncherState) {
    let Some(window) = app.get_window("main") else { return };
    if window.get_webview("twitch_view").is_some() {
        return;
    }

    let Ok(inner_size) = window.inner_size() else { return };
    let Ok(scale_factor) = window.scale_factor() else { return };
    let logical_size = inner_size.to_logical::<f64>(scale_factor);
    let sidebar_w = current_sidebar_width(state);
    let content_w = (logical_size.width - sidebar_w).max(100.0);
    let content_h = logical_size.height.max(100.0);

    let app_data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| {
        std::env::temp_dir().join("pokeafk_launcher_data")
    });
    let twitch_profile = app_data_dir.join("profiles").join("twitch");
    ensure_dir_permissions(&twitch_profile);

    let mut webview_builder = WebviewBuilder::new("twitch_view", WebviewUrl::App("twitch.html".into()));

    #[cfg(target_os = "windows")]
    {
        webview_builder = webview_builder
            .data_directory(twitch_profile)
            .additional_browser_args(BROWSER_ARGS);
    }

    #[cfg(target_os = "macos")]
    {
        webview_builder = webview_builder
            .data_directory(twitch_profile)
            .data_store_identifier([0x50, 0x6F, 0x6B, 0x65, 0x54, 0x57, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        webview_builder = webview_builder.data_directory(twitch_profile);
    }

    let app_handle_nav = app.clone();
    let webview_builder = webview_builder.on_new_window(move |url, _features| {
        open_external_url(&app_handle_nav, url.as_str());
        NewWindowResponse::Deny
    });

    if let Err(e) = window.add_child(
        webview_builder,
        LogicalPosition::new(sidebar_w, 0.0),
        LogicalSize::new(content_w, content_h),
    ) {
        log_debug(&format!("[PokeBox] Erro ao criar twitch_view: {:?}", e));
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
        st.is_twitch = false;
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
        st.is_twitch = false;
        st.clone()
    };

    if let Some(win) = app.get_window("main") {
        apply_layout(&win, &current_state);
    }
    let _ = app.emit("state-changed", &current_state);
}

pub fn is_topidle_url(url: &Url) -> bool {
    url.host_str()
        .map(|h| {
            let lower = h.to_lowercase();
            lower == "topidle.com" || lower.ends_with(".topidle.com") || lower.contains("topidle.")
        })
        .unwrap_or(false)
}

pub fn extract_twitch_channel(url: &Url) -> Option<String> {
    let host = url.host_str()?.to_lowercase();
    if host != "twitch.tv" && host != "www.twitch.tv" && host != "m.twitch.tv" {
        return None;
    }
    let seg = url.path_segments()?.next()?.trim().to_lowercase();
    if seg.is_empty() || seg.len() < 2 || seg.len() > 25 {
        return None;
    }
    if !seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    const RESERVED: &[&str] = &[
        "directory", "videos", "downloads", "jobs", "p", "login", "signup",
        "settings", "subscriptions", "inventory", "drops", "wallet", "turbo",
        "prime", "search", "moderator", "popout", "embed", "u",
    ];
    if RESERVED.contains(&seg.as_str()) {
        return None;
    }
    Some(seg)
}

pub fn open_twitch_with_channel(app: &AppHandle, channel: &str) {
    let channel_owned = channel.to_string();
    let app_state = app.state::<AppState>();
    {
        let mut pending = app_state.pending_twitch_channel.lock().unwrap();
        *pending = Some(channel_owned.clone());
    }
    let current_state = {
        let mut st = app_state.state.lock().unwrap();
        st.is_twitch = true;
        st.clone()
    };
    let _ = app.emit("state-changed", &current_state);

    let exists = app
        .get_window("main")
        .and_then(|w| w.get_webview("twitch_view"))
        .is_some();

    if exists {
        if let Some(win) = app.get_window("main") {
            apply_layout(&win, &current_state);
        }
        let _ = app.emit("twitch-add-channel", &channel_owned);
    } else {
        let app_clone = app.clone();
        std::thread::spawn(move || {
            let st_now = app_clone.state::<AppState>().state.lock().unwrap().clone();
            ensure_twitch_webview(&app_clone, &st_now);
            let st_after = app_clone.state::<AppState>().state.lock().unwrap().clone();
            if let Some(win) = app_clone.get_window("main") {
                apply_layout(&win, &st_after);
            }
            let _ = app_clone.emit("twitch-add-channel", &channel_owned);
        });
    }
}

pub fn toggle_twitch_internal(app: &AppHandle) {
    let app_state = app.state::<AppState>();
    let current_state = {
        let mut st = app_state.state.lock().unwrap();
        st.is_twitch = !st.is_twitch;
        st.clone()
    };

    let _ = app.emit("state-changed", &current_state);

    let needs_create = current_state.is_twitch
        && app
            .get_window("main")
            .and_then(|w| w.get_webview("twitch_view"))
            .is_none();

    if needs_create {
        let app_clone = app.clone();
        std::thread::spawn(move || {
            let st_now = {
                let st = app_clone.state::<AppState>();
                let guard = st.state.lock().unwrap();
                guard.clone()
            };
            ensure_twitch_webview(&app_clone, &st_now);
            let st_after = {
                let st = app_clone.state::<AppState>();
                let guard = st.state.lock().unwrap();
                guard.clone()
            };
            if let Some(win) = app_clone.get_window("main") {
                apply_layout(&win, &st_after);
            }
        });
    } else if let Some(win) = app.get_window("main") {
        apply_layout(&win, &current_state);
    }
}

pub fn toggle_sidebar_internal(app: &AppHandle) {
    let app_state = app.state::<AppState>();
    let current_state = {
        let mut st = app_state.state.lock().unwrap();
        st.sidebar_collapsed = !st.sidebar_collapsed;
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
        if current_state.is_twitch {
            if let Some(wv) = win.get_webview("twitch_view") {
                let _ = wv.reload();
            }
        } else if current_state.is_grid {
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
    let sidebar_w = {
        let app_state = app.state::<AppState>();
        let st = app_state.state.lock().unwrap();
        current_sidebar_width(&st)
    };
    let content_w = (width - sidebar_w).max(100.0);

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
                if let Some(channel) = extract_twitch_channel(&url) {
                    open_twitch_with_channel(&app_handle_new_win, &channel);
                } else if is_topidle_url(&url) {
                    open_topidle_window(&app_handle_new_win, i, &url_str);
                } else {
                    open_external_url(&app_handle_new_win, &url_str);
                }
                NewWindowResponse::Deny
            })
            .on_navigation(move |url| {
                let url_str = url.as_str().to_string();
                log_debug(&format!("[PokeBox Webview {}] on_navigation recebido: {}", label_nav, url_str));
                if is_allowed_game_navigation(url) {
                    true
                } else if let Some(channel) = extract_twitch_channel(url) {
                    log_debug(&format!("[PokeBox Webview {}] on_navigation abriu live na aba Twitch: {}", label_nav, channel));
                    open_twitch_with_channel(&app_handle_nav, &channel);
                    false
                } else if is_topidle_url(url) {
                    log_debug(&format!("[PokeBox Webview {}] on_navigation abriu janela TopIdle da conta: {}", label_nav, url_str));
                    open_topidle_window(&app_handle_nav, i, &url_str);
                    false
                } else {
                    log_debug(&format!("[PokeBox Webview {}] on_navigation desviou link externo: {}", label_nav, url_str));
                    open_external_url(&app_handle_nav, &url_str);
                    false
                }
            });

        log_debug(&format!("[PokeBox] Chamando window.add_child para {}", label));
        let child_wv = window.add_child(
            webview_builder,
            LogicalPosition::new(sidebar_w, 0.0),
            LogicalSize::new(content_w, height),
        ).map_err(|e| {
            let err_msg = format!("Erro ao acoplar webview {}: {:?}", label, e);
            log_debug(&err_msg);
            err_msg
        })?;

        if i != 1 {
            hide_child_webview(&child_wv);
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
fn toggle_twitch(app: AppHandle) {
    toggle_twitch_internal(&app);
}

#[tauri::command]
fn toggle_sidebar(app: AppHandle) {
    toggle_sidebar_internal(&app);
}

#[tauri::command]
fn reload_active(app: AppHandle) {
    reload_active_internal(&app);
}

#[derive(Clone, serde::Serialize)]
pub struct SystemStats {
    pub cpu_percent: u32,
    pub ram_percent: u32,
    pub app_ram_mb: u32,
    pub ram_total_gb: f32,
    pub proc_count: u32,
}

#[cfg(target_os = "windows")]
struct PrevAppCpuState {
    sys_total: u64,
    proc_times: std::collections::HashMap<u32, u64>,
}

#[cfg(target_os = "windows")]
static PREV_APP_CPU: Mutex<Option<PrevAppCpuState>> = Mutex::new(None);

#[cfg(target_os = "windows")]
fn read_system_stats() -> SystemStats {
    use std::collections::{HashMap, HashSet};

    const TH32CS_SNAPPROCESS: u32 = 0x00000002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE: isize = -1;

    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }

    extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
        fn GetSystemTimes(
            lp_idle_time: *mut FileTime,
            lp_kernel_time: *mut FileTime,
            lp_user_time: *mut FileTime,
        ) -> i32;
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> isize;
        fn Process32FirstW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        fn CloseHandle(h_object: isize) -> i32;
        fn GetProcessTimes(
            h_process: isize,
            lp_creation_time: *mut FileTime,
            lp_exit_time: *mut FileTime,
            lp_kernel_time: *mut FileTime,
            lp_user_time: *mut FileTime,
        ) -> i32;
        fn K32GetProcessMemoryInfo(
            process: isize,
            ppsmem_counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
    }

    let mut mem = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };

    let mut total_phys_bytes = 0u64;
    let mut ram_total_gb = 0.0f32;
    unsafe {
        if GlobalMemoryStatusEx(&mut mem) != 0 && mem.ull_total_phys > 0 {
            total_phys_bytes = mem.ull_total_phys;
            ram_total_gb = (mem.ull_total_phys as f64 / (1024.0 * 1024.0 * 1024.0)) as f32;
        }
    }

    // 1. Coleta todos os processos da árvore do PokeBox 4 (processo principal + WebView2 filhos)
    let root_pid = std::process::id();
    let mut all_procs: Vec<(u32, u32)> = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE && snap != 0 {
            let mut entry: ProcessEntry32W = std::mem::zeroed();
            entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    all_procs.push((entry.th32_process_id, entry.th32_parent_process_id));
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    let mut tree_pids: HashSet<u32> = HashSet::new();
    tree_pids.insert(root_pid);
    loop {
        let before = tree_pids.len();
        for &(pid, ppid) in &all_procs {
            if tree_pids.contains(&ppid) {
                tree_pids.insert(pid);
            }
        }
        if tree_pids.len() == before {
            break;
        }
    }

    // 2. Soma RAM (WorkingSetSize) e tempo de CPU de cada processo da árvore
    let to_u64 = |ft: FileTime| -> u64 {
        ((ft.dw_high_date_time as u64) << 32) | (ft.dw_low_date_time as u64)
    };

    let mut app_ram_bytes: u64 = 0;
    let mut cur_proc_times: HashMap<u32, u64> = HashMap::new();

    for &pid in &tree_pids {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h != 0 && h != INVALID_HANDLE {
                let mut pmc = ProcessMemoryCountersEx::default();
                pmc.cb = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
                if K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb) != 0 {
                    app_ram_bytes = app_ram_bytes.saturating_add(pmc.working_set_size as u64);
                }

                let mut c = FileTime::default();
                let mut e = FileTime::default();
                let mut k = FileTime::default();
                let mut u = FileTime::default();
                if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0 {
                    cur_proc_times.insert(pid, to_u64(k).saturating_add(to_u64(u)));
                }
                CloseHandle(h);
            }
        }
    }

    let app_ram_mb = (app_ram_bytes / (1024 * 1024)) as u32;
    let ram_percent = if total_phys_bytes > 0 {
        ((app_ram_bytes as f64 / total_phys_bytes as f64) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u32
    } else {
        0
    };

    // 3. Calcula % de CPU do aplicativo em relação ao tempo total do sistema
    let mut cpu_percent = 0u32;
    let mut sys_idle = FileTime::default();
    let mut sys_kernel = FileTime::default();
    let mut sys_user = FileTime::default();
    unsafe {
        if GetSystemTimes(&mut sys_idle, &mut sys_kernel, &mut sys_user) != 0 {
            let sys_total = to_u64(sys_kernel).saturating_add(to_u64(sys_user));
            if let Ok(mut prev_guard) = PREV_APP_CPU.lock() {
                if let Some(ref prev) = *prev_guard {
                    let sys_diff = sys_total.saturating_sub(prev.sys_total);
                    if sys_diff > 0 {
                        let mut proc_diff_sum: u64 = 0;
                        for (&pid, &cur_t) in &cur_proc_times {
                            if let Some(&prev_t) = prev.proc_times.get(&pid) {
                                proc_diff_sum = proc_diff_sum.saturating_add(cur_t.saturating_sub(prev_t));
                            }
                        }
                        cpu_percent = ((proc_diff_sum as f64 / sys_diff as f64) * 100.0)
                            .round()
                            .clamp(0.0, 100.0) as u32;
                    }
                }
                *prev_guard = Some(PrevAppCpuState {
                    sys_total,
                    proc_times: cur_proc_times,
                });
            }
        }
    }

    SystemStats {
        cpu_percent,
        ram_percent,
        app_ram_mb,
        ram_total_gb,
        proc_count: tree_pids.len() as u32,
    }
}

#[cfg(not(target_os = "windows"))]
fn read_system_stats() -> SystemStats {
    SystemStats {
        cpu_percent: 0,
        ram_percent: 0,
        app_ram_mb: 0,
        ram_total_gb: 0.0,
        proc_count: 1,
    }
}

#[tauri::command]
fn get_system_stats() -> SystemStats {
    read_system_stats()
}

#[tauri::command]
fn consume_pending_twitch_channel(app: AppHandle) -> Option<String> {
    let app_state = app.state::<AppState>();
    let mut pending = app_state.pending_twitch_channel.lock().unwrap();
    pending.take()
}

fn set_webview_tab_muted(wv: &tauri::Webview, muted: bool) {
    #[cfg(target_os = "windows")]
    {
        let _ = wv.with_webview(move |platform_webview| {
            use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
            use windows::core::Interface;
            unsafe {
                if let Ok(core) = platform_webview.controller().CoreWebView2() {
                    if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
                        let _ = core8.SetIsMuted(muted);
                    }
                }
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (wv, muted);
    }
}

fn build_twitch_player_url(channel: &str, eco_mode: bool) -> String {
    let mut url = format!(
        "https://player.twitch.tv/?channel={}&parent=twitch.tv&muted=false&autoplay=true",
        channel
    );
    if eco_mode {
        url.push_str("&quality=160p30");
    }
    url
}

#[tauri::command]
fn set_twitch_tab_mute(app: AppHandle, muted: bool) {
    {
        let app_state = app.state::<AppState>();
        let mut cfg = app_state.twitch_config.lock().unwrap();
        cfg.tab_muted = muted;
    }
    if let Some(window) = app.get_window("main") {
        for idx in 0..MAX_TWITCH_STREAMS {
            let label = format!("twitch_stream_{}", idx);
            if let Some(wv) = window.get_webview(&label) {
                set_webview_tab_muted(&wv, muted);
            }
        }
    }
}

#[tauri::command]
fn sync_twitch_streams(
    app: AppHandle,
    channels: Vec<String>,
    chat_channels: Vec<String>,
    maximized_channel: Option<String>,
    eco_mode: bool,
    paused_all: bool,
    tab_muted: bool,
) {
    let sanitized: Vec<String> = channels
        .into_iter()
        .map(|c| c.trim().to_lowercase())
        .filter(|c| !c.is_empty() && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'))
        .take(MAX_TWITCH_STREAMS)
        .collect();

    let sanitized_chats: Vec<String> = chat_channels
        .into_iter()
        .map(|c| c.trim().to_lowercase())
        .filter(|c| !c.is_empty() && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'))
        .collect();

    let sanitized_max = maximized_channel
        .map(|c| c.trim().to_lowercase())
        .filter(|c| sanitized.iter().any(|s| s == c));

    let (old_channels, old_eco) = {
        let app_state = app.state::<AppState>();
        let mut cfg = app_state.twitch_config.lock().unwrap();
        let prev = (cfg.channels.clone(), cfg.eco_mode);
        cfg.channels = sanitized.clone();
        cfg.chat_channels = sanitized_chats.clone();
        cfg.maximized_channel = sanitized_max;
        cfg.eco_mode = eco_mode;
        cfg.paused_all = paused_all;
        cfg.tab_muted = tab_muted;
        prev
    };

    std::thread::spawn(move || {
        let Some(window) = app.get_window("main") else { return };
        let Ok(inner_size) = window.inner_size() else { return };
        let Ok(scale_factor) = window.scale_factor() else { return };
        let logical_size = inner_size.to_logical::<f64>(scale_factor);
        let st_now = app.state::<AppState>().state.lock().unwrap().clone();
        let sidebar_w = current_sidebar_width(&st_now);
        let content_w = (logical_size.width - sidebar_w).max(100.0);
        let content_h = logical_size.height.max(100.0);

        let app_data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| {
            std::env::temp_dir().join("pokeafk_launcher_data")
        });
        let twitch_profile = app_data_dir.join("profiles").join("twitch");
        ensure_dir_permissions(&twitch_profile);

        let active_count = if paused_all { 0 } else { sanitized.len() };

        for idx in 0..MAX_TWITCH_STREAMS {
            let label = format!("twitch_stream_{}", idx);
            let chat_label = format!("twitch_chat_{}", idx);
            if idx >= active_count {
                if let Some(wv) = window.get_webview(&label) {
                    let _ = wv.close();
                }
                if let Some(cwv) = window.get_webview(&chat_label) {
                    let _ = cwv.close();
                }
                continue;
            }

            let ch = &sanitized[idx];
            let has_chat = sanitized_chats.iter().any(|c| c == ch);
            let (x, y, w, h) =
                twitch_stream_rect(idx, active_count, sidebar_w, content_w, content_h);
            let (player_w, chat_w) = if has_chat {
                let cw = (w * 0.36).clamp(240.0, 360.0).min(w * 0.55);
                ((w - cw).max(80.0), cw)
            } else {
                (w, 0.0)
            };

            let url_str = build_twitch_player_url(ch, eco_mode);
            if let Ok(parsed_url) = Url::parse(&url_str) {
                if let Some(wv) = window.get_webview(&label) {
                    let changed = old_channels.get(idx) != Some(ch) || old_eco != eco_mode;
                    if changed {
                        let _ = wv.navigate(parsed_url);
                    }
                    set_webview_tab_muted(&wv, tab_muted);
                } else {
                    let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(parsed_url));
                    #[cfg(target_os = "windows")]
                    {
                        builder = builder
                            .data_directory(twitch_profile.clone())
                            .additional_browser_args(BROWSER_ARGS);
                    }
                    #[cfg(target_os = "macos")]
                    {
                        builder = builder
                            .data_directory(twitch_profile.clone())
                            .data_store_identifier([0x50, 0x6F, 0x6B, 0x65, 0x54, 0x57, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
                    }
                    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                    {
                        builder = builder.data_directory(twitch_profile.clone());
                    }

                    let app_nav = app.clone();
                    builder = builder.on_new_window(move |url, _features| {
                        let host = url.host_str().unwrap_or("").to_lowercase();
                        if host == "twitch.tv" || host.ends_with(".twitch.tv") {
                            open_twitch_login_window(&app_nav, url.as_str());
                        } else {
                            open_external_url(&app_nav, url.as_str());
                        }
                        NewWindowResponse::Deny
                    });

                    match window.add_child(
                        builder,
                        LogicalPosition::new(x, y),
                        LogicalSize::new(player_w, h),
                    ) {
                        Ok(wv) => set_webview_tab_muted(&wv, tab_muted),
                        Err(e) => log_debug(&format!("[PokeBox] Erro ao criar {}: {:?}", label, e)),
                    }
                }
            }

            if !has_chat {
                if let Some(cwv) = window.get_webview(&chat_label) {
                    let _ = cwv.close();
                }
            } else {
                let chat_url_str = format!("https://www.twitch.tv/popout/{}/chat?darkpopout", ch);
                if let Ok(parsed_chat_url) = Url::parse(&chat_url_str) {
                    if let Some(cwv) = window.get_webview(&chat_label) {
                        if old_channels.get(idx) != Some(ch) {
                            let _ = cwv.navigate(parsed_chat_url);
                        }
                    } else {
                        let mut cbuilder =
                            WebviewBuilder::new(&chat_label, WebviewUrl::External(parsed_chat_url));
                        #[cfg(target_os = "windows")]
                        {
                            cbuilder = cbuilder
                                .data_directory(twitch_profile.clone())
                                .additional_browser_args(BROWSER_ARGS);
                        }
                        #[cfg(target_os = "macos")]
                        {
                            cbuilder = cbuilder
                                .data_directory(twitch_profile.clone())
                                .data_store_identifier([0x50, 0x6F, 0x6B, 0x65, 0x54, 0x57, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
                        }
                        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                        {
                            cbuilder = cbuilder.data_directory(twitch_profile.clone());
                        }

                        let app_nav_c = app.clone();
                        cbuilder = cbuilder.on_new_window(move |url, _features| {
                            let host = url.host_str().unwrap_or("").to_lowercase();
                            if host == "twitch.tv" || host.ends_with(".twitch.tv") {
                                open_twitch_login_window(&app_nav_c, url.as_str());
                            } else {
                                open_external_url(&app_nav_c, url.as_str());
                            }
                            NewWindowResponse::Deny
                        });

                        if let Err(e) = window.add_child(
                            cbuilder,
                            LogicalPosition::new(x + player_w, y),
                            LogicalSize::new(chat_w, h),
                        ) {
                            log_debug(&format!("[PokeBox] Erro ao criar {}: {:?}", chat_label, e));
                        }
                    }
                }
            }
        }

        let st_after = app.state::<AppState>().state.lock().unwrap().clone();
        apply_layout(&window, &st_after);
    });
}

#[tauri::command]
fn reload_twitch_stream(app: AppHandle, index: usize) {
    if let Some(window) = app.get_window("main") {
        let label = format!("twitch_stream_{}", index);
        if let Some(wv) = window.get_webview(&label) {
            let _ = wv.reload();
        }
    }
}

fn open_twitch_login_window(app: &AppHandle, url_str: &str) {
    let Ok(parsed_url) = Url::parse(url_str) else {
        open_external_url(app, url_str);
        return;
    };

    if let Some(existing) = app.get_webview_window("twitch_login_popup") {
        let _ = existing.navigate(parsed_url);
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return;
    }

    let app_handle = app.clone();
    std::thread::spawn(move || {
        let app_data_dir = app_handle.path().app_local_data_dir().unwrap_or_else(|_| {
            std::env::temp_dir().join("pokeafk_launcher_data")
        });
        let twitch_profile = app_data_dir.join("profiles").join("twitch");
        ensure_dir_permissions(&twitch_profile);

        let mut builder = WebviewWindowBuilder::new(
            &app_handle,
            "twitch_login_popup",
            WebviewUrl::External(parsed_url),
        )
        .title("PokeBox 4 - Conta Twitch")
        .inner_size(520.0, 720.0)
        .min_inner_size(420.0, 560.0)
        .center();

        #[cfg(target_os = "windows")]
        {
            builder = builder
                .data_directory(twitch_profile)
                .additional_browser_args(BROWSER_ARGS);
        }

        #[cfg(target_os = "macos")]
        {
            builder = builder
                .data_directory(twitch_profile)
                .data_store_identifier([0x50, 0x6F, 0x6B, 0x65, 0x54, 0x57, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            builder = builder.data_directory(twitch_profile);
        }

        if let Err(e) = builder.build() {
            log_debug(&format!("[PokeBox] Erro ao abrir popup Twitch: {:?}", e));
        }
    });
}

#[tauri::command]
fn open_twitch_login(app: AppHandle) {
    open_twitch_login_window(&app, "https://www.twitch.tv/login");
}

#[tauri::command]
fn get_launcher_state(app: AppHandle) -> LauncherState {
    let app_state = app.state::<AppState>();
    let current_state = app_state.state.lock().unwrap().clone();
    current_state
}

const APP_SHORTCUTS: &[&str] = &[
    "CmdOrControl+1",
    "CmdOrControl+2",
    "CmdOrControl+3",
    "CmdOrControl+4",
    "CmdOrControl+g",
    "CmdOrControl+r",
    "CmdOrControl+b",
    "CmdOrControl+t",
];

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    std::panic::set_hook(Box::new(|info| {
        log_debug(&format!("[PANIC] {:?}", info));
    }));
    log_debug("[lib.rs] run() chamado!");

    log_debug("[lib.rs] Configurando shortcuts_plugin com CmdOrControl (somente quando focado)...");
    let shortcuts_plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(move |app, shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let is_focused = app
                    .get_window("main")
                    .and_then(|w| w.is_focused().ok())
                    .unwrap_or(false);
                if !is_focused {
                    return;
                }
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
                } else if text.contains('b') {
                    toggle_sidebar_internal(app);
                } else if text.contains('t') {
                    toggle_twitch_internal(app);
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
            pending_twitch_channel: Mutex::new(None),
            twitch_config: Mutex::new(TwitchConfig {
                channels: Vec::new(),
                chat_channels: Vec::new(),
                maximized_channel: None,
                eco_mode: true,
                paused_all: false,
                tab_muted: true,
            }),
        })
        .invoke_handler(tauri::generate_handler![
            init_game_views,
            switch_account,
            toggle_grid,
            toggle_mute,
            toggle_twitch,
            toggle_sidebar,
            reload_active,
            get_launcher_state,
            get_system_stats,
            consume_pending_twitch_channel,
            sync_twitch_streams,
            reload_twitch_stream,
            open_twitch_login,
            set_twitch_tab_mute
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
                .min_inner_size(960.0, 600.0);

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

            if window.is_focused().unwrap_or(false) {
                let gs = app.global_shortcut();
                for s in APP_SHORTCUTS {
                    let _ = gs.register(*s);
                }
            }

            // 1. Listener de Redimensionamento e Foco da Janela Principal
            let win_clone = window.clone();
            let app_handle_clone = app.handle().clone();
            window.on_window_event(move |event| {
                match event {
                    tauri::WindowEvent::Resized(_) => {
                        let app_state = app_handle_clone.state::<AppState>();
                        let current_state = app_state.state.lock().unwrap().clone();
                        apply_layout(&win_clone, &current_state);
                    }
                    tauri::WindowEvent::Focused(focused) => {
                        let gs = app_handle_clone.global_shortcut();
                        if *focused {
                            for s in APP_SHORTCUTS {
                                let _ = gs.register(*s);
                            }
                        } else {
                            let _ = gs.unregister_all();
                        }
                    }
                    _ => {}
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
