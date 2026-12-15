use crate::audio::TARGET_SAMPLE_RATE;
use crate::config::AsrConfig;
use crate::models::{
    find_model, resolve_model_files, vad_model_path, ModelKind, ResolvedModelFiles,
};
use anyhow::{anyhow, Result};
use sherpa_onnx::{
    OfflineQwen3ASRModelConfig, OfflineRecognizer, OfflineRecognizerConfig,
    OfflineSenseVoiceModelConfig, OfflineTransducerModelConfig, OnlineRecognizer,
    OnlineRecognizerConfig, SileroVadModelConfig, VadModelConfig, VoiceActivityDetector,
};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub enum LoadedEngine {
    Offline {
        model_id: String,
        kind: ModelKind,
        recognizer: OfflineRecognizer,
    },
    Online {
        model_id: String,
        recognizer: OnlineRecognizer,
    },
}

impl LoadedEngine {
    pub fn model_id(&self) -> &str {
        match self {
            LoadedEngine::Offline { model_id, .. } | LoadedEngine::Online { model_id, .. } => {
                model_id
            }
        }
    }
}

struct EngineSlot {
    engine: Option<LoadedEngine>,
    hotwords_key: String,
    threads_key: i32,
    last_used: Instant,
}

pub struct AsrManager {
    slot: Mutex<EngineSlot>,
}

impl AsrManager {
    pub fn new() -> Self {
        Self {
            slot: Mutex::new(EngineSlot {
                engine: None,
                hotwords_key: String::new(),
                threads_key: 0,
                last_used: Instant::now(),
            }),
        }
    }

    pub fn loaded_model_id(&self) -> Option<String> {
        self.slot
            .lock()
            .ok()
            .and_then(|g| g.engine.as_ref().map(|e| e.model_id().to_string()))
    }

    pub fn is_loaded(&self, model_id: &str) -> bool {
        self.loaded_model_id().as_deref() == Some(model_id)
    }

    pub fn unload(&self) -> bool {
        if let Ok(mut guard) = self.slot.lock() {
            let had = guard.engine.is_some();
            guard.engine = None;
            return had;
        }
        false
    }

    /// Unloads the recognizer if idle longer than `ttl_minutes` (0 disables auto-unload).
    pub fn unload_if_idle(&self, ttl_minutes: u32) -> bool {
        if ttl_minutes == 0 {
            return false;
        }
        if let Ok(mut guard) = self.slot.lock() {
            if guard.engine.is_some()
                && guard.last_used.elapsed() >= Duration::from_secs(ttl_minutes as u64 * 60)
            {
                log::info!(
                    "Auto-unloading ASR model '{}' after {}m idle",
                    guard.engine.as_ref().unwrap().model_id(),
                    ttl_minutes
                );
                guard.engine = None;
                return true;
            }
        }
        false
    }

    pub fn touch(&self) {
        if let Ok(mut guard) = self.slot.lock() {
            guard.last_used = Instant::now();
        }
    }

    /// Ensures the configured model is loaded into memory. Safe to run on a blocking worker thread.
    pub fn ensure_loaded(&self, cfg: &AsrConfig) -> Result<()> {
        let threads = resolve_threads(cfg.num_threads);
        {
            let mut guard = self
                .slot
                .lock()
                .map_err(|_| anyhow!("ASR state lock poisoned"))?;
            if let Some(ref eng) = guard.engine {
                if eng.model_id() == cfg.model_id
                    && guard.hotwords_key == cfg.hotwords
                    && guard.threads_key == threads
                {
                    guard.last_used = Instant::now();
                    return Ok(());
                }
            }
        }

        let spec = find_model(&cfg.model_id)
            .ok_or_else(|| anyhow!("不明なモデル ID です: {}", cfg.model_id))?;
        let files = resolve_model_files(spec).ok_or_else(|| {
            anyhow!(
                "モデル「{}」が未ダウンロードです。設定画面からダウンロードしてください。",
                spec.display_name
            )
        })?;

        let started = Instant::now();
        let new_engine = build_engine(spec.id, spec.kind, &files, threads, &cfg.hotwords)?;
        log::info!(
            "Loaded sherpa-onnx model '{}' in {:.2}s (threads={})",
            spec.id,
            started.elapsed().as_secs_f32(),
            threads
        );

        let mut guard = self
            .slot
            .lock()
            .map_err(|_| anyhow!("ASR state lock poisoned"))?;
        guard.engine = Some(new_engine);
        guard.hotwords_key = cfg.hotwords.clone();
        guard.threads_key = threads;
        guard.last_used = Instant::now();
        Ok(())
    }

