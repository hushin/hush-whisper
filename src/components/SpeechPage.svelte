<script lang="ts">
  import { api } from "../lib/api";
  import type {
    AppConfig,
    DownloadProgressEvent,
    ModelStatusItem,
    RuntimeSnapshot,
    StreamingMode,
  } from "../lib/types";

  let {
    config,
    models,
    runtime,
    downloadProgress,
    onSave,
    onRefresh,
    onToast,
  }: {
    config: AppConfig;
    models: ModelStatusItem[];
    runtime: RuntimeSnapshot;
    downloadProgress: DownloadProgressEvent | null;
    onSave: (next: AppConfig) => Promise<void>;
    onRefresh: () => Promise<void>;
    onToast: (msg: string, tone?: "ok" | "error") => void;
  } = $props();

  let busyModelId = $state<string | null>(null);
  let hotwordsDraft = $derived(config.asr.hotwords);

  let selectedModel = $derived(models.find((m) => m.id === config.asr.modelId) ?? null);

  async function selectModel(modelId: string) {
    await onSave({
      ...config,
      asr: { ...config.asr, modelId },
    });
  }

  async function handleDownload(model: ModelStatusItem) {
    busyModelId = model.id;
    try {
      await api.downloadModel(model.id);
      await onRefresh();
      onToast(`${model.displayName} のダウンロードが完了しました`);
      if (config.asr.modelId !== model.id) {
        await selectModel(model.id);
      }
    } catch (e) {
      onToast(`ダウンロード失敗: ${e}`, "error");
    } finally {
      busyModelId = null;
    }
  }

  async function handleLoad(model: ModelStatusItem) {
    busyModelId = model.id;
    try {
      await api.loadModel(model.id);
      if (config.asr.modelId !== model.id) {
        await selectModel(model.id);
      } else {
        await onRefresh();
      }
      onToast(`${model.displayName} を読み込みました`);
    } catch (e) {
      onToast(`読み込み失敗: ${e}`, "error");
    } finally {
      busyModelId = null;
    }
  }

  async function handleUnload() {
    await api.unloadModel();
    await onRefresh();
    onToast("モデルをメモリから解放しました");
  }

  async function handleDelete(model: ModelStatusItem) {
    busyModelId = model.id;
    try {
      await api.deleteModel(model.id);
      await onRefresh();
      onToast(`${model.displayName} を削除しました`);
    } catch (e) {
      onToast(`削除失敗: ${e}`, "error");
    } finally {
      busyModelId = null;
    }
  }

  function updateAsr(patch: Partial<AppConfig["asr"]>) {
    void onSave({
      ...config,
      asr: { ...config.asr, ...patch },
    });
  }
</script>

