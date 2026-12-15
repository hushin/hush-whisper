<script lang="ts">
  import type { HistoryEntry } from "../lib/types";

  let {
    history,
    onClear,
    onCopy,
  }: {
    history: HistoryEntry[];
    onClear: () => Promise<void>;
    onCopy: (text: string) => Promise<void>;
  } = $props();

  function formatTime(iso: string): string {
    try {
      return new Date(iso).toLocaleString("ja-JP", {
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
      });
    } catch {
      return iso;
    }
  }
</script>

<div class="mx-auto max-w-3xl space-y-5">
  <header class="flex items-center justify-between">
    <div>
      <h1 class="text-xl font-semibold tracking-tight">音声入力履歴</h1>
      <p class="mt-1 text-xs text-muted">直近 {history.length} 件の認識結果（ローカル保存）</p>
    </div>
    {#if history.length > 0}
      <button
        type="button"
        onclick={onClear}
        class="rounded-lg border border-border bg-panel px-3 py-1.5 text-xs text-muted hover:border-red-500/40 hover:text-red-300"
      >
        履歴をすべて削除
      </button>
    {/if}
  </header>

  {#if history.length === 0}
    <div class="rounded-xl border border-dashed border-border py-14 text-center text-xs text-muted">
      まだ履歴がありません。グローバルショートカットを押して話しかけてみてください。
    </div>
  {:else}
    <div class="space-y-2.5">
      {#each history as item (item.id)}
        <article class="rounded-xl border border-border bg-panel/60 p-3.5">
          <div class="flex items-center justify-between gap-2 text-[11px] text-muted">
            <div class="flex flex-wrap items-center gap-2">
              <span class="font-mono">{formatTime(item.timestamp)}</span>
              <span class="rounded bg-surface px-1.5 py-0.5 font-mono text-[10px]">{item.modelId}</span>
              {#if item.streaming}
                <span class="rounded bg-violet-500/20 px-1.5 py-0.5 text-[10px] text-violet-300">
                  Streaming
                </span>
              {/if}
              {#if item.llmUsed}
                <span class="rounded bg-accent/20 px-1.5 py-0.5 text-[10px] text-blue-300">
                  LLM整形済
                </span>
              {/if}
              <span class="font-mono">{item.durationMs} ms</span>
            </div>
            <button
              type="button"
              onclick={() => onCopy(item.finalText)}
              class="rounded border border-border bg-surface px-2 py-0.5 text-[11px] text-ink hover:bg-panel-hover"
            >
              コピー
            </button>
          </div>

          <p class="mt-2 select-text whitespace-pre-wrap text-sm leading-relaxed text-ink">
            {item.finalText}
          </p>

          {#if item.llmUsed && item.rawText !== item.finalText}
            <details class="mt-2 text-[11px] text-muted">
              <summary class="cursor-pointer hover:text-ink">整形前の認識テキスト</summary>
              <p class="mt-1 select-text whitespace-pre-wrap rounded bg-surface p-2 text-muted">
                {item.rawText}
              </p>
            </details>
          {/if}
        </article>
      {/each}
    </div>
  {/if}
</div>