    /// Runs batch transcription on 16kHz mono f32 samples (with optional Silero VAD trimming).
    pub fn transcribe_batch(&self, cfg: &AsrConfig, samples_16k: &[f32]) -> Result<String> {
        if samples_16k.is_empty() {
            return Ok(String::new());
        }

        self.ensure_loaded(cfg)?;

        let processed_audio = if cfg.vad_enabled {
            let vad_path = vad_model_path();
            if vad_path.is_file() {
                match filter_speech_with_vad(&vad_path, samples_16k) {
                    Ok(filtered) => filtered,
                    Err(e) => {
                        log::warn!("Silero VAD failed, falling back to raw audio: {e}");
                        samples_16k.to_vec()
                    }
                }
            } else {
                samples_16k.to_vec()
            }
        } else {
            samples_16k.to_vec()
        };

        if processed_audio.len() < 1600 {
            return Ok(String::new());
        }

        let mut guard = self
            .slot
            .lock()
            .map_err(|_| anyhow!("ASR state lock poisoned"))?;
        guard.last_used = Instant::now();

        let engine = guard
            .engine
            .as_ref()
            .ok_or_else(|| anyhow!("ASR モデルがロードされていません"))?;

        let raw = match engine {
            LoadedEngine::Offline {
                kind, recognizer, ..
            } => {
                let stream = recognizer.create_stream();
                stream.accept_waveform(TARGET_SAMPLE_RATE, &processed_audio);
                recognizer.decode(&stream);
                let text = stream.get_result().map(|r| r.text).unwrap_or_default();
                clean_transcript(*kind, &text)
            }
            LoadedEngine::Online { recognizer, .. } => {
                let stream = recognizer.create_stream();
                for chunk in processed_audio.chunks(3200) {
                    stream.accept_waveform(TARGET_SAMPLE_RATE, chunk);
                    while recognizer.is_ready(&stream) {
                        recognizer.decode(&stream);
                    }
                }
                let tail = vec![0.0f32; (TARGET_SAMPLE_RATE as usize) / 3];
                stream.accept_waveform(TARGET_SAMPLE_RATE, &tail);
                stream.input_finished();
                while recognizer.is_ready(&stream) {
                    recognizer.decode(&stream);
                }
                recognizer
                    .get_result(&stream)
                    .map(|r| r.text.trim().to_string())
                    .unwrap_or_default()
            }
        };

        Ok(raw)
    }

    /// Executes a live streaming session consuming 16kHz chunks until the channel disconnects.
    /// Supports both native OnlineRecognizer models AND VAD-driven simulated streaming on fast Offline models!
    /// Returns the combined finalized transcript.
    pub fn run_streaming_session<F>(
        &self,
        cfg: &AsrConfig,
        chunk_rx: std::sync::mpsc::Receiver<Vec<f32>>,
        mut on_update: F,
    ) -> Result<String>
    where
        F: FnMut(&str, Option<&str>),
    {
        self.ensure_loaded(cfg)?;

        let mut guard = self
            .slot
            .lock()
            .map_err(|_| anyhow!("ASR state lock poisoned"))?;
        guard.last_used = Instant::now();

        let engine = guard
            .engine
            .as_ref()
            .ok_or_else(|| anyhow!("ASR モデルがロードされていません"))?;

        let result = match engine {
            LoadedEngine::Online { recognizer, .. } => {
                run_native_streaming(recognizer, chunk_rx, &mut on_update)
            }
            LoadedEngine::Offline {
                kind, recognizer, ..
            } => run_simulated_streaming(*kind, recognizer, chunk_rx, &mut on_update),
        };

        guard.last_used = Instant::now();
        result
    }
}

