import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppConfig,
  DownloadProgressEvent,
  HistoryEntry,
  LlmConfig,
  ModelStatusItem,
  RuntimeSnapshot,
  StatusEvent,
} from "./types";

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (newConfig: AppConfig) => invoke<AppConfig>("save_config", { newConfig }),
  listModels: () => invoke<ModelStatusItem[]>("list_models"),
  getRuntimeSnapshot: () => invoke<RuntimeSnapshot>("get_runtime_snapshot"),
  downloadModel: (modelId: string) => invoke<void>("download_model", { modelId }),
  deleteModel: (modelId: string) => invoke<void>("delete_model", { modelId }),
  loadModel: (modelId: string) => invoke<void>("load_model", { modelId }),
  unloadModel: () => invoke<boolean>("unload_model"),
  toggleRecording: () => invoke<void>("toggle_recording"),
  testLlmConnection: (llmConfig: LlmConfig) =>
    invoke<string>("test_llm_connection", { llmConfig }),
  getHistory: (limit = 100) => invoke<HistoryEntry[]>("get_history", { limit }),
  clearHistory: () => invoke<void>("clear_history"),
  copyToClipboard: (text: string) => invoke<void>("copy_to_clipboard", { text }),
  previewOverlay: (show: boolean) => invoke<void>("preview_overlay", { show }),
  resetOverlayPosition: () => invoke<AppConfig>("reset_overlay_position"),
  openDataFolder: () => invoke<void>("open_data_folder"),

  onConfigUpdated: (cb: (cfg: AppConfig) => void): Promise<UnlistenFn> =>
    listen<AppConfig>("hush://config-updated", (e) => cb(e.payload)),

  onDownloadProgress: (cb: (ev: DownloadProgressEvent) => void): Promise<UnlistenFn> =>
    listen<DownloadProgressEvent>("hush://download-progress", (e) => cb(e.payload)),
  onStatus: (cb: (ev: StatusEvent) => void): Promise<UnlistenFn> =>
    listen<StatusEvent>("hush://status", (e) => cb(e.payload)),
  onTranscriptionComplete: (cb: (entry: HistoryEntry) => void): Promise<UnlistenFn> =>
    listen<HistoryEntry>("hush://transcription-complete", (e) => cb(e.payload)),
};
