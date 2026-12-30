# HushWhisper v2

Windows 11 向け超軽量ローカル日本語音声入力アプリ。グローバルショートカットで任意のアプリに日本語音声入力できます。

![HushWhisper 音声認識設定画面](docs/images/screenshot-speech.png)

## v2 の特徴（2026 スタック刷新）

- **Whisper / CUDA 依存を廃止し `sherpa-onnx` に一本化**: GPU・CUDA・追加ランタイム不要。int8 量子化モデル + 内蔵 Silero VAD による高速 CPU 推論
- **極小の配布サイズ＆省メモリ常駐**:
  - Rust + Tauri 2 単一ネイティブバイナリ（NSIS インストーラ 約 7.3 MB / ポータブル EXE 単体動作）
  - **設定ウィンドウはオンデマンド生成・閉じたら破棄（Destroy）** → トレイ待機中の WebView2 プロセスは 0 個
  - **アイドル時モデル自動アンロード（TTL）**＋**録音開始と並列プリロード** → トレイ待機時の本体常駐メモリを約 10〜20 MB 水準に抑制
- **一括変換 ＋ ストリーミング入力の両対応**:
  - 既定は高精度な「録音終了後に一括変換＆貼り付け」
  - 話しながら文字が見える**純 Win32 フローティング字幕オーバーレイ**（WebView2 不使用・フォーカス非奪取・ドラッグ移動＆位置保存対応）＋ 実験的な逐次直接入力モードを搭載
- **ローカル LLM 文章整形**: Ollama / LM Studio 等の OpenAI 互換 API に対応（標準・議事録・メモ・チャット・カスタムの各種プロンプト対応）
- **システム統合**: Win32 `RegisterHotKey` / Clipboard 復元付き直接入力 (`Shift+Insert`) / システムトレイ常駐 / Windows 自動起動 / 履歴保存

## 動作要件

- **OS**: Windows 11 (x64)
- **追加ランタイム不要**: `sherpa-onnx` / ONNX Runtime を静的リンク済み、UI は Windows 11 標準 WebView2 を利用するため、.NET / CUDA / Visual C++ ランタイムの別途インストールは不要です
- **GPU 不要**: CPU のみで高速動作します

## インストール

[GitHub Releases](https://github.com/hushin/hush-whisper/releases) からお好みの配布形式をダウンロードしてください。

- **インストーラ版（推奨）**: `HushWhisper_<version>_x64-setup.exe` を実行してインストール
- **ポータブル版**: `hush-whisper_<version>_x64-portable.zip` を任意のフォルダに展開し、`hush-whisper.exe` を実行

## 使い方

1. アプリを起動するとシステムトレイに常駐します（モデル未導入の初回起動時は設定画面が自動で開きます）
2. 「音声認識」タブでモデルを選択し、**ダウンロード**をクリック（既定推奨: `Parakeet TDT-CTC 0.6B JA (int8)`、Silero VAD も自動取得）
3. 任意のアプリ上でグローバルショートカット（既定: `Ctrl+Space`）を押して録音開始
4. もう一度押して録音停止すると、認識結果がカーソル位置に自動貼り付けされます
5. 設定を変更したいときはシステムトレイのアイコンをクリック（ウィンドウを閉じると WebView2 が破棄され、省メモリ待機に戻ります）

## スクリーンショット

<details>
<summary>他の設定画面を見る（入力・出力 / 一般・省メモリ / LLM 整形）</summary>

### ショートカット・出力設定

![ショートカット・出力設定](docs/images/screenshot-shortcut.png)

### 一般・省メモリ設計

![一般・省メモリ設計](docs/images/screenshot-general.png)

### LLM 文章整形

![LLM 文章整形](docs/images/screenshot-llm.png)

</details>

## 対応モデル（自動ダウンロード）

すべて `k2-fsa/sherpa-onnx` 公式リリース（`asr-models`）からアプリ内で初回ダウンロードできます。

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
- **ASR / VAD / Resampler**: `sherpa-onnx` 2.x（`OfflineRecognizer` / `OnlineRecognizer` / `VoiceActivityDetector` / `LinearResampler`、静的リンク）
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

v1（`%APPDATA%\voice-input\`）とは独立したフォルダに保存されます。

- 設定: `%APPDATA%\hush-whisper\config.json`
- モデル: `%APPDATA%\hush-whisper\models\`
- 履歴: `%APPDATA%\hush-whisper\logs\history.jsonl`

## License

[MIT](LICENSE)
