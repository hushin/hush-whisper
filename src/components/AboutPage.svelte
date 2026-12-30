<script lang="ts">
  import { api } from "../lib/api";
  import type { RuntimeSnapshot } from "../lib/types";

  let { runtime }: { runtime: RuntimeSnapshot } = $props();
</script>

<div class="mx-auto max-w-3xl space-y-6">
  <header>
    <h1 class="text-xl font-semibold tracking-tight">HushWhisper v2.0</h1>
    <p class="mt-1 text-xs text-muted">
      Windows 11 向け超軽量ローカル日本語音声入力アプリ
    </p>
  </header>

  <section class="rounded-xl border border-border bg-panel/60 p-4 text-xs leading-relaxed">
    <h2 class="mb-2.5 text-sm font-semibold">2026 アーキテクチャ</h2>
    <dl class="grid grid-cols-1 gap-2 sm:grid-cols-2">
      <div class="rounded-lg bg-surface p-3">
        <dt class="text-muted">コア / OS 統合</dt>
        <dd class="mt-0.5 font-medium text-ink">Rust (Edition 2024) + Tauri 2 + Win32 API</dd>
      </div>
      <div class="rounded-lg bg-surface p-3">
        <dt class="text-muted">音声認識 / VAD</dt>
        <dd class="mt-0.5 font-medium text-ink">sherpa-onnx 2.x (Offline / Streaming / Silero VAD)</dd>
      </div>
      <div class="rounded-lg bg-surface p-3">
        <dt class="text-muted">設定画面</dt>
        <dd class="mt-0.5 font-medium text-ink">Svelte 5 + Tailwind CSS v4 (オンデマンド破棄型)</dd>
      </div>
      <div class="rounded-lg bg-surface p-3">
        <dt class="text-muted">リアルタイム字幕</dt>
        <dd class="mt-0.5 font-medium text-ink">純 Win32 Layered Overlay (WebView2 非依存)</dd>
      </div>
    </dl>
  </section>

  <section class="flex items-center justify-between rounded-xl border border-border bg-panel/60 p-4 text-xs">
    <div>
      <div class="font-medium text-ink">ローカルデータ保存先</div>
      <div class="mt-0.5 font-mono text-[11px] text-muted">{runtime.dataDir}</div>
    </div>
    <button
      type="button"
      onclick={() => api.openDataFolder()}
      class="rounded-lg border border-border bg-surface px-3 py-1.5 hover:bg-panel-hover"
    >
      エクスプローラーで開く
    </button>
  </section>
</div>
