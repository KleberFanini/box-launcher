#![windows_subsystem = "windows"]

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use serde::Deserialize;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Networking::WinInet::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const DEFAULT_DOWNLOAD_URL: &str = "https://github.com/KleberFanini/pokeafk-multi-launcher/releases/latest/download/launcher-files.zip";
const APP_DIR_NAME: &str = "PokeAFKLauncher";
const BIN_DIR_NAME: &str = "bin";
const EXE_NAME: &str = "pokeafk-multi-launcher.exe";
const DLL_NAME: &str = "WebView2Loader.dll";

// Mensagens personalizadas do Win32
const WM_UPDATE_PROGRESS: u32 = WM_USER + 1;
const WM_UPDATE_STATUS: u32 = WM_USER + 2;
const WM_DOWNLOAD_COMPLETE: u32 = WM_USER + 3;
const WM_DOWNLOAD_FAILED: u32 = WM_USER + 4;

#[derive(Deserialize, Default)]
struct Config {
    download_url: Option<String>,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn get_local_appdata_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Local"));
    base.join(APP_DIR_NAME)
}

fn get_bin_dir() -> PathBuf {
    get_local_appdata_dir().join(BIN_DIR_NAME)
}

fn get_exe_path() -> PathBuf {
    get_bin_dir().join(EXE_NAME)
}

fn get_exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

fn check_already_installed() -> Option<PathBuf> {
    // 1. Verifica se está na mesma pasta do executável do iniciador
    let exe_dir = get_exe_dir();
    let local_exe = exe_dir.join(EXE_NAME);
    let local_dll = exe_dir.join(DLL_NAME);
    if local_exe.exists() && local_dll.exists() {
        return Some(local_exe);
    }

    // 2. Verifica se está em %LOCALAPPDATA%\PokeAFKLauncher\bin
    let appdata_exe = get_exe_path();
    let appdata_dll = get_bin_dir().join(DLL_NAME);
    if appdata_exe.exists() && appdata_dll.exists() {
        return Some(appdata_exe);
    }

    None
}

fn launch_game(exe_path: &Path) {
    let mut cmd = std::process::Command::new(exe_path);
    if let Some(parent) = exe_path.parent() {
        cmd.current_dir(parent);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let _ = cmd.spawn();
}

use windows_sys::core::GUID;
type HRESULT = i32;
type BOOL = i32;

#[repr(C)]
#[allow(non_snake_case)]
struct IShellLinkWVtbl {
    QueryInterface: unsafe extern "system" fn(*mut std::ffi::c_void, *const GUID, *mut *mut std::ffi::c_void) -> HRESULT,
    AddRef: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    Release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    GetPath: *const std::ffi::c_void,
    GetIDList: *const std::ffi::c_void,
    SetIDList: *const std::ffi::c_void,
    GetDescription: *const std::ffi::c_void,
    SetDescription: *const std::ffi::c_void,
    GetWorkingDirectory: *const std::ffi::c_void,
    SetWorkingDirectory: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16) -> HRESULT,
    GetArguments: *const std::ffi::c_void,
    SetArguments: *const std::ffi::c_void,
    GetHotkey: *const std::ffi::c_void,
    SetHotkey: *const std::ffi::c_void,
    GetShowCmd: *const std::ffi::c_void,
    SetShowCmd: *const std::ffi::c_void,
    GetIconLocation: *const std::ffi::c_void,
    SetIconLocation: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16, i32) -> HRESULT,
    SetRelativePath: *const std::ffi::c_void,
    Resolve: *const std::ffi::c_void,
    SetPath: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IPersistFileVtbl {
    QueryInterface: unsafe extern "system" fn(*mut std::ffi::c_void, *const GUID, *mut *mut std::ffi::c_void) -> HRESULT,
    AddRef: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    Release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    GetClassID: *const std::ffi::c_void,
    IsDirty: *const std::ffi::c_void,
    Load: *const std::ffi::c_void,
    Save: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16, BOOL) -> HRESULT,
    SaveCompleted: *const std::ffi::c_void,
    GetCurFile: *const std::ffi::c_void,
}

