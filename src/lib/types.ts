export type OutputMode = "directInput" | "clipboardOnly" | "both";
export type StreamingMode = "overlayThenPaste" | "directType";
export type LlmProvider = "ollama" | "openAiCompat";
export type PromptPreset = "default" | "meeting" | "memo" | "chat" | "custom";
export type RecordingState = "idle" | "recording" | "processing";

export type ModelKind =
  | "offlineNemoCtc"
  | "offlineTransducer"
  | "offlineQwen3Asr"
  | "offlineSenseVoice"
  | "offlineMoonshineV2"
  | "onlineTransducer";

export interface AsrConfig {
  modelId: string;
  vadEnabled: boolean;
  streamingEnabled: boolean;
  streamingMode: StreamingMode;
  idleUnloadMinutes: number;
  numThreads: number;
  hotwords: string;
  maxRecordingSeconds: number;
  insertNewline: boolean;
}

export interface ShortcutConfig {
  recordingToggle: string;
}

export interface LlmConfig {
  enabled: boolean;
  provider: LlmProvider;
  apiUrl: string;
  apiKey: string;
  modelName: string;
  preset: PromptPreset;
  customPrompt: string;
}

export interface GeneralConfig {
  autostart: boolean;
  showOverlay: boolean;
  overlayX: number | null;
  overlayY: number | null;
}

export interface AppConfig {
  asr: AsrConfig;
  shortcut: ShortcutConfig;
  outputMode: OutputMode;
  llm: LlmConfig;
  general: GeneralConfig;
}

export interface ModelStatusItem {
  id: string;
  displayName: string;
  description: string;
  kind: ModelKind;
  sizeMb: number;
  license: string;
  recommended: boolean;
  supportsStreaming: boolean;
  nativeStreaming: boolean;
  supportsHotwords: boolean;
  downloaded: boolean;
  loaded: boolean;
}

export interface MemoryStats {
  workingSetMb: number;
  privateMb: number;
}

export interface RuntimeSnapshot {
  state: RecordingState;
  loadedModelId: string | null;
  vadDownloaded: boolean;
  autostartEnabled: boolean;
  memory: MemoryStats;
  dataDir: string;
}

export interface DownloadProgressEvent {
  targetId: string;
  phase: "downloading" | "extracting" | "done" | "error";
  downloaded: number;
  total: number;
  percentage: number;
}

export interface StatusEvent {
  state: RecordingState;
  message: string;
}

export interface HistoryEntry {
  id: string;
  timestamp: string;
  rawText: string;
  finalText: string;
  modelId: string;
  llmUsed: boolean;
  durationMs: number;
  streaming: boolean;
}
