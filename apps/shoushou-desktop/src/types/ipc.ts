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

// ── M3/M4: Multi-Bot Spaces, Knowledge Base & Connectors ─────────────────────

export interface BotProfile {
  botId: string;
  name: string;
  avatar: string;
  tagline: string;
  personaPrompt: string;
  knowledgeProjectId: string;
  agentId: string;
  shareGlobalMemory: boolean;
  createdAt: string;
}

export interface UpsertBotRequest {
  botId?: string | null;
  name: string;
  avatar?: string | null;
  tagline?: string | null;
  personaPrompt?: string | null;
  shareGlobalMemory?: boolean | null;
}

export interface TaxonomyCategory {
  id: string;
  description: string;
  documentCount: number;
}

export interface KnowledgeDocumentSummary {
  docId: string;
  categoryId: string;
  title: string;
  summary: string;
  topicCount: number;
  sourceName: string | null;
  sourcePath: string | null;
  relDir: string;
  ingestMode: string;
  updatedAt: string | null;
}

export interface KnowledgeTopicItem {
  topicId: string;
  topicName: string;
  topicPath: string;
  depth: number;
  summary: string;
  content: string;
  relPath: string;
  labels: string[];
}

export interface KnowledgeDocumentDetail {
  doc: KnowledgeDocumentSummary;
  topics: KnowledgeTopicItem[];
  originalFilePath: string | null;
}

export interface KnowledgeImportOutcome {
  imported: number;
  skippedUnchanged: number;
  blockedByPrivacy: number;
  failed: string[];
  mode: string;
  commitHash: string | null;
}

export interface BotKnowledgeSearchResult {
  hits: UnifiedKnowledgeHit[];
  degraded: boolean;
}

export interface ScannedSession {
  path: string;
  sourceAgent: string;
  title: string;
  messageCount: number;
  sizeBytes: number;
  modifiedAt: string;
  alreadyImported: boolean;
}

export interface SessionImportReport {
  imported: number;
  skippedAlreadyImported: number;
  blockedByPrivacy: number;
  failed: string[];
  commitHash: string | null;
}

export interface ScannedObsidianFile {
  path: string;
  relPath: string;
  title: string;
  sizeBytes: number;
  modifiedAt: string;
  alreadyImported: boolean;
}

export interface AgentMcpStatus {
  agentId: string;
  name: string;
  detected: boolean;
  configPath: string;
  everosInstalled: boolean;
  canAutoInstall: boolean;
  manualSnippet: string;
}

// ── M5: EverMe-style Multi-Bot Chat ──────────────────────────────────────────

export interface ChatCitation {
  kind: "knowledge" | "memory" | "profile" | string;
  title: string;
  snippet: string;
  source: string;
}

export interface BotChatMessage {
  messageId: string;
  botId: string;
  role: "user" | "assistant" | string;
  content: string;
  citations: ChatCitation[];
  createdAt: string;
}

export interface BotChatReply {
  userMessage: BotChatMessage;
  assistantMessage: BotChatMessage;
  remembered: boolean;
  knowledgeDegraded: boolean;
}
