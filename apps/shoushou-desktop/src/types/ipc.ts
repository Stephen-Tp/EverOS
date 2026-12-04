export type ModelTemplateId =
  | "deepseek_local_full"
  | "deepseek_local_lite"
  | "pure_local";

export interface MemoryScopeConfig {
  appId: string;
  projectId: string;
  userId: string;
}

export interface ModelRoutingConfig {
  templateId: ModelTemplateId;
  timezone: string;
  llmModel: string;
  llmBaseUrl: string;
  llmResponseFormatMode: string;
  llmTimeoutSeconds: number;
  llmUsesLocalEndpoint: boolean;
  embeddingEnabled: boolean;
  embeddingModel: string;
  embeddingBaseUrl: string;
  embeddingDim: number;
  rerankEnabled: boolean;
  rerankProvider: string;
  rerankModel: string;
  rerankBaseUrl: string;
}

export interface DesktopConfig {
  onboardingCompleted: boolean;
  everosRoot: string;
  everosBin: string | null;
  preferredPort: number;
  memoryScope: MemoryScopeConfig;
  models: ModelRoutingConfig;
}

export interface LoadedConfigPayload {
  config: DesktopConfig;
  hasLlmApiKey: boolean;
}

export interface StorageValidationResult {
  valid: boolean;
  resolvedPath: string;
  exists: boolean;
  externalVolume: string | null;
  volumeMounted: boolean | null;
  errors: string[];
  warnings: string[];
}

export interface OllamaModelInfo {
  name: string;
  sizeBytes: number;
  modifiedAt: string;
}

export interface ProbeStatus {
  name: string;
  enabled: boolean;
  ok: boolean;
  latencyMs: number;
  message: string;
  detail: string | null;
}

export interface ModelDoctorReport {
  llm: ProbeStatus;
  embedding: ProbeStatus;
  rerank: ProbeStatus;
  knowledgeReady: boolean;
}

export type EngineStateKind =
  | "stopped"
  | "starting"
  | "running_managed"
  | "attached"
  | "error";

export interface HealthCapabilities {
  embed: boolean;
  rerank: boolean;
  multimodal_llm: boolean;
  parser: boolean;
}

export interface EngineStatus {
  state: EngineStateKind;
  pid: number | null;
  port: number | null;
  portReassigned: boolean;
  resolvedRoot: string;
  version: string | null;
  capabilities: HealthCapabilities;
  disabledFeatures: string[];
  lastError: string | null;
  detectedBinary: string | null;
}

export interface OverviewCounts {
  knowledgeCategories: number;
  knowledgeDocuments: number;
  localMarkdownFiles: number;
}

export interface UnifiedMemoryHit {
  id: string;
  kind: string;
  title: string;
  snippet: string;
  score: number;
  source: string | null;
  timestamp: string | null;
}

export interface UnifiedKnowledgeHit {
  topicId: string;
  docId: string;
  docTitle: string;
  categoryId: string;
  topicName: string;
  snippet: string;
  score: number;
  degraded: boolean;
}

export interface UnifiedSearchResponse {
  query: string;
  tookMs: number;
  memoryHits: UnifiedMemoryHit[];
  knowledgeHits: UnifiedKnowledgeHit[];
  knowledgeDegraded: boolean;
  knowledgeDegradedReason: string | null;
  memoryError: string | null;
}
