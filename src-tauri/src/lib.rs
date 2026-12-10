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
pub const DEFAULT_TOPIDLE_URL: &str = "https://topidle.com/jogo/pokeafk-445391";
pub const TITLEBAR_HEIGHT: f64 = 34.0;
pub const MAIN_TITLEBAR_HEIGHT: f64 = if cfg!(target_os = "macos") { 0.0 } else { 24.0 };
pub const ACCOUNT_HEADER_HEIGHT: f64 = 24.0;
pub const SIDEBAR_WIDTH_EXPANDED: f64 = 54.0;
pub const SIDEBAR_WIDTH_COLLAPSED: f64 = 20.0;
pub const NUM_ACCOUNTS: usize = 4;
pub const DEFAULT_GAME_ZOOM: f64 = 0.90;

// Flags de linha de comando otimizadas para Windows (Microsoft Edge WebView2 / Chromium):
// - Mantém timers/WebSockets ativos em background (jogo idle não congela)
// - Limita heap V8 (256 MB) e caches de disco/mídia (32 MB / 16 MB) para baixo consumo de RAM
// - Desativa recursos supérfluos do Chromium (Translate, Sync, Extensions, MediaRouter, Autofill)
#[cfg(target_os = "windows")]
pub const BROWSER_ARGS: &str = "--disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --autoplay-policy=no-user-gesture-required --disk-cache-size=33554432 --media-cache-size=16777216 --disable-extensions --disable-sync --disable-default-apps --disable-component-update --disable-domain-reliability --no-first-run --disable-features=Translate,OptimizationHints,MediaRouter,DialMediaRouteProvider,InterestFeedContentSuggestions,AutofillServerCommunication --js-flags=\"--max-old-space-size=256\"";

// Script mínimo injetado apenas no domínio do jogo para redirecionar links externos (votação/redes)
// Controle de áudio agora é 100% nativo no motor WebView2 (ICoreWebView2_8::SetIsMuted), eliminando
// monkey-patching de AudioContext e vazamento de memória do array capturedAudioContexts.
pub const AUDIO_INIT_SCRIPT: &str = r#"
(function() {
    const host = (window.location && window.location.hostname || '').toLowerCase();
    if (host !== 'pokeafk.io' && !host.endsWith('.pokeafk.io')) {
        return;
    }

    function isInternalOrAuth(urlStr) {
        try {
            const parsed = new URL(urlStr, window.location.href);
            const h = parsed.hostname.toLowerCase();
            const matchHost = (domain) => h === domain || h.endsWith("." + domain);
            return matchHost("pokeafk.io") ||
                matchHost("google.com") || matchHost("google.com.br") || matchHost("youtube.com") ||
                matchHost("googleapis.com") || matchHost("googleusercontent.com") || matchHost("gstatic.com") ||
                matchHost("discord.com") || matchHost("discordapp.com") || matchHost("cloudflare.com") ||
                matchHost("apple.com") || matchHost("icloud.com") ||
                matchHost("hcaptcha.com") || matchHost("recaptcha.net");
        } catch(e) {
            return false;
        }
    }

    const origOpen = window.open;
    window.open = function(url, target, features) {
        if (url && typeof url === 'string') {
            try {
                const parsed = new URL(url, window.location.href);
                if (!isInternalOrAuth(parsed.href)) {
                    return origOpen.call(window, parsed.href, '_blank', features);
                }
            } catch(e) {}
        }
        return origOpen.apply(window, arguments);
    };

    ['click', 'auxclick'].forEach(function(evtName) {
        document.addEventListener(evtName, function(e) {
            const a = e.target && e.target.closest ? e.target.closest('a') : null;
            if (!a) return;
            const href = a.getAttribute('href') || a.href;
            if (!href || href.startsWith('#') || href.startsWith('javascript:')) return;
            try {
                const parsed = new URL(href, window.location.href);
                if (!isInternalOrAuth(parsed.href)) {
                    e.preventDefault();
                    window.open(parsed.href, '_blank');
                }
            } catch(err) {}
        }, true);
    });
})();
"#;

fn lock_unpoisoned<'a, T>(m: &'a Mutex<T>) -> std::sync::MutexGuard<'a, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Watchdog leve para recuperar contas em caso de queda de rede, página de erro do navegador
/// ou tela branca travada (com cooldown de 35s para nunca entrar em loop nem interromper jogo ativo).
pub const WATCHDOG_INIT_SCRIPT: &str = r#"
(function() {
    if (window.__pokeboxWatchdogInstalled) return;
    window.__pokeboxWatchdogInstalled = true;

    const TARGET_URL = 'https://pokeafk.io';
    const COOLDOWN_MS = 35000;
    let wasOffline = !navigator.onLine;

    function canReloadNow() {
        try {
            const last = parseInt(sessionStorage.getItem('pokebox_wd_last') || '0', 10);
            const now = Date.now();
            if (now - last < COOLDOWN_MS) return false;
            sessionStorage.setItem('pokebox_wd_last', String(now));
            return true;
        } catch(e) {
            return true;
        }
    }

    function isBrowserErrorPage() {
        const p = (window.location && window.location.protocol || '').toLowerCase();
        return p === 'chrome-error:' || p === 'edge:' || p === 'about:neterror';
    }

    function isDeadBlankPage() {
        if (document.readyState !== 'complete') return false;
        const h = (window.location && window.location.hostname || '').toLowerCase();
        if (h !== 'pokeafk.io' && !h.endsWith('.pokeafk.io')) return false;
        if (!document.body) return true;
        const textLen = (document.body.innerText || '').trim().length;
        const hasMedia = !!document.querySelector('canvas, iframe, input, button');
        return textLen === 0 && !hasMedia;
    }

    function recover(reason) {
        if (!navigator.onLine) return;
        if (!canReloadNow()) return;
        console.warn('[PokeBox Watchdog] Recuperando instância (' + reason + ')...');
        if (isBrowserErrorPage()) {
            window.location.replace(TARGET_URL);
        } else {
            window.location.reload();
        }
    }

    window.addEventListener('offline', () => { wasOffline = true; });
    window.addEventListener('online', () => {
        if (wasOffline) {
            wasOffline = false;
            setTimeout(() => {
                if (isBrowserErrorPage() || isDeadBlankPage()) {
                    recover('reconexão de rede');
                }
            }, 3000);
        }
    });

    setInterval(() => {
        if (!navigator.onLine) return;
        if (isBrowserErrorPage()) {
            recover('página de erro do navegador');
            return;
        }
        if (isDeadBlankPage()) {
            setTimeout(() => {
                if (navigator.onLine && isDeadBlankPage()) {
                    recover('tela em branco travada');
                }
            }, 5000);
        }
    }, 25000);
})();
"#;

