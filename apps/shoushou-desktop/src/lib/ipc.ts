import { invoke } from "@tauri-apps/api/core";
import type {
  AgentMcpStatus,
  BotChatMessage,
  BotChatReply,
  BotKnowledgeSearchResult,
  BotProfile,
  ControlledRunReport,
  DesktopConfig,
  DoNotRecordItem,
  EngineStatus,
  ExportResult,
  GitCommitDiff,
  GitCommitSummary,
  GovernanceOverview,
  IngressFilterOutcome,
  IngressRule,
  KnowledgeDocumentDetail,
  KnowledgeDocumentSummary,
  KnowledgeImportOutcome,
  LoadedConfigPayload,
  MemoryHubSnapshot,
  MemoryLock,
  MemorySuggestion,
  ModelDoctorReport,
  ModelRoutingConfig,
  ModelTemplateId,
  OllamaModelInfo,
  OverviewCounts,
  QuickAddMemoryResult,
  ResolveSuggestionRequest,
  ReviewMode,
  ScannedObsidianFile,
  ScannedSession,
  SessionImportReport,
  StorageValidationResult,
  TaxonomyCategory,
  UnifiedSearchResponse,
  UpsertBotRequest,
} from "../types/ipc";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export const MODEL_TEMPLATES: Record<ModelTemplateId, ModelRoutingConfig> = {
  deepseek_local_full: {
    templateId: "deepseek_local_full",
    timezone: "Asia/Shanghai",
    llmModel: "deepseek-chat",
    llmBaseUrl: "https://api.deepseek.com/v1",
    llmResponseFormatMode: "json_object",
    llmTimeoutSeconds: 60,
    llmUsesLocalEndpoint: false,
    embeddingEnabled: true,
    embeddingModel: "qwen3-embedding:0.6b",
    embeddingBaseUrl: "http://127.0.0.1:11434/v1",
    embeddingDim: 1024,
    rerankEnabled: true,
    rerankProvider: "vllm",
    rerankModel: "bge-reranker-v2-m3",
    rerankBaseUrl: "http://127.0.0.1:11435/v1",
  },
  deepseek_local_lite: {
    templateId: "deepseek_local_lite",
    timezone: "Asia/Shanghai",
    llmModel: "deepseek-chat",
    llmBaseUrl: "https://api.deepseek.com/v1",
    llmResponseFormatMode: "json_object",
    llmTimeoutSeconds: 60,
    llmUsesLocalEndpoint: false,
    embeddingEnabled: true,
    embeddingModel: "qwen3-embedding:0.6b",
    embeddingBaseUrl: "http://127.0.0.1:11434/v1",
    embeddingDim: 1024,
    rerankEnabled: false,
    rerankProvider: "vllm",
    rerankModel: "bge-reranker-v2-m3",
    rerankBaseUrl: "http://127.0.0.1:11435/v1",
  },
  pure_local: {
    templateId: "pure_local",
    timezone: "Asia/Shanghai",
    llmModel: "qwen3:14b",
    llmBaseUrl: "http://127.0.0.1:11434/v1",
    llmResponseFormatMode: "json_object",
    llmTimeoutSeconds: 180,
    llmUsesLocalEndpoint: true,
    embeddingEnabled: true,
    embeddingModel: "qwen3-embedding:0.6b",
    embeddingBaseUrl: "http://127.0.0.1:11434/v1",
    embeddingDim: 1024,
    rerankEnabled: true,
    rerankProvider: "vllm",
    rerankModel: "bge-reranker-v2-m3",
    rerankBaseUrl: "http://127.0.0.1:11435/v1",
  },
};

// ── Browser Preview Fallback State (only used when running outside Tauri) ────

let previewConfig: DesktopConfig = {
  onboardingCompleted: true,
  everosRoot: "/Volumes/SSD/EverOS-data",
  everosBin: "/Volumes/SSD/EverOS/.venv/bin/everos",
  preferredPort: 8000,
  memoryScope: { appId: "personal", projectId: "global", userId: "stephen" },
  models: { ...MODEL_TEMPLATES.deepseek_local_full },
};
let previewHasKey = true;
let previewRunning = true;

