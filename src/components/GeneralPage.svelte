<script lang="ts">
  import { api } from "../lib/api";
  import type { AppConfig, RuntimeSnapshot } from "../lib/types";

  let {
    config,
    runtime,
    onSave,
    onRefresh,
    onToast,
  }: {
    config: AppConfig;
    runtime: RuntimeSnapshot;
    onSave: (next: AppConfig) => Promise<void>;
    onRefresh: () => Promise<void>;
    onToast: (msg: string, tone?: "ok" | "error") => void;
  } = $props();

  async function handleUnload() {
    const unloaded = await api.unloadModel();
    await onRefresh();
    onToast(unloaded ? "モデルを解放しました" : "読み込み済みのモデルはありません");
  }
</script>

<div class="mx-auto max-w-3xl space-y-6">
  <header>
    <h1 class="text-xl font-semibold tracking-tight">一般・省メモリ設計</h1>
    <p class="mt-1 text-xs text-muted">
      常駐時のメモリ消費を最小限に抑えるためのライフサイクル設定とシステム統合です。
    </p>
  </header>

  <!-- Live Memory Monitor -->
  <section class="rounded-xl border border-border bg-panel/60 p-4">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div>
        <div class="text-sm font-medium">現在のプロセスメモリ使用量（Rust コア）</div>
        <div class="mt-1 flex items-baseline gap-4 font-mono">
          <div>
            <span class="text-2xl font-semibold text-ink">
              {runtime.memory.workingSetMb.toFixed(1)}
            </span>
            <span class="ml-1 text-xs text-muted">MB (Working Set)</span>
          </div>
          <div class="text-xs text-muted">
            Private: {runtime.memory.privateMb.toFixed(1)} MB
          </div>
        </div>
        <p class="mt-2 text-[11px] leading-relaxed text-muted">
          この設定ウィンドウを閉じると WebView2 プロセスは完全に破棄されます。さらにアイドル自動解放を有効にすると、トレイ待機時の常駐メモリは最小水準（約 10〜20 MB）まで低下します。
        </p>
      </div>

      {#if runtime.loadedModelId}
        <button
          type="button"
          onclick={handleUnload}
          class="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs hover:bg-panel-hover"
        >
          今すぐモデルを解放
        </button>
      {/if}
    </div>
  </section>

  <!-- Lifecycle & OS Settings -->
  <section class="divide-y divide-border rounded-xl border border-border bg-panel/60">
    <div class="flex items-center justify-between p-4">
      <div>
        <div class="text-sm font-medium">アイドル時モデル自動解放 (TTL)</div>
        <div class="mt-0.5 text-xs text-muted">
          最後の音声入力から指定分数が経過するとモデルを自動アンロードし、次回録音時に並列ロードします
        </div>
      </div>
      <select
        value={config.asr.idleUnloadMinutes}
        onchange={(e) =>
          onSave({
            ...config,
            asr: { ...config.asr, idleUnloadMinutes: Number(e.currentTarget.value) },
          })}
        class="rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs text-ink"
      >
        <option value={0}>無効（常にメモリ保持）</option>
        <option value={2}>2 分</option>
        <option value={5}>5 分（推奨）</option>
        <option value={10}>10 分</option>
        <option value={30}>30 分</option>
      </select>
    </div>

    <div class="flex items-center justify-between p-4">
      <div>
        <div class="text-sm font-medium">Windows 起動時に自動起動</div>
        <div class="mt-0.5 text-xs text-muted">
          ログオン時にシステムトレイへ常駐起動します（ウィンドウは開きません）
        </div>
      </div>
      <input
        type="checkbox"
        checked={config.general.autostart}
        onchange={(e) =>
          onSave({
            ...config,
            general: { ...config.general, autostart: e.currentTarget.checked },
          })}
        class="h-4 w-4 accent-accent"
      />
    </div>

    <div class="flex items-center justify-between p-4">
      <div class="min-w-0 pr-4">
        <div class="text-sm font-medium">データ・モデル保存フォルダ</div>
        <div class="mt-0.5 truncate font-mono text-[11px] text-muted">{runtime.dataDir}</div>
      </div>
      <button
        type="button"
        onclick={() => api.openDataFolder()}
        class="shrink-0 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs hover:bg-panel-hover"
      >
        フォルダを開く
      </button>
    </div>
  </section>
</div>
