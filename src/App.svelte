<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api } from "./lib/api";
  import type {
    AppConfig,
    DownloadProgressEvent,
    HistoryEntry,
    ModelStatusItem,
    RuntimeSnapshot,
  } from "./lib/types";
  import SpeechPage from "./components/SpeechPage.svelte";
  import ShortcutOutputPage from "./components/ShortcutOutputPage.svelte";
  import LlmPage from "./components/LlmPage.svelte";
  import GeneralPage from "./components/GeneralPage.svelte";
  import HistoryPage from "./components/HistoryPage.svelte";
  import AboutPage from "./components/AboutPage.svelte";

  type TabId = "speech" | "shortcut" | "llm" | "history" | "general" | "about";

  const navItems: { id: TabId; label: string; icon: string }[] = [
    { id: "speech", label: "音声認識", icon: "M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z M19 10v2a7 7 0 0 1-14 0v-2 M12 19v4 M8 23h8" },
    { id: "shortcut", label: "入力・出力", icon: "M4 6h16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z M6 10h.01 M10 10h.01 M14 10h.01 M18 10h.01 M8 14h8" },
    { id: "llm", label: "LLM 整形", icon: "M12 3l1.9 5.8h6.1l-4.9 3.6 1.9 5.8L12 14.6 7 18.2l1.9-5.8L4 8.8h6.1z" },
    { id: "history", label: "履歴", icon: "M12 8v4l3 3 M3 12a9 9 0 1 0 3-6.7L3 8 M3 3v5h5" },
    { id: "general", label: "一般・省メモリ", icon: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" },
    { id: "about", label: "情報", icon: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20z M12 16v-4 M12 8h.01" },
  ];

  let activeTab = $state<TabId>("speech");
  let config = $state<AppConfig | null>(null);
  let models = $state<ModelStatusItem[]>([]);
  let runtime = $state<RuntimeSnapshot | null>(null);
  let history = $state<HistoryEntry[]>([]);
  let downloadProgress = $state<DownloadProgressEvent | null>(null);
  let statusMessage = $state<string>("待機中");
  let toast = $state<{ text: string; tone: "ok" | "error" } | null>(null);

  let unlisteners: (() => void)[] = [];
  let pollTimer: ReturnType<typeof setInterval> | null = null;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  function showToast(text: string, tone: "ok" | "error" = "ok") {
    toast = { text, tone };
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toast = null;
    }, 3200);
  }

  async function refreshAll() {
    const [cfg, mdls, snap, hist] = await Promise.all([
      api.getConfig(),
      api.listModels(),
      api.getRuntimeSnapshot(),
      api.getHistory(100),
    ]);
    config = cfg;
    models = mdls;
    runtime = snap;
    history = hist;
  }

  async function refreshRuntimeAndModels() {
    const [mdls, snap] = await Promise.all([
      api.listModels(),
      api.getRuntimeSnapshot(),
    ]);
    models = mdls;
    runtime = snap;
  }

  async function persistConfig(next: AppConfig) {
    try {
      const saved = await api.saveConfig(next);
      config = saved;
      await refreshRuntimeAndModels();
      showToast("設定を保存しました");
    } catch (e) {
      showToast(`設定の保存に失敗: ${e}`, "error");
    }
  }

  onMount(async () => {
    await refreshAll();

    unlisteners.push(
      await api.onConfigUpdated((updated) => {
        config = updated;
      }),
    );

    unlisteners.push(
      await api.onDownloadProgress((ev) => {
        if (ev.phase === "done" || ev.phase === "error") {
          downloadProgress = null;
          void refreshRuntimeAndModels();
        } else {
          downloadProgress = ev;
        }
      }),
    );

    unlisteners.push(
      await api.onStatus((ev) => {
        statusMessage = ev.message;
        if (runtime) {
          runtime = { ...runtime, state: ev.state };
        }
      }),
    );

    unlisteners.push(
      await api.onTranscriptionComplete((entry) => {
        history = [entry, ...history].slice(0, 100);
        void refreshRuntimeAndModels();
      }),
    );

    pollTimer = setInterval(() => {
      void api.getRuntimeSnapshot().then((snap) => {
        runtime = snap;
      });
    }, 3000);
  });

  onDestroy(() => {
    for (const u of unlisteners) u();
    if (pollTimer) clearInterval(pollTimer);
    if (toastTimer) clearTimeout(toastTimer);
  });

  let stateBadge = $derived.by(() => {
    const st = runtime?.state ?? "idle";
    if (st === "recording") return { label: "録音中", dot: "bg-red-500 animate-pulse" };
    if (st === "processing") return { label: "処理中", dot: "bg-amber-400 animate-pulse" };
    return { label: "待機中", dot: "bg-emerald-400" };
  });
