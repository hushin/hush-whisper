<script lang="ts">
  import { onDestroy } from "svelte";
  import { api } from "../lib/api";
  import type { AppConfig, OutputMode } from "../lib/types";

  let {
    config,
    onSave,
  }: {
    config: AppConfig;
    onSave: (next: AppConfig) => Promise<void>;
  } = $props();

  let capturing = $state(false);
  let shortcutDraft = $derived(config.shortcut.recordingToggle);
  let previewing = $state(false);

  async function togglePreview() {
    previewing = !previewing;
    await api.previewOverlay(previewing);
  }

  async function handleResetPosition() {
    await api.resetOverlayPosition();
  }

  onDestroy(() => {
    if (previewing) {
      void api.previewOverlay(false);
    }
  });

  function formatKeyEvent(e: KeyboardEvent): string | null {
    const ignored = ["Control", "Shift", "Alt", "Meta"];
    if (ignored.includes(e.key)) return null;

    const parts: string[] = [];
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    if (e.metaKey) parts.push("Win");

    let keyName = e.key;
    if (e.code === "Space" || keyName === " ") keyName = "Space";
    else if (keyName.length === 1) keyName = keyName.toUpperCase();
    else if (keyName.startsWith("Arrow")) keyName = keyName.replace("Arrow", "");

    parts.push(keyName);
    return parts.join("+");
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (!capturing) return;
    e.preventDefault();
    e.stopPropagation();
    const formatted = formatKeyEvent(e);
    if (!formatted) return;
    capturing = false;
    shortcutDraft = formatted;
    void onSave({
      ...config,
      shortcut: { recordingToggle: formatted },
    });
  }

  const outputModes: { value: OutputMode; title: string; desc: string }[] = [
    {
      value: "directInput",
      title: "直接入力（クリップボード復元）",
      desc: "Shift+Insert でアクティブアプリへ貼り付け後、元のクリップボード内容を復元します。",
    },
    {
      value: "both",
      title: "直接入力 ＋ クリップボード保持",
      desc: "アクティブアプリへ貼り付けつつ、認識結果をクリップボードにも残します。",
    },
    {
      value: "clipboardOnly",
      title: "クリップボードのみ",
      desc: "認識結果をクリップボードへコピーするだけ（自動貼り付けしません）。",
    },
  ];
</script>

<div class="mx-auto max-w-3xl space-y-6">
  <header>
    <h1 class="text-xl font-semibold tracking-tight">ショートカット・出力設定</h1>
    <p class="mt-1 text-xs text-muted">
      任意のアプリ上からグローバルショートカットで録音を開始・停止できます。
    </p>
  </header>

  <!-- Global Shortcut -->
  <section class="rounded-xl border border-border bg-panel/60 p-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <div class="text-sm font-medium">録音開始 / 停止ショートカット</div>
        <div class="mt-0.5 text-xs text-muted">
          ボタンを押してから希望のキー組み合わせを押してください（例: Ctrl+Space, Alt+F8）
        </div>
      </div>

      <div class="flex items-center gap-2">
        <button
          type="button"
          onkeydown={handleKeyDown}
          onblur={() => (capturing = false)}
          onclick={() => (capturing = !capturing)}
          class="min-w-36 rounded-lg border px-3 py-2 font-mono text-xs font-medium transition-colors {capturing
            ? 'border-accent bg-accent/20 text-blue-200'
            : 'border-border bg-surface text-ink hover:border-muted'}"
        >
          {capturing ? "キーを入力…" : shortcutDraft}
        </button>
      </div>
    </div>
  </section>

  <!-- Output Mode -->
  <section class="space-y-2">
    <h2 class="text-sm font-medium">テキスト出力方式</h2>
    <div class="space-y-2">
      {#each outputModes as opt}
        {@const active = config.outputMode === opt.value}
        <button
          type="button"
          onclick={() => onSave({ ...config, outputMode: opt.value })}
          class="flex w-full items-start gap-3 rounded-xl border p-3.5 text-left transition-colors {active
            ? 'border-accent/60 bg-accent/10'
            : 'border-border bg-panel/60 hover:bg-panel'}"
        >
          <span
            class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border {active
              ? 'border-accent'
              : 'border-muted'}"
          >
            {#if active}
              <span class="h-2 w-2 rounded-full bg-accent"></span>
            {/if}
          </span>
          <div>
            <div class="text-sm font-medium">{opt.title}</div>
            <div class="mt-0.5 text-xs text-muted">{opt.desc}</div>
          </div>
        </button>
      {/each}
    </div>
  </section>

  <!-- Behavior Tweaks -->
  <section class="divide-y divide-border rounded-xl border border-border bg-panel/60">
    <div class="p-4">
      <div class="flex items-center justify-between">
        <div>
          <div class="text-sm font-medium">フローティング字幕オーバーレイ</div>
          <div class="mt-0.5 text-xs text-muted">
            録音・認識中に超軽量 Win32 ステータスバーを表示します（ドラッグで任意の位置へ移動可能・フォーカス非奪取）
          </div>
        </div>
        <input
          type="checkbox"
          checked={config.general.showOverlay}
          onchange={(e) =>
            onSave({
              ...config,
              general: { ...config.general, showOverlay: e.currentTarget.checked },
            })}
          class="h-4 w-4 accent-accent"
        />
      </div>

      <div class="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-border/70 pt-3">
        <div class="font-mono text-[11px] text-muted">
          {#if config.general.overlayX !== null && config.general.overlayY !== null}
            保存位置: X={config.general.overlayX}, Y={config.general.overlayY}
          {:else}
            保存位置: 既定（画面下部中央）
          {/if}
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            onclick={togglePreview}
            class="rounded-lg px-3 py-1.5 text-xs font-medium transition-colors {previewing
              ? 'bg-emerald-600 text-white hover:bg-emerald-500'
              : 'border border-border bg-surface text-ink hover:bg-panel-hover'}"
          >
            {previewing ? "位置調整を終了" : "プレビュー表示して位置を調整"}
          </button>
          {#if config.general.overlayX !== null || config.general.overlayY !== null}
            <button
              type="button"
              onclick={handleResetPosition}
              class="rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs text-muted hover:bg-panel-hover hover:text-ink"
            >
              中央へリセット
            </button>
          {/if}
        </div>
      </div>
    </div>

    <div class="flex items-center justify-between p-4">
      <div>
        <div class="text-sm font-medium">出力末尾に改行を付与</div>
        <div class="mt-0.5 text-xs text-muted">連続入力やメモアプリでの箇条書きに便利です</div>
      </div>
      <input
        type="checkbox"
        checked={config.asr.insertNewline}
        onchange={(e) =>
          onSave({
            ...config,
            asr: { ...config.asr, insertNewline: e.currentTarget.checked },
          })}
        class="h-4 w-4 accent-accent"
      />
    </div>

    <div class="flex items-center justify-between p-4">
      <div>
        <div class="text-sm font-medium">最大録音時間（秒）</div>
        <div class="mt-0.5 text-xs text-muted">切り忘れ防止のため、この秒数で自動停止して認識します</div>
      </div>
      <input
        type="number"
        min="10"
        max="1800"
        value={config.asr.maxRecordingSeconds}
        onchange={(e) =>
          onSave({
            ...config,
            asr: {
              ...config.asr,
              maxRecordingSeconds: Math.max(10, Number(e.currentTarget.value) || 300),
            },
          })}
        class="w-24 rounded-lg border border-border bg-surface px-2.5 py-1 text-right font-mono text-xs text-ink"
      />
    </div>
  </section>
</div>
