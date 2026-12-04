import { invoke } from "@tauri-apps/api/core";
import type {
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
  StorageValidationResult,
  UnifiedSearchResponse,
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

  async memoryLoadHub(): Promise<MemoryHubSnapshot> {
    if (isTauriRuntime()) {
      return invoke("memory_load_hub");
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
};