fn run_native_streaming<F>(
    recognizer: &OnlineRecognizer,
    chunk_rx: std::sync::mpsc::Receiver<Vec<f32>>,
    on_update: &mut F,
) -> Result<String>
where
    F: FnMut(&str, Option<&str>),
{
    let stream = recognizer.create_stream();
    let mut committed = String::new();
    let mut last_partial = String::new();

    while let Ok(chunk) = chunk_rx.recv() {
        stream.accept_waveform(TARGET_SAMPLE_RATE, &chunk);
        while recognizer.is_ready(&stream) {
            recognizer.decode(&stream);
        }

        let current = recognizer
            .get_result(&stream)
            .map(|r| r.text.trim().to_string())
            .unwrap_or_default();

        if recognizer.is_endpoint(&stream) {
            if !current.is_empty() {
                committed.push_str(&current);
                on_update(&committed, Some(&current));
            }
            recognizer.reset(&stream);
            last_partial.clear();
        } else if current != last_partial {
            last_partial = current.clone();
            let combined = format!("{committed}{current}");
            on_update(&combined, None);
        }
    }

    // Flush tail padding on recording stop
    let tail = vec![0.0f32; (TARGET_SAMPLE_RATE as usize) / 3];
    stream.accept_waveform(TARGET_SAMPLE_RATE, &tail);
    stream.input_finished();
    while recognizer.is_ready(&stream) {
        recognizer.decode(&stream);
    }
    if let Some(final_seg) = recognizer.get_result(&stream) {
        let seg = final_seg.text.trim();
        if !seg.is_empty() {
            committed.push_str(seg);
            on_update(&committed, Some(seg));
        }
    }

    Ok(committed.trim().to_string())
}

