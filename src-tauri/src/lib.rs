use std::sync::Mutex;
use tauri::{
    webview::{WebviewBuilder, WebviewWindowBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, WebviewUrl, Window,
};
use tauri_plugin_global_shortcut::ShortcutState;

// Constante com a URL padrão do jogo, configurável
pub const DEFAULT_URL: &str = "https://pokeafk.io";
pub const SIDEBAR_WIDTH: f64 = 68.0;
pub const NUM_ACCOUNTS: usize = 4;

pub const BROWSER_ARGS: &str = "--disable-gpu --disable-gpu-compositing --disable-direct-composition --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";

// Script injetado nas webviews do jogo para controlar áudio (Web Audio API e tags HTML5)
pub const AUDIO_INIT_SCRIPT: &str = r#"
(function() {
    window.__pokeafk_muted = false;
    window.__pokeafk_audio_contexts = [];

    // Intercepta AudioContext (usado pela maioria dos motores HTML5/Canvas como Phaser/Pixi)
    const OrigAudioContext = window.AudioContext || window.webkitAudioContext;
    if (OrigAudioContext) {
        window.AudioContext = function(...args) {
            const ctx = new OrigAudioContext(...args);
            window.__pokeafk_audio_contexts.push(ctx);
            if (window.__pokeafk_muted) {
                try { ctx.suspend(); } catch(e) {}
            }
            return ctx;
        };
        window.AudioContext.prototype = OrigAudioContext.prototype;
        if (window.webkitAudioContext) {
            window.webkitAudioContext = window.AudioContext;
        }
    }

    // Intercepta HTMLMediaElement play
    const origPlay = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function() {
        if (window.__pokeafk_muted) {
            this.muted = true;
        }
        return origPlay.apply(this, arguments);
    };

    // Função global de controle chamada pelo backend Rust
    window.__pokeafk_set_muted = function(muted) {
        window.__pokeafk_muted = muted;
        document.querySelectorAll('audio, video').forEach(el => {
            el.muted = muted;
        });
        window.__pokeafk_audio_contexts.forEach(ctx => {
            try {
                if (muted && ctx.state === 'running') {
                    ctx.suspend();
                } else if (!muted && ctx.state === 'suspended') {
                    ctx.resume();
                }
            } catch(e) {}
        });
    };

    // Intercepta window.open para links externos (como votação)
    const origOpen = window.open;
    window.open = function(url, target, features) {
        if (url && typeof url === 'string') {
            try {
                const fullUrl = new URL(url, window.location.href).href;
                window.location.href = '__pokeafk_open_external__:' + fullUrl;
                return null;
            } catch(e) {}
        }
        return origOpen ? origOpen.apply(this, arguments) : null;
    };

    // Intercepta cliques em links com target="_blank" ou links externos
    document.addEventListener('click', function(e) {
        let el = e.target;
        while (el && el.tagName !== 'A') {
            el = el.parentElement;
        }
        if (el && el.tagName === 'A' && el.href) {
            const href = el.href;
            const target = (el.target || '').toLowerCase();
            const isBlank = target === '_blank';
            const isExternal = !href.includes('pokeafk.io') && !href.includes('pokeafk.com') && (href.startsWith('http://') || href.startsWith('https://'));
            if (isBlank || isExternal) {
                e.preventDefault();
                e.stopPropagation();
                window.location.href = '__pokeafk_open_external__:' + href;
            }
        }
    }, true);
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
                    let _ = wv.hide();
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

    let script = format!("if (window.__pokeafk_set_muted) {{ window.__pokeafk_set_muted({}); }}", is_muted);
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
    log_debug("[PokeAFK] create_game_views iniciado");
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
    log_debug(&format!("[PokeAFK] app_data_dir: {:?}", app_data_dir));

    for i in 1..=NUM_ACCOUNTS {
        let label = format!("conta_{}", i);
        if window.get_webview(&label).is_some() {
            log_debug(&format!("[PokeAFK] Webview {} já existe", label));
            continue;
        }

        let profile_dir = app_data_dir.join("profiles").join(&label);
        ensure_dir_permissions(&profile_dir);
        log_debug(&format!("[PokeAFK] Criando webview {} em {:?}", label, profile_dir));

        let game_url = WebviewUrl::External(DEFAULT_URL.parse().expect("Invalid DEFAULT_URL"));

        let webview_builder = WebviewBuilder::new(&label, game_url)
            .data_directory(profile_dir)
            .additional_browser_args(BROWSER_ARGS)
            .initialization_script(AUDIO_INIT_SCRIPT)
            .on_navigation(|url| {
                let url_str = url.as_str();
                if let Some(target) = url_str.strip_prefix("__pokeafk_open_external__:") {
                    open_in_external_browser(target);
                    return false;
                }

                if (url_str.starts_with("http://") || url_str.starts_with("https://"))
                    && !url_str.contains("pokeafk.io")
                    && !url_str.contains("pokeafk.com")
                {
                    open_in_external_browser(url_str);
                    return false;
                }

                true
            });

        log_debug(&format!("[PokeAFK] Chamando window.add_child para {}", label));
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
            let _ = child_wv.hide();
        }
        log_debug(&format!("[PokeAFK] Webview {} acoplada com sucesso!", label));
    }

    log_debug("[PokeAFK] Todas as 4 contas inicializadas com sucesso!");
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
    log_debug("[lib.rs] run() chamado!");

    // Garante que o WebView2 encontra o executável nativo do Evergreen Runtime
    let default_webview_path = std::path::Path::new("C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application\\157.0.4341.46");
    if default_webview_path.exists() {
        std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", default_webview_path);
        log_debug(&format!("[PokeAFK] WEBVIEW2_BROWSER_EXECUTABLE_FOLDER definido para {:?}", default_webview_path));
    } else {
        let edge_dir = std::path::Path::new("C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application");
        if let Ok(entries) = std::fs::read_dir(edge_dir) {
            for entry in entries.flatten() {
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    let p = entry.path();
                    if p.join("msedgewebview2.exe").exists() {
                        std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &p);
                        log_debug(&format!("[PokeAFK] Auto-detectado WEBVIEW2_BROWSER_EXECUTABLE_FOLDER: {:?}", p));
                        break;
                    }
                }
            }
        }
    }


    log_debug("[lib.rs] Configurando shortcuts_plugin...");
    let shortcuts_plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_shortcuts(["ctrl+1", "ctrl+2", "ctrl+3", "ctrl+4", "ctrl+g"])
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
                }
            }
        })
        .build();
    log_debug("[lib.rs] shortcuts_plugin construído!");

    log_debug("[lib.rs] Configurando tauri::Builder...");
    let builder = tauri::Builder::default()
        .plugin(shortcuts_plugin)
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
            log_debug("[PokeAFK] Setup iniciado");

            let app_data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| {
                std::env::temp_dir().join("pokeafk_launcher_data")
            });
            let ui_profile = app_data_dir.join("profiles").join("ui");
            ensure_dir_permissions(&ui_profile);

            log_debug(&format!("[PokeAFK] Criando WebviewWindow principal em {:?}", ui_profile));
            let webview_win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("PokeAFK Multi-Launcher")
                .inner_size(1280.0, 800.0)
                .min_inner_size(960.0, 600.0)
                .data_directory(ui_profile)
                .additional_browser_args(BROWSER_ARGS)
                .build()
                .map_err(|e| {
                    let err = format!("Falha ao criar janela principal: {:?}", e);
                    log_debug(&err);
                    err
                })?;

            log_debug("[PokeAFK] Janela principal criada com sucesso!");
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
                log_debug("[PokeAFK] Thread de background disparando create_game_views...");
                if let Err(e) = create_game_views(&handle_init) {
                    log_debug(&format!("[PokeAFK] Falha ao criar game views: {}", e));
                }
            });

            Ok(())
        });

    log_debug("[lib.rs] Chamando builder.run()...");
    builder
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
