use crate::config::models_dir;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const SHERPA_RELEASE_BASE: &str =
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models";

pub const SILERO_VAD_FILENAME: &str = "silero_vad.onnx";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelKind {
    /// Offline NeMo CTC (e.g. parakeet-tdt_ctc-0.6b-ja)
    OfflineNemoCtc,
    /// Offline Transducer (e.g. ReazonSpeech Zipformer)
    OfflineTransducer,
    /// Offline Qwen3-ASR (supports hotwords)
    OfflineQwen3Asr,
    /// Offline SenseVoice (multilingual, non-autoregressive)
    OfflineSenseVoice,
    /// Offline Moonshine v2 (ultra-light edge model)
    OfflineMoonshineV2,
    /// Native Online Streaming Transducer (Nemotron 3.5 / Streaming Zipformer)
    OnlineTransducer,
}

impl ModelKind {
    pub fn is_native_streaming(self) -> bool {
        matches!(self, ModelKind::OnlineTransducer)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub kind: ModelKind,
    pub archive_name: &'static str,
    pub size_mb: u32,
    pub license: &'static str,
    pub recommended: bool,
    pub supports_streaming: bool,
    pub native_streaming: bool,
    pub supports_hotwords: bool,
}

pub static MODEL_CATALOG: &[ModelSpec] = &[
    ModelSpec {
        id: "parakeet-tdt-ctc-0.6b-ja",
        display_name: "Parakeet TDT-CTC 0.6B JA (int8)",
        description: "2026年バランス最強。CPUでも高速・句読点付き・雑音耐性◎。VAD併用で疑似ストリーミングにも対応",
        kind: ModelKind::OfflineNemoCtc,
        archive_name: "sherpa-onnx-nemo-parakeet-tdt_ctc-0.6b-ja-35000-int8.tar.bz2",
        size_mb: 467,
        license: "CC-BY-4.0",
        recommended: true,
        supports_streaming: true,
        native_streaming: false,
        supports_hotwords: false,
    },
    ModelSpec {
        id: "zipformer-ja-reazonspeech",
        display_name: "ReazonSpeech Zipformer JA (int8)",
        description: "日本語3.5万時間コーパス学習の国産軽量モデル。CPU推論が非常に高速でハルシネーション極小",
        kind: ModelKind::OfflineTransducer,
        archive_name: "sherpa-onnx-zipformer-ja-reazonspeech-2024-08-01.tar.bz2",
        size_mb: 680,
        license: "Apache-2.0",
        recommended: false,
        supports_streaming: true,
        native_streaming: false,
        supports_hotwords: false,
    },
    ModelSpec {
        id: "qwen3-asr-0.6b",
        display_name: "Qwen3-ASR 0.6B (int8)",
        description: "読み上げ・日英混在・専門用語に強い多言語モデル。Hotwordsによる単語ブースト対応",
        kind: ModelKind::OfflineQwen3Asr,
        archive_name: "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25.tar.bz2",
        size_mb: 838,
        license: "Apache-2.0",
        recommended: false,
        supports_streaming: false,
        native_streaming: false,
        supports_hotwords: true,
    },
    ModelSpec {
        id: "sense-voice-small-int8",
        display_name: "SenseVoice Small (int8)",
        description: "超軽量・非自己回帰で数十ms級の爆速推論。日英中韓の多言語混在を軽快に処理",
        kind: ModelKind::OfflineSenseVoice,
        archive_name: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2025-09-09.tar.bz2",
        size_mb: 158,
        license: "FunAudioLLM",
        recommended: false,
        supports_streaming: true,
        native_streaming: false,
        supports_hotwords: false,
    },
    ModelSpec {
        id: "moonshine-base-ja",
        display_name: "Moonshine Base JA (quantized)",
        description: "エッジ向け超軽量モデル（約100MB）。最小ストレージ・省メモリ優先＋LLM整形前提に最適",
        kind: ModelKind::OfflineMoonshineV2,
        archive_name: "sherpa-onnx-moonshine-base-ja-quantized-2026-02-27.tar.bz2",
        size_mb: 99,
        license: "MIT / Community",
        recommended: false,
        supports_streaming: true,
        native_streaming: false,
        supports_hotwords: false,
    },
    ModelSpec {
        id: "nemotron-3.5-streaming-0.6b",
        display_name: "Nemotron 3.5 Streaming 0.6B (560ms, int8)",
        description: "NVIDIA最新ネイティブストリーミング対応。低遅延リアルタイム認識を試したい場合に推奨",
        kind: ModelKind::OnlineTransducer,
        archive_name: "sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11.tar.bz2",
        size_mb: 453,
        license: "NVIDIA Open Model",
        recommended: false,
        supports_streaming: true,
        native_streaming: true,
        supports_hotwords: false,
    },
    ModelSpec {
        id: "streaming-zipformer-ja",
        display_name: "Streaming Zipformer Multilingual (JA含む)",
        description: "軽量なネイティブストリーミング Transducer（約250MB）。CPUのみでスムーズに逐次出力",
        kind: ModelKind::OnlineTransducer,
        archive_name: "sherpa-onnx-streaming-zipformer-ar_en_id_ja_ru_th_vi_zh-2025-02-10.tar.bz2",
        size_mb: 247,
        license: "Apache-2.0",
        recommended: false,
        supports_streaming: true,
        native_streaming: true,
        supports_hotwords: false,
    },
];

pub fn find_model(id: &str) -> Option<&'static ModelSpec> {
    MODEL_CATALOG.iter().find(|m| m.id == id)
}