fn run_simulated_streaming<F>(
    kind: ModelKind,
    recognizer: &OfflineRecognizer,
    chunk_rx: std::sync::mpsc::Receiver<Vec<f32>>,
    on_update: &mut F,
) -> Result<String>
where
    F: FnMut(&str, Option<&str>),
{
    let vad_path = vad_model_path();
    let vad = if vad_path.is_file() {
        create_vad(&vad_path, 0.35, 0.35, 0.25, 12.0).ok()
    } else {
        None
    };

    const WINDOW_SIZE: usize = 512;
    let mut buffer = Vec::<f32>::new();
    let mut offset = 0usize;
    let mut speech_started = false;
    let mut last_interim = Instant::now();
    let mut committed = String::new();

    while let Ok(chunk) = chunk_rx.recv() {
        buffer.extend_from_slice(&chunk);

        if let Some(ref vad) = vad {
            while offset + WINDOW_SIZE <= buffer.len() {
                vad.accept_waveform(&buffer[offset..offset + WINDOW_SIZE]);
                if !speech_started && vad.detected() {
                    speech_started = true;
                    last_interim = Instant::now();
                }
                offset += WINDOW_SIZE;
            }

            if !speech_started && buffer.len() > 12 * WINDOW_SIZE {
                let trim = buffer.len() - 12 * WINDOW_SIZE;
                offset = offset.saturating_sub(trim);
                buffer.drain(..trim);
            }

            // Interim decode roughly every 400ms while speaking
            if speech_started && last_interim.elapsed() >= Duration::from_millis(400) {
                if buffer.len() >= 3200 {
                    let stream = recognizer.create_stream();
                    stream.accept_waveform(TARGET_SAMPLE_RATE, &buffer);
                    recognizer.decode(&stream);
                    if let Some(res) = stream.get_result() {
                        let partial = clean_transcript(kind, &res.text);
                        if !partial.is_empty() {
                            let combined = format!("{committed}{partial}");
                            on_update(&combined, None);
                        }
                    }
                }
                last_interim = Instant::now();
            }

            // Finalize completed VAD segments
            while let Some(seg) = vad.front() {
                let samples = seg.samples().to_vec();
                vad.pop();
                if samples.len() >= 1600 {
                    let stream = recognizer.create_stream();
                    stream.accept_waveform(TARGET_SAMPLE_RATE, &samples);
                    recognizer.decode(&stream);
                    if let Some(res) = stream.get_result() {
                        let seg_text = clean_transcript(kind, &res.text);
                        if !seg_text.is_empty() {
                            committed.push_str(&seg_text);
                            on_update(&committed, Some(&seg_text));
                        }
                    }
                }
                buffer.clear();
                offset = 0;
                speech_started = false;
            }
        } else if last_interim.elapsed() >= Duration::from_millis(600) && buffer.len() >= 4800 {
            // Fallback without VAD: decode sliding buffer for preview
            let stream = recognizer.create_stream();
            stream.accept_waveform(TARGET_SAMPLE_RATE, &buffer);
            recognizer.decode(&stream);
            if let Some(res) = stream.get_result() {
                let partial = clean_transcript(kind, &res.text);
                if !partial.is_empty() {
                    on_update(&partial, None);
                }
            }
            last_interim = Instant::now();
        }
    }

    // Flush remaining audio on stop
    if let Some(ref vad) = vad {
        vad.flush();
        let mut flushed_any = false;
        while let Some(seg) = vad.front() {
            let samples = seg.samples().to_vec();
            vad.pop();
            if samples.len() >= 1600 {
                flushed_any = true;
                let stream = recognizer.create_stream();
                stream.accept_waveform(TARGET_SAMPLE_RATE, &samples);
                recognizer.decode(&stream);
                if let Some(res) = stream.get_result() {
                    let seg_text = clean_transcript(kind, &res.text);
                    if !seg_text.is_empty() {
                        committed.push_str(&seg_text);
                        on_update(&committed, Some(&seg_text));
                    }
                }
            }
        }
        // If user stopped mid-utterance and VAD buffer still holds un-popped speech
        if !flushed_any && speech_started && buffer.len() >= 1600 {
            let stream = recognizer.create_stream();
            stream.accept_waveform(TARGET_SAMPLE_RATE, &buffer);
            recognizer.decode(&stream);
            if let Some(res) = stream.get_result() {
                let seg_text = clean_transcript(kind, &res.text);
                if !seg_text.is_empty() {
                    committed.push_str(&seg_text);
                    on_update(&committed, Some(&seg_text));
                }
            }
        }
    } else if buffer.len() >= 1600 {
        let stream = recognizer.create_stream();
        stream.accept_waveform(TARGET_SAMPLE_RATE, &buffer);
        recognizer.decode(&stream);
        if let Some(res) = stream.get_result() {
            let text = clean_transcript(kind, &res.text);
            if !text.is_empty() {
                committed = text.clone();
                on_update(&committed, Some(&text));
            }
        }
    }

    Ok(committed.trim().to_string())
}

