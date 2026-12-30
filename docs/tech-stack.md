# 技術スタック (v2 / 2026)

## フレームワーク・言語

| 領域 | 選定 | 理由 |
| --- | --- | --- |
| Core / Backend | Rust (Edition 2024) + Tauri 2 | 単一ネイティブバイナリ、最小配布サイズ、低常駐メモリ |
| Frontend (設定画面) | Svelte 5 + TypeScript + Tailwind CSS v4 + Vite | 高速・軽量バンドル。Windows 11 標準 WebView2 を利用 |
| ウィンドウ戦略 | オンデマンド生成・閉鎖時破棄 (Destroy) | トレイ常駐中の WebView2 RAM を 0 MB に維持 |
| OS 統合 | `windows` クレート (Win32 API 直接) | 依存最小化、ホットキー・貼り付け・字幕オーバーレイを直接制御 |

> v1（WinUI 3 + .NET 9 + Whisper.net CUDA）からの刷新理由は、配布サイズ（数百 MB〜）と CUDA/VRAM 負荷、常駐メモリの抜本的な削減。

## 音声処理・ASR

| 領域 | 選定 | 理由 |
| --- | --- | --- |
| ASR / VAD ランタイム | `sherpa-onnx` 2.x (公式 Rust クレート / 静的リンク) | CUDA 不要の高速 CPU 推論。Offline / Streaming / VAD を単一ランタイムに統合 |
| 既定モデル | `parakeet-tdt_ctc-0.6b-ja` (int8, CC-BY-4.0) | 2026 年日本語ローカル ASR で速度×精度のバランス最良、句読点付き |
| 選択可能モデル | ReazonSpeech Zipformer / Qwen3-ASR 0.6B / SenseVoice / Moonshine JA / Nemotron 3.5 Streaming / Streaming Zipformer | 用途（超軽量・専門用語 Hotwords・ネイティブストリーミング）別に切替可能 |
| VAD | Silero VAD (`silero_vad.onnx`, 0.6 MB) | `sherpa-onnx` 内蔵 `VoiceActivityDetector` で無音除去＆疑似ストリーミング |
| Audio Capture | `cpal` (WASAPI) + `sherpa_onnx::LinearResampler` | 低遅延 16kHz モノラル録音、追加リサンプラ依存なし |

## 省メモリライフサイクル

- **アイドル時モデル自動解放 (TTL)**: 既定 5 分間入力がなければ `OfflineRecognizer` / `OnlineRecognizer` を解放。
- **並列プリロード**: ホットキー押下時に録音開始と並行してモデルをロードし、発話終了時の待ち時間を最小化。
- **純 Win32 字幕オーバーレイ**: `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE` で描画。WebView2 を起動せず < 2 MB RAM で動作。

## LLM・システム統合

| 領域 | 選定 | 理由 |
| --- | --- | --- |
| LLM クライアント | `reqwest` (rustls) | Ollama (`/api/generate`) および OpenAI 互換 API (`/v1/chat/completions`) |
| Global Shortcut | Win32 `RegisterHotKey` (専用メッセージウィンドウ) | 動的リバインド対応、確実な OS レベル捕捉 |
| Clipboard / Paste | Win32 Clipboard API + `SendInput` (`Shift+Insert` / `KEYEVENTF_UNICODE`) | 直接入力（クリップボード復元）および実験的ストリーミング逐次入力 |
| Autostart | レジストリ `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` | Windows 標準の自動起動 |