<div class="mx-auto max-w-3xl space-y-6">
  <header class="flex items-start justify-between gap-4">
    <div>
      <h1 class="text-xl font-semibold tracking-tight">音声認識エンジン (sherpa-onnx)</h1>
      <p class="mt-1 text-xs text-muted">
        CUDA 不要・完全ローカル CPU 推論。軽量 int8 モデルと自動メモリ解放で常駐負荷を最小化します。
      </p>
    </div>
    {#if runtime.loadedModelId}
      <button
        type="button"
        onclick={handleUnload}
        class="shrink-0 rounded-lg border border-border bg-panel px-3 py-1.5 text-xs text-muted hover:bg-panel-hover hover:text-ink"
      >
        メモリ解放 (アンロード)
      </button>
    {/if}
  </header>

  <!-- Active Download Bar -->
  {#if downloadProgress}
    <div class="rounded-xl border border-accent/40 bg-accent/10 p-3.5 text-xs">
      <div class="mb-1.5 flex items-center justify-between font-medium">
        <span>
          {downloadProgress.phase === "extracting"
            ? `${downloadProgress.targetId} を展開中…`
            : `${downloadProgress.targetId} をダウンロード中…`}
        </span>
        <span class="font-mono">
          {#if downloadProgress.phase === "extracting"}
            展開中
          {:else if downloadProgress.total > 0}
            {(downloadProgress.downloaded / 1048576).toFixed(1)} / {(downloadProgress.total / 1048576).toFixed(1)} MB ({downloadProgress.percentage.toFixed(0)}%)
          {/if}
        </span>
      </div>
      <div class="h-1.5 w-full overflow-hidden rounded-full bg-surface">
        <div
          class="h-full rounded-full bg-accent transition-all duration-150"
          style="width: {Math.min(100, Math.max(4, downloadProgress.percentage))}%"
        ></div>
      </div>
    </div>
  {/if}

  <!-- Model Catalog -->
  <section class="space-y-2.5">
    <div class="flex items-center justify-between">
      <h2 class="text-sm font-medium">モデル一覧</h2>
      <span class="text-[11px] text-muted">
        Silero VAD: {runtime.vadDownloaded ? "導入済み (0.6 MB)" : "モデルDL時に自動取得"}
      </span>
    </div>

    <div class="space-y-2">
      {#each models as m (m.id)}
        {@const isSelected = config.asr.modelId === m.id}
        {@const isBusy = busyModelId === m.id || downloadProgress?.targetId === m.id}
        <div
          class="rounded-xl border p-3.5 transition-colors {isSelected
            ? 'border-accent/60 bg-accent/5'
            : 'border-border bg-panel/60 hover:bg-panel'}"
        >
          <div class="flex items-start justify-between gap-3">
            <div class="min-w-0 flex-1">
              <div class="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onclick={() => selectModel(m.id)}
                  class="text-left text-sm font-semibold hover:underline"
                >
                  {m.displayName}
                </button>
                {#if m.recommended}
                  <span class="rounded bg-accent/20 px-1.5 py-0.5 text-[10px] font-medium text-blue-300">
                    推奨
                  </span>
                {/if}
                {#if m.nativeStreaming}
                  <span class="rounded bg-violet-500/20 px-1.5 py-0.5 text-[10px] font-medium text-violet-300">
                    ネイティブストリーミング
                  </span>
                {:else if m.supportsStreaming}
                  <span class="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-medium text-emerald-300">
                    疑似ストリーミング可
                  </span>
                {/if}
                {#if m.loaded}
                  <span class="rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] font-medium text-amber-300">
                    メモリ読込中
                  </span>
                {/if}
              </div>

              <p class="mt-1 text-xs leading-relaxed text-muted">{m.description}</p>
              <div class="mt-1.5 flex items-center gap-3 text-[11px] text-muted/80">
                <span>約 {m.sizeMb} MB</span>
                <span>·</span>
                <span>{m.license}</span>
                {#if m.supportsHotwords}
                  <span>·</span>
                  <span>Hotwords 対応</span>
                {/if}
              </div>
            </div>

            <div class="flex shrink-0 items-center gap-1.5">
              {#if !m.downloaded}
                <button
                  type="button"
                  disabled={isBusy || downloadProgress !== null}
                  onclick={() => handleDownload(m)}
                  class="rounded-lg bg-accent px-3 py-1.5 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-40"
                >
                  {isBusy ? "取得中…" : "ダウンロード"}
                </button>
              {:else}
                {#if !isSelected}
                  <button
                    type="button"
                    onclick={() => selectModel(m.id)}
                    class="rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs hover:bg-panel-hover"
                  >
                    使用する
                  </button>
                {/if}
                {#if !m.loaded}
                  <button
                    type="button"
                    disabled={isBusy}
                    onclick={() => handleLoad(m)}
                    class="rounded-lg bg-panel-hover px-2.5 py-1.5 text-xs text-ink hover:bg-border disabled:opacity-40"
                  >
                    {isBusy ? "読込中…" : "今すぐ読込"}
                  </button>
                {/if}
                <button
                  type="button"
                  disabled={isBusy}
                  onclick={() => handleDelete(m)}
                  title="モデルファイルを削除"
                  class="rounded-lg border border-border px-2 py-1.5 text-xs text-muted hover:border-red-500/40 hover:text-red-300 disabled:opacity-40"
                >
                  削除
                </button>
              {/if}
            </div>
          </div>
        </div>
      {/each}
    </div>
  </section>

  <!-- Streaming & VAD Options -->
  <section class="grid grid-cols-1 gap-3 sm:grid-cols-2">
    <div class="rounded-xl border border-border bg-panel/60 p-4">
      <div class="flex items-center justify-between">
        <div>
          <div class="text-sm font-medium">ストリーミング入力を試す</div>
          <div class="mt-0.5 text-[11px] text-muted">
            話しながらリアルタイムに文字起こし表示
          </div>
        </div>
        <input
          type="checkbox"
          checked={selectedModel?.nativeStreaming ? true : config.asr.streamingEnabled}
          disabled={!selectedModel?.supportsStreaming || selectedModel?.nativeStreaming}
          onchange={(e) => updateAsr({ streamingEnabled: e.currentTarget.checked })}
          class="h-4 w-4 accent-accent"
        />
      </div>

      {#if config.asr.streamingEnabled || selectedModel?.nativeStreaming}
        <div class="mt-3 space-y-1.5 border-t border-border pt-3">
          <label class="block text-[11px] text-muted" for="streaming-mode">ストリーミング出力方式</label>
          <select
            id="streaming-mode"
            value={config.asr.streamingMode}
            onchange={(e) => updateAsr({ streamingMode: e.currentTarget.value as StreamingMode })}
            class="w-full rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs text-ink"
          >
            <option value="overlayThenPaste">字幕オーバーレイ表示 → 停止時に一括貼付（推奨）</option>
            <option value="directType">確定セグメントごとに逐次直接入力（実験的）</option>
          </select>
        </div>
      {/if}
    </div>

    <div class="space-y-3 rounded-xl border border-border bg-panel/60 p-4">
      <div class="flex items-center justify-between">
        <div>
          <div class="text-sm font-medium">Silero VAD (無音区間除去)</div>
          <div class="mt-0.5 text-[11px] text-muted">無音時の誤認識・ハルシネーションを抑制</div>
        </div>
        <input
          type="checkbox"
          checked={config.asr.vadEnabled}
          onchange={(e) => updateAsr({ vadEnabled: e.currentTarget.checked })}
          class="h-4 w-4 accent-accent"
        />
      </div>

      <div class="flex items-center justify-between border-t border-border pt-3">
        <div>
          <div class="text-sm font-medium">CPU スレッド数</div>
          <div class="mt-0.5 text-[11px] text-muted">0 で自動最適化（物理コア数の半分）</div>
        </div>
        <input
          type="number"
          min="0"
          max="16"
          value={config.asr.numThreads}
          onchange={(e) => updateAsr({ numThreads: Number(e.currentTarget.value) || 0 })}
          class="w-16 rounded-lg border border-border bg-surface px-2 py-1 text-right font-mono text-xs text-ink"
        />
      </div>
    </div>
  </section>

  <!-- Qwen3 Hotwords -->
  {#if selectedModel?.supportsHotwords}
    <section class="rounded-xl border border-border bg-panel/60 p-4">
      <div class="flex items-center justify-between">
        <div>
          <div class="text-sm font-medium">Hotwords（専門用語ブースト / Qwen3-ASR）</div>
          <div class="mt-0.5 text-[11px] text-muted">
            認識させたい固有名詞・技術用語をカンマまたは改行区切りで指定します
          </div>
        </div>
        <button
          type="button"
          onclick={() => updateAsr({ hotwords: hotwordsDraft })}
          class="rounded-lg bg-accent px-3 py-1 text-xs font-medium text-white hover:bg-accent-hover"
        >
          適用
        </button>
      </div>
      <textarea
        bind:value={hotwordsDraft}
        rows="2"
        placeholder="例: HushWhisper, Tauri, sherpa-onnx, Kubernetes"
        class="mt-2.5 w-full rounded-lg border border-border bg-surface p-2.5 text-xs text-ink placeholder:text-muted/50"
      ></textarea>
    </section>
  {/if}
</div>