#[repr(C)]
struct ComObj<T> {
    vtbl: *const T,
}

fn create_desktop_shortcut(target: &Path, working_dir: &Path) {
    use windows_sys::Win32::System::Com::*;

    const CLSID_SHELL_LINK: GUID = GUID {
        data1: 0x00021401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    const IID_ISHELL_LINK_W: GUID = GUID {
        data1: 0x000214F9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    const IID_IPERSIST_FILE: GUID = GUID {
        data1: 0x0000010B,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as _);

        let mut shell_link_raw: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_SHELL_LINK,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut shell_link_raw,
        );

        if hr >= 0 && !shell_link_raw.is_null() {
            let link = shell_link_raw as *mut ComObj<IShellLinkWVtbl>;
            let target_wide = to_wide(&target.to_string_lossy());
            let work_wide = to_wide(&working_dir.to_string_lossy());

            ((*(*link).vtbl).SetPath)(shell_link_raw, target_wide.as_ptr());
            ((*(*link).vtbl).SetWorkingDirectory)(shell_link_raw, work_wide.as_ptr());
            ((*(*link).vtbl).SetIconLocation)(shell_link_raw, target_wide.as_ptr(), 0);

            let mut persist_file_raw: *mut std::ffi::c_void = std::ptr::null_mut();
            let hr_pf = ((*(*link).vtbl).QueryInterface)(
                shell_link_raw,
                &IID_IPERSIST_FILE,
                &mut persist_file_raw,
            );

            if hr_pf >= 0 && !persist_file_raw.is_null() {
                let pfile = persist_file_raw as *mut ComObj<IPersistFileVtbl>;
                if let Some(user_profile) = std::env::var_os("USERPROFILE") {
                    let desktop_lnk = PathBuf::from(user_profile)
                        .join("Desktop")
                        .join("PokeAFK Multi-Launcher.lnk");
                    let lnk_wide = to_wide(&desktop_lnk.to_string_lossy());
                    ((*(*pfile).vtbl).Save)(persist_file_raw, lnk_wide.as_ptr(), 1);
                }
                ((*(*pfile).vtbl).Release)(persist_file_raw);
            }

            ((*(*link).vtbl).Release)(shell_link_raw);
        }

        CoUninitialize();
    }
}

fn get_download_url() -> String {
    let exe_dir = get_exe_dir();
    let candidates = [
        exe_dir.join("iniciador_config.json"),
        PathBuf::from("iniciador_config.json"),
        get_local_appdata_dir().join("iniciador_config.json"),
    ];

    for c in &candidates {
        if let Ok(content) = fs::read_to_string(c) {
            if let Ok(cfg) = serde_json::from_str::<Config>(&content) {
                if let Some(url) = cfg.download_url {
                    if !url.trim().is_empty() {
                        return url.trim().to_string();
                    }
                }
            }
        }
    }

    DEFAULT_DOWNLOAD_URL.to_string()
}

// Estrutura de estado compartilhada com a thread da UI
struct AppUIState {
    _hwnd_label: HWND,
    hwnd_progress: HWND,
    hwnd_details: HWND,
}