fn dir_size_bytes(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Limpa caches temporários do WebView2 (Cache, Code Cache, GPUCache, Dawn*) no startup
/// caso o total ultrapasse `max_total_bytes`, preservando Cookies, Local Storage e sessões.
pub fn clean_stale_temp_caches(app_data_dir: &std::path::Path, max_total_bytes: u64) -> u64 {
    let profiles_dir = app_data_dir.join("profiles");
    let Ok(profiles) = std::fs::read_dir(&profiles_dir) else {
        return 0;
    };

    let temp_cache_names = [
        "Cache",
        "Code Cache",
        "GPUCache",
        "DawnGraphiteCache",
        "DawnWebGPUCache",
    ];
    let mut candidates: Vec<(std::path::PathBuf, u64)> = Vec::new();
    let mut total_bytes = 0u64;

    for profile in profiles.flatten() {
        let p_path = profile.path();
        if !p_path.is_dir() {
            continue;
        }
        let bases = [
            p_path.join("EBWebView").join("Default"),
            p_path.join("Default"),
        ];
        for base in bases {
            if !base.is_dir() {
                continue;
            }
            for name in temp_cache_names {
                let target = base.join(name);
                if target.is_dir() {
                    let sz = dir_size_bytes(&target);
                    if sz > 0 {
                        total_bytes = total_bytes.saturating_add(sz);
                        candidates.push((target, sz));
                    }
                }
            }
        }
    }

    if total_bytes <= max_total_bytes {
        return 0;
    }

    let mut freed = 0u64;
    for (dir, sz) in candidates {
        if std::fs::remove_dir_all(&dir).is_ok() {
            freed = freed.saturating_add(sz);
        }
    }
    freed
}

fn is_valid_http_url(url_str: &str) -> Option<Url> {
    let trimmed = url_str.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    if parsed.scheme() == "http" || parsed.scheme() == "https" {
        Some(parsed)
    } else {
        None
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct LauncherState {
    pub active_account: usize,
    pub is_grid: bool,
    pub is_muted: bool,
    pub is_twitch: bool,
    pub sidebar_collapsed: bool,
    pub always_on_top: bool,
    pub twitch_live_count: usize,
    pub loaded_accounts: Vec<usize>,
    pub muted_accounts: Vec<usize>,
}

impl Default for LauncherState {
    fn default() -> Self {
        Self {
            active_account: 1,
            is_grid: false,
            is_muted: false,
            is_twitch: false,
            sidebar_collapsed: false,
            always_on_top: false,
            twitch_live_count: 0,
            loaded_accounts: Vec::new(),
            muted_accounts: Vec::new(),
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
    pub auto_claim_points: bool,
    pub claimed_bonuses: u32,
    pub logs_open: bool,
}

#[derive(Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VoteStatus {
    pub account: usize,
    pub logged_in: bool,
    pub trainer_name: Option<String>,
    pub trainer_sprite: Option<String>,
    pub trainer_sprite_meta: Option<String>,
    pub active: bool,
    pub ready: bool,
    pub time_text: Option<String>,
    pub raw_text: String,
    pub vote_url: Option<String>,
}

#[derive(serde::Deserialize)]
struct VoteProbePayload {
    #[serde(rename = "loggedIn")]
    logged_in: bool,
    #[serde(rename = "trainerName", default)]
    trainer_name: String,
    #[serde(rename = "trainerSprite", default)]
    trainer_sprite: String,
    #[serde(rename = "trainerSpriteMeta", default)]
    trainer_sprite_meta: String,
    #[serde(rename = "spriteDebug", default)]
    sprite_debug: String,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    ready: bool,
    #[serde(rename = "rawText", default)]
    raw_text: String,
    #[serde(rename = "voteUrl", default)]
    vote_url: String,
}

// Expressão somente-leitura (passiva, zero variáveis globais, zero mutação de DOM) executada via
// ICoreWebView2::ExecuteScript apenas em pokeafk.io para sincronizar o status real do voto TopIdle e sprite.
#[cfg(target_os = "windows")]
const VOTE_PROBE_SCRIPT: &str = r#"(() => {
  try {
    const h = (location && location.hostname || '').toLowerCase();
    if (h !== 'pokeafk.io' && !h.endsWith('.pokeafk.io')) return null;
    const btn = document.querySelector('#hud-pmenu button[data-act="vote"]');
    const nameEl = document.querySelector('.hud-trainer-name');
    const trainerName = nameEl ? (nameEl.textContent || '').trim() : '';
    if (!btn && !trainerName) {
      return { loggedIn: false, trainerName: '', trainerSprite: '', trainerSpriteMeta: '', spriteDebug: '', active: false, ready: false, rawText: '', voteUrl: '' };
    }
    let trainerSprite = '';
    let trainerSpriteMeta = '';
    let spriteDebug = '';
    try {
      const isUiIcon = (s) => /twitch|kick|discord|vip|coin|gem|emerald|diamond|badge|pokeball|crown/.test((s || '').toLowerCase());

      const readBg = (el) => {
        if (!el || !getComputedStyle) return null;
        const st = getComputedStyle(el);
        const bg = st.backgroundImage || '';
        const m = bg.match(/url\(["']?([^"')]+)["']?\)/i);
        if (!m || !m[1]) return null;
        let url = m[1].trim();
        if (!url || isUiIcon(url)) return null;
        try { url = new URL(url, location.href).href; } catch(_) {}
        const rect = el.getBoundingClientRect ? el.getBoundingClientRect() : null;
        const w = Math.round((rect && rect.width) || el.offsetWidth || 32);
        const h = Math.round((rect && rect.height) || el.offsetHeight || 32);
        const meta = [
          Math.max(12, Math.min(256, w)),
          Math.max(12, Math.min(256, h)),
          st.backgroundSize || 'auto',
          st.backgroundPosition || '0px 0px',
          st.backgroundRepeat || 'no-repeat'
        ].join('|');
        return { url, meta };
      };

      // 1) Seletor exato do avatar no PokeAFK (.hud-trainer .hud-avatar .sprite)
      const exactEls = document.querySelectorAll(
        '.hud-trainer .hud-avatar .sprite, .hud-avatar .sprite, .hud-trainer .hud-avatar span, .hud-avatar span[style*="background-image"]'
      );
      for (const el of exactEls) {
        const res = readBg(el);
        if (res) {
          trainerSprite = res.url;
          trainerSpriteMeta = res.meta;
          break;
        }
      }

      // 2) Fallback: busca canvas/img/bg próximo a .hud-trainer-name
      if (!trainerSprite) {
        const readCanvas = (el) => {
          if (!el || el.width < 12 || el.height < 12 || el.width > 512 || el.height > 512) return '';
          try {
            const d = el.toDataURL('image/png');
            if (d && d.startsWith('data:image/png;base64,') && d.length > 100 && d.length <= 65536) return d;
          } catch(err) {
            spriteDebug = 'canvas-err:' + (err && err.name || 'err');
          }
          return '';
        };
        const readImg = (el) => {
          if (!el) return '';
          const src = (el.currentSrc || el.getAttribute('src') || '').trim();
          if (!src || isUiIcon(src)) return '';
          if (el.complete && el.naturalWidth >= 12 && el.naturalWidth <= 1024) return src;
          return '';
        };
        const scope = document.querySelector('.hud-trainer, .hud-profile, .hud-player') || (nameEl && nameEl.closest('.hud-trainer, .hud-profile'));
        if (scope) {
          for (const c of scope.querySelectorAll('canvas')) {
            trainerSprite = readCanvas(c);
            if (trainerSprite) break;
          }
          if (!trainerSprite) {
            for (const img of scope.querySelectorAll('img')) {
              trainerSprite = readImg(img);
              if (trainerSprite) break;
            }
          }
          if (!trainerSprite) {
            for (const el of scope.querySelectorAll('[class*="sprite"], [class*="avatar"], [style*="background-image"]')) {
              const res = readBg(el);
              if (res) {
                trainerSprite = res.url;
                trainerSpriteMeta = res.meta;
                break;
              }
            }
          }
        }
      }

      if (!trainerSprite && !spriteDebug) {
        spriteDebug = 'no-match-in-hud-trainer';
      }
    } catch(e) {
      spriteDebug = 'ex:' + (e && e.message || 'err');
    }
    const active = !!(btn && btn.classList.contains('active'));
    const ready = !!(btn && btn.classList.contains('ready'));
    const smallEl = btn ? btn.querySelector('small') : null;
    const rawText = smallEl ? (smallEl.textContent || '').trim() : '';
    const modalLink = document.querySelector('a[data-vt-vote]');
    let voteUrl = modalLink ? (modalLink.getAttribute('href') || '').trim() : '';
    if (!voteUrl && trainerName) {
      voteUrl = 'https://topidle.com/jogo/pokeafk-445391?votar=1&playerIdentifier=' + encodeURIComponent(trainerName);
    }
    return { loggedIn: true, trainerName, trainerSprite, trainerSpriteMeta, spriteDebug, active, ready, rawText, voteUrl };
  } catch (e) {
    return null;
  }
})()"#;

fn extract_vote_time_token(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < len && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let num_str = &raw[start..i];
            let mut j = i;
            while j < len && bytes[j] == b' ' {
                j += 1;
            }
            let rest = &raw[j..];
            let rest_lower = rest.to_lowercase();
            for unit in ["min", "hrs", "hr", "h", "m"] {
                if rest_lower.starts_with(unit) {
                    let after = rest_lower.as_bytes().get(unit.len()).copied();
                    let boundary_ok = match after {
                        None => true,
                        Some(b) => !b.is_ascii_alphabetic(),
                    };
                    if boundary_ok {
                        let normalized_unit = match unit {
                            "hrs" | "hr" | "h" => "h",
                            "min" | "m" => "min",
                            _ => unit,
                        };
                        return Some(format!("{} {}", num_str, normalized_unit));
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn handle_vote_probe_result(app: &AppHandle, account: usize, result_json: &str) {
    let trimmed = result_json.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return;
    }

    let Ok(payload) = serde_json::from_str::<VoteProbePayload>(trimmed) else {
        return;
    };

    let trainer_name = {
        let t = payload.trainer_name.trim();
        if t.is_empty() { None } else { Some(t.to_string()) }
    };
    let trainer_sprite = {
        let s = payload.trainer_sprite.trim();
        let valid = s.len() <= 65536
            && (s.starts_with("https://") || s.starts_with("http://") || s.starts_with("data:image/"));
        if payload.logged_in && valid { Some(s.to_string()) } else { None }
    };
    let trainer_sprite_meta = if trainer_sprite.is_some() {
        let m = payload.trainer_sprite_meta.trim();
        if m.is_empty() || m.len() > 160 { None } else { Some(m.to_string()) }
    } else {
        None
    };
    if payload.logged_in && trainer_sprite.is_none() && !payload.sprite_debug.is_empty() {
        log_debug(&format!(
            "[PokeBox Sprite {}] sem sprite ({})",
            account, payload.sprite_debug
        ));
    }
    let vote_url = {
        let u = payload.vote_url.trim();
        if u.is_empty() { None } else { Some(u.to_string()) }
    };

    // Só extrai tempo restante quando o voto está ativo OU em cooldown (evita ler "12 horas" do texto de convite)
    let time_text = if payload.logged_in && (payload.active || !payload.ready) {
        extract_vote_time_token(&payload.raw_text)
    } else {
        None
    };

    let status = VoteStatus {
        account,
        logged_in: payload.logged_in,
        trainer_name,
        trainer_sprite,
        trainer_sprite_meta,
        active: payload.logged_in && payload.active,
        ready: payload.logged_in && payload.ready,
        time_text,
        raw_text: payload.raw_text,
        vote_url: vote_url.clone(),
    };

    let app_state = app.state::<AppState>();
    if let Some(ref url) = vote_url {
        if let Ok(mut urls) = app_state.topidle_urls.lock() {
            urls.insert(account, url.clone());
        }
    }

    let changed = {
        let mut map = app_state.vote_statuses.lock().unwrap_or_else(|e| e.into_inner());
        let prev = map.get(&account);
        if prev == Some(&status) {
            false
        } else {
            map.insert(account, status.clone());
            true
        }
    };

    if changed {
        let _ = app.emit("vote-status-changed", &status);
    }
}

fn clear_account_vote_status(app: &AppHandle, account: usize) {
    let app_state = app.state::<AppState>();
    let removed = {
        let mut map = app_state.vote_statuses.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(&account).is_some()
    };
    if removed {
        let empty = VoteStatus {
            account,
            ..Default::default()
        };
        let _ = app.emit("vote-status-changed", &empty);
    }
}

fn probe_webview_vote_status(app: &AppHandle, wv: &tauri::Webview, account: usize) {
    #[cfg(target_os = "windows")]
    {
        let app_clone = app.clone();
        let _ = wv.with_webview(move |platform_webview| {
            use webview2_com::ExecuteScriptCompletedHandler;
            use windows::core::PCWSTR;
            unsafe {
                if let Ok(core) = platform_webview.controller().CoreWebView2() {
                    let handler = ExecuteScriptCompletedHandler::create(Box::new(
                        move |hr: windows::core::Result<()>, result_json: String| -> windows::core::Result<()> {
                            if hr.is_ok() {
                                handle_vote_probe_result(&app_clone, account, &result_json);
                            }
                            Ok(())
                        },
                    ));
                    let script_w: Vec<u16> = VOTE_PROBE_SCRIPT
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let _ = core.ExecuteScript(PCWSTR(script_w.as_ptr()), &handler);
                }
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, wv, account);
    }
}

fn probe_all_game_votes(app: &AppHandle) {
    let loaded_accounts = {
        let app_state = app.state::<AppState>();
        let st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        st.loaded_accounts.clone()
    };

    if let Some(main_win) = app.get_window("main") {
        for acc in loaded_accounts {
            let label = format!("conta_{}", acc);
            if let Some(wv) = main_win.get_webview(&label) {
                probe_webview_vote_status(app, &wv, acc);
            }
        }
    }

    // Também sincroniza janelas isoladas abertas (instance_X -> instance_game_X)
    for (win_label, win) in app.windows() {
        if let Some(id_str) = win_label.strip_prefix("instance_") {
            if let Ok(acc) = id_str.parse::<usize>() {
                let wv_label = format!("instance_game_{}", acc);
                if let Some(wv) = win.get_webview(&wv_label) {
                    probe_webview_vote_status(app, &wv, acc);
                }
            }
        }
    }
}

pub struct AppState {
    pub state: Mutex<LauncherState>,
    pub view_lock: Mutex<()>,
    pub pending_twitch_channel: Mutex<Option<String>>,
    pub twitch_config: Mutex<TwitchConfig>,
    pub topidle_urls: Mutex<std::collections::HashMap<usize, String>>,
    pub vote_statuses: Mutex<std::collections::HashMap<usize, VoteStatus>>,
    pub next_instance_id: Mutex<usize>,
}

fn log_debug(msg: &str) {
    use std::io::Write;
    #[cfg(debug_assertions)]
    {
        println!("{}", msg);
        eprintln!("{}", msg);
    }
    if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
        let dir = std::path::PathBuf::from(local_appdata).join("PokeAFKLauncher");
        let _ = std::fs::create_dir_all(&dir);
        let local_path = dir.join("pokeafk_debug.log");
        // Rotaciona o arquivo se ultrapassar 2 MB para evitar crescimento ilimitado em disco
        if let Ok(meta) = std::fs::metadata(&local_path) {
            if meta.len() > 2 * 1024 * 1024 {
                let _ = std::fs::write(&local_path, "");
            }
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&local_path) {
            let _ = writeln!(f, "{}", msg);
        }
    }
}

fn ensure_dir_permissions(dir: &std::path::Path) {
    // Mantém as ACLs padrão do %LOCALAPPDATA% (restritas ao usuário atual),
    // evitando expor cookies e tokens OAuth a outros usuários/containers.
    let _ = std::fs::create_dir_all(dir);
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

/// Abre URLs externas (estritamente http/https) no navegador padrão do sistema com debounce
pub fn open_external_url(app: &AppHandle, url_str: &str) {
    let Some(parsed) = is_valid_http_url(url_str) else {
        log_debug(&format!("[PokeBox] URL externa bloqueada (esquema inválido): {}", url_str));
        return;
    };
    let clean_url = parsed.as_str().to_string();

    // Debounce: evita abrir abas duplicadas se múltiplos eventos dispararem para a mesma URL em menos de 800ms
    {
        let mut last = lock_unpoisoned(&LAST_OPENED_URL);
        let now = std::time::Instant::now();
        if let Some((ref last_url, ref last_time)) = *last {
            if last_url == &clean_url && now.duration_since(*last_time).as_millis() < 800 {
                log_debug("[PokeBox] Ignorando abertura duplicada (debounce).");
                return;
            }
        }
        *last = Some((clean_url.clone(), now));
    }

    log_debug(&format!("[PokeBox] Abrindo URL externa no navegador padrão: {}://{}{}", parsed.scheme(), parsed.host_str().unwrap_or(""), parsed.path()));
    if let Err(e) = app.opener().open_url(&clean_url, None::<&str>) {
        log_debug(&format!("[PokeBox] Falha ao abrir URL externa via opener: {:?}", e));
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

    // Memoriza a última URL do TopIdle da conta e avisa a barra superior para sincronizar o timer de voto
    if let Ok(mut urls) = app.state::<AppState>().topidle_urls.lock() {
        urls.insert(account, url_str.to_string());
    }
    let _ = app.emit(
        "topidle-opened",
        serde_json::json!({ "account": account, "url": url_str }),
    );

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

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{}", domain))
}

/// Valida se uma URL pertence ao PokeAFK ou a provedores de autenticação OAuth autorizados.
/// Retorna `true` para manter a navegação dentro da Webview do jogo.
/// Retorna `false` para redirecionar links externos ao navegador padrão do sistema operacional.
fn is_allowed_game_navigation(url: &Url) -> bool {
    let scheme = url.scheme();
    // Permite apenas esquemas internos seguros da Webview
    if matches!(scheme, "about" | "blob") {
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
    if host_matches(&host, "pokeafk.io") {
        return true;
    }
    if let Ok(default_url_parsed) = Url::parse(DEFAULT_URL) {
        if let Some(def_host) = default_url_parsed.host_str() {
            if host_matches(&host, &def_host.to_lowercase()) {
                return true;
            }
        }
    }

    // 2. Provedores de Autenticação / OAuth (Google, Discord, Apple) e serviços essenciais (Cloudflare, Captchas)
    // Discord: mantém autorização OAuth no jogo, mas convites externos (/invite/ ou discord.gg) abrem no navegador do SO
    if host_matches(&host, "discord.gg") || (host_matches(&host, "discord.com") && url.path().contains("/invite/")) {
        return false;
    }
    if host_matches(&host, "discord.com") || host_matches(&host, "discordapp.com") {
        return true;
    }

    // Google e YouTube (accounts.youtube.com é usado no handshake SetSID da sessão Google OAuth)
    if host_matches(&host, "google.com")
        || host_matches(&host, "google.com.br")
        || host_matches(&host, "youtube.com")
        || host_matches(&host, "googleapis.com")
        || host_matches(&host, "googleusercontent.com")
        || host_matches(&host, "gstatic.com")
        || host_matches(&host, "doubleclick.net")
    {
        return true;
    }

    // Apple ID
    if host_matches(&host, "apple.com") || host_matches(&host, "icloud.com") {
        return true;
    }

    // Cloudflare / Bot Protection / Captchas
    if host_matches(&host, "cloudflare.com")
        || host_matches(&host, "hcaptcha.com")
        || host_matches(&host, "recaptcha.net")
    {
        return true;
    }

    false
}

/// Ajusta o alvo de consumo de memória do WebView2 no Windows (ICoreWebView2_19):
/// - `low = true` (abas ocultas): libera caches de imagens/V8 agressivamente SEM congelar timers JS do jogo idle
/// - `low = false` (abas visíveis): desempenho normal imediato
fn set_webview_memory_low(wv: &tauri::Webview, low: bool) {
    #[cfg(target_os = "windows")]
    {
        let _ = wv.with_webview(move |platform_webview| {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
            };
            use windows::core::Interface;
            unsafe {
                if let Ok(core) = platform_webview.controller().CoreWebView2() {
                    if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                        let level = if low {
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                        } else {
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                        };
                        let _ = core19.SetMemoryUsageTargetLevel(level);
                    }
                }
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (wv, low);
    }
}

fn hide_child_webview(wv: &tauri::Webview) {
    set_webview_memory_low(wv, true);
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
    let card_header_h = 30.0;

    let area_x = sidebar_w + pad;
    let area_y = MAIN_TITLEBAR_HEIGHT + topbar_h + pad;
    let area_w = (content_w - pad * 2.0).max(100.0);
    let area_h = (content_h - MAIN_TITLEBAR_HEIGHT - topbar_h - pad * 2.0).max(80.0);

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

/// Calcula automaticamente o zoom ideal no modo Grade 2x2 para garantir que cada quadrante
/// mantenha resolução CSS de Desktop (mínimo 1280x720) e não ative o layout mobile do jogo.
pub fn compute_grid_zoom(quad_w: f64, quad_h: f64) -> f64 {
    const TARGET_DESKTOP_W: f64 = 1280.0;
    const TARGET_DESKTOP_H: f64 = 720.0;
    let zoom_w = quad_w / TARGET_DESKTOP_W;
    let zoom_h = quad_h / TARGET_DESKTOP_H;
    zoom_w.min(zoom_h).clamp(0.35, DEFAULT_GAME_ZOOM)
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
    let avail_h = (win_h - MAIN_TITLEBAR_HEIGHT).max(100.0);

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
                position: LogicalPosition::new(sidebar_w, MAIN_TITLEBAR_HEIGHT).into(),
                size: LogicalSize::new(content_w, avail_h).into(),
            });
            set_webview_memory_low(&twitch_wv, false);
            let _ = twitch_wv.show();
        }
        let tw_cfg = lock_unpoisoned(&window.app_handle().state::<AppState>().twitch_config).clone();
        let stream_area_w = if tw_cfg.logs_open {
            (content_w - 300.0).max(240.0)
        } else {
            content_w
        };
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
                    twitch_stream_rect(0, 1, sidebar_w, stream_area_w, content_h)
                } else {
                    twitch_stream_rect(idx, active_count, sidebar_w, stream_area_w, content_h)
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
                    set_webview_memory_low(&wv, false);
                    let _ = wv.show();
                }
                if let Some(cwv) = window.get_webview(&chat_label) {
                    if has_chat {
                        let _ = cwv.set_bounds(Rect {
                            position: LogicalPosition::new(x + player_w, y).into(),
                            size: LogicalSize::new(chat_w, h).into(),
                        });
                        set_webview_memory_low(&cwv, false);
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
        // Modo Grid 2x2 com padding 6px e gap 6px para separação visual entre quadrantes
        let grid_pad = 6.0;
        let grid_gap = 6.0;
        let inner_w = (content_w - grid_pad * 2.0 - grid_gap).max(160.0);
        let inner_h = (avail_h - grid_pad * 2.0 - grid_gap).max(160.0);
        let w1 = (inner_w / 2.0).floor();
        let w2 = (inner_w - w1).max(80.0);
        let h1 = (inner_h / 2.0).floor();
        let h2 = (inner_h - h1).max(80.0);

        let col1_x = sidebar_w + grid_pad;
        let col2_x = sidebar_w + grid_pad + w1 + grid_gap;
        let row1_y = MAIN_TITLEBAR_HEIGHT + grid_pad + ACCOUNT_HEADER_HEIGHT;
        let row2_y = MAIN_TITLEBAR_HEIGHT + grid_pad + h1 + grid_gap + ACCOUNT_HEADER_HEIGHT;
        let top_wv_h = (h1 - ACCOUNT_HEADER_HEIGHT).max(40.0);
        let bot_wv_h = (h2 - ACCOUNT_HEADER_HEIGHT).max(40.0);

        let grid_bounds = [
            // C1: Top-Left
            (col1_x, row1_y, w1, top_wv_h),
            // C2: Top-Right
            (col2_x, row1_y, w2, top_wv_h),
            // C3: Bottom-Left
            (col1_x, row2_y, w1, bot_wv_h),
            // C4: Bottom-Right
            (col2_x, row2_y, w2, bot_wv_h),
        ];

        for i in 1..=NUM_ACCOUNTS {
            let label = format!("conta_{}", i);
            if let Some(wv) = window.get_webview(&label) {
                let (x, y, w, h) = grid_bounds[i - 1];
                let _ = wv.set_bounds(Rect {
                    position: LogicalPosition::new(x, y).into(),
                    size: LogicalSize::new(w, h).into(),
                });
                set_webview_memory_low(&wv, false);
                let _ = wv.set_zoom(compute_grid_zoom(w, h));
                let _ = wv.show();
            }
        }
    } else {
        // Modo Individual / Tela Cheia: Conta ativa abaixo da barra de título principal e da barra da conta
        let single_h = (avail_h - ACCOUNT_HEADER_HEIGHT).max(100.0);
        for i in 1..=NUM_ACCOUNTS {
            let label = format!("conta_{}", i);
            if let Some(wv) = window.get_webview(&label) {
                let _ = wv.set_zoom(DEFAULT_GAME_ZOOM);
                if i == state.active_account {
                    let _ = wv.set_bounds(Rect {
                        position: LogicalPosition::new(sidebar_w, MAIN_TITLEBAR_HEIGHT + ACCOUNT_HEADER_HEIGHT).into(),
                        size: LogicalSize::new(content_w, single_h).into(),
                    });
                    set_webview_memory_low(&wv, false);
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
    let content_h = (logical_size.height - MAIN_TITLEBAR_HEIGHT).max(100.0);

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
        LogicalPosition::new(sidebar_w, MAIN_TITLEBAR_HEIGHT),
        LogicalSize::new(content_w, content_h),
    ) {
        log_debug(&format!("[PokeBox] Erro ao criar twitch_view: {:?}", e));
    }
}

pub fn switch_account_internal(app: &AppHandle, account: usize) {
    if account < 1 || account > NUM_ACCOUNTS {
        return;
    }
    let _ = ensure_single_game_view(app, account);
    let app_state = app.state::<AppState>();
    let current_state = {
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        st.active_account = account;
        st.is_grid = false;
        st.is_twitch = false;
        st.clone()
    };

    if let Some(win) = app.get_window("main") {
        apply_layout(&win, &current_state);
        let label = format!("conta_{}", account);
        if let Some(wv) = win.get_webview(&label) {
            probe_webview_vote_status(app, &wv, account);
        }
    }
    let _ = app.emit("state-changed", &current_state);
}

pub fn close_account_internal(app: &AppHandle, account: usize) {
    if account < 1 || account > NUM_ACCOUNTS {
        return;
    }
    let label = format!("conta_{}", account);
    if let Some(win) = app.get_window("main") {
        if let Some(wv) = win.get_webview(&label) {
            let _ = wv.close();
            log_debug(&format!("[PokeBox] {} descarregada (RAM liberada)", label));
        }
    }

    let app_state = app.state::<AppState>();
    let current_state = {
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        st.loaded_accounts.retain(|&x| x != account);
        if st.active_account == account {
            if let Some(&next_acc) = st.loaded_accounts.first() {
                st.active_account = next_acc;
            }
        }
        if st.loaded_accounts.is_empty() {
            st.is_grid = false;
        }
        st.clone()
    };

    if let Some(win) = app.get_window("main") {
        apply_layout(&win, &current_state);
    }
    clear_account_vote_status(app, account);
    let _ = app.emit("state-changed", &current_state);
}

pub fn toggle_grid_internal(app: &AppHandle) {
    let app_state = app.state::<AppState>();
    let will_be_grid = {
        let st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        !st.is_grid
    };

    if will_be_grid {
        for i in 1..=NUM_ACCOUNTS {
            let _ = ensure_single_game_view(app, i);
        }
    }

    let current_state = {
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        st.is_grid = will_be_grid;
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
            host_matches(&lower, "topidle.com")
                || host_matches(&lower, "topidle.gg")
                || host_matches(&lower, "topidle.io")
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
        let mut pending = app_state.pending_twitch_channel.lock().unwrap_or_else(|e| e.into_inner());
        *pending = Some(channel_owned.clone());
    }
    let current_state = {
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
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
            let st_now = app_clone.state::<AppState>().state.lock().unwrap_or_else(|e| e.into_inner()).clone();
            ensure_twitch_webview(&app_clone, &st_now);
            let st_after = app_clone.state::<AppState>().state.lock().unwrap_or_else(|e| e.into_inner()).clone();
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
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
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
                let guard = st.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.clone()
            };
            ensure_twitch_webview(&app_clone, &st_now);
            let st_after = {
                let st = app_clone.state::<AppState>();
                let guard = st.state.lock().unwrap_or_else(|e| e.into_inner());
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
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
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
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        st.is_muted = !st.is_muted;
        if st.is_muted {
            st.muted_accounts = (1..=NUM_ACCOUNTS).collect();
        } else {
            st.muted_accounts.clear();
        }
        (st.is_muted, st.clone())
    };

    if let Some(win) = app.get_window("main") {
        for i in 1..=NUM_ACCOUNTS {
            let label = format!("conta_{}", i);
            if let Some(wv) = win.get_webview(&label) {
                set_webview_tab_muted(&wv, is_muted);
            }
        }
    }

    let _ = app.emit("state-changed", &current_state);
}

pub fn toggle_account_mute_internal(app: &AppHandle, account: usize) {
    if account < 1 || account > NUM_ACCOUNTS {
        return;
    }
    let app_state = app.state::<AppState>();
    let (acc_muted, current_state) = {
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        let now_muted = if st.muted_accounts.contains(&account) {
            st.muted_accounts.retain(|&x| x != account);
            false
        } else {
            st.muted_accounts.push(account);
            st.muted_accounts.sort_unstable();
            true
        };
        st.is_muted = st.muted_accounts.len() >= NUM_ACCOUNTS;
        (now_muted, st.clone())
    };

    if let Some(win) = app.get_window("main") {
        let label = format!("conta_{}", account);
        if let Some(wv) = win.get_webview(&label) {
            set_webview_tab_muted(&wv, acc_muted);
        }
    }
    let _ = app.emit("state-changed", &current_state);
}

pub fn reload_account_internal(app: &AppHandle, account: usize) {
    if account < 1 || account > NUM_ACCOUNTS {
        return;
    }
    if let Some(win) = app.get_window("main") {
        let label = format!("conta_{}", account);
        if let Some(wv) = win.get_webview(&label) {
            let _ = wv.reload();
        }
    }
}

pub fn reload_active_internal(app: &AppHandle) {
    let app_state = app.state::<AppState>();
    let current_state = app_state.state.lock().unwrap_or_else(|e| e.into_inner()).clone();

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

pub fn ensure_single_game_view(app: &AppHandle, account: usize) -> Result<(), String> {
    if account < 1 || account > NUM_ACCOUNTS {
        return Err("Conta inválida".to_string());
    }

    let app_state = app.state::<AppState>();
    let _guard = app_state.view_lock.lock().unwrap_or_else(|e| e.into_inner());

    let window = app.get_window("main").ok_or("Janela principal não encontrada")?;
    let label = format!("conta_{}", account);
    if window.get_webview(&label).is_some() {
        return Ok(());
    }

    let inner_size = window.inner_size().map_err(|e| e.to_string())?;
    let scale_factor = window.scale_factor().map_err(|e| e.to_string())?;
    let logical_size = inner_size.to_logical::<f64>(scale_factor);
    let width = logical_size.width;
    let height = (logical_size.height - ACCOUNT_HEADER_HEIGHT).max(100.0);
    let (sidebar_w, is_muted) = {
        let st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            current_sidebar_width(&st),
            st.is_muted || st.muted_accounts.contains(&account),
        )
    };
    let content_w = (width - sidebar_w).max(100.0);

    let app_data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| {
        std::env::temp_dir().join("pokeafk_launcher_data")
    });
    let _ = std::fs::create_dir_all(&app_data_dir);

    let profile_dir = app_data_dir.join("profiles").join(&label);
    ensure_dir_permissions(&profile_dir);
    log_debug(&format!("[PokeBox] Criando webview {} em {:?}", label, profile_dir));

    let game_url = WebviewUrl::External(DEFAULT_URL.parse().expect("Invalid DEFAULT_URL"));

    let label_win = label.clone();
    let label_nav = label.clone();
    let app_handle_new_win = app.clone();
    let app_handle_nav = app.clone();

    let mut webview_builder = WebviewBuilder::new(&label, game_url)
        .initialization_script(AUDIO_INIT_SCRIPT)
        .initialization_script(WATCHDOG_INIT_SCRIPT);

    #[cfg(target_os = "windows")]
    {
        webview_builder = webview_builder
            .data_directory(profile_dir)
            .additional_browser_args(BROWSER_ARGS);
    }

    #[cfg(target_os = "macos")]
    {
        webview_builder = webview_builder
            .data_directory(profile_dir)
            .data_store_identifier(get_account_data_store_id(account));
    }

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
                open_topidle_window(&app_handle_new_win, account, &url_str);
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
                open_topidle_window(&app_handle_nav, account, &url_str);
                false
            } else {
                log_debug(&format!("[PokeBox Webview {}] on_navigation desviou link externo: {}", label_nav, url_str));
                open_external_url(&app_handle_nav, &url_str);
                false
            }
        });

    let child_wv = window.add_child(
        webview_builder,
        LogicalPosition::new(sidebar_w, MAIN_TITLEBAR_HEIGHT + ACCOUNT_HEADER_HEIGHT),
        LogicalSize::new(content_w, (height - MAIN_TITLEBAR_HEIGHT - ACCOUNT_HEADER_HEIGHT).max(100.0)),
    ).map_err(|e| {
        let err_msg = format!("Erro ao acoplar webview {}: {:?}", label, e);
        log_debug(&err_msg);
        err_msg
    })?;

    let _ = child_wv.set_zoom(DEFAULT_GAME_ZOOM);

    if is_muted {
        set_webview_tab_muted(&child_wv, true);
    }

    let updated = {
        let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
        if !st.loaded_accounts.contains(&account) {
            st.loaded_accounts.push(account);
            st.loaded_accounts.sort_unstable();
        }
        st.clone()
    };

    if account != updated.active_account && !updated.is_grid {
        hide_child_webview(&child_wv);
    }
    let _ = app.emit("state-changed", &updated);
    log_debug(&format!("[PokeBox] Webview {} acoplada com sucesso!", label));
    Ok(())
}

pub fn create_game_views(app: &AppHandle) -> Result<(), String> {
    log_debug("[PokeBox] create_game_views iniciado");
    for i in 1..=NUM_ACCOUNTS {
        ensure_single_game_view(app, i)?;
    }
    log_debug("[PokeBox] Todas as 4 contas inicializadas com sucesso!");
    Ok(())
}

// Comandos Tauri invocáveis pelo frontend
#[tauri::command]
async fn init_game_views(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || create_game_views(&app))
        .await
        .map_err(|e| format!("{:?}", e))?
}

#[tauri::command]
async fn switch_account(app: AppHandle, account: usize) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        switch_account_internal(&app, account);
    })
    .await;
}

#[tauri::command]
async fn close_account(app: AppHandle, account: usize) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        close_account_internal(&app, account);
    })
    .await;
}