</script>

<div class="flex h-screen w-screen overflow-hidden bg-surface text-ink">
  <!-- Sidebar -->
  <aside class="flex w-56 shrink-0 flex-col border-r border-border bg-panel/70 px-3 py-4">
    <div class="mb-5 flex items-center gap-2.5 px-2">
      <div class="flex h-8 w-8 items-center justify-center rounded-lg bg-accent/20 text-accent">
        <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z" />
          <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
          <line x1="12" y1="19" x2="12" y2="23" />
          <line x1="8" y1="23" x2="16" y2="23" />
        </svg>
      </div>
      <div>
        <div class="text-sm font-semibold tracking-tight">HushWhisper</div>
        <div class="text-[11px] text-muted">v2.0 · sherpa-onnx</div>
      </div>
    </div>

    <nav class="flex-1 space-y-1">
      {#each navItems as item}
        <button
          type="button"
          onclick={() => (activeTab = item.id)}
          class="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm transition-colors {activeTab === item.id
            ? 'bg-accent/15 font-medium text-ink'
            : 'text-muted hover:bg-panel-hover hover:text-ink'}"
        >
          <svg
            class="h-4 w-4 shrink-0 {activeTab === item.id ? 'text-accent' : 'text-muted'}"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <path d={item.icon} />
          </svg>
          <span>{item.label}</span>
        </button>
      {/each}
    </nav>

    <!-- Live Runtime Status Footer -->
    <div class="mt-4 space-y-2.5 rounded-xl border border-border bg-surface/80 p-3 text-xs">
      <div class="flex items-center justify-between">
        <span class="flex items-center gap-1.5 font-medium">
          <span class="h-2 w-2 rounded-full {stateBadge.dot}"></span>
          {stateBadge.label}
        </span>
        {#if runtime}
          <span class="font-mono text-[11px] text-muted">
            {runtime.memory.workingSetMb.toFixed(0)} MB
          </span>
        {/if}
      </div>

      <div class="truncate text-[11px] text-muted" title={statusMessage}>
        {#if runtime?.loadedModelId}
          読込済: {runtime.loadedModelId}
        {:else}
          モデル未読込 (省メモリ待機)
        {/if}
      </div>

      <button
        type="button"
        onclick={() => api.toggleRecording()}
        class="w-full rounded-lg px-2.5 py-1.5 text-xs font-medium transition-colors {runtime?.state === 'recording'
          ? 'bg-red-500/90 text-white hover:bg-red-500'
          : 'bg-accent text-white hover:bg-accent-hover'}"
      >
        {runtime?.state === "recording" ? "録音を停止" : `録音テスト (${config?.shortcut.recordingToggle ?? "Ctrl+Space"})`}
      </button>
    </div>
  </aside>

  <!-- Main Content -->
  <main class="relative flex-1 overflow-y-auto px-7 py-6">
    {#if !config || !runtime}
      <div class="flex h-full items-center justify-center text-sm text-muted">読み込み中…</div>
    {:else if activeTab === "speech"}
      <SpeechPage
        {config}
        {models}
        {runtime}
        {downloadProgress}
        onSave={persistConfig}
        onRefresh={refreshRuntimeAndModels}
        onToast={showToast}
      />
    {:else if activeTab === "shortcut"}
      <ShortcutOutputPage {config} onSave={persistConfig} />
    {:else if activeTab === "llm"}
      <LlmPage {config} onSave={persistConfig} onToast={showToast} />
    {:else if activeTab === "history"}
      <HistoryPage
        {history}
        onClear={async () => {
          await api.clearHistory();
          history = [];
          showToast("履歴を削除しました");
        }}
        onCopy={async (text) => {
          await api.copyToClipboard(text);
          showToast("クリップボードにコピーしました");
        }}
      />
    {:else if activeTab === "general"}
      <GeneralPage
        {config}
        {runtime}
        onSave={persistConfig}
        onRefresh={refreshRuntimeAndModels}
        onToast={showToast}
      />
    {:else if activeTab === "about"}
      <AboutPage {runtime} />
    {/if}

    {#if toast}
      <div
        class="fixed right-6 bottom-5 z-50 rounded-lg border px-4 py-2.5 text-xs font-medium shadow-lg backdrop-blur-md {toast.tone === 'error'
          ? 'border-red-500/40 bg-red-950/90 text-red-200'
          : 'border-border bg-panel/95 text-ink'}"
      >
        {toast.text}
      </div>
    {/if}
  </main>
</div>
