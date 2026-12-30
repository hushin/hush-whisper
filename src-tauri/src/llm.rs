use crate::config::{LlmConfig, LlmProvider};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize)]
struct OllamaGenerateRequest<'a> {
    model: &'a str,
    prompt: &'a str,
    stream: bool,
}

#[derive(Deserialize)]
struct OllamaGenerateResponse {
    response: String,
}

#[derive(Serialize)]
struct OpenAiChatRequest<'a> {
    model: &'a str,
    messages: Vec<OpenAiMessage<'a>>,
    temperature: f32,
}

#[derive(Serialize)]
struct OpenAiMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct OpenAiChatResponse {
    choices: Vec<OpenAiChoice>,
}

#[derive(Deserialize)]
struct OpenAiChoice {
    message: OpenAiChoiceMessage,
}

#[derive(Deserialize)]
struct OpenAiChoiceMessage {
    content: String,
}

pub async fn format_text(cfg: &LlmConfig, raw_text: &str) -> Result<String> {
    if !cfg.enabled || raw_text.trim().is_empty() {
        return Ok(raw_text.to_string());
    }

    let prompt = cfg.prompt_template().replace("{input}", raw_text);
    let base = cfg.api_url.trim_end_matches('/');

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;

    let formatted = match cfg.provider {
        LlmProvider::Ollama => {
            let url = format!("{base}/api/generate");
            let body = OllamaGenerateRequest {
                model: &cfg.model_name,
                prompt: &prompt,
                stream: false,
            };
            let resp = client
                .post(&url)
                .json(&body)
                .send()
                .await
                .with_context(|| format!("Ollama request failed ({url})"))?;
            if !resp.status().is_success() {
                return Err(anyhow!("Ollama returned HTTP {}", resp.status()));
            }
            let data: OllamaGenerateResponse = resp.json().await?;
            data.response
        }
        LlmProvider::OpenAiCompat => {
            let url = if base.ends_with("/v1") {
                format!("{base}/chat/completions")
            } else {
                format!("{base}/v1/chat/completions")
            };
            let body = OpenAiChatRequest {
                model: &cfg.model_name,
                messages: vec![OpenAiMessage {
                    role: "user",
                    content: &prompt,
                }],
                temperature: 0.2,
            };
            let mut req = client.post(&url).json(&body);
            if !cfg.api_key.trim().is_empty() {
                req = req.bearer_auth(cfg.api_key.trim());
            }
            let resp = req
                .send()
                .await
                .with_context(|| format!("OpenAI-compat request failed ({url})"))?;
            if !resp.status().is_success() {
                return Err(anyhow!("LLM API returned HTTP {}", resp.status()));
            }
            let data: OpenAiChatResponse = resp.json().await?;
            data.choices
                .into_iter()
                .next()
                .map(|c| c.message.content)
                .unwrap_or_default()
        }
    };

    let cleaned = formatted.trim();
    if cleaned.is_empty() {
        Ok(raw_text.to_string())
    } else {
        Ok(cleaned.to_string())
    }
}

pub async fn test_connection(cfg: &LlmConfig) -> Result<String> {
    let base = cfg.api_url.trim_end_matches('/');
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()?;

    let (url, label) = match cfg.provider {
        LlmProvider::Ollama => (format!("{base}/api/tags"), "Ollama"),
        LlmProvider::OpenAiCompat => {
            let u = if base.ends_with("/v1") {
                format!("{base}/models")
            } else {
                format!("{base}/v1/models")
            };
            (u, "OpenAI互換API")
        }
    };

    let mut req = client.get(&url);
    if matches!(cfg.provider, LlmProvider::OpenAiCompat) && !cfg.api_key.trim().is_empty() {
        req = req.bearer_auth(cfg.api_key.trim());
    }

    let resp = req
        .send()
        .await
        .with_context(|| format!("{label} に接続できませんでした ({url})"))?;

    if resp.status().is_success() {
        Ok(format!("{label} への接続に成功しました"))
    } else {
        Err(anyhow!("{label} から HTTP {} が返されました", resp.status()))
    }
}