#[tauri::command]
async fn toggle_grid(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        toggle_grid_internal(&app);
    })
    .await;
}

#[tauri::command]
fn toggle_mute(app: AppHandle) {
    toggle_mute_internal(&app);
}

#[tauri::command]
fn toggle_account_mute(app: AppHandle, account: usize) {
    toggle_account_mute_internal(&app, account);
}

#[tauri::command]
fn reload_account(app: AppHandle, account: usize) {
    reload_account_internal(&app, account);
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
async fn get_system_stats() -> SystemStats {
    tauri::async_runtime::spawn_blocking(read_system_stats)
        .await
        .unwrap_or(SystemStats {
            cpu_percent: 0,
            ram_percent: 0,
            app_ram_mb: 0,
            ram_total_gb: 0.0,
            proc_count: 1,
        })
}

#[tauri::command]
fn consume_pending_twitch_channel(app: AppHandle) -> Option<String> {
    let app_state = app.state::<AppState>();
    let mut pending = app_state.pending_twitch_channel.lock().unwrap_or_else(|e| e.into_inner());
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

#[cfg(target_os = "windows")]
const TWITCH_AUTO_CLAIM_SCRIPT: &str = r#"(() => {
  try {
    const h = (location && location.hostname || '').toLowerCase();
    if (h !== 'twitch.tv' && !h.endsWith('.twitch.tv')) return false;
    let btn = null;
    const icon = document.querySelector('.claimable-bonus__icon');
    if (icon) btn = icon.closest('button');
    if (!btn) {
      btn = document.querySelector(
        '.community-points-summary button[aria-label*="bônus" i], ' +
        '.community-points-summary button[aria-label*="bonus" i], ' +
        '.community-points-summary button[aria-label*="resgatar" i], ' +
        '.community-points-summary button[aria-label*="claim" i], ' +
        '.community-points-summary button[aria-label*="reclamar" i], ' +
        '.community-points-summary button[class*="ScCoreButtonSuccess"]'
      );
    }
    if (!btn || btn.disabled) return false;
    const st = window.getComputedStyle(btn);
    if (!st || st.display === 'none' || st.visibility === 'hidden') return false;
    const last = Number(btn.dataset.pbClaimedAt || 0);
    if (last && (Date.now() - last) < 5000) return false;
    btn.dataset.pbClaimedAt = String(Date.now());
    btn.click();
    return true;
  } catch (e) {
    return false;
  }
})()"#;