fn build_engine(
    model_id: &str,
    kind: ModelKind,
    files: &ResolvedModelFiles,
    num_threads: i32,
    hotwords: &str,
) -> Result<LoadedEngine> {
    match files {
        ResolvedModelFiles::OfflineNemoCtc { model, tokens } => {
            let mut cfg = OfflineRecognizerConfig::default();
            cfg.model_config.nemo_ctc.model = Some(path_str(model)?);
            cfg.model_config.tokens = Some(path_str(tokens)?);
            cfg.model_config.provider = Some("cpu".to_string());
            cfg.model_config.num_threads = num_threads;
            let recognizer = OfflineRecognizer::create(&cfg)
                .ok_or_else(|| anyhow!("NeMo CTC Recognizer の初期化に失敗しました"))?;
            Ok(LoadedEngine::Offline {
                model_id: model_id.to_string(),
                kind,
                recognizer,
            })
        }
        ResolvedModelFiles::OfflineTransducer {
            encoder,
            decoder,
            joiner,
            tokens,
        } => {
            let mut cfg = OfflineRecognizerConfig::default();
            cfg.model_config.transducer = OfflineTransducerModelConfig {
                encoder: Some(path_str(encoder)?),
                decoder: Some(path_str(decoder)?),
                joiner: Some(path_str(joiner)?),
            };
            cfg.model_config.tokens = Some(path_str(tokens)?);
            cfg.model_config.provider = Some("cpu".to_string());
            cfg.model_config.num_threads = num_threads;
            let recognizer = OfflineRecognizer::create(&cfg)
                .ok_or_else(|| anyhow!("Transducer Recognizer の初期化に失敗しました"))?;
            Ok(LoadedEngine::Offline {
                model_id: model_id.to_string(),
                kind,
                recognizer,
            })
        }
        ResolvedModelFiles::OfflineQwen3Asr {
            conv_frontend,
            encoder,
            decoder,
            tokenizer_dir,
        } => {
            let mut cfg = OfflineRecognizerConfig::default();
            let hw = normalize_hotwords(hotwords);
            cfg.model_config.qwen3_asr = OfflineQwen3ASRModelConfig {
                conv_frontend: Some(path_str(conv_frontend)?),
                encoder: Some(path_str(encoder)?),
                decoder: Some(path_str(decoder)?),
                tokenizer: Some(path_str(tokenizer_dir)?),
                hotwords: if hw.is_empty() { None } else { Some(hw) },
                max_new_tokens: 512,
                ..Default::default()
            };
            cfg.model_config.tokens = Some(String::new());
            cfg.model_config.provider = Some("cpu".to_string());
            cfg.model_config.num_threads = num_threads;
            let recognizer = OfflineRecognizer::create(&cfg)
                .ok_or_else(|| anyhow!("Qwen3-ASR Recognizer の初期化に失敗しました"))?;
            Ok(LoadedEngine::Offline {
                model_id: model_id.to_string(),
                kind,
                recognizer,
            })
        }
        ResolvedModelFiles::OfflineSenseVoice { model, tokens } => {
            let mut cfg = OfflineRecognizerConfig::default();
            cfg.model_config.sense_voice = OfflineSenseVoiceModelConfig {
                model: Some(path_str(model)?),
                language: Some("ja".to_string()),
                use_itn: true,
            };
            cfg.model_config.tokens = Some(path_str(tokens)?);
            cfg.model_config.provider = Some("cpu".to_string());
            cfg.model_config.num_threads = num_threads;
            let recognizer = OfflineRecognizer::create(&cfg)
                .ok_or_else(|| anyhow!("SenseVoice Recognizer の初期化に失敗しました"))?;
            Ok(LoadedEngine::Offline {
                model_id: model_id.to_string(),
                kind,
                recognizer,
            })
        }
        ResolvedModelFiles::OfflineMoonshineV2 {
            encoder,
            merged_decoder,
            tokens,
        } => {
            let mut cfg = OfflineRecognizerConfig::default();
            cfg.model_config.moonshine.encoder = Some(path_str(encoder)?);
            cfg.model_config.moonshine.merged_decoder = Some(path_str(merged_decoder)?);
            cfg.model_config.tokens = Some(path_str(tokens)?);
            cfg.model_config.provider = Some("cpu".to_string());
            cfg.model_config.num_threads = num_threads;
            let recognizer = OfflineRecognizer::create(&cfg)
                .ok_or_else(|| anyhow!("Moonshine Recognizer の初期化に失敗しました"))?;
            Ok(LoadedEngine::Offline {
                model_id: model_id.to_string(),
                kind,
                recognizer,
            })
        }
        ResolvedModelFiles::OnlineTransducer {
            encoder,
            decoder,
            joiner,
            tokens,
        } => {
            let mut cfg = OnlineRecognizerConfig::default();
            cfg.model_config.transducer.encoder = Some(path_str(encoder)?);
            cfg.model_config.transducer.decoder = Some(path_str(decoder)?);
            cfg.model_config.transducer.joiner = Some(path_str(joiner)?);
            cfg.model_config.tokens = Some(path_str(tokens)?);
            cfg.model_config.provider = Some("cpu".to_string());
            cfg.model_config.num_threads = num_threads;
            cfg.enable_endpoint = true;
            cfg.decoding_method = Some("greedy_search".to_string());
            let recognizer = OnlineRecognizer::create(&cfg)
                .ok_or_else(|| anyhow!("Online Streaming Recognizer の初期化に失敗しました"))?;
            Ok(LoadedEngine::Online {
                model_id: model_id.to_string(),
                recognizer,
            })
        }
    }
}