export const ipc = {
  async validateStorageRoot(path: string): Promise<StorageValidationResult> {
    if (isTauriRuntime()) {
      return invoke("validate_storage_root", { path });
    }
    const trimmed = path.trim();
    const errors: string[] = [];
    const warnings: string[] = [];
    if (!trimmed) errors.push("存储目录不能为空");
    if (trimmed === "/Volumes/SSD/EverOS" || trimmed.startsWith("/Volumes/SSD/EverOS/")) {
      errors.push("运行数据目录不能位于源码仓库内部，请改用平级独立目录 /Volumes/SSD/EverOS-data。");
    }
    return {
      valid: errors.length === 0,
      resolvedPath: trimmed,
      exists: trimmed === "/Volumes/SSD/EverOS-data",
      externalVolume: trimmed.startsWith("/Volumes/SSD") ? "SSD" : null,
      volumeMounted: trimmed.startsWith("/Volumes/SSD") ? true : null,
      errors,
      warnings,
    };
  },

  async loadConfig(): Promise<LoadedConfigPayload> {
    if (isTauriRuntime()) {
      return invoke("load_config");
    }
    return { config: { ...previewConfig }, hasLlmApiKey: previewHasKey };
  },

  async getModelTemplate(templateId: ModelTemplateId): Promise<ModelRoutingConfig> {
    if (isTauriRuntime()) {
      return invoke("get_model_template", { templateId });
    }
    return { ...MODEL_TEMPLATES[templateId] };
  },

  async saveConfig(
    config: DesktopConfig,
    newLlmApiKey?: string
  ): Promise<LoadedConfigPayload> {
    if (isTauriRuntime()) {
      return invoke("save_config", {
        config,
        newLlmApiKey: newLlmApiKey?.trim() ? newLlmApiKey.trim() : null,
      });
    }
    previewConfig = { ...config };
    if (newLlmApiKey?.trim()) previewHasKey = true;
    return { config: { ...previewConfig }, hasLlmApiKey: previewHasKey };
  },

  async clearLlmApiKey(): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke("clear_llm_api_key");
    }
    previewHasKey = false;
    return false;
  },

  async listOllamaModels(ollamaHost?: string): Promise<OllamaModelInfo[]> {
    if (isTauriRuntime()) {
      return invoke("list_ollama_models", { ollamaHost: ollamaHost ?? null });
    }
    return [
      { name: "qwen3-embedding:0.6b", sizeBytes: 639_000_000, modifiedAt: "2026-12-03" },
      { name: "qwen3:8b", sizeBytes: 5_200_000_000, modifiedAt: "2026-12-01" },
      { name: "qwen3:14b", sizeBytes: 9_100_000_000, modifiedAt: "2026-11-28" },
    ];
  },

  async testModelConnectivity(
    models: ModelRoutingConfig,
    overrideLlmApiKey?: string
  ): Promise<ModelDoctorReport> {
    if (isTauriRuntime()) {
      return invoke("test_model_connectivity", {
        models,
        overrideLlmApiKey: overrideLlmApiKey?.trim() ? overrideLlmApiKey.trim() : null,
      });
    }
    const rerankOk = models.rerankEnabled;
    return {
      llm: {
        name: "LLM",
        enabled: true,
        ok: models.llmUsesLocalEndpoint || previewHasKey || Boolean(overrideLlmApiKey?.trim()),
        latencyMs: 312,
        message: `连通正常（${models.llmModel}）`,
        detail: `JSON 模式：${models.llmResponseFormatMode}`,
      },
      embedding: {
        name: "Embedding",
        enabled: models.embeddingEnabled,
        ok: models.embeddingEnabled,
        latencyMs: 24,
        message: `本地向量化正常（维度 1024 ≥ ${models.embeddingDim}）`,
        detail: models.embeddingModel,
      },
      rerank: {
        name: "Rerank",
        enabled: models.rerankEnabled,
        ok: rerankOk,
        latencyMs: rerankOk ? 38 : 0,
        message: rerankOk
          ? `本地重排就绪（${models.rerankModel}）`
          : "未启用 Rerank（知识库上传/语义检索将自动降级）",
        detail: rerankOk
          ? "检索词与候选正文全程留在 127.0.0.1"
          : "记忆库保留 keyword + vector + user-hybrid；知识库降级为本地关键词检索。",
      },
      knowledgeReady: models.embeddingEnabled && rerankOk,
    };
  },

  async engineGetStatus(): Promise<EngineStatus> {
    if (isTauriRuntime()) {
      return invoke("engine_get_status");
    }
    return {
      state: previewRunning ? "running_managed" : "stopped",
      pid: previewRunning ? 48210 : null,
      port: previewRunning ? previewConfig.preferredPort : null,
      portReassigned: false,
      resolvedRoot: previewConfig.everosRoot,
      version: "1.1.4",
      capabilities: {
        embed: previewConfig.models.embeddingEnabled,
        rerank: previewConfig.models.rerankEnabled,
        multimodal_llm: false,
        parser: true,
      },
      disabledFeatures: previewConfig.models.rerankEnabled ? ["multimodal_llm"] : ["rerank", "multimodal_llm"],
      lastError: null,
      detectedBinary: "/Volumes/SSD/EverOS/.venv/bin/everos",
    };
  },

  async engineStart(): Promise<EngineStatus> {
    if (isTauriRuntime()) {
      return invoke("engine_start");
    }
    previewRunning = true;
    return this.engineGetStatus();
  },

  async engineStop(): Promise<EngineStatus> {
    if (isTauriRuntime()) {
      return invoke("engine_stop");
    }
    previewRunning = false;
    return this.engineGetStatus();
  },

  async engineRestart(): Promise<EngineStatus> {
    if (isTauriRuntime()) {
      return invoke("engine_restart");
    }
    previewRunning = true;
    return this.engineGetStatus();
  },

  async engineGetLogs(): Promise<string[]> {
    if (isTauriRuntime()) {
      return invoke("engine_get_logs");
    }
    return [
      "[shoushou] 启动命令: /Volumes/SSD/EverOS/.venv/bin/everos server start --root /Volumes/SSD/EverOS-data --host 127.0.0.1 --port 8000",
      "INFO everos.api: listening on http://127.0.0.1:8000 (pid=48210)",
      "INFO everos.cascade: watcher active on /Volumes/SSD/EverOS-data",
      "INFO everos.health: embed=true rerank=true tokenizer=jieba",
    ];
  },

  async engineTriggerReflection(): Promise<unknown> {
    if (isTauriRuntime()) {
      return invoke("engine_trigger_reflection");
    }
    return { triggered: true, mode: "preview" };
  },

  async getOverviewCounts(): Promise<OverviewCounts> {
    if (isTauriRuntime()) {
      return invoke("get_overview_counts");
    }
    return {
      knowledgeCategories: 6,
      knowledgeDocuments: 14,
      localMarkdownFiles: 42,
    };
  },

  async unifiedSearch(query: string, topK = 8): Promise<UnifiedSearchResponse> {
    if (isTauriRuntime()) {
      return invoke("unified_search", { query, topK });
    }
    const degraded = !previewConfig.models.rerankEnabled;
    return {
      query,
      tookMs: 46,
      memoryHits: [
        {
          id: "ep_20261204_001",
          kind: "episodic",
          title: "敲定「兽兽Ever」采用 DeepSeek + 本地向量/重排架构",
          snippet:
            "决定后台记忆抽取采用 DeepSeek API，向量化与重排留在本地 127.0.0.1，避免搜索词外发第三方云端服务。",
          score: 0.94,
          source: "antigravity:session-01",
          timestamp: "2026-12-04",
        },
        {
          id: "prof_001",
          kind: "profile",
          title: "存储路径偏好与 SSD 隔离规范",
          snippet:
            "源码拉取到 /Volumes/SSD/EverOS，运行期 EVEROS_ROOT 固定独立放在 /Volumes/SSD/EverOS-data。",
          score: 0.89,
          source: "codex:session-12",
          timestamp: "2026-12-03",
        },
      ],
      knowledgeHits: [
        {
          topicId: "d_01_2",
          docId: "d_01",
          docTitle: "06_模型与本地Agent混合驱动方案",
          categoryId: "PersonalProjects",
          topicName: "数据外发边界矩阵与凭据注入",
          snippet:
            "everos.toml 不展开 ${VAR}，API Key 存入 macOS Keychain 并在启动子进程时通过 EVEROS_LLM__API_KEY 注入。",
          score: 0.92,
          degraded,
        },
      ],
      knowledgeDegraded: degraded,
      knowledgeDegradedReason: degraded
        ? "当前未启用本地 Rerank，已按设计规范自动降级为本地 Markdown 关键词检索"
        : null,
      memoryError: null,
    };
  },

  // ── M2: Memory Hub ───────────────────────────────────────────────────────

  async memoryLoadHub(projectFilter?: string | null): Promise<MemoryHubSnapshot> {
    if (isTauriRuntime()) {
      return invoke("memory_load_hub", {
        projectFilter: projectFilter ?? null,
      });
    }
    return {
      counts: { profile: 2, behaviors: 1, episodic: 2, foresights: 1, skills: 1, cases: 0 },
      items: [
        {
          id: "profile_main_stephen",
          category: "profile",
          subGroup: "核心画像 (user.md)",
          title: "stephen 的个人核心画像",
          summary: "正在基于开源 EverOS 构建本地优先个人记忆中枢「兽兽Ever」，偏好 DeepSeek API + 本地 Ollama。",
          content:
            "---\nid: profile_stephen\ntype: user_profile\nschema_version: 1\nuser_id: stephen\ntrack: user\nsummary: 正在构建本地优先个人记忆中枢「兽兽Ever」\n---\n正在基于开源 EverOS 构建本地优先个人记忆中枢「兽兽Ever」，偏好 DeepSeek API 配合本地 Ollama 向量化。",
          relPath: "personal/global/users/stephen/user.md",
          entryKey: "file",
          timestamp: "2026-12-04 17:10",
          locked: true,
          lockReason: "核心技术路线锁定",
          editable: true,
          traceability: {
            channel: "EverOS Profile",
            sessionId: null,
            parentId: null,
            evidence: "由 EverOS 画像抽取器维护，支持直接编辑与 Lock 锁保护",
            atomicFacts: [],
          },
        },
        {
          id: "ep_20261204_001",
          category: "episodic",
          subGroup: "2026-12-04",
          title: "确定采用 DeepSeek API + 本地 qwen3-embedding:0.6b",
          summary: "明确不走阿里云百炼，后台 LLM 走 DeepSeek，向量化走本地 Ollama 保护搜索隐私。",
          content:
            "**session_id**: antigravity:sess-01\n**subject**: 确定采用 DeepSeek API + 本地向量化\n\n明确不走百炼，后台抽取走 DeepSeek API，搜索向量化与重排留在本地 127.0.0.1。",
          relPath: "personal/global/users/stephen/episodes/episode-2026-12-04.md",
          entryKey: "ep_20261204_00000001",
          timestamp: "2026-12-04",
          locked: false,
          lockReason: null,
          editable: true,
          traceability: {
            channel: "Antigravity",
            sessionId: "antigravity:sess-01",
            parentId: "mc_001",
            evidence: null,
            atomicFacts: ["使用 DeepSeek API 替代 OpenRouter/百炼", "本地运行 qwen3-embedding:0.6b"],
          },
        },
      ],
      doNotRecord: [{ topic: "临时测试密码", observedAt: "2026-12-04T09:00:00Z" }],
    };
  },

  async memoryUpdateMarkdown(
    relPath: string,
    entryKey: string,
    newContent: string,
    forceUnlock = false
  ): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke("memory_update_markdown", {
        relPath,
        entryKey,
        newContent,
        forceUnlock,
      });
    }
    return "preview-commit-1";
  },

  async memorySaveCustomDoc(
    kind: "behaviors" | "foresights",
    content: string
  ): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke("memory_save_custom_doc", { kind, content });
    }
    return "preview-custom-1";
  },

  async memoryQuickAdd(
    content: string,
    sourcePrefix = "shoushou"
  ): Promise<QuickAddMemoryResult> {
    if (isTauriRuntime()) {
      return invoke("memory_quick_add", { content, sourcePrefix });
    }
    return {
      blocked: false,
      blockedBy: null,
      appliedRedactions: [],
      sessionId: `${sourcePrefix}:preview`,
      commitHash: "preview-add-1",
    };
  },

  async memoryExportAll(format: "md" | "json"): Promise<ExportResult> {
    if (isTauriRuntime()) {
      return invoke("memory_export_all", { format });
    }
    return {
      format,
      outputPath: `/Volumes/SSD/EverOS-data/.shoushou/exports/preview.${format}`,
      itemCount: 2,
    };
  },

  async memoryAddDoNotRecord(topic: string): Promise<DoNotRecordItem[]> {
    if (isTauriRuntime()) {
      return invoke("memory_add_do_not_record", { topic });
    }
    return [{ topic, observedAt: new Date().toISOString() }];
  },

  async memoryRemoveDoNotRecord(topic: string): Promise<DoNotRecordItem[]> {
    if (isTauriRuntime()) {
      return invoke("memory_remove_do_not_record", { topic });
    }
    return [];
  },

  // ── M2: Governance, Locks, Suggestions, Privacy & Git ────────────────────

  async governanceGetOverview(): Promise<GovernanceOverview> {
    if (isTauriRuntime()) {
      return invoke("governance_get_overview");
    }
    return {
      reviewMode: "auto_with_locks",
      controlledOmeEnabled: true,
      pendingSuggestionCount: 1,
      lockCount: 1,
      ingressRuleCount: 1,
    };
  },

  async governanceSetReviewMode(mode: ReviewMode): Promise<ReviewMode> {
    if (isTauriRuntime()) {
      return invoke("governance_set_review_mode", { mode });
    }
    return mode;
  },

  async governanceSetControlledOme(enabled: boolean): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke("governance_set_controlled_ome", { enabled });
    }
    return enabled;
  },

  async governanceLockEntry(
    targetType: string,
    targetPath: string,
    entryKey: string,
    lockedContent: string,
    reason?: string
  ): Promise<MemoryLock> {
    if (isTauriRuntime()) {
      return invoke("governance_lock_entry", {
        targetType,
        targetPath,
        entryKey,
        lockedContent,
        reason: reason ?? null,
      });
    }
    return {
      lockId: "preview-lock",
      targetType,
      targetPath,
      entryKey,
      lockedContent,
      lockedAt: new Date().toISOString(),
      reason: reason ?? null,
    };
  },

  async governanceUnlockEntry(
    targetPath: string,
    entryKey: string
  ): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke("governance_unlock_entry", { targetPath, entryKey });
    }
    return true;
  },

  async governanceListSuggestions(status?: string): Promise<MemorySuggestion[]> {
    if (isTauriRuntime()) {
      return invoke("governance_list_suggestions", { status: status ?? null });
    }
    return [];
  },

  async governanceResolveSuggestion(
    req: ResolveSuggestionRequest
  ): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke("governance_resolve_suggestion", { req });
    }
    return "preview-resolve-1";
  },

  async governanceRunControlledOme(
    strategy?: string
  ): Promise<ControlledRunReport> {
    if (isTauriRuntime()) {
      return invoke("governance_run_controlled_ome", {
        strategy: strategy ?? null,
      });
    }
    return {
      strategy: strategy ?? "extract_user_profile",
      reviewMode: "auto_with_locks",
      omeStatus: "ok",
      autoCommittedFiles: [],
      stagedSuggestions: [],
      protectedLockedFiles: [],
      commitHash: null,
    };
  },

  async governanceListIngressRules(): Promise<IngressRule[]> {
    if (isTauriRuntime()) {
      return invoke("governance_list_ingress_rules");
    }
    return [
      {
        ruleId: "r-builtin",
        name: "API密钥自动脱敏",
        pattern: "(sk-[A-Za-z0-9_\\-]{16,}|ghp_[A-Za-z0-9]{20,})",
        isRegex: true,
        action: "redact",
        enabled: true,
        createdAt: "2026-12-04T00:00:00Z",
      },
    ];
  },

  async governanceUpsertIngressRule(params: {
    ruleId?: string;
    name: string;
    pattern: string;
    isRegex: boolean;
    action: "block" | "redact";
    enabled: boolean;
  }): Promise<IngressRule> {
    if (isTauriRuntime()) {
      return invoke("governance_upsert_ingress_rule", {
        ruleId: params.ruleId ?? null,
        name: params.name,
        pattern: params.pattern,
        isRegex: params.isRegex,
        action: params.action,
        enabled: params.enabled,
      });
    }
    return {
      ruleId: params.ruleId ?? "r-new",
      name: params.name,
      pattern: params.pattern,
      isRegex: params.isRegex,
      action: params.action,
      enabled: params.enabled,
      createdAt: new Date().toISOString(),
    };
  },

  async governanceDeleteIngressRule(ruleId: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke("governance_delete_ingress_rule", { ruleId });
    }
    return true;
  },

  async governanceTestIngressFilter(
    sampleText: string
  ): Promise<IngressFilterOutcome> {
    if (isTauriRuntime()) {
      return invoke("governance_test_ingress_filter", { sampleText });
    }
    return {
      blocked: false,
      blockedBy: null,
      sanitizedText: sampleText,
      appliedRedactions: [],
    };
  },

  async governanceListCommits(limit = 30): Promise<GitCommitSummary[]> {
    if (isTauriRuntime()) {
      return invoke("governance_list_commits", { limit });
    }
    return [];
  },

  async governanceGetCommitDiff(commitHash: string): Promise<GitCommitDiff> {
    if (isTauriRuntime()) {
      return invoke("governance_get_commit_diff", { commitHash });
    }
    return { hash: commitHash, message: "preview", lines: [] };
  },

  async governanceRollbackCommit(
    commitHash: string,
    relFile?: string
  ): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke("governance_rollback_commit", {
        commitHash,
        relFile: relFile ?? null,
      });
    }
    return "preview-rollback";
  },

  // ── M3: Multi-Bot Persona Spaces ─────────────────────────────────────────

  async botList(): Promise<BotProfile[]> {
    if (isTauriRuntime()) {
      return invoke("bot_list");
    }
    return [
      {
        botId: "general",
        name: "通用记忆助手",
        avatar: "🧠",
        tagline: "共享全局个人画像与日常知识沉淀",
        personaPrompt: "你是用户的个人通用记忆助手，熟悉用户的长期偏好、生活与项目背景。",
        knowledgeProjectId: "global",
        agentId: "bot_general",
        shareGlobalMemory: true,
        createdAt: "2026-12-04T00:00:00Z",
      },
      {
        botId: "frontend",
        name: "前端专家 Bot",
        avatar: "⚛️",
        tagline: "专注 React / TypeScript / CSS / 工程化与前端架构知识库",
        personaPrompt:
          "你是资深前端架构师，优先结合前端知识库中的设计规范、组件模式与性能最佳实践回答。",
        knowledgeProjectId: "bot_frontend",
        agentId: "bot_frontend",
        shareGlobalMemory: true,
        createdAt: "2026-12-04T00:00:00Z",
      },
    ];
  },

  async botUpsert(req: UpsertBotRequest): Promise<BotProfile> {
    if (isTauriRuntime()) {
      return invoke("bot_upsert", { req });
    }
    const id = req.botId?.trim() || "custom_bot";
    return {
      botId: id,
      name: req.name,
      avatar: req.avatar || "🤖",
      tagline: req.tagline || "",
      personaPrompt: req.personaPrompt || "",
      knowledgeProjectId: id === "general" ? "global" : `bot_${id}`,
      agentId: `bot_${id}`,
      shareGlobalMemory: req.shareGlobalMemory ?? true,
      createdAt: new Date().toISOString(),
    };
  },

  async botDelete(botId: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke("bot_delete", { botId });
    }
    return true;
  },

  // ── M3: Bot-Isolated Knowledge Base (Dual-Mode) ──────────────────────────

  async knowledgeGetTaxonomy(botProjectId: string): Promise<TaxonomyCategory[]> {
    if (isTauriRuntime()) {
      return invoke("knowledge_get_taxonomy", { botProjectId });
    }
    return [
      { id: "FrontendDocs", description: "React / TypeScript / CSS 与工程化文档", documentCount: 2 },
      { id: "Architecture", description: "架构设计、状态管理与性能优化", documentCount: 1 },
      { id: "Notes", description: "Obsidian 导入笔记与速查手册", documentCount: 0 },
    ];
  },

  async knowledgeSaveTaxonomy(
    botProjectId: string,
    categories: TaxonomyCategory[]
  ): Promise<TaxonomyCategory[]> {
    if (isTauriRuntime()) {
      return invoke("knowledge_save_taxonomy", { botProjectId, categories });
    }
    return categories;
  },

  async knowledgeListDocuments(
    botProjectId: string,
    categoryId?: string | null
  ): Promise<KnowledgeDocumentSummary[]> {
    if (isTauriRuntime()) {
      return invoke("knowledge_list_documents", {
        botProjectId,
        categoryId: categoryId ?? null,
      });
    }
    return [
      {
        docId: "d_fe_01",
        categoryId: categoryId || "FrontendDocs",
        title: "React 19 渲染与状态分层指南",
        summary: "拆分 Server/Client 状态，避免 Context 过度重渲染与派生状态冗余。",
        topicCount: 3,
        sourceName: "react19-guide.md",
        sourcePath: "/Users/stephen/Documents/obsidian/Frontend/react19-guide.md",
        relDir: `personal/${botProjectId}/knowledge/FrontendDocs/d_fe_01`,
        ingestMode: "local_direct",
        updatedAt: "2026-12-04 17:30",
      },
    ];
  },

  async knowledgeGetDocumentDetail(relDir: string): Promise<KnowledgeDocumentDetail> {
    if (isTauriRuntime()) {
      return invoke("knowledge_get_document_detail", { relDir });
    }
    return {
      doc: {
        docId: "d_fe_01",
        categoryId: "FrontendDocs",
        title: "React 19 渲染与状态分层指南",
        summary: "拆分 Server/Client 状态，避免 Context 过度重渲染与派生状态冗余。",
        topicCount: 2,
        sourceName: "react19-guide.md",
        sourcePath: "/Users/stephen/Documents/obsidian/Frontend/react19-guide.md",
        relDir,
        ingestMode: "local_direct",
        updatedAt: "2026-12-04 17:30",
      },
      topics: [
        {
          topicId: "d_fe_01_1",
          topicName: "状态分层原则",
          topicPath: "状态分层原则",
          depth: 1,
          summary: "优先使用 URL / TanStack Query 管理服务端状态，本地 UI 状态尽量下沉。",
          content:
            "## 状态分层原则\n\n优先使用 URL / Query 缓存服务端数据，本地表单和浮层状态尽量留在组件内部。",
          relPath: `${relDir}/topic_01.md`,
          labels: ["react", "state"],
        },
        {
          topicId: "d_fe_01_2",
          topicName: "性能排查清单",
          topicPath: "性能排查清单",
          depth: 1,
          summary: "利用 React Profiler 定位高频 Commit，优先结构拆组件而非盲目 useMemo。",
          content:
            "## 性能排查清单\n\n利用 React Profiler 定位高频 Commit，将变化频率高的子树下移。",
          relPath: `${relDir}/topic_02.md`,
          labels: ["performance"],
        },
      ],
      originalFilePath: `${relDir}/original/react19-guide.md`,
    };
  },

  async knowledgeImportFiles(
    botProjectId: string,
    categoryId: string,
    filePaths: string[]
  ): Promise<KnowledgeImportOutcome> {
    if (isTauriRuntime()) {
      return invoke("knowledge_import_files", {
        botProjectId,
        categoryId,
        filePaths,
      });
    }
    return {
      imported: filePaths.length,
      skippedUnchanged: 0,
      blockedByPrivacy: 0,
      failed: [],
      mode: previewConfig.models.rerankEnabled ? "everos_native" : "local_direct",
      commitHash: "preview-kb-import",
    };
  },

  async knowledgeUpdateTopic(
    relPath: string,
    newContent: string
  ): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke("knowledge_update_topic", { relPath, newContent });
    }
    return "preview-topic-save";
  },

  async knowledgeDeleteDocument(relDir: string): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke("knowledge_delete_document", { relDir });
    }
    return "preview-doc-del";
  },

  async knowledgeSearchInBot(
    botProjectId: string,
    query: string,
    topK = 10
  ): Promise<BotKnowledgeSearchResult> {
    if (isTauriRuntime()) {
      return invoke("knowledge_search_in_bot", { botProjectId, query, topK });
    }
    return {
      hits: [
        {
          topicId: "d_fe_01_1",
          docId: "d_fe_01",
          docTitle: "React 19 渲染与状态分层指南",
          categoryId: "FrontendDocs",
          topicName: "状态分层原则",
          snippet: "优先使用 URL / Query 缓存服务端数据，本地表单状态尽量下沉。",
          score: 0.91,
          degraded: !previewConfig.models.rerankEnabled,
        },
      ],
      degraded: !previewConfig.models.rerankEnabled,
    };
  },

  // ── M4: Connectors (Codex / Antigravity Sessions, Obsidian, MCP) ─────────

  async connectorScanSessions(
    sourceAgent: string,
    customDir?: string | null,
    targetProjectId?: string | null
  ): Promise<ScannedSession[]> {
    if (isTauriRuntime()) {
      return invoke("connector_scan_sessions", {
        sourceAgent,
        customDir: customDir?.trim() ? customDir.trim() : null,
        targetProjectId: targetProjectId ?? null,
      });
    }
    return [
      {
        path: `/Users/stephen/.${sourceAgent}/sessions/2026-12-04-shoushou.jsonl`,
        sourceAgent,
        title: "兽兽Ever 架构设计与 DeepSeek 模型选型",
        messageCount: 18,
        sizeBytes: 42_100,
        modifiedAt: "2026-12-04 16:40",
        alreadyImported: false,
      },
    ];
  },

  async connectorImportSessions(
    sourceAgent: string,
    sessionPaths: string[],
    targetProjectId?: string | null,
    alsoArchiveToKnowledge = true
  ): Promise<SessionImportReport> {
    if (isTauriRuntime()) {
      return invoke("connector_import_sessions", {
        sourceAgent,
        sessionPaths,
        targetProjectId: targetProjectId ?? null,
        alsoArchiveToKnowledge,
      });
    }
    return {
      imported: sessionPaths.length,
      skippedAlreadyImported: 0,
      blockedByPrivacy: 0,
      failed: [],
      commitHash: "preview-sess-import",
    };
  },

  async connectorScanObsidian(
    folderPath: string,
    mode: "knowledge" | "memory",
    targetProjectId: string
  ): Promise<ScannedObsidianFile[]> {
    if (isTauriRuntime()) {
      return invoke("connector_scan_obsidian", {
        folderPath,
        mode,
        targetProjectId,
      });
    }
    return [
      {
        path: `${folderPath}/React设计模式.md`,
        relPath: "React设计模式.md",
        title: "React设计模式",
        sizeBytes: 12_400,
        modifiedAt: "2026-12-04 15:20",
        alreadyImported: false,
      },
    ];
  },

  async connectorImportObsidian(
    mode: "knowledge" | "memory",
    targetProjectId: string,
    categoryId: string,
    filePaths: string[]
  ): Promise<KnowledgeImportOutcome> {
    if (isTauriRuntime()) {
      return invoke("connector_import_obsidian", {
        mode,
        targetProjectId,
        categoryId,
        filePaths,
      });
    }
    return {
      imported: filePaths.length,
      skippedUnchanged: 0,
      blockedByPrivacy: 0,
      failed: [],
      mode: mode === "memory" ? "everos_memory" : "local_direct",
      commitHash: "preview-obs-import",
    };
  },

  async connectorDetectAgents(): Promise<AgentMcpStatus[]> {
    if (isTauriRuntime()) {
      return invoke("connector_detect_agents");
    }
    return [
      {
        agentId: "codex",
        name: "Codex CLI",
        detected: true,
        configPath: "~/.codex/config.toml",
        everosInstalled: false,
        canAutoInstall: true,
        manualSnippet:
          '[mcp_servers.shoushou_ever]\ncommand = "python3"\nargs = ["/Volumes/SSD/EverOS-data/.shoushou/shoushou_mcp.py"]',
      },
      {
        agentId: "antigravity",
        name: "Antigravity",
        detected: true,
        configPath: "~/.gemini/antigravity/mcp_config.json",
        everosInstalled: false,
        canAutoInstall: true,
        manualSnippet:
          '{\n  "mcpServers": {\n    "shoushou-ever": { "command": "python3", "args": ["/Volumes/SSD/EverOS-data/.shoushou/shoushou_mcp.py"] }\n  }\n}',
      },
    ];
  },

  async connectorInstallMcp(agentId: string): Promise<string> {
    if (isTauriRuntime()) {
      return invoke("connector_install_mcp", { agentId });
    }
    return `已为 ${agentId} 写入 shoushou-ever MCP 配置（Preview）`;
  },

  // ── M5: EverMe-style Multi-Bot Chat ──────────────────────────────────────

  async botChatList(botId: string, limit = 60): Promise<BotChatMessage[]> {
    if (isTauriRuntime()) {
      return invoke("bot_chat_list", { botId, limit });
    }
    return [];
  },

  async botChatSend(
    botId: string,
    message: string,
    autoRemember = true
  ): Promise<BotChatReply> {
    if (isTauriRuntime()) {
      return invoke("bot_chat_send", { botId, message, autoRemember });
    }
    const now = new Date().toISOString();
    return {
      userMessage: {
        messageId: "u-preview",
        botId,
        role: "user",
        content: message,
        citations: [],
        createdAt: now,
      },
      assistantMessage: {
        messageId: "a-preview",
        botId,
        role: "assistant",
        content: `（Preview 回复）已结合 Bot「${botId}」的专属知识库与个人记忆回答：${message}`,
        citations: [],
        createdAt: now,
      },
      remembered: autoRemember,
      knowledgeDegraded: !previewConfig.models.rerankEnabled,
    };
  },

  async botChatClear(botId: string): Promise<number> {
    if (isTauriRuntime()) {
      return invoke("bot_chat_clear", { botId });
    }
    return 0;
  },
};
