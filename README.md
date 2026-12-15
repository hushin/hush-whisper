# HushWhisper v2

Windows 11 向け超軽量ローカル日本語音声入力アプリ。グローバルショートカットで任意のアプリに日本語音声入力できます。

## v2 の特徴（2026 スタック刷新）

- **Whisper / CUDA 依存を廃止し `sherpa-onnx` に一本化**: GPU 不要・高速な CPU 推論（int8 量子化モデル + 内蔵 Silero VAD）
- **極小の配布サイズ＆常駐メモリ**:
  - Rust + Tauri 2（Windows 11 内蔵 WebView2 を利用、ブラウザ非同梱）
  - **設定ウィンドウはオンデマンド生成・閉じたら破棄（Destroy）** → トレイ待機中の WebView2 プロセスは 0 個
  - **アイドル時モデル自動アンロード（TTL）**＋**録音開始と並列プリロード** → 待機時の本体常駐メモリを最小限に抑制
- **一括変換 ＋ ストリーミング入力の両対応**:
  - 既定は高精度な「録音終了後に一括変換＆貼り付け」
  - 話しながら文字が見える**純 Win32 フローティング字幕オーバーレイ**（WebView2 不使用・フォーカス非奪取）＋ 実験的な逐次直接入力モードを搭載
- **ローカル LLM 文章整形**: Ollama / LM Studio 等の OpenAI 互換 API に対応（プロンプトプリセット＆カスタム対応）
- **システム統合**: Win32 `RegisterHotKey` / Clipboard + `SendInput` (`Shift+Insert`) / トレイ常駐 / 自動起動 / 履歴保存

## 対応モデル（自動ダウンロード）

すべて `k2-fsa/sherpa-onnx` 公式リリース（`asr-models`）から初回ダウンロードできます。

| モデル | 特徴 | サイズ目安 | ストリーミング |
| :--- | :--- | :--- | :--- |
| **Parakeet TDT-CTC 0.6B JA (int8)** *(推奨)* | 高精度・CPU 爆速・句読点付き・雑音耐性◎ (CC-BY-4.0) | ~467 MB | 疑似対応 (VAD) |
| **ReazonSpeech Zipformer JA (int8)** | 日本語 3.5 万時間コーパス学習・超高速 (Apache-2.0) | ~680 MB | 疑似対応 (VAD) |
| **Qwen3-ASR 0.6B (int8)** | 日英混在・専門用語に強い・Hotwords 対応 (Apache-2.0) | ~838 MB | 一括専用 |
| **SenseVoice Small (int8)** | 超軽量・数十ms 級推論・日英中韓対応 | ~158 MB | 疑似対応 (VAD) |
| **Moonshine Base JA (quantized)** | 最小サイズ（約 100 MB）・LLM 整形前提の超軽量構成向け | ~99 MB | 疑似対応 (VAD) |
| **Nemotron 3.5 Streaming 0.6B (560ms, int8)** | NVIDIA 最新ネイティブストリーミング対応 | ~453 MB | **ネイティブ** |
| **Streaming Zipformer Multilingual** | 軽量ネイティブストリーミング Transducer | ~247 MB | **ネイティブ** |

## 技術スタック

- **Core / OS**: Rust (Edition 2024) + Tauri 2 + `windows` (Win32 API 直接)
- **ASR / VAD / Resampler**: `sherpa-onnx` 2.x（`OfflineRecognizer` / `OnlineRecognizer` / `VoiceActivityDetector` / `LinearResampler`）
- **Audio**: `cpal` (Windows WASAPI)
- **Settings UI**: Svelte 5 + TypeScript + Tailwind CSS v4 + Vite
- **Overlay**: 純 Win32 Layered Window（`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE`）
- **LLM**: `reqwest`（Ollama / OpenAI 互換 API）

詳細は [`docs/tech-stack.md`](docs/tech-stack.md) を参照。

## 開発環境セットアップ

### 必要な環境

- Windows 11 (x64)
- Rust (1.91+ / MSVC ツールチェーン)
- Node.js 22+ & pnpm

### コマンド

```powershell
# 依存関係インストール
pnpm install

# フロントエンド型チェック & ビルド
pnpm check
pnpm build

# 開発起動
pnpm tauri dev

# Rust ユニットテスト
cargo test --manifest-path src-tauri/Cargo.toml

# リリースビルド (NSIS インストーラ / 単体バイナリ)
pnpm tauri build
```

## データ保存先

- 設定: `%APPDATA%\hush-whisper\config.json`
- モデル: `%APPDATA%\hush-whisper\models\`
- 履歴: `%APPDATA%\hush-whisper\logs\history.jsonl`

## License

[MIT](LICENSE)