fn create_vad(
    vad_path: &Path,
    threshold: f32,
    min_silence: f32,
    min_speech: f32,
    max_speech: f32,
) -> Result<VoiceActivityDetector> {
    let mut silero = SileroVadModelConfig::default();
    silero.model = Some(path_str(vad_path)?);
    silero.threshold = threshold;
    silero.min_silence_duration = min_silence;
    silero.min_speech_duration = min_speech;
    silero.max_speech_duration = max_speech;
    silero.window_size = 512;

    let vad_cfg = VadModelConfig {
        silero_vad: silero,
        ten_vad: Default::default(),
        sample_rate: TARGET_SAMPLE_RATE,
        num_threads: 1,
        provider: Some("cpu".to_string()),
        debug: false,
    };

    VoiceActivityDetector::create(&vad_cfg, 60.0)
        .ok_or_else(|| anyhow!("Silero VAD の初期化に失敗しました"))
}

fn filter_speech_with_vad(vad_path: &Path, samples: &[f32]) -> Result<Vec<f32>> {
    let vad = create_vad(vad_path, 0.4, 0.3, 0.2, 30.0)?;
    let mut speech = Vec::with_capacity(samples.len());
    const WINDOW: usize = 512;

    for chunk in samples.chunks(WINDOW) {
        if chunk.len() == WINDOW {
            vad.accept_waveform(chunk);
        } else {
            let mut padded = vec![0.0f32; WINDOW];
            padded[..chunk.len()].copy_from_slice(chunk);
            vad.accept_waveform(&padded);
        }
        while let Some(seg) = vad.front() {
            speech.extend_from_slice(seg.samples());
            vad.pop();
        }
    }

    vad.flush();
    while let Some(seg) = vad.front() {
        speech.extend_from_slice(seg.samples());
        vad.pop();
    }

    Ok(speech)
}

fn resolve_threads(requested: i32) -> i32 {
    if requested > 0 {
        return requested.clamp(1, 16);
    }
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as i32)
        .unwrap_or(4);
    (cores / 2).clamp(2, 8)
}

fn normalize_hotwords(raw: &str) -> String {
    raw.split([',', '\n', '、'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(",")
}

fn path_str(path: &Path) -> Result<String> {
    path.to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("パスに不正な UTF-8 が含まれています: {}", path.display()))
}

pub fn clean_transcript(kind: ModelKind, raw: &str) -> String {
    let mut text = raw.trim();
    if kind == ModelKind::OfflineQwen3Asr {
        if let Some(idx) = text.rfind("<asr_text>") {
            text = &text[idx + "<asr_text>".len()..];
        }
    }
    if kind == ModelKind::OfflineSenseVoice {
        // Strip leading SenseVoice tags like <|ja|><|NEUTRAL|><|Speech|><|woitn|>
        while let Some(rest) = text.strip_prefix("<|") {
            if let Some(end) = rest.find("|>") {
                text = &rest[end + 2..];
            } else {
                break;
            }
        }
    }
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_qwen3_marker() {
        let out = clean_transcript(
            ModelKind::OfflineQwen3Asr,
            "language Japanese<asr_text>こんにちは世界",
        );
        assert_eq!(out, "こんにちは世界");
    }

    #[test]
    fn cleans_sense_voice_tags() {
        let out = clean_transcript(
            ModelKind::OfflineSenseVoice,
            "<|ja|><|NEUTRAL|><|Speech|>テストです。",
        );
        assert_eq!(out, "テストです。");
    }
}