pub fn model_download_url(spec: &ModelSpec) -> String {
    format!("{SHERPA_RELEASE_BASE}/{}", spec.archive_name)
}

pub fn vad_download_url() -> String {
    format!("{SHERPA_RELEASE_BASE}/{SILERO_VAD_FILENAME}")
}

pub fn vad_model_path() -> PathBuf {
    models_dir().join("vad").join(SILERO_VAD_FILENAME)
}

pub fn model_install_root(spec: &ModelSpec) -> PathBuf {
    models_dir().join(spec.id)
}

/// Returns the actual directory containing the extracted model files.
/// sherpa-onnx `.tar.bz2` archives unpack into a single top-level directory.
pub fn resolve_model_content_dir(spec: &ModelSpec) -> Option<PathBuf> {
    let root = model_install_root(spec);
    if !root.is_dir() {
        return None;
    }

    // Check root itself first
    if contains_model_files(&root) {
        return Some(root);
    }

    // Otherwise check immediate subdirectories
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && contains_model_files(&path) {
                return Some(path);
            }
        }
    }

    None
}

fn contains_model_files(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        e.file_name()
            .to_str()
            .is_some_and(|n| n.ends_with(".onnx") || n == "tokens.txt")
    })
}

#[derive(Debug, Clone)]
pub enum ResolvedModelFiles {
    OfflineNemoCtc {
        model: PathBuf,
        tokens: PathBuf,
    },
    OfflineTransducer {
        encoder: PathBuf,
        decoder: PathBuf,
        joiner: PathBuf,
        tokens: PathBuf,
    },
    OfflineQwen3Asr {
        conv_frontend: PathBuf,
        encoder: PathBuf,
        decoder: PathBuf,
        tokenizer_dir: PathBuf,
    },
    OfflineSenseVoice {
        model: PathBuf,
        tokens: PathBuf,
    },
    OfflineMoonshineV2 {
        encoder: PathBuf,
        merged_decoder: PathBuf,
        tokens: PathBuf,
    },
    OnlineTransducer {
        encoder: PathBuf,
        decoder: PathBuf,
        joiner: PathBuf,
        tokens: PathBuf,
    },
}

