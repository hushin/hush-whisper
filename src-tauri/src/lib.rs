pub mod asr;
pub mod audio;
pub mod config;
pub mod coordinator;
pub mod downloader;
pub mod history;
pub mod llm;
pub mod models;
pub mod win32;

use crate::asr::AsrManager;
use crate::config::{AppConfig, DEFAULT_MODEL_ID};
use crate::coordinator::{RecordingCoordinator, RecordingState};
use crate::downloader::DownloadProgressEvent;
use crate::history::HistoryEntry;
use crate::models::{
    find_model, is_model_downloaded, is_vad_downloaded, ModelStatusItem, MODEL_CATALOG,
};
use crate::win32::hotkey::GlobalHotkey;
use crate::win32::memory::MemoryStats;
use crate::win32::overlay::{FloatingOverlay, OverlayStatus};
use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

const SETTINGS_WINDOW_LABEL: &str = "settings";

pub struct AppState {
    pub config: Arc<Mutex<AppConfig>>,
    pub asr: Arc<AsrManager>,
    pub overlay: Arc<FloatingOverlay>,
    pub coordinator: Arc<RecordingCoordinator>,
    pub hotkey: Mutex<Option<GlobalHotkey>>,
    pub quitting: Arc<AtomicBool>,
    pub download_busy: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
    pub state: RecordingState,
    pub loaded_model_id: Option<String>,
    pub vad_downloaded: bool,
    pub autostart_enabled: bool,
    pub memory: MemoryStats,
    pub data_dir: String,
}

pub fn open_settings_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(SETTINGS_WINDOW_LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    match WebviewWindowBuilder::new(
        app,
        SETTINGS_WINDOW_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("HushWhisper 設定")
    .inner_size(860.0, 620.0)
    .min_inner_size(720.0, 520.0)
    .center()
    .resizable(true)
    .build()
    {
        Ok(win) => {
            let _ = win.set_focus();
        }
        Err(e) => log::error!("Failed to build settings window: {e}"),
    }
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    state
        .config
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "config lock poisoned".to_string())
}

