use crate::asr::AsrManager;
use crate::audio::AudioRecorder;
use crate::config::{AppConfig, StreamingMode};
use crate::history::{self, HistoryEntry};
use crate::llm;
use crate::models::find_model;
use crate::win32::output;
use crate::win32::overlay::{FloatingOverlay, OverlayStatus};
use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::Serialize;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RecordingState {
    Idle,
    Recording,
    Processing,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusEvent {
    pub state: RecordingState,
    pub message: String,
}

struct ActiveSession {
    recorder: AudioRecorder,
    streaming_worker: Option<JoinHandle<Result<String>>>,
    streaming_used: bool,
    streaming_direct_typed: bool,
    config_snapshot: AppConfig,
}

pub struct RecordingCoordinator {
    state: Mutex<RecordingState>,
    session: Mutex<Option<ActiveSession>>,
    config: Arc<Mutex<AppConfig>>,
    asr: Arc<AsrManager>,
    overlay: Arc<FloatingOverlay>,
}

impl RecordingCoordinator {
    pub fn new(
        config: Arc<Mutex<AppConfig>>,
        asr: Arc<AsrManager>,
        overlay: Arc<FloatingOverlay>,
    ) -> Self {
        Self {
            state: Mutex::new(RecordingState::Idle),
            session: Mutex::new(None),
            config,
            asr,
            overlay,
        }
    }

    pub fn current_state(&self) -> RecordingState {
        self.state
            .lock()
            .map(|g| *g)
            .unwrap_or(RecordingState::Idle)
    }

    pub fn toggle(self: &Arc<Self>, app: AppHandle) {
        let current = self.current_state();
        match current {
            RecordingState::Idle => {
                if let Err(e) = self.start_recording(app.clone()) {
                    log::error!("Failed to start recording: {e:#}");
                    self.overlay.hide();
                    self.emit_status(&app, RecordingState::Idle, format!("録音開始エラー: {e}"));
                }
            }
            RecordingState::Recording => {
                let this = Arc::clone(self);
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = this.stop_and_process(app.clone()).await {
                        log::error!("Transcription pipeline error: {e:#}");
                        this.overlay.hide();
                        this.set_state(&app, RecordingState::Idle, format!("処理エラー: {e}"));
                    }
                });
            }
            RecordingState::Processing => {
                log::info!("Ignoring toggle while processing");
            }
        }
    }

    fn start_recording(self: &Arc<Self>, app: AppHandle) -> Result<()> {
        let cfg = self
            .config
            .lock()
            .map_err(|_| anyhow!("config lock poisoned"))?
            .clone();

        let spec = find_model(&cfg.asr.model_id)
            .ok_or_else(|| anyhow!("モデル設定が無効です: {}", cfg.asr.model_id))?;

        let use_streaming =
            spec.native_streaming || (cfg.asr.streaming_enabled && spec.supports_streaming);
        let direct_type =
            use_streaming && cfg.asr.streaming_mode == StreamingMode::DirectType;

        let already_loaded = self.asr.is_loaded(&cfg.asr.model_id);
        let show_overlay = cfg.general.show_overlay || use_streaming;

        if show_overlay {
            if already_loaded {
                self.overlay.update(OverlayStatus::Recording, "");
            } else {
                self.overlay.update(OverlayStatus::Loading, "");
            }
        }

        let (chunk_tx, streaming_worker) = if use_streaming {
            let (tx, rx) = mpsc::channel::<Vec<f32>>();
            let asr_clone = Arc::clone(&self.asr);
            let overlay_clone = Arc::clone(&self.overlay);
            let asr_cfg = cfg.asr.clone();

            let worker = std::thread::Builder::new()
                .name("hush-streaming-asr".to_string())
                .spawn(move || {
                    asr_clone.ensure_loaded(&asr_cfg)?;
                    if show_overlay {
                        overlay_clone.update(OverlayStatus::Recording, "");
                    }
                    asr_clone.run_streaming_session(&asr_cfg, rx, |full_preview, newly_committed| {
                        if show_overlay {
                            overlay_clone.update(OverlayStatus::Recording, full_preview);
                        }
                        if direct_type {
                            if let Some(seg) = newly_committed {
                                if let Err(e) = output::send_unicode_text(seg) {
                                    log::warn!("Streaming DirectType SendInput failed: {e}");
                                }
                            }
                        }
                    })
                })?;

            (Some(tx), Some(worker))
        } else {
            // Parallel background model preload while user starts speaking!
            if !already_loaded {
                let asr_clone = Arc::clone(&self.asr);
                let overlay_clone = Arc::clone(&self.overlay);
                let asr_cfg = cfg.asr.clone();
                std::thread::Builder::new()
                    .name("hush-model-preload".to_string())
                    .spawn(move || {
                        if let Err(e) = asr_clone.ensure_loaded(&asr_cfg) {
                            log::error!("Background preload failed: {e:#}");
                        } else if show_overlay {
                            overlay_clone.update(OverlayStatus::Recording, "");
                        }
                    })?;
            }
            (None, None)
        };

        let this_weak = Arc::downgrade(self);
        let app_for_auto = app.clone();
        let recorder = AudioRecorder::start(
            cfg.asr.max_recording_seconds,
            chunk_tx,
            Some(Box::new(move || {
                if let Some(coord) = this_weak.upgrade() {
                    coord.toggle(app_for_auto);
                }
            })),
        )?;

        {
            let mut s = self
                .session
                .lock()
                .map_err(|_| anyhow!("session lock poisoned"))?;
            *s = Some(ActiveSession {
                recorder,
                streaming_worker,
                streaming_used: use_streaming,
                streaming_direct_typed: direct_type,
                config_snapshot: cfg,
            });
        }

        self.set_state(&app, RecordingState::Recording, "録音中…".to_string());
        Ok(())
    }

    async fn stop_and_process(self: &Arc<Self>, app: AppHandle) -> Result<()> {
        let active = {
            let mut s = self
                .session
                .lock()
                .map_err(|_| anyhow!("session lock poisoned"))?;
            s.take()
        };

        let Some(active) = active else {
            self.set_state(&app, RecordingState::Idle, "待機中".to_string());
            return Ok(());
        };

        let cfg = active.config_snapshot;
        let show_overlay = cfg.general.show_overlay || active.streaming_used;

        self.set_state(&app, RecordingState::Processing, "文字起こし中…".to_string());
        if show_overlay {
            self.overlay.update(OverlayStatus::Transcribing, "");
        }

        let pipeline_start = Instant::now();

        // Stop WASAPI capture (this also closes chunk_tx so streaming worker flushes and exits)
        let (audio_samples, _rec_dur) = tokio::task::spawn_blocking(move || active.recorder.stop())
            .await
            .map_err(|e| anyhow!("audio stop join error: {e}"))?;

        let raw_text = if let Some(worker) = active.streaming_worker {
            tokio::task::spawn_blocking(move || {
                worker
                    .join()
                    .map_err(|_| anyhow!("streaming worker panicked"))?
            })
            .await
            .map_err(|e| anyhow!("streaming join error: {e}"))??
        } else {
            let asr_clone = Arc::clone(&self.asr);
            let asr_cfg = cfg.asr.clone();
            tokio::task::spawn_blocking(move || asr_clone.transcribe_batch(&asr_cfg, &audio_samples))
                .await
                .map_err(|e| anyhow!("ASR task panicked: {e}"))??
        };

        let raw_trimmed = raw_text.trim().to_string();
        if raw_trimmed.is_empty() {
            self.overlay.hide();
            self.set_state(&app, RecordingState::Idle, "音声が検出されませんでした".to_string());
            return Ok(());
        }

        let mut final_text = raw_trimmed.clone();
        let mut llm_used = false;

        // Skip LLM formatting if DirectType already typed text incrementally
        if cfg.llm.enabled && !active.streaming_direct_typed {
            if show_overlay {
                self.overlay.update(OverlayStatus::Formatting, &raw_trimmed);
            }
            self.emit_status(&app, RecordingState::Processing, "LLM で文章整形中…".to_string());
            match llm::format_text(&cfg.llm, &raw_trimmed).await {
                Ok(formatted) => {
                    final_text = formatted;
                    llm_used = true;
                }
                Err(e) => {
                    log::warn!("LLM formatting failed, using raw ASR text: {e:#}");
                }
            }
        }

        self.overlay.hide();

        // Deliver output (unless already incrementally typed)
        if !active.streaming_direct_typed {
            let text_out = final_text.clone();
            let mode = cfg.output_mode;
            let nl = cfg.asr.insert_newline;
            tokio::task::spawn_blocking(move || output::deliver_text(&text_out, mode, nl))
                .await
                .map_err(|e| anyhow!("output join error: {e}"))??;
        } else if cfg.asr.insert_newline {
            let _ = output::send_unicode_text("\n");
        }

        let entry = HistoryEntry {
            id: history::new_entry_id(),
            timestamp: Utc::now().to_rfc3339(),
            raw_text: raw_trimmed,
            final_text: final_text.clone(),
            model_id: cfg.asr.model_id.clone(),
            llm_used,
            duration_ms: pipeline_start.elapsed().as_millis() as u64,
            streaming: active.streaming_used,
        };

        if let Err(e) = history::append_entry(&entry) {
            log::warn!("Failed to append history: {e}");
        }

        let _ = app.emit("hush://transcription-complete", &entry);
        self.set_state(&app, RecordingState::Idle, "完了".to_string());
        Ok(())
    }

    fn set_state(&self, app: &AppHandle, state: RecordingState, message: String) {
        if let Ok(mut g) = self.state.lock() {
            *g = state;
        }
        self.emit_status(app, state, message);
    }

    fn emit_status(&self, app: &AppHandle, state: RecordingState, message: String) {
        let _ = app.emit("hush://status", StatusEvent { state, message });
    }
}