fn find_onnx_file(dir: &Path, prefix: &str, prefer_int8: bool) -> Option<PathBuf> {
    let entries: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".onnx"))
        })
        .collect();

    if entries.is_empty() {
        return None;
    }

    if prefer_int8 {
        if let Some(int8) = entries.iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.contains(".int8.") || n.contains("quantized"))
        }) {
            return Some(int8.clone());
        }
    }

    // Prefer non-int8 or deterministic shortest name
    let mut sorted = entries;
    sorted.sort();
    sorted.into_iter().next()
}

pub fn resolve_model_files(spec: &ModelSpec) -> Option<ResolvedModelFiles> {
    let dir = resolve_model_content_dir(spec)?;
    let tokens = dir.join("tokens.txt");

    match spec.kind {
        ModelKind::OfflineNemoCtc => {
            let model = find_onnx_file(&dir, "model", true)?;
            tokens.is_file().then_some(ResolvedModelFiles::OfflineNemoCtc { model, tokens })
        }
        ModelKind::OfflineTransducer => {
            let encoder = find_onnx_file(&dir, "encoder", true)?;
            // Transducer decoders are small and often only shipped as fp32 (.onnx)
            let decoder = find_onnx_file(&dir, "decoder", false)?;
            let joiner = find_onnx_file(&dir, "joiner", true)?;
            tokens
                .is_file()
                .then_some(ResolvedModelFiles::OfflineTransducer {
                    encoder,
                    decoder,
                    joiner,
                    tokens,
                })
        }
        ModelKind::OfflineQwen3Asr => {
            let conv_frontend = find_onnx_file(&dir, "conv_frontend", false)?;
            let encoder = find_onnx_file(&dir, "encoder", true)?;
            let decoder = find_onnx_file(&dir, "decoder", true)?;
            let tokenizer_dir = dir.join("tokenizer");
            tokenizer_dir
                .is_dir()
                .then_some(ResolvedModelFiles::OfflineQwen3Asr {
                    conv_frontend,
                    encoder,
                    decoder,
                    tokenizer_dir,
                })
        }
        ModelKind::OfflineSenseVoice => {
            let model = find_onnx_file(&dir, "model", true)?;
            tokens
                .is_file()
                .then_some(ResolvedModelFiles::OfflineSenseVoice { model, tokens })
        }
        ModelKind::OfflineMoonshineV2 => {
            let encoder = find_onnx_file(&dir, "encoder", true)?;
            let merged_decoder = find_onnx_file(&dir, "decoder_model_merged", true)
                .or_else(|| find_onnx_file(&dir, "merged_decoder", true))
                .or_else(|| find_onnx_file(&dir, "decoder", true))?;
            tokens
                .is_file()
                .then_some(ResolvedModelFiles::OfflineMoonshineV2 {
                    encoder,
                    merged_decoder,
                    tokens,
                })
        }
        ModelKind::OnlineTransducer => {
            let encoder = find_onnx_file(&dir, "encoder", true)?;
            let decoder = find_onnx_file(&dir, "decoder", true)
                .or_else(|| find_onnx_file(&dir, "decoder", false))?;
            let joiner = find_onnx_file(&dir, "joiner", true)?;
            tokens
                .is_file()
                .then_some(ResolvedModelFiles::OnlineTransducer {
                    encoder,
                    decoder,
                    joiner,
                    tokens,
                })
        }
    }
}

pub fn is_model_downloaded(spec: &ModelSpec) -> bool {
    resolve_model_files(spec).is_some()
}

pub fn is_vad_downloaded() -> bool {
    vad_model_path().is_file()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatusItem {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub kind: ModelKind,
    pub size_mb: u32,
    pub license: String,
    pub recommended: bool,
    pub supports_streaming: bool,
    pub native_streaming: bool,
    pub supports_hotwords: bool,
    pub downloaded: bool,
    pub loaded: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_default_model() {
        let spec = find_model(crate::config::DEFAULT_MODEL_ID).expect("default model exists");
        assert!(spec.recommended);
        assert_eq!(spec.kind, ModelKind::OfflineNemoCtc);
    }
}
