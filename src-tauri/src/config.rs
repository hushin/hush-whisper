use anyhow::{Context, Result};
use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_MODEL_ID: &str = "parakeet-tdt-ctc-0.6b-ja";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub asr: AsrConfig,
    pub shortcut: ShortcutConfig,
    pub output_mode: OutputMode,
    pub llm: LlmConfig,
    pub general: GeneralConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            asr: AsrConfig::default(),
            shortcut: ShortcutConfig::default(),
            output_mode: OutputMode::DirectInput,
            llm: LlmConfig::default(),
            general: GeneralConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AsrConfig {
    pub model_id: String,
    pub vad_enabled: bool,
    pub streaming_enabled: bool,
    pub streaming_mode: StreamingMode,
    /// Unload model after N idle minutes (0 = keep loaded)
    pub idle_unload_minutes: u32,
    /// CPU threads (0 = auto)
    pub num_threads: i32,
    /// Optional comma/newline separated hotwords (used by Qwen3-ASR)
    pub hotwords: String,
    pub max_recording_seconds: u32,
    pub insert_newline: bool,
}

impl Default for AsrConfig {
    fn default() -> Self {
        Self {
            model_id: DEFAULT_MODEL_ID.to_string(),
            vad_enabled: true,
            streaming_enabled: false,
            streaming_mode: StreamingMode::OverlayThenPaste,
            idle_unload_minutes: 5,
            num_threads: 0,
            hotwords: String::new(),
            max_recording_seconds: 300,
            insert_newline: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamingMode {
    /// Show real-time subtitle overlay during recording, then paste final text on stop
    OverlayThenPaste,
    /// Incrementally send finalized segments via SendInput Unicode while speaking
    DirectType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShortcutConfig {
    pub recording_toggle: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            recording_toggle: "Ctrl+Space".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutputMode {
    DirectInput,
    ClipboardOnly,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LlmProvider {
    Ollama,
    OpenAiCompat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PromptPreset {
    Default,
    Meeting,
    Memo,
    Chat,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LlmConfig {
    pub enabled: bool,
    pub provider: LlmProvider,
    pub api_url: String,
    pub api_key: String,
    pub model_name: String,
    pub preset: PromptPreset,
    pub custom_prompt: String,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: LlmProvider::Ollama,
            api_url: "http://localhost:11434".to_string(),
            api_key: String::new(),
            model_name: "gemma3:4b".to_string(),
            preset: PromptPreset::Default,
            custom_prompt: String::new(),
        }
    }
}

impl LlmConfig {
    pub fn prompt_template(&self) -> &str {
        match self.preset {
            PromptPreset::Custom if !self.custom_prompt.trim().is_empty() => &self.custom_prompt,
            preset => preset_prompt(preset),
        }
    }
}

pub fn preset_prompt(preset: PromptPreset) -> &'static str {
    match preset {
        PromptPreset::Default | PromptPreset::Custom => {
            "以下の音声認識結果を自然な日本語に整形してください。\n\
             誤字脱字の修正、句読点の追加、文法の修正を行ってください。\n\
             整形後のテキストのみを出力してください。余計な説明は不要です。\n\n\
             入力: {input}\n\n\
             出力:"
        }
        PromptPreset::Meeting => {
            "以下の音声認識結果を議事録形式で整形してください。\n\
             - 発言内容を箇条書きで整理\n\
             - 重要なポイントや決定事項を明確に\n\
             - 誤字脱字を修正\n\
             整形後のテキストのみを出力してください。\n\n\
             入力: {input}\n\n\
             出力:"
        }
        PromptPreset::Memo => {
            "以下の音声認識結果を簡潔なメモに整形してください。\n\
             - 要点を短くまとめる\n\
             - 不要な言葉を省く\n\
             - 誤字脱字を修正\n\
             整形後のテキストのみを出力してください。\n\n\
             入力: {input}\n\n\
             出力:"
        }
        PromptPreset::Chat => {
            "以下の音声認識結果をカジュアルなチャット文に整形してください。\n\
             - 口語的な表現を維持\n\
             - 適度な句読点を追加\n\
             - 誤字脱字のみ修正\n\
             整形後のテキストのみを出力してください。\n\n\
             入力: {input}\n\n\
             出力:"
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralConfig {
    pub autostart: bool,
    pub show_overlay: bool,
    pub overlay_x: Option<i32>,
    pub overlay_y: Option<i32>,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            autostart: false,
            show_overlay: true,
            overlay_x: None,
            overlay_y: None,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    BaseDirs::new()
        .map(|b| b.config_dir().join("hush-whisper"))
        .unwrap_or_else(|| PathBuf::from(".hush-whisper"))
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn models_dir() -> PathBuf {
    app_data_dir().join("models")
}

pub fn logs_dir() -> PathBuf {
    app_data_dir().join("logs")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|e| {
            log::warn!("Failed to parse config ({e}), using defaults");
            AppConfig::default()
        }),
        Err(_) => AppConfig::default(),
    }
}

pub fn save_config(cfg: &AppConfig) -> Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).context("failed to create config directory")?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(cfg)?;
    fs::write(&tmp, json).context("failed to write temp config")?;
    fs::rename(&tmp, &path).context("failed to atomically replace config")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).unwrap();
        let parsed: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.asr.model_id, DEFAULT_MODEL_ID);
        assert_eq!(parsed.asr.idle_unload_minutes, 5);
        assert_eq!(parsed.shortcut.recording_toggle, "Ctrl+Space");
    }
}