static mut UI_STATE: Option<AppUIState> = None;

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_UPDATE_PROGRESS => {
            if let Some(ref state) = UI_STATE {
                SendMessageW(state.hwnd_progress, PBM_SETPOS, wparam as _, 0);
            }
            0
        }
        WM_UPDATE_STATUS => {
            let ptr = wparam as *const u16;
            if !ptr.is_null() {
                if let Some(ref state) = UI_STATE {
                    SetWindowTextW(state.hwnd_details, ptr);
                }
                // Libera a memória alocada para a string Wide
                let _ = Box::from_raw(ptr as *mut Vec<u16>);
            }
            0
        }
        WM_DOWNLOAD_COMPLETE => {
            // Sucesso! Inicia o jogo e encerra o iniciador
            let exe = get_exe_path();
            launch_game(&exe);
            PostQuitMessage(0);
            0
        }
        WM_DOWNLOAD_FAILED => {
            let ptr = wparam as *const u16;
            let err_msg = if !ptr.is_null() {
                let slice = std::slice::from_raw_parts(ptr, wcslen(ptr));
                String::from_utf16_lossy(slice)
            } else {
                "Erro desconhecido durante o download.".to_string()
            };

            let title_wide = to_wide("Erro - PokeAFK Iniciador");
            let msg_wide = to_wide(&format!(
                "{}\n\nVerifique sua conexão ou configure o link no iniciador_config.json.",
                err_msg
            ));
            MessageBoxW(
                hwnd,
                msg_wide.as_ptr(),
                title_wide.as_ptr(),
                MB_ICONERROR | MB_OK,
            );
            PostQuitMessage(1);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn wcslen(mut s: *const u16) -> usize {
    let mut len = 0;
    while *s != 0 {
        len += 1;
        s = s.add(1);
    }
    len
}

fn download_and_extract(hwnd_raw: isize, cancel_flag: Arc<AtomicBool>) {
    let hwnd = hwnd_raw as HWND;
    let bin_dir = get_bin_dir();
    let app_dir = get_local_appdata_dir();
    let _ = fs::create_dir_all(&bin_dir);

    // Envia status inicial
    let send_status = |text: &str| {
        let wide = Box::new(to_wide(text));
        let ptr = Box::into_raw(wide);
        unsafe {
            PostMessageW(
                hwnd,
                WM_UPDATE_STATUS,
                ptr as _,
                0,
            );
        }
    };

    let send_error = |err: &str| {
        let wide = Box::new(to_wide(err));
        let ptr = Box::into_raw(wide);
        unsafe {
            PostMessageW(hwnd, WM_DOWNLOAD_FAILED, ptr as _, 0);
        }
    };

    // Verifica se já existe um launcher-files.zip local para teste ou distribuição offline
    let local_zip_candidate = get_exe_dir().join("launcher-files.zip");
    let zip_path = app_dir.join("launcher-files.zip");

    if local_zip_candidate.exists() {
        send_status("Instalando a partir do pacote local...");
        if let Err(e) = fs::copy(&local_zip_candidate, &zip_path) {
            send_error(&format!("Falha ao copiar pacote local: {}", e));
            return;
        }
    } else {
        let url = get_download_url();
        send_status("Conectando ao servidor...");

        let temp_zip_path = app_dir.join("launcher-files.zip.tmp");
        let wide_agent = to_wide("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36");
        let wide_url = to_wide(&url);

        unsafe {
            let h_internet = InternetOpenW(
                wide_agent.as_ptr(),
                INTERNET_OPEN_TYPE_PRECONFIG,
                std::ptr::null(),
                std::ptr::null(),
                0,
            );

            if h_internet.is_null() {
                send_error("Falha ao inicializar conexão de rede (WinINet).");
                return;
            }

            let flags = INTERNET_FLAG_RELOAD
                | INTERNET_FLAG_DONT_CACHE
                | INTERNET_FLAG_IGNORE_REDIRECT_TO_HTTPS;

            let h_file = InternetOpenUrlW(
                h_internet,
                wide_url.as_ptr(),
                std::ptr::null(),
                0,
                flags,
                0,
            );

            if h_file.is_null() {
                InternetCloseHandle(h_internet);
                send_error(&format!("Não foi possível conectar na URL:\n{}", url));
                return;
            }

            // Descobre tamanho do arquivo se disponível
            let mut content_len: u32 = 0;
            let mut len_size = std::mem::size_of::<u32>() as u32;
            let mut index = 0u32;
            let has_content_len = HttpQueryInfoW(
                h_file,
                HTTP_QUERY_CONTENT_LENGTH | HTTP_QUERY_FLAG_NUMBER,
                &mut content_len as *mut _ as _,
                &mut len_size,
                &mut index,
            ) != 0 && content_len > 0;

            let mut out_file = match File::create(&temp_zip_path) {
                Ok(f) => f,
                Err(e) => {
                    InternetCloseHandle(h_file);
                    InternetCloseHandle(h_internet);
                    send_error(&format!("Falha ao criar arquivo temporário: {}", e));
                    return;
                }
            };

            let mut buffer = [0u8; 32 * 1024];
            let mut downloaded_bytes = 0usize;

            loop {
                if cancel_flag.load(Ordering::Relaxed) {
                    InternetCloseHandle(h_file);
                    InternetCloseHandle(h_internet);
                    let _ = fs::remove_file(&temp_zip_path);
                    return;
                }

                let mut bytes_read = 0u32;
                let read_res = InternetReadFile(
                    h_file,
                    buffer.as_mut_ptr() as _,
                    buffer.len() as u32,
                    &mut bytes_read,
                );

                if read_res == 0 || bytes_read == 0 {
                    break;
                }

                if let Err(e) = out_file.write_all(&buffer[..bytes_read as usize]) {
                    InternetCloseHandle(h_file);
                    InternetCloseHandle(h_internet);
                    send_error(&format!("Falha ao gravar arquivo em disco: {}", e));
                    return;
                }

                downloaded_bytes += bytes_read as usize;

                if has_content_len {
                    let pct = ((downloaded_bytes as f64 / content_len as f64) * 100.0) as usize;
                    let pct_clamped = pct.min(100);
                    PostMessageW(hwnd, WM_UPDATE_PROGRESS, pct_clamped, 0);

                    let mb_down = downloaded_bytes as f64 / (1024.0 * 1024.0);
                    let mb_total = content_len as f64 / (1024.0 * 1024.0);
                    send_status(&format!(
                        "Baixando: {:.1} MB / {:.1} MB ({}%)",
                        mb_down, mb_total, pct_clamped
                    ));
                } else {
                    let mb_down = downloaded_bytes as f64 / (1024.0 * 1024.0);
                    send_status(&format!("Baixando: {:.1} MB...", mb_down));
                }
            }

            InternetCloseHandle(h_file);
            InternetCloseHandle(h_internet);

            if downloaded_bytes < 1000 {
                let _ = fs::remove_file(&temp_zip_path);
                send_error("O arquivo baixado parece corrompido ou URL inválida.");
                return;
            }

            let _ = fs::rename(&temp_zip_path, &zip_path);
        }
    }

    // 2. Extrai os arquivos do ZIP
    send_status("Extraindo arquivos do launcher...");
    unsafe {
        PostMessageW(hwnd, WM_UPDATE_PROGRESS, 95, 0);
    }

    let file = match File::open(&zip_path) {
        Ok(f) => f,
        Err(e) => {
            send_error(&format!("Falha ao abrir pacote ZIP: {}", e));
            return;
        }
    };

    let mut archive = match zip::ZipArchive::new(file) {
        Ok(a) => a,
        Err(e) => {
            send_error(&format!("Arquivo ZIP inválido: {}", e));
            return;
        }
    };

    for i in 0..archive.len() {
        let mut item = match archive.by_index(i) {
            Ok(it) => it,
            Err(_) => continue,
        };

        let out_path = match item.enclosed_name() {
            Some(path) => bin_dir.join(path),
            None => continue,
        };

        if item.is_dir() {
            let _ = fs::create_dir_all(&out_path);
        } else {
            if let Some(p) = out_path.parent() {
                let _ = fs::create_dir_all(p);
            }
            if let Ok(mut outfile) = File::create(&out_path) {
                let _ = std::io::copy(&mut item, &mut outfile);
            }
        }
    }

    // Remove arquivo ZIP temporário para liberar espaço
    let _ = fs::remove_file(&zip_path);

    // 3. Cria atalho na Área de Trabalho
    send_status("Criando atalho na Área de Trabalho...");
    create_desktop_shortcut(&get_exe_path(), &bin_dir);

    // 4. Pronto!
    send_status("Pronto! Iniciando PokeAFK Multi-Launcher...");
    unsafe {
        PostMessageW(hwnd, WM_UPDATE_PROGRESS, 100, 0);
        PostMessageW(hwnd, WM_DOWNLOAD_COMPLETE, 0, 0);
    }
}

fn main() {
    // 1. Verificação rápida: Se o jogo já está presente, executa instantaneamente
    if let Some(exe_path) = check_already_installed() {
        launch_game(&exe_path);
        return;
    }

    // 2. Inicializa controles comuns (Progress Bar)
    unsafe {
        let icce = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_PROGRESS_CLASS,
        };
        InitCommonControlsEx(&icce);
    }

    let h_instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let class_name = to_wide("PokeAFKIniciadorClass");
    let window_title = to_wide("PokeAFK Multi-Launcher - Iniciador");

    unsafe {
        let wnd_class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: h_instance as _,
            hIcon: LoadIconW(0 as _, IDI_APPLICATION),
            hCursor: LoadCursorW(0 as _, IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: LoadIconW(0 as _, IDI_APPLICATION),
        };

        RegisterClassExW(&wnd_class);

        // Dimensões e centralização na tela
        let win_width = 460;
        let win_height = 180;
        let screen_width = GetSystemMetrics(SM_CXSCREEN);
        let screen_height = GetSystemMetrics(SM_CYSCREEN);
        let pos_x = (screen_width - win_width) / 2;
        let pos_y = (screen_height - win_height) / 2;

        let hwnd_main = CreateWindowExW(
            WS_EX_APPWINDOW,
            class_name.as_ptr(),
            window_title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            pos_x,
            pos_y,
            win_width,
            win_height,
            0 as _,
            0 as _,
            h_instance as _,
            std::ptr::null(),
        );

        if hwnd_main.is_null() {
            return;
        }

        // Label principal
        let static_class = to_wide("STATIC");
        let label_text = to_wide("Iniciador PokeAFK Multi-Launcher");
        let hwnd_label = CreateWindowExW(
            0,
            static_class.as_ptr(),
            label_text.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            24,
            18,
            400,
            22,
            hwnd_main,
            0 as _,
            h_instance as _,
            std::ptr::null(),
        );

        // Barra de progresso nativa
        let progress_class = to_wide("msctls_progress32");
        let hwnd_progress = CreateWindowExW(
            0,
            progress_class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | PBS_SMOOTH as u32,
            24,
            48,
            400,
            26,
            hwnd_main,
            0 as _,
            h_instance as _,
            std::ptr::null(),
        );

        // Configura range da barra de progresso (0 a 100)
        SendMessageW(hwnd_progress, PBM_SETRANGE32, 0, 100);

        // Label de detalhes / status
        let initial_status = to_wide("Preparando download dos arquivos...");
        let hwnd_details = CreateWindowExW(
            0,
            static_class.as_ptr(),
            initial_status.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            24,
            86,
            400,
            20,
            hwnd_main,
            0 as _,
            h_instance as _,
            std::ptr::null(),
        );

        UI_STATE = Some(AppUIState {
            _hwnd_label: hwnd_label,
            hwnd_progress,
            hwnd_details,
        });

        ShowWindow(hwnd_main, SW_SHOW);
        UpdateWindow(hwnd_main);

        // Inicia thread de download
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let flag_clone = cancel_flag.clone();
        let hwnd_raw = hwnd_main as isize;
        thread::spawn(move || {
            download_and_extract(hwnd_raw, flag_clone);
        });

        // Loop de mensagens do Win32
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0 as _, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

