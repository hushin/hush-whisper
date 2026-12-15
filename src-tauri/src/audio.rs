use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use sherpa_onnx::LinearResampler;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const TARGET_SAMPLE_RATE: i32 = 16_000;

pub struct AudioRecorder {
    stop_flag: Arc<AtomicBool>,
    buffer: Arc<Mutex<Vec<f32>>>,
    worker: Option<JoinHandle<()>>,
    started_at: Instant,
}

impl AudioRecorder {
    /// Starts capturing mono 16kHz f32 audio from the default Windows WASAPI microphone.
    /// If `chunk_tx` is provided, resampled 16kHz chunks are also streamed live for real-time ASR.
    pub fn start(
        max_duration_secs: u32,
        chunk_tx: Option<mpsc::Sender<Vec<f32>>>,
        on_auto_stop: Option<Box<dyn FnOnce() + Send>>,
    ) -> Result<Self> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let buffer = Arc::new(Mutex::new(Vec::<f32>::with_capacity(
            TARGET_SAMPLE_RATE as usize * 15,
        )));

        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();
        let stop_clone = Arc::clone(&stop_flag);
        let buf_clone = Arc::clone(&buffer);

        let worker = thread::Builder::new()
            .name("hush-audio-capture".to_string())
            .spawn(move || {
                let host = cpal::default_host();
                let device = match host.default_input_device() {
                    Some(d) => d,
                    None => {
                        let _ = ready_tx.send(Err(anyhow!("入力マイクが見つかりません")));
                        return;
                    }
                };

                let supported = match device.default_input_config() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = ready_tx.send(Err(anyhow!("マイク設定の取得に失敗: {e}")));
                        return;
                    }
                };

                let mic_rate = supported.sample_rate().0 as i32;
                let channels = supported.channels() as usize;
                let sample_format = supported.sample_format();
                let config = supported.config();

                let resampler = if mic_rate != TARGET_SAMPLE_RATE {
                    match LinearResampler::create(mic_rate, TARGET_SAMPLE_RATE) {
                        Some(r) => Some(r),
                        None => {
                            let _ = ready_tx
                                .send(Err(anyhow!("リサンプラの初期化に失敗 ({mic_rate}Hz -> 16kHz)")));
                            return;
                        }
                    }
                } else {
                    None
                };

                let (raw_tx, raw_rx) = mpsc::channel::<Vec<f32>>();
                let err_fn = |err| log::error!("Audio capture stream error: {err:?}");

                let stream_res = match sample_format {
                    SampleFormat::F32 => device.build_input_stream(
                        &config,
                        move |data: &[f32], _| {
                            if !data.is_empty() {
                                let mono = mix_to_mono_f32(data, channels);
                                let _ = raw_tx.send(mono);
                            }
                        },
                        err_fn,
                        None,
                    ),
                    SampleFormat::I16 => device.build_input_stream(
                        &config,
                        move |data: &[i16], _| {
                            if !data.is_empty() {
                                let mono = mix_to_mono_i16(data, channels);
                                let _ = raw_tx.send(mono);
                            }
                        },
                        err_fn,
                        None,
                    ),
                    SampleFormat::U16 => device.build_input_stream(
                        &config,
                        move |data: &[u16], _| {
                            if !data.is_empty() {
                                let mono = mix_to_mono_u16(data, channels);
                                let _ = raw_tx.send(mono);
                            }
                        },
                        err_fn,
                        None,
                    ),
                    other => {
                        let _ =
                            ready_tx.send(Err(anyhow!("未対応の音声サンプル形式: {other:?}")));
                        return;
                    }
                };

                let stream = match stream_res {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(anyhow!("マイクストリーム構築に失敗: {e}")));
                        return;
                    }
                };

                if let Err(e) = stream.play() {
                    let _ = ready_tx.send(Err(anyhow!("マイク録音の開始に失敗: {e}")));
                    return;
                }

                let _ = ready_tx.send(Ok(()));

                let max_samples =
                    (max_duration_secs.max(5) as usize) * (TARGET_SAMPLE_RATE as usize);
                let mut total_samples = 0usize;
                let mut auto_stop_cb = on_auto_stop;

                while !stop_clone.load(Ordering::Relaxed) {
                    match raw_rx.recv_timeout(Duration::from_millis(25)) {
                        Ok(mono) => {
                            let pcm16k = if let Some(ref r) = resampler {
                                r.resample(&mono, false)
                            } else {
                                mono
                            };

                            if pcm16k.is_empty() {
                                continue;
                            }

                            total_samples += pcm16k.len();
                            if let Some(ref tx) = chunk_tx {
                                let _ = tx.send(pcm16k.clone());
                            }
                            if let Ok(mut guard) = buf_clone.lock() {
                                guard.extend_from_slice(&pcm16k);
                            }

                            if total_samples >= max_samples {
                                stop_clone.store(true, Ordering::SeqCst);
                                if let Some(cb) = auto_stop_cb.take() {
                                    cb();
                                }
                                break;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }

                // Flush resampler tail
                if let Some(ref r) = resampler {
                    let tail = r.resample(&[], true);
                    if !tail.is_empty() {
                        if let Some(ref tx) = chunk_tx {
                            let _ = tx.send(tail.clone());
                        }
                        if let Ok(mut guard) = buf_clone.lock() {
                            guard.extend_from_slice(&tail);
                        }
                    }
                }

                drop(stream);
            })?;

        ready_rx
            .recv()
            .map_err(|_| anyhow!("録音スレッドの開始に失敗しました"))??;

        Ok(Self {
            stop_flag,
            buffer,
            worker: Some(worker),
            started_at: Instant::now(),
        })
    }

    /// Stops recording and returns the full 16kHz mono f32 audio buffer plus elapsed duration.
    pub fn stop(mut self) -> (Vec<f32>, Duration) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        let samples = self
            .buffer
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default();
        (samples, self.started_at.elapsed())
    }
}

impl Drop for AudioRecorder {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn mix_to_mono_f32(data: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return data.to_vec();
    }
    let inv = 1.0 / channels as f32;
    data.chunks(channels)
        .map(|f| f.iter().copied().sum::<f32>() * inv)
        .collect()
}

fn mix_to_mono_i16(data: &[i16], channels: usize) -> Vec<f32> {
    let scale = 1.0 / (i16::MAX as f32 * channels.max(1) as f32);
    data.chunks(channels.max(1))
        .map(|f| f.iter().map(|&s| s as f32).sum::<f32>() * scale)
        .collect()
}

fn mix_to_mono_u16(data: &[u16], channels: usize) -> Vec<f32> {
    let inv = 1.0 / channels.max(1) as f32;
    data.chunks(channels.max(1))
        .map(|f| {
            f.iter()
                .map(|&s| (s as f32 - 32768.0) / 32768.0)
                .sum::<f32>()
                * inv
        })
        .collect()
}