fn claim_twitch_chat_points(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    {
        let (enabled, paused_all, channels, chat_channels) = {
            let app_state = app.state::<AppState>();
            let cfg = app_state.twitch_config.lock().unwrap_or_else(|e| e.into_inner());
            (
                cfg.auto_claim_points,
                cfg.paused_all,
                cfg.channels.clone(),
                cfg.chat_channels.clone(),
            )
        };
        if !enabled || paused_all || chat_channels.is_empty() {
            return;
        }
        let Some(main_win) = app.get_window("main") else { return };

        for (idx, ch) in channels.iter().take(MAX_TWITCH_STREAMS).enumerate() {
            if !chat_channels.iter().any(|c| c == ch) {
                continue;
            }
            let chat_label = format!("twitch_chat_{}", idx);
            if let Some(cwv) = main_win.get_webview(&chat_label) {
                let app_clone = app.clone();
                let ch_name = ch.clone();
                let _ = cwv.with_webview(move |platform_webview| {
                    use webview2_com::ExecuteScriptCompletedHandler;
                    use windows::core::PCWSTR;
                    unsafe {
                        if let Ok(core) = platform_webview.controller().CoreWebView2() {
                            let handler = ExecuteScriptCompletedHandler::create(Box::new(
                                move |hr: windows::core::Result<()>, result_json: String| -> windows::core::Result<()> {
                                    if hr.is_ok() && result_json.trim() == "true" {
                                        let total = {
                                            let app_state = app_clone.state::<AppState>();
                                            let mut cfg = app_state.twitch_config.lock().unwrap_or_else(|e| e.into_inner());
                                            cfg.claimed_bonuses = cfg.claimed_bonuses.saturating_add(1);
                                            cfg.claimed_bonuses
                                        };
                                        log_debug(&format!(
                                            "[PokeBox Twitch] Baú de pontos coletado em {} (total: {})",
                                            ch_name, total
                                        ));
                                        let _ = app_clone.emit(
                                            "twitch-bonus-claimed",
                                            serde_json::json!({ "channel": ch_name, "total": total }),
                                        );
                                    }
                                    Ok(())
                                },
                            ));
                            let script_w: Vec<u16> = TWITCH_AUTO_CLAIM_SCRIPT
                                .encode_utf16()
                                .chain(std::iter::once(0))
                                .collect();
                            let _ = core.ExecuteScript(PCWSTR(script_w.as_ptr()), &handler);
                        }
                    }
                });
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }
}

#[tauri::command]
fn set_twitch_auto_claim(app: AppHandle, enabled: bool) {
    let app_state = app.state::<AppState>();
    let mut cfg = app_state.twitch_config.lock().unwrap_or_else(|e| e.into_inner());
    cfg.auto_claim_points = enabled;
}

#[tauri::command]
fn get_twitch_claimed_count(app: AppHandle) -> u32 {
    let app_state = app.state::<AppState>();
    let cfg = app_state.twitch_config.lock().unwrap_or_else(|e| e.into_inner());
    cfg.claimed_bonuses
}

#[tauri::command]
fn set_twitch_tab_mute(app: AppHandle, muted: bool) {
    {
        let app_state = app.state::<AppState>();
        let mut cfg = app_state.twitch_config.lock().unwrap_or_else(|e| e.into_inner());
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
    logs_open: Option<bool>,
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
        let mut cfg = app_state.twitch_config.lock().unwrap_or_else(|e| e.into_inner());
        let prev = (cfg.channels.clone(), cfg.eco_mode);
        cfg.channels = sanitized.clone();
        cfg.chat_channels = sanitized_chats.clone();
        cfg.maximized_channel = sanitized_max;
        cfg.eco_mode = eco_mode;
        cfg.paused_all = paused_all;
        cfg.tab_muted = tab_muted;
        cfg.logs_open = logs_open.unwrap_or(false);
        prev
    };

    // Atualiza contador de lives no estado da barra superior
    {
        let app_state = app.state::<AppState>();
        let updated = {
            let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
            st.twitch_live_count = if paused_all { 0 } else { sanitized.len() };
            st.clone()
        };
        let _ = app.emit("state-changed", &updated);
    }

    std::thread::spawn(move || {
        let app_state_ref = app.state::<AppState>();
        let _view_guard = lock_unpoisoned(&app_state_ref.view_lock);
        let Some(window) = app.get_window("main") else { return };
        let Ok(inner_size) = window.inner_size() else { return };
        let Ok(scale_factor) = window.scale_factor() else { return };
        let logical_size = inner_size.to_logical::<f64>(scale_factor);
        let st_now = app.state::<AppState>().state.lock().unwrap_or_else(|e| e.into_inner()).clone();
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

        let st_after = app.state::<AppState>().state.lock().unwrap_or_else(|e| e.into_inner()).clone();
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
    let current_state = app_state.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
    current_state
}

// === CONTROLES DA CUSTOM TITLEBAR (JANELA PRINCIPAL E INSTÂNCIAS ISOLADAS) ===
#[tauri::command]
fn window_minimize(window: Window) {
    let _ = window.minimize();
}

#[tauri::command]
fn window_toggle_maximize(window: Window) -> bool {
    let is_max = window.is_maximized().unwrap_or(false);
    if is_max {
        let _ = window.unmaximize();
        false
    } else {
        let _ = window.maximize();
        true
    }
}

#[tauri::command]
fn window_is_maximized(window: Window) -> bool {
    window.is_maximized().unwrap_or(false)
}

#[tauri::command]
fn window_close(window: Window) {
    let _ = window.close();
}

#[tauri::command]
fn window_toggle_pin(app: AppHandle, window: Window) -> bool {
    let current = window.is_always_on_top().unwrap_or(false);
    let next = !current;
    let _ = window.set_always_on_top(next);

    if window.label() == "main" {
        let app_state = app.state::<AppState>();
        let updated = {
            let mut st = app_state.state.lock().unwrap_or_else(|e| e.into_inner());
            st.always_on_top = next;
            st.clone()
        };
        let _ = app.emit("state-changed", &updated);
    }

    next
}

#[tauri::command]
fn get_vote_statuses(app: AppHandle) -> Vec<VoteStatus> {
    let app_state = app.state::<AppState>();
    let map = app_state.vote_statuses.lock().unwrap_or_else(|e| e.into_inner());
    map.values().cloned().collect()
}

#[tauri::command]
fn refresh_vote_status(app: AppHandle, account: Option<usize>) {
    match account {
        Some(acc) => {
            if let Some(main_win) = app.get_window("main") {
                let label = format!("conta_{}", acc);
                if let Some(wv) = main_win.get_webview(&label) {
                    probe_webview_vote_status(&app, &wv, acc);
                }
            }
            let inst_win_label = format!("instance_{}", acc);
            let inst_wv_label = format!("instance_game_{}", acc);
            if let Some(inst_win) = app.get_window(&inst_win_label) {
                if let Some(wv) = inst_win.get_webview(&inst_wv_label) {
                    probe_webview_vote_status(&app, &wv, acc);
                }
            }
        }
        None => probe_all_game_votes(&app),
    }
}

#[tauri::command]
fn open_topidle_vote(app: AppHandle, account: usize, custom_url: Option<String>) {
    let app_state = app.state::<AppState>();
    let url = custom_url
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            app_state
                .vote_statuses
                .lock()
                .ok()
                .and_then(|map| map.get(&account).and_then(|v| v.vote_url.clone()))
        })
        .or_else(|| {
            app_state
                .topidle_urls
                .lock()
                .ok()
                .and_then(|map| map.get(&account).cloned())
        })
        .unwrap_or_else(|| DEFAULT_TOPIDLE_URL.to_string());

    open_topidle_window(&app, account, &url);
}

#[tauri::command]
fn reload_instance_game(app: AppHandle, account: usize) {
    let win_label = format!("instance_{}", account);
    let wv_label = format!("instance_game_{}", account);
    if let Some(win) = app.get_window(&win_label) {
        if let Some(wv) = win.get_webview(&wv_label) {
            let _ = wv.reload();
        }
    }
}

#[tauri::command]
fn mute_instance_game(app: AppHandle, account: usize, muted: bool) {
    let win_label = format!("instance_{}", account);
    let wv_label = format!("instance_game_{}", account);
    if let Some(win) = app.get_window(&win_label) {
        if let Some(wv) = win.get_webview(&wv_label) {
            set_webview_tab_muted(&wv, muted);
        }
    }
}

/// Abre uma janela autônoma/isolada com sua própria Custom Titlebar, sessão/cookies separados
/// e controle independente de voto TopIdle (ex: "Conta 1", "Conta 5", etc.).
#[tauri::command]
async fn open_instance_window(app: AppHandle, account: Option<usize>) -> Result<usize, String> {
    let target_account = match account {
        Some(acc) if acc >= 1 => acc,
        _ => {
            let app_state = app.state::<AppState>();
            let mut next = app_state.next_instance_id.lock().unwrap_or_else(|e| e.into_inner());
            let id = *next;
            *next += 1;
            id
        }
    };

    let win_label = format!("instance_{}", target_account);
    if let Some(existing) = app.get_window(&win_label) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(target_account);
    }

    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<usize, String> {
        let win_label = format!("instance_{}", target_account);
        let wv_label = format!("instance_game_{}", target_account);
        let title = format!("Conta {}", target_account);

        let app_data_dir = app_clone.path().app_local_data_dir().unwrap_or_else(|_| {
            std::env::temp_dir().join("pokeafk_launcher_data")
        });
        let ui_profile = app_data_dir.join("profiles").join("ui");
        let game_profile = app_data_dir
            .join("profiles")
            .join(format!("conta_{}", target_account));
        ensure_dir_permissions(&ui_profile);
        ensure_dir_permissions(&game_profile);

        let ui_url = format!("instance.html?account={}", target_account);
        let mut win_builder = WebviewWindowBuilder::new(
            &app_clone,
            &win_label,
            WebviewUrl::App(ui_url.into()),
        )
        .title(&title)
        .inner_size(1100.0, 720.0)
        .min_inner_size(640.0, 420.0)
        .decorations(false)
        .center();

        #[cfg(target_os = "windows")]
        {
            win_builder = win_builder
                .data_directory(ui_profile)
                .additional_browser_args(BROWSER_ARGS);
        }

        #[cfg(target_os = "macos")]
        {
            win_builder = win_builder
                .data_directory(ui_profile)
                .data_store_identifier([0x50, 0x6F, 0x6B, 0x65, 0x55, 0x49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            win_builder = win_builder.data_directory(ui_profile);
        }

        let webview_win = win_builder.build().map_err(|e| format!("{:?}", e))?;
        let window = webview_win.as_ref().window();

        let inner_size = window.inner_size().map_err(|e| e.to_string())?;
        let scale_factor = window.scale_factor().map_err(|e| e.to_string())?;
        let logical_size = inner_size.to_logical::<f64>(scale_factor);
        let content_w = logical_size.width.max(100.0);
        let content_h = (logical_size.height - TITLEBAR_HEIGHT).max(100.0);

        let game_url = WebviewUrl::External(DEFAULT_URL.parse().expect("Invalid DEFAULT_URL"));
        let mut child_builder = WebviewBuilder::new(&wv_label, game_url)
            .initialization_script(AUDIO_INIT_SCRIPT)
            .initialization_script(WATCHDOG_INIT_SCRIPT);

        #[cfg(target_os = "windows")]
        {
            child_builder = child_builder
                .data_directory(game_profile)
                .additional_browser_args(BROWSER_ARGS);
        }

        #[cfg(target_os = "macos")]
        {
            child_builder = child_builder
                .data_directory(game_profile)
                .data_store_identifier(get_account_data_store_id(target_account));
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            child_builder = child_builder.data_directory(game_profile);
        }

        let app_new_win = app_clone.clone();
        let app_nav = app_clone.clone();
        let child_builder = child_builder
            .on_new_window(move |url, _features| {
                let url_str = url.as_str().to_string();
                if let Some(channel) = extract_twitch_channel(&url) {
                    open_twitch_with_channel(&app_new_win, &channel);
                } else if is_topidle_url(&url) {
                    open_topidle_window(&app_new_win, target_account, &url_str);
                } else {
                    open_external_url(&app_new_win, &url_str);
                }
                NewWindowResponse::Deny
            })
            .on_navigation(move |url| {
                if is_allowed_game_navigation(url) {
                    true
                } else if let Some(channel) = extract_twitch_channel(url) {
                    open_twitch_with_channel(&app_nav, &channel);
                    false
                } else if is_topidle_url(url) {
                    open_topidle_window(&app_nav, target_account, url.as_str());
                    false
                } else {
                    open_external_url(&app_nav, url.as_str());
                    false
                }
            });

        if let Ok(inst_wv) = window.add_child(
            child_builder,
            LogicalPosition::new(0.0, TITLEBAR_HEIGHT),
            LogicalSize::new(content_w, content_h),
        ) {
            let _ = inst_wv.set_zoom(DEFAULT_GAME_ZOOM);
        }

        let win_resize = window.clone();
        let wv_label_resize = wv_label.clone();
        let app_close = app_clone.clone();
        window.on_window_event(move |event| {
            match event {
                tauri::WindowEvent::Resized(_) => {
                    if let (Ok(sz), Ok(sf)) = (win_resize.inner_size(), win_resize.scale_factor()) {
                        let logical = sz.to_logical::<f64>(sf);
                        if let Some(child) = win_resize.get_webview(&wv_label_resize) {
                            let _ = child.set_bounds(Rect {
                                position: LogicalPosition::new(0.0, TITLEBAR_HEIGHT).into(),
                                size: LogicalSize::new(
                                    logical.width.max(100.0),
                                    (logical.height - TITLEBAR_HEIGHT).max(100.0),
                                )
                                .into(),
                            });
                        }
                    }
                    let is_max = win_resize.is_maximized().unwrap_or(false);
                    let _ = win_resize.emit("window-maximized-changed", is_max);
                }
                tauri::WindowEvent::CloseRequested { .. } => {
                    // Destrói explicitamente a webview filha para liberar imediatamente toda a RAM da instância
                    if let Some(child) = win_resize.get_webview(&wv_label_resize) {
                        let _ = child.close();
                    }
                    if target_account > NUM_ACCOUNTS {
                        clear_account_vote_status(&app_close, target_account);
                    }
                }
                _ => {}
            }
        });

        Ok(target_account)
    })
    .await
    .map_err(|e| format!("{:?}", e))?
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
                let app_handle = app.clone();
                std::thread::spawn(move || {
                    if text.contains('1') {
                        switch_account_internal(&app_handle, 1);
                    } else if text.contains('2') {
                        switch_account_internal(&app_handle, 2);
                    } else if text.contains('3') {
                        switch_account_internal(&app_handle, 3);
                    } else if text.contains('4') {
                        switch_account_internal(&app_handle, 4);
                    } else if text.contains('g') {
                        toggle_grid_internal(&app_handle);
                    } else if text.contains('r') {
                        reload_active_internal(&app_handle);
                    } else if text.contains('b') {
                        toggle_sidebar_internal(&app_handle);
                    } else if text.contains('t') {
                        toggle_twitch_internal(&app_handle);
                    }
                });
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
            view_lock: Mutex::new(()),
            pending_twitch_channel: Mutex::new(None),
            twitch_config: Mutex::new(TwitchConfig {
                channels: Vec::new(),
                chat_channels: Vec::new(),
                maximized_channel: None,
                eco_mode: true,
                paused_all: false,
                tab_muted: true,
                auto_claim_points: true,
                claimed_bonuses: 0,
                logs_open: false,
            }),
            topidle_urls: Mutex::new(std::collections::HashMap::new()),
            vote_statuses: Mutex::new(std::collections::HashMap::new()),
            next_instance_id: Mutex::new(NUM_ACCOUNTS + 1),
        })
        .invoke_handler(tauri::generate_handler![
            init_game_views,
            switch_account,
            close_account,
            toggle_grid,
            toggle_mute,
            toggle_account_mute,
            reload_account,
            toggle_twitch,
            toggle_sidebar,
            reload_active,
            get_launcher_state,
            get_system_stats,
            consume_pending_twitch_channel,
            sync_twitch_streams,
            reload_twitch_stream,
            open_twitch_login,
            set_twitch_tab_mute,
            set_twitch_auto_claim,
            get_twitch_claimed_count,
            window_minimize,
            window_toggle_maximize,
            window_is_maximized,
            window_close,
            window_toggle_pin,
            get_vote_statuses,
            refresh_vote_status,
            open_topidle_vote,
            open_instance_window,
            reload_instance_game,
            mute_instance_game
        ])
        .setup(|app| {
            log_debug("[PokeBox] Setup iniciado");

            let app_data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| {
                std::env::temp_dir().join("pokeafk_launcher_data")
            });
            let freed_bytes = clean_stale_temp_caches(&app_data_dir, 120 * 1024 * 1024);
            if freed_bytes > 0 {
                log_debug(&format!(
                    "[PokeBox] Limpeza automática liberou {:.1} MB de cache temporário (sessões preservadas)",
                    freed_bytes as f64 / (1024.0 * 1024.0)
                ));
            }
            let ui_profile = app_data_dir.join("profiles").join("ui");
            ensure_dir_permissions(&ui_profile);

            log_debug(&format!("[PokeBox] Criando WebviewWindow principal em {:?}", ui_profile));
            let mut webview_win_builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("PokeBox 4")
                .inner_size(1280.0, 800.0)
                .min_inner_size(960.0, 600.0);

            #[cfg(not(target_os = "macos"))]
            {
                webview_win_builder = webview_win_builder.decorations(false);
            }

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
                        let current_state = app_state.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        apply_layout(&win_clone, &current_state);
                        let is_max = win_clone.is_maximized().unwrap_or(false);
                        let _ = win_clone.emit("window-maximized-changed", is_max);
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

            // 3. Sincronização passiva em tempo real do status de voto TopIdle por conta logada
            #[cfg(target_os = "windows")]
            {
                let handle_vote_sync = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    loop {
                        if handle_vote_sync.get_window("main").is_none()
                            && handle_vote_sync.windows().is_empty()
                        {
                            break;
                        }
                        probe_all_game_votes(&handle_vote_sync);
                        claim_twitch_chat_points(&handle_vote_sync);
                        std::thread::sleep(std::time::Duration::from_secs(4));
                    }
                });
            }

            Ok(())
        });

    log_debug("[lib.rs] Chamando builder.run()...");
    builder
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_valid_http_url() {
        assert!(is_valid_http_url("https://pokeafk.io").is_some());
        assert!(is_valid_http_url("http://localhost:8080/test").is_some());
        assert!(is_valid_http_url("").is_none());
        assert!(is_valid_http_url("javascript:alert(1)").is_none());
        assert!(is_valid_http_url("JAVASCRIPT:alert(1)").is_none());
        assert!(is_valid_http_url("file:///C:/Windows/win.ini").is_none());
        assert!(is_valid_http_url("about:blank").is_none());
    }

    #[test]
    fn test_is_topidle_url() {
        assert!(is_topidle_url(&Url::parse("https://topidle.com/game/pokeafk").unwrap()));
        assert!(is_topidle_url(&Url::parse("https://www.topidle.com/vote").unwrap()));
        assert!(is_topidle_url(&Url::parse("https://topidle.gg/vote").unwrap()));
        assert!(!is_topidle_url(&Url::parse("https://topidle.attacker.com").unwrap()));
        assert!(!is_topidle_url(&Url::parse("https://evil.com/topidle.com").unwrap()));
    }

    #[test]
    fn test_is_allowed_game_navigation() {
        assert!(is_allowed_game_navigation(&Url::parse("https://pokeafk.io/play").unwrap()));
        assert!(is_allowed_game_navigation(&Url::parse("https://c1.pokeafk.io/ws").unwrap()));
        assert!(is_allowed_game_navigation(&Url::parse("https://accounts.google.com/o/oauth2/auth").unwrap()));
        assert!(is_allowed_game_navigation(&Url::parse("https://challenges.cloudflare.com/turnstile").unwrap()));
        assert!(!is_allowed_game_navigation(&Url::parse("https://evil.google.attacker.com").unwrap()));
        assert!(!is_allowed_game_navigation(&Url::parse("https://discord.gg/abc").unwrap()));
        assert!(!is_allowed_game_navigation(&Url::parse("https://discord.com/invite/abc").unwrap()));
        assert!(!is_allowed_game_navigation(&Url::parse("javascript:alert(1)").unwrap()));
        assert!(!is_allowed_game_navigation(&Url::parse("data:text/html,<script>").unwrap()));
    }

    #[test]
    fn test_extract_twitch_channel() {
        assert_eq!(
            extract_twitch_channel(&Url::parse("https://www.twitch.tv/Gaules").unwrap()),
            Some("gaules".to_string())
        );
        assert_eq!(
            extract_twitch_channel(&Url::parse("https://twitch.tv/ovelhera?ref=pokeafk").unwrap()),
            Some("ovelhera".to_string())
        );
        assert_eq!(
            extract_twitch_channel(&Url::parse("https://www.twitch.tv/directory/all").unwrap()),
            None
        );
        assert_eq!(
            extract_twitch_channel(&Url::parse("https://www.twitch.tv/login").unwrap()),
            None
        );
        assert_eq!(
            extract_twitch_channel(&Url::parse("https://kick.com/gaules").unwrap()),
            None
        );
    }

    #[test]
    fn test_compute_twitch_grid() {
        assert_eq!(compute_twitch_grid(0), (1, 1));
        assert_eq!(compute_twitch_grid(1), (1, 1));
        assert_eq!(compute_twitch_grid(2), (2, 1));
        assert_eq!(compute_twitch_grid(3), (2, 2));
        assert_eq!(compute_twitch_grid(4), (2, 2));
        assert_eq!(compute_twitch_grid(5), (3, 2));
        assert_eq!(compute_twitch_grid(9), (3, 3));
    }

    #[test]
    fn test_twitch_stream_rect_bounds() {
        let (x, y, w, h) = twitch_stream_rect(0, 1, 54.0, 1000.0, 700.0);
        assert!(x > 54.0);
        assert!(y >= 46.0 + MAIN_TITLEBAR_HEIGHT);
        assert!(w > 900.0);
        assert!(h > 570.0);
    }

    #[test]
    fn test_launcher_state_default() {
        let st = LauncherState::default();
        assert_eq!(st.active_account, 1);
        assert!(!st.is_grid);
        assert!(!st.is_twitch);
        assert!(!st.sidebar_collapsed);
        assert!(st.loaded_accounts.is_empty());
    }

    #[test]
    fn test_compute_grid_zoom() {
        let z_1080p = compute_grid_zoom(933.0, 495.0);
        assert!(933.0 / z_1080p >= 1279.0);
        assert!(495.0 / z_1080p >= 719.0);

        let z_720p = compute_grid_zoom(613.0, 355.0);
        assert!(613.0 / z_720p >= 1279.0);
        assert!(355.0 / z_720p >= 719.0);

        assert_eq!(compute_grid_zoom(2000.0, 1200.0), DEFAULT_GAME_ZOOM);
    }

    #[test]
    fn test_clean_stale_temp_caches_preserves_sessions() {
        let base = std::env::temp_dir().join(format!("pokebox_cache_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let prof_default = base.join("profiles").join("conta_1").join("EBWebView").join("Default");
        let cache_dir = prof_default.join("Cache");
        let code_cache = prof_default.join("Code Cache");
        let local_storage = prof_default.join("Local Storage");
        std::fs::create_dir_all(&cache_dir).unwrap();
        std::fs::create_dir_all(&code_cache).unwrap();
        std::fs::create_dir_all(&local_storage).unwrap();
        std::fs::write(cache_dir.join("data_0"), vec![1u8; 2048]).unwrap();
        std::fs::write(code_cache.join("js_0"), vec![2u8; 1024]).unwrap();
        std::fs::write(prof_default.join("Cookies"), b"session_cookie").unwrap();
        std::fs::write(local_storage.join("leveldb"), b"auth_token").unwrap();

        // Abaixo do limite: não deve apagar nada
        assert_eq!(clean_stale_temp_caches(&base, 10_000), 0);
        assert!(cache_dir.exists());

        // Acima do limite: limpa caches temporários e preserva Cookies / Local Storage
        let freed = clean_stale_temp_caches(&base, 1024);
        assert_eq!(freed, 3072);
        assert!(!cache_dir.exists());
        assert!(!code_cache.exists());
        assert!(prof_default.join("Cookies").exists());
        assert!(local_storage.join("leveldb").exists());

        let _ = std::fs::remove_dir_all(&base);
    }
}
