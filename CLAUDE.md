# HushWhisper v2

Windows 11 向け超軽量ローカル日本語音声入力アプリ。グローバルショートカットで任意のアプリに日本語音声入力。

## Tech Stack

- **App Framework**: Rust (Edition 2024) + Tauri 2 (Windows 11 内蔵 WebView2、設定ウィンドウは閉じたら Destroy)
- **Frontend**: Svelte 5 + TypeScript + Tailwind CSS v4 + Vite (pnpm)
- **Speech Recognition / VAD / Resampling**: `sherpa-onnx` 2.x (公式 Rust クレート、静的リンク、CUDA 不要・CPU 推論)
  - Offline: Parakeet TDT-CTC 0.6B JA (既定) / ReazonSpeech Zipformer / Qwen3-ASR 0.6B / SenseVoice Small / Moonshine Base JA
  - Streaming: Nemotron 3.5 Streaming 0.6B / Streaming Zipformer (+ Offline モデルの VAD 疑似ストリーミング)
  - VAD: `silero_vad.onnx` (`VoiceActivityDetector`)
- **Audio**: `cpal` (WASAPI) + `sherpa_onnx::LinearResampler` (16kHz mono f32)
- **Win32 Integration**: `windows` crate (`RegisterHotKey`, Clipboard, `SendInput` Shift+Insert / Unicode, レジストリ自動起動, `GetProcessMemoryInfo`, 純 Win32 フローティング字幕オーバーレイ)
- **LLM**: `reqwest` (Ollama / OpenAI 互換 API)

## Project Structure

```
src/                         # Svelte 5 設定画面 (オンデマンド起動・閉鎖時破棄)
  lib/                       # Tauri IPC ラッパー・型定義
  components/                # 各設定ページ
src-tauri/
  src/
    lib.rs                   # Tauri 2 セットアップ・トレイ・IPC・TTL 監視
    config.rs                # v2 設定 (%APPDATA%/hush-whisper/config.json)
    models.rs                # sherpa-onnx モデルカタログ・ファイル解決
    downloader.rs            # ストリーミング DL + tar.bz2 展開 (ZipSlip 対策済)
    audio.rs                 # cpal WASAPI 録音 + 16kHz リサンプリング + チャンク配信
    asr.rs                   # sherpa-onnx 統合エンジン (Offline / Online / VAD / TTL 解放)
    coordinator.rs           # 録音→認識→LLM→出力→履歴パイプライン
    llm.rs                   # Ollama / OpenAI 互換 API クライアント
    history.rs               # JSONL 履歴保存
    win32/                   # hotkey, output, startup, memory, overlay
docs/                        # 技術スタック・設計資料
```

## Commands

```powershell
# フロントエンド検証・ビルド
pnpm check
pnpm build

# Rust チェック・テスト
cargo test --manifest-path src-tauri/Cargo.toml

# 開発実行 / リリースビルド
pnpm tauri dev
pnpm tauri build
```

## Key Design Principles

- **Zero-WebView2 Idle**: `tauri.conf.json` の `windows` は空配列。トレイ常駐時は WebView2 プロセスを持たず、設定画面を開いた時だけ生成し閉じたら破棄する。
- **TTL Model Auto-Unload**: 既定 5 分アイドルで ASR モデルを自動解放し、次回録音開始と並列でバックグラウンドプリロードする。
- **Pure Win32 Overlay**: 録音・ストリーミング字幕表示に WebView2 を使わず、純 Win32 Layered Window でフォーカスを奪わず描画する。
- **Data Directory**: `%APPDATA%\hush-whisper\`（v1 の `%APPDATA%\voice-input\` とは独立）