#[tauri::command]
fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    new_config: AppConfig,
) -> Result<AppConfig, String> {
    let prev_shortcut = state
        .config
        .lock()
        .map(|g| g.shortcut.recording_toggle.clone())
        .unwrap_or_default();

    if new_config.shortcut.recording_toggle != prev_shortcut {
        if let Ok(guard) = state.hotkey.lock() {
            if let Some(ref hk) = *guard {
                hk.rebind(&new_config.shortcut.recording_toggle)
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    // Sync Windows autostart registry
    if let Err(e) = win32::startup::set_autostart(new_config.general.autostart) {
        log::warn!("Failed to update autostart: {e}");
    }

    config::save_config(&new_config).map_err(|e| e.to_string())?;

    {
        let mut guard = state
            .config
            .lock()
            .map_err(|_| "config lock poisoned".to_string())?;
        *guard = new_config.clone();
    }

    let _ = app.emit("hush://config-updated", &new_config);
    Ok(new_config)
}

#[tauri::command]
fn list_models(state: State<'_, AppState>) -> Vec<ModelStatusItem> {
    let loaded = state.asr.loaded_model_id();
    MODEL_CATALOG
        .iter()
        .map(|m| ModelStatusItem {
            id: m.id.to_string(),
            display_name: m.display_name.to_string(),
            description: m.description.to_string(),
            kind: m.kind,
            size_mb: m.size_mb,
            license: m.license.to_string(),
            recommended: m.recommended,
            supports_streaming: m.supports_streaming,
            native_streaming: m.native_streaming,
            supports_hotwords: m.supports_hotwords,
            downloaded: is_model_downloaded(m),
            loaded: loaded.as_deref() == Some(m.id),
        })
        .collect()
}

#[tauri::command]
fn get_runtime_snapshot(state: State<'_, AppState>) -> RuntimeSnapshot {
    RuntimeSnapshot {
        state: state.coordinator.current_state(),
        loaded_model_id: state.asr.loaded_model_id(),
        vad_downloaded: is_vad_downloaded(),
        autostart_enabled: win32::startup::is_autostart_enabled(),
        memory: win32::memory::current_memory_stats(),
        data_dir: config::app_data_dir().to_string_lossy().to_string(),
    }
}

#[tauri::command]
async fn download_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    let spec = find_model(&model_id).ok_or_else(|| format!("不明なモデル: {model_id}"))?;

    if state
        .download_busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("別のダウンロードが進行中です".to_string());
    }

    let busy = Arc::clone(&state.download_busy);
    let app_clone = app.clone();

    let res = async {
        // Also ensure Silero VAD (~0.6 MB) is ready automatically
        if !is_vad_downloaded() {
            let app_vad = app_clone.clone();
            let _ = downloader::ensure_vad_model(move |ev| {
                let _ = app_vad.emit("hush://download-progress", &ev);
            })
            .await;
        }

        let app_dl = app_clone.clone();
        downloader::download_model(spec, move |ev| {
            let _ = app_dl.emit("hush://download-progress", &ev);
        })
        .await
    }
    .await;

    busy.store(false, Ordering::SeqCst);

    if let Err(ref e) = res {
        let _ = app.emit(
            "hush://download-progress",
            &DownloadProgressEvent {
                target_id: model_id,
                phase: "error".to_string(),
                downloaded: 0,
                total: 0,
                percentage: 0.0,
            },
        );
        return Err(e.to_string());
    }

    Ok(())
}

#[tauri::command]
fn delete_model(state: State<'_, AppState>, model_id: String) -> Result<(), String> {
    let spec = find_model(&model_id).ok_or_else(|| format!("不明なモデル: {model_id}"))?;
    if state.asr.is_loaded(&model_id) {
        state.asr.unload();
    }
    downloader::delete_model(spec).map_err(|e| e.to_string())
}

#[tauri::command]
async fn load_model(state: State<'_, AppState>, model_id: String) -> Result<(), String> {
    let mut asr_cfg = state
        .config
        .lock()
        .map_err(|_| "config lock poisoned".to_string())?
        .asr
        .clone();
    asr_cfg.model_id = model_id.clone();

    let asr = Arc::clone(&state.asr);
    tokio::task::spawn_blocking(move || asr.ensure_loaded(&asr_cfg))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn unload_model(state: State<'_, AppState>) -> bool {
    state.asr.unload()
}

#[tauri::command]
fn toggle_recording(app: AppHandle, state: State<'_, AppState>) {
    state.coordinator.toggle(app);
}

#[tauri::command]
async fn test_llm_connection(llm_config: config::LlmConfig) -> Result<String, String> {
    llm::test_connection(&llm_config)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_history(limit: Option<usize>) -> Vec<HistoryEntry> {
    history::load_recent(limit.unwrap_or(100))
}

#[tauri::command]
fn clear_history() -> Result<(), String> {
    history::clear_history().map_err(|e| e.to_string())
}

#[tauri::command]
fn copy_to_clipboard(text: String) -> Result<(), String> {
    win32::output::set_clipboard_text(&text).map_err(|e| e.to_string())
}

#[tauri::command]
fn preview_overlay(state: State<'_, AppState>, show: bool) {
    if state.coordinator.current_state() != RecordingState::Idle {
        return;
    }
    if show {
        state.overlay.update(OverlayStatus::Preview, "");
    } else {
        state.overlay.hide();
    }
}

#[tauri::command]
fn reset_overlay_position(app: AppHandle, state: State<'_, AppState>) -> Result<AppConfig, String> {
    state.overlay.set_position(None);
    let updated = {
        let mut guard = state
            .config
            .lock()
            .map_err(|_| "config lock poisoned".to_string())?;
        guard.general.overlay_x = None;
        guard.general.overlay_y = None;
        guard.clone()
    };
    config::save_config(&updated).map_err(|e| e.to_string())?;
    let _ = app.emit("hush://config-updated", &updated);
    Ok(updated)
}

#[tauri::command]
fn open_data_folder() -> Result<(), String> {
    let dir = config::app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    std::process::Command::new("explorer.exe")
        .arg(&dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let mut initial_cfg = config::load_config();
    initial_cfg.general.autostart = win32::startup::is_autostart_enabled();

    let config_arc = Arc::new(Mutex::new(initial_cfg.clone()));
    let asr_arc = Arc::new(AsrManager::new());

    let app_handle_slot: Arc<Mutex<Option<AppHandle>>> = Arc::new(Mutex::new(None));
    let initial_overlay_pos = match (initial_cfg.general.overlay_x, initial_cfg.general.overlay_y) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    let cfg_for_drag = Arc::clone(&config_arc);
    let handle_for_drag = Arc::clone(&app_handle_slot);
    let overlay_arc = Arc::new(FloatingOverlay::start(initial_overlay_pos, move |x, y| {
        if let Ok(mut guard) = cfg_for_drag.lock() {
            guard.general.overlay_x = Some(x);
            guard.general.overlay_y = Some(y);
            let snapshot = guard.clone();
            drop(guard);
            if let Err(e) = config::save_config(&snapshot) {
                log::warn!("Failed to save overlay position: {e}");
            }
            if let Ok(h_guard) = handle_for_drag.lock() {
                if let Some(ref handle) = *h_guard {
                    let _ = handle.emit("hush://config-updated", &snapshot);
                }
            }
        }
    }));

    let coordinator_arc = Arc::new(RecordingCoordinator::new(
        Arc::clone(&config_arc),
        Arc::clone(&asr_arc),
        Arc::clone(&overlay_arc),
    ));
    let quitting = Arc::new(AtomicBool::new(false));

    let app_state = AppState {
        config: Arc::clone(&config_arc),
        asr: Arc::clone(&asr_arc),
        overlay: Arc::clone(&overlay_arc),
        coordinator: Arc::clone(&coordinator_arc),
        hotkey: Mutex::new(None),
        quitting: Arc::clone(&quitting),
        download_busy: Arc::new(AtomicBool::new(false)),
    };

    let selected = find_model(&initial_cfg.asr.model_id)
        .or_else(|| find_model(DEFAULT_MODEL_ID));
    let open_on_start = !selected.is_some_and(is_model_downloaded);

    let app = tauri::Builder::default()
        .manage(app_state)
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let st = window.state::<AppState>();
                if st.coordinator.current_state() == RecordingState::Idle {
                    st.overlay.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            list_models,
            get_runtime_snapshot,
            download_model,
            delete_model,
            load_model,
            unload_model,
            toggle_recording,
            test_llm_connection,
            get_history,
            clear_history,
            copy_to_clipboard,
            preview_overlay,
            reset_overlay_position,
            open_data_folder,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            if let Ok(mut h_guard) = app_handle_slot.lock() {
                *h_guard = Some(handle.clone());
            }

            // Register global shortcut
            let coord_hk = Arc::clone(&coordinator_arc);
            let handle_hk = handle.clone();
            let shortcut_str = initial_cfg.shortcut.recording_toggle.clone();
            match GlobalHotkey::start(&shortcut_str, move || {
                coord_hk.toggle(handle_hk.clone());
            }) {
                Ok(hk) => {
                    if let Ok(mut g) = app.state::<AppState>().hotkey.lock() {
                        *g = Some(hk);
                    }
                }
                Err(e) => log::error!("Failed to start global hotkey thread: {e:#}"),
            }

            // Build system tray
            let open_item = MenuItem::with_id(app, "open", "設定を開く", true, None::<&str>)?;
            let toggle_item =
                MenuItem::with_id(app, "toggle", "録音開始 / 停止", true, None::<&str>)?;
            let unload_item = MenuItem::with_id(
                app,
                "unload",
                "モデルを解放 (省メモリ)",
                true,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "終了", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[&open_item, &toggle_item, &unload_item, &sep, &quit_item],
            )?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .tooltip("HushWhisper - ローカル日本語音声入力")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => open_settings_window(app),
                    "toggle" => {
                        let st = app.state::<AppState>();
                        st.coordinator.toggle(app.clone());
                    }
                    "unload" => {
                        let st = app.state::<AppState>();
                        st.asr.unload();
                    }
                    "quit" => {
                        let st = app.state::<AppState>();
                        st.quitting.store(true, Ordering::SeqCst);
                        st.asr.unload();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_settings_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            tray_builder.build(app)?;

            // Background TTL idle-unload watchdog (checks every 30s)
            let asr_ttl = Arc::clone(&asr_arc);
            let cfg_ttl = Arc::clone(&config_arc);
            let coord_ttl = Arc::clone(&coordinator_arc);
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(30));
                loop {
                    interval.tick().await;
                    if coord_ttl.current_state() != RecordingState::Idle {
                        continue;
                    }
                    let ttl = cfg_ttl
                        .lock()
                        .map(|g| g.asr.idle_unload_minutes)
                        .unwrap_or(5);
                    asr_ttl.unload_if_idle(ttl);
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building HushWhisper");

    // Keep tray app alive when the on-demand settings window is closed & destroyed!
    let quit_flag = Arc::clone(&quitting);
    let opened_once = AtomicBool::new(false);
    app.run(move |app_handle, event| match event {
        RunEvent::Ready => {
            // Open settings window automatically on first run (when no model is downloaded yet).
            // Otherwise stay 100% resident in tray with 0 WebView2 processes!
            if open_on_start && !opened_once.swap(true, Ordering::SeqCst) {
                open_settings_window(app_handle);
            }
        }
        RunEvent::ExitRequested { api, .. } => {
            if !quit_flag.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
        _ => {}
    });
}
