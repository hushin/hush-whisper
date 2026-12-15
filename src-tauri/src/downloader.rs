use crate::models::{
    model_download_url, model_install_root, vad_download_url, vad_model_path, ModelSpec,
};
use anyhow::{anyhow, Context, Result};
use bzip2::read::BzDecoder;
use futures_util::StreamExt;
use serde::Serialize;
use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};
use tar::Archive;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub target_id: String,
    pub phase: String, // "downloading" | "extracting" | "done" | "error"
    pub downloaded: u64,
    pub total: u64,
    pub percentage: f64,
}

pub async fn download_model<F>(spec: &ModelSpec, mut on_progress: F) -> Result<PathBuf>
where
    F: FnMut(DownloadProgressEvent) + Send,
{
    let root = model_install_root(spec);
    fs::create_dir_all(&root).context("failed to create model root directory")?;

    let archive_path = root.join(spec.archive_name);
    let url = model_download_url(spec);

    download_file_streaming(&url, &archive_path, spec.id, &mut on_progress).await?;

    on_progress(DownloadProgressEvent {
        target_id: spec.id.to_string(),
        phase: "extracting".to_string(),
        downloaded: 0,
        total: 0,
        percentage: 100.0,
    });

    let archive_clone = archive_path.clone();
    let root_clone = root.clone();
    tokio::task::spawn_blocking(move || extract_tar_bz2(&archive_clone, &root_clone))
        .await
        .context("extract task panicked")??;

    let _ = fs::remove_file(&archive_path);

    on_progress(DownloadProgressEvent {
        target_id: spec.id.to_string(),
        phase: "done".to_string(),
        downloaded: 0,
        total: 0,
        percentage: 100.0,
    });

    Ok(root)
}

pub async fn ensure_vad_model<F>(mut on_progress: F) -> Result<PathBuf>
where
    F: FnMut(DownloadProgressEvent) + Send,
{
    let dest = vad_model_path();
    if dest.is_file() {
        return Ok(dest);
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).context("failed to create vad directory")?;
    }
    let url = vad_download_url();
    download_file_streaming(&url, &dest, "silero-vad", &mut on_progress).await?;
    Ok(dest)
}

pub fn delete_model(spec: &ModelSpec) -> Result<()> {
    let root = model_install_root(spec);
    if root.exists() {
        fs::remove_dir_all(&root).context("failed to remove model directory")?;
    }
    Ok(())
}

async fn download_file_streaming<F>(
    url: &str,
    dest: &Path,
    target_id: &str,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(DownloadProgressEvent),
{
    let client = reqwest::Client::builder()
        .user_agent("HushWhisper/2.0")
        .build()?;

    let resp = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("failed to request {url}"))?;

    if !resp.status().is_success() {
        return Err(anyhow!("HTTP {} while downloading {url}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let tmp_path = dest.with_extension("download.tmp");
    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .context("failed to create temp download file")?;

    let mut downloaded: u64 = 0;
    let mut last_reported: u64 = 0;
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.context("error while reading download stream")?;
        file.write_all(&bytes)
            .await
            .context("failed to write download chunk")?;
        downloaded += bytes.len() as u64;

        // Throttle progress callbacks (~512KB steps)
        if downloaded.saturating_sub(last_reported) >= 512 * 1024 || (total > 0 && downloaded >= total)
        {
            last_reported = downloaded;
            let pct = if total > 0 {
                (downloaded as f64 / total as f64) * 100.0
            } else {
                0.0
            };
            on_progress(DownloadProgressEvent {
                target_id: target_id.to_string(),
                phase: "downloading".to_string(),
                downloaded,
                total,
                percentage: pct,
            });
        }
    }

    file.flush().await?;
    drop(file);

    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&tmp_path, dest).context("failed to finalize downloaded file")?;
    Ok(())
}

fn extract_tar_bz2(archive_path: &Path, dest_dir: &Path) -> Result<()> {
    let file = File::open(archive_path).context("failed to open tar.bz2 archive")?;
    let decoder = BzDecoder::new(file);
    let mut archive = Archive::new(decoder);

    for entry in archive.entries().context("failed to read tar entries")? {
        let mut entry = entry.context("corrupted tar entry")?;
        let rel_path = entry.path().context("invalid entry path")?.into_owned();

        // Guard against ZipSlip / path traversal
        if rel_path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err(anyhow!("unsafe path in archive: {}", rel_path.display()));
        }

        let out_path = dest_dir.join(&rel_path);
        if entry.header().entry_type().is_dir() {
            fs::create_dir_all(&out_path)?;
        } else if entry.header().entry_type().is_file() {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            entry.unpack(&out_path)?;
        }
    }
    Ok(())
}
