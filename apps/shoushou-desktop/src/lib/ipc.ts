import { invoke } from "@tauri-apps/api/core";
import type {
  DesktopConfig,
  EngineStatus,
  LoadedConfigPayload,
  ModelDoctorReport,
  ModelRoutingConfig,
  ModelTemplateId,
  OllamaModelInfo,
  OverviewCounts,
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
};
