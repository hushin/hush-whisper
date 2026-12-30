<script lang="ts">
  import { api } from "../lib/api";
  import type { AppConfig, LlmProvider, PromptPreset } from "../lib/types";

  let {
    config,
    onSave,
    onToast,
  }: {
    config: AppConfig;
    onSave: (next: AppConfig) => Promise<void>;
    onToast: (msg: string, tone?: "ok" | "error") => void;
  } = $props();

  let draft = $derived({ ...config.llm });
  let testing = $state(false);

  const presets: { value: PromptPreset; label: string }[] = [
    { value: "default", label: "標準（自然な日本語・句読点補正）" },
    { value: "meeting", label: "議事録（箇条書き・要点整理）" },
    { value: "memo", label: "メモ（簡潔に要約）" },
    { value: "chat", label: "チャット（口語維持・軽快）" },
    { value: "custom", label: "カスタムプロンプト" },
  ];

  async function saveLlm() {
    await onSave({ ...config, llm: { ...draft } });
  }

  async function handleTest() {
    testing = true;
    try {
      const msg = await api.testLlmConnection(draft);
      onToast(msg);
    } catch (e) {
      onToast(`${e}`, "error");
    } finally {
      testing = false;
    }
  }
</script>

<div class="mx-auto max-w-3xl space-y-6">
  <header class="flex items-start justify-between gap-4">
    <div>
      <h1 class="text-xl font-semibold tracking-tight">LLM 文章整形</h1>
      <p class="mt-1 text-xs text-muted">
        Ollama や LM Studio などのローカル / OpenAI 互換 API で、音声認識結果を自然な文章に整形します。
      </p>
    </div>
    <label class="flex cursor-pointer items-center gap-2 text-xs font-medium">
      <input
        type="checkbox"
        bind:checked={draft.enabled}
        onchange={saveLlm}
        class="h-4 w-4 accent-accent"
      />
      有効にする
    </label>
  </header>

  <section class="space-y-4 rounded-xl border border-border bg-panel/60 p-4">
    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
      <div>
        <label class="mb-1 block text-xs text-muted" for="llm-provider">プロバイダー</label>
        <select
          id="llm-provider"
          value={draft.provider}
          onchange={(e) => {
            const p = e.currentTarget.value as LlmProvider;
            draft.provider = p;
            if (p === "ollama" && draft.apiUrl.includes("1234")) {
              draft.apiUrl = "http://localhost:11434";
            } else if (p === "openAiCompat" && draft.apiUrl.includes("11434")) {
              draft.apiUrl = "http://localhost:1234";
            }
          }}
          class="w-full rounded-lg border border-border bg-surface px-3 py-2 text-xs text-ink"
        >
          <option value="ollama">Ollama (/api/generate)</option>
          <option value="openAiCompat">OpenAI 互換 API (LM Studio / llama.cpp 等)</option>
        </select>
      </div>

      <div>
        <label class="mb-1 block text-xs text-muted" for="llm-model">モデル名</label>
        <input
          id="llm-model"
          type="text"
          bind:value={draft.modelName}
          placeholder="例: gemma3:4b / qwen3:8b"
          class="w-full rounded-lg border border-border bg-surface px-3 py-2 font-mono text-xs text-ink"
        />
      </div>
    </div>

    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
      <div>
        <label class="mb-1 block text-xs text-muted" for="llm-url">エンドポイント URL</label>
        <input
          id="llm-url"
          type="text"
          bind:value={draft.apiUrl}
          placeholder="http://localhost:11434"
          class="w-full rounded-lg border border-border bg-surface px-3 py-2 font-mono text-xs text-ink"
        />
      </div>

      {#if draft.provider === "openAiCompat"}
        <div>
          <label class="mb-1 block text-xs text-muted" for="llm-key">API キー（任意）</label>
          <input
            id="llm-key"
            type="password"
            bind:value={draft.apiKey}
            placeholder="ローカルサーバーなら空でOK"
            class="w-full rounded-lg border border-border bg-surface px-3 py-2 font-mono text-xs text-ink"
          />
        </div>
      {/if}
    </div>

    <div>
      <label class="mb-1 block text-xs text-muted" for="llm-preset">整形プロンプト プリセット</label>
      <select
        id="llm-preset"
        bind:value={draft.preset}
        class="w-full rounded-lg border border-border bg-surface px-3 py-2 text-xs text-ink"
      >
        {#each presets as p}
          <option value={p.value}>{p.label}</option>
        {/each}
      </select>
    </div>

    {#if draft.preset === "custom"}
      <div>
        <label class="mb-1 block text-xs text-muted" for="llm-custom">
          カスタムプロンプト（<code class="text-ink">{"{input}"}</code> が認識テキストに置換されます）
        </label>
        <textarea
          id="llm-custom"
          rows="5"
          bind:value={draft.customPrompt}
          placeholder="以下の音声認識結果を整形してください: &#10;&#10;入力: {'{input}'}"
          class="w-full rounded-lg border border-border bg-surface p-2.5 text-xs text-ink"
        ></textarea>
      </div>
    {/if}

    <div class="flex items-center justify-end gap-2 pt-1">
      <button
        type="button"
        disabled={testing}
        onclick={handleTest}
        class="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs text-ink hover:bg-panel-hover disabled:opacity-40"
      >
        {testing ? "接続確認中…" : "接続テスト"}
      </button>
      <button
        type="button"
        onclick={saveLlm}
        class="rounded-lg bg-accent px-4 py-1.5 text-xs font-medium text-white hover:bg-accent-hover"
      >
        保存
      </button>
    </div>
  </section>
</div>
