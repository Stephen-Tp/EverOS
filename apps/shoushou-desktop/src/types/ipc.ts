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

// ── M2: Memory Hub & Governance Types ────────────────────────────────────────

export type MemoryCategoryKey =
  | "profile"
  | "behaviors"
  | "episodic"
  | "foresights"
  | "skills"
  | "cases";

export type ReviewMode = "auto_with_locks" | "strict_pre_approval";

export interface MemoryTraceability {
  channel: string;
  sessionId: string | null;
  parentId: string | null;
  evidence: string | null;
  atomicFacts: string[];
}

export interface MemoryItem {
  id: string;
  category: MemoryCategoryKey;
  subGroup: string | null;
  title: string;
  summary: string;
  content: string;
  relPath: string;
  entryKey: string;
  timestamp: string | null;
  locked: boolean;
  lockReason: string | null;
  editable: boolean;
  traceability: MemoryTraceability;
}

export interface MemoryCategoryCounts {
  profile: number;
  behaviors: number;
  episodic: number;
  foresights: number;
  skills: number;
  cases: number;
}

export interface DoNotRecordItem {
  topic: string;
  observedAt: string | null;
}

export interface MemoryHubSnapshot {
  counts: MemoryCategoryCounts;
  items: MemoryItem[];
  doNotRecord: DoNotRecordItem[];
}

export interface ExportResult {
  format: string;
  outputPath: string;
  itemCount: number;
}

export interface QuickAddMemoryResult {
  blocked: boolean;
  blockedBy: string | null;
  appliedRedactions: string[];
  sessionId: string | null;
  commitHash: string | null;
}

export interface GovernanceOverview {
  reviewMode: ReviewMode;
  controlledOmeEnabled: boolean;
  pendingSuggestionCount: number;
  lockCount: number;
  ingressRuleCount: number;
}

export interface MemoryLock {
  lockId: string;
  targetType: string;
  targetPath: string;
  entryKey: string;
  lockedContent: string;
  lockedAt: string;
  reason: string | null;
}

export interface MemorySuggestion {
  suggestionId: string;
  targetPath: string;
  entryKey: string;
  title: string;
  beforeContent: string;
  afterContent: string;
  sourceStrategy: string;
  evidence: string | null;
  status: string;
  createdAt: string;
  resolvedAt: string | null;
}

export interface ControlledRunReport {
  strategy: string;
  reviewMode: ReviewMode;
  omeStatus: string;
  autoCommittedFiles: string[];
  stagedSuggestions: MemorySuggestion[];
  protectedLockedFiles: string[];
  commitHash: string | null;
}

export type ResolveAction =
  | "accept"
  | "accept_and_lock"
  | "edit_and_accept"
  | "reject";

export interface ResolveSuggestionRequest {
  suggestionId: string;
  action: ResolveAction;
  editedContent?: string | null;
  lockReason?: string | null;
  addIngressBlockPattern?: string | null;
  addDoNotRecordTopic?: string | null;
}

export interface IngressRule {
  ruleId: string;
  name: string;
  pattern: string;
  isRegex: boolean;
  action: "block" | "redact";
  enabled: boolean;
  createdAt: string;
}

export interface IngressFilterOutcome {
  blocked: boolean;
  blockedBy: string | null;
  sanitizedText: string;
  appliedRedactions: string[];
}

export interface GitCommitSummary {
  hash: string;
  shortHash: string;
  message: string;
  timestamp: string;
  files: string[];
}

export interface GitDiffLine {
  kind: "add" | "del" | "hunk" | "meta" | "ctx";
  text: string;
}

export interface GitCommitDiff {
  hash: string;
  message: string;
  lines: GitDiffLine[];
}
