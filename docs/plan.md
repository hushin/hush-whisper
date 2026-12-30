# HushWhisper 実装計画

## 概要

Windows 11 向け超軽量ローカル日本語音声入力アプリ

### 主要機能

1. グローバルショートカットで任意アプリ上から音声入力
2. ローカル日本語音声認識（`sherpa-onnx` 2.x + Silero VAD、CPU のみ・CUDA 不要）
3. 一括変換 ＋ 純 Win32 フローティング字幕オーバーレイ / ストリーミング入力
4. ローカル LLM による文章整形（Ollama / LM Studio 等の OpenAI 互換 API 対応、プリセット・カスタムプロンプト対応）
5. 省メモリ常駐設計（オンデマンド設定ウィンドウ破棄 ＋ アイドル時モデル自動解放 TTL ＋ 並列プリロード）
6. 完全ローカル処理（クラウド不要）・音声入力履歴のローカル保存
7. `sherpa-onnx` 公式モデルのアプリ内自動ダウンロード

---

## 完了済み

- **Phase 1: MVP** - 詳細は [`docs/done.md`](./done.md) を参照
- **Phase 2: UX 改善** - 詳細は [`docs/done.md`](./done.md) を参照
- **Phase 3: 精度向上・LLM 統合** - 詳細は [`docs/done.md`](./done.md) を参照
- **Phase 4: UX 改善・最適化** - 詳細は [`docs/done.md`](./done.md) を参照
- **Phase 5: WinUI 3 移植** - Tauri (Rust + Svelte) から WinUI 3 + Windows App SDK へ移植。詳細は [`docs/done.md`](./done.md) を参照
- **Phase 6: v2 全面刷新 (Tauri 2 + sherpa-onnx + Svelte 5)** - Whisper / CUDA / .NET 依存を廃止し、超軽量・省メモリ設計へ刷新。詳細は [`docs/done.md`](./done.md) および [`docs/tech-stack.md`](./tech-stack.md) を参照

---

## 参考リソース

- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) - ローカル ASR / VAD 推論エンジン
- [Tauri 2](https://v2.tauri.app/) - Rust ベースのデスクトップアプリフレームワーク
- [Svelte 5](https://svelte.dev/) - 設定画面 UI フレームワーク
- [Ollama](https://ollama.ai/) - ローカル LLM 実行環境
