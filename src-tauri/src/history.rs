use crate::config::logs_dir;
use anyhow::{Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

const MAX_HISTORY_ENTRIES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp: String,
    pub raw_text: String,
    pub final_text: String,
    pub model_id: String,
    pub llm_used: bool,
    pub duration_ms: u64,
    pub streaming: bool,
}

fn history_file_path() -> PathBuf {
    logs_dir().join("history.jsonl")
}

pub fn append_entry(entry: &HistoryEntry) -> Result<()> {
    let dir = logs_dir();
    fs::create_dir_all(&dir).context("failed to create logs dir")?;
    let path = history_file_path();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .context("failed to open history file")?;
    let line = serde_json::to_string(entry)?;
    writeln!(file, "{line}")?;
    Ok(())
}

pub fn load_recent(limit: usize) -> Vec<HistoryEntry> {
    let path = history_file_path();
    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut entries: Vec<HistoryEntry> = reader
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<HistoryEntry>(&line).ok())
        .collect();

    entries.reverse();
    entries.truncate(limit.min(MAX_HISTORY_ENTRIES));
    entries
}

pub fn clear_history() -> Result<()> {
    let path = history_file_path();
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn new_entry_id() -> String {
    format!("{}", Utc::now().timestamp_nanos_opt().unwrap_or(0))
}
