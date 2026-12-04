import { useEffect, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  KeyRound,
  RefreshCw,
  Save,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { DataEgressTable } from "../components/DataEgressTable";
import { ipc } from "../lib/ipc";
import type {
  DesktopConfig,
  ModelDoctorReport,
  ModelTemplateId,
  OllamaModelInfo,
  StorageValidationResult,
} from "../types/ipc";

interface SettingsPageProps {
  initialConfig: DesktopConfig;
  initialHasKey: boolean;
  onConfigSaved: (cfg: DesktopConfig, hasKey: boolean) => void;
  onReopenWizard: () => void;
}

export function SettingsPage({
  initialConfig,
  initialHasKey,
  onConfigSaved,
  onReopenWizard,
}: SettingsPageProps) {
  const [config, setConfig] = useState<DesktopConfig>(initialConfig);
  const [hasKey, setHasKey] = useState(initialHasKey);
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [validation, setValidation] = useState<StorageValidationResult | null>(
    null
  );
  const [ollamaModels, setOllamaModels] = useState<OllamaModelInfo[]>([]);
  const [ollamaMsg, setOllamaMsg] = useState<string | null>(null);
  const [doctor, setDoctor] = useState<ModelDoctorReport | null>(null);
  const [testing, setTesting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [banner, setBanner] = useState<{ kind: "ok" | "error"; text: string } | null>(
    null
  );

  useEffect(() => {
    setConfig(initialConfig);
    setHasKey(initialHasKey);
  }, [initialConfig, initialHasKey]);

  useEffect(() => {
    void ipc.validateStorageRoot(config.everosRoot).then(setValidation);
  }, [config.everosRoot]);

  const handleSelectTemplate = async (tpl: ModelTemplateId) => {
    const preset = await ipc.getModelTemplate(tpl);
    setConfig((p) => ({ ...p, models: preset }));
    setDoctor(null);
  };

  const handleDiscoverOllama = async () => {
    setOllamaMsg("正在连接本地 Ollama...");
    try {
      const list = await ipc.listOllamaModels();
      setOllamaModels(list);
      setOllamaMsg(
        list.length > 0
          ? `发现 ${list.length} 个本地模型（点击标签填入）`
          : "Ollama 在线，但尚未拉取任何模型"
      );
    } catch (e) {
      setOllamaModels([]);
      setOllamaMsg(String(e));
    }
  };

  const handleRunDoctor = async () => {
    setTesting(true);
    setBanner(null);
    try {
      const res = await ipc.testModelConnectivity(config.models, apiKeyInput);
      setDoctor(res);
    } catch (e) {
      setBanner({ kind: "error", text: String(e) });
    } finally {
      setTesting(false);
    }
  };

  const handleSave = async () => {
    setSaving(true);
    setBanner(null);
    try {
      const saved = await ipc.saveConfig(config, apiKeyInput);
      setApiKeyInput("");
      setHasKey(saved.hasLlmApiKey);
      onConfigSaved(saved.config, saved.hasLlmApiKey);
      setBanner({
        kind: "ok",
        text: "配置已安全写入 everos.toml 与系统钥匙串。若引擎正在运行，请在概览页重启 EverOS 使新模型配置生效。",
      });
    } catch (err) {
      setBanner({ kind: "error", text: String(err) });
    } finally {
      setSaving(false);
    }
  };

  const handleClearKey = async () => {
    const stillHas = await ipc.clearLlmApiKey();
    setHasKey(stillHas);
    setBanner({ kind: "ok", text: "已从系统钥匙串移除保存的 LLM API Key。" });
  };

  return (
    <div className="page-container">
      {banner && <div className={`banner ${banner.kind}`}>{banner.text}</div>}

      {/* Storage & Scope */}
      <section className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">存储根目录与运行环境</h2>
            <p className="panel-desc">
              严格隔离源码目录与运行数据目录，外置 SSD 未挂载时自动拦截启动。
            </p>
          </div>
          <button className="btn sm" onClick={onReopenWizard}>
            重新打开初始化向导
          </button>
        </div>

        <div className="form-grid">
          <div className="field full">
            <label htmlFor="settings-root">独立运行数据目录（EVEROS_ROOT）</label>
            <input
              id="settings-root"
              className="input mono"
              value={config.everosRoot}
              onChange={(e) =>
                setConfig((p) => ({ ...p, everosRoot: e.target.value }))
              }
            />
            {validation && !validation.valid && (
              <div className="banner error" style={{ marginTop: 6 }}>
                <AlertTriangle size={15} style={{ flexShrink: 0, marginTop: 2 }} />
                <span>{validation.errors.join("；")}</span>
              </div>
            )}
          </div>

          <div className="field">
            <label htmlFor="settings-bin">everos 可执行文件路径（可选，留空自动探测）</label>
            <input
              id="settings-bin"
              className="input mono"
              value={config.everosBin ?? ""}
              placeholder="/Volumes/SSD/EverOS/.venv/bin/everos"
              onChange={(e) =>
                setConfig((p) => ({
                  ...p,
                  everosBin: e.target.value.trim() || null,
                }))
              }
            />
          </div>

          <div className="field">
            <label htmlFor="settings-port">首选监听端口（127.0.0.1）</label>
            <input
              id="settings-port"
              type="number"
              className="input mono"
              value={config.preferredPort}
              onChange={(e) =>
                setConfig((p) => ({
                  ...p,
                  preferredPort: Number(e.target.value) || 8000,
                }))
              }
            />
          </div>

          <div className="field">
            <label htmlFor="settings-app-id">统一作用域 app_id / project_id</label>
            <div style={{ display: "flex", gap: 8 }}>
              <input
                id="settings-app-id"
                className="input mono"
                value={config.memoryScope.appId}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    memoryScope: { ...p.memoryScope, appId: e.target.value },
                  }))
                }
              />
              <input
                aria-label="project_id"
                className="input mono"
                value={config.memoryScope.projectId}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    memoryScope: { ...p.memoryScope, projectId: e.target.value },
                  }))
                }
              />
            </div>
          </div>

          <div className="field">
            <label htmlFor="settings-user-id">默认用户标识（user_id）</label>
            <input
              id="settings-user-id"
              className="input mono"
              value={config.memoryScope.userId}
              onChange={(e) =>
                setConfig((p) => ({
                  ...p,
                  memoryScope: { ...p.memoryScope, userId: e.target.value },
                }))
              }
            />
          </div>
        </div>
      </section>

      {/* Model Strategy */}
      <section className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">模型路由与凭据管理（DeepSeek + 本地模型）</h2>
            <p className="panel-desc">
              everos.toml 不保存任何明文 API Key；密钥由系统钥匙串托管并在启动时通过 EVEROS_LLM__API_KEY 环境变量注入。
            </p>
          </div>
          <button
            className="btn sm"
            onClick={() => void handleDiscoverOllama()}
          >
            <RefreshCw size={13} /> 探测本地 Ollama
          </button>
        </div>

        <div className="template-grid" style={{ marginBottom: 16 }}>
          {(
            [
              {
                id: "deepseek_local_full",
                title: "模板 A：DeepSeek + 本地向量/重排",
                desc: "推荐主力。知识库完整可用，搜索词与重排正文留在 127.0.0.1。",
              },
              {
                id: "deepseek_local_lite",
                title: "模板 B：DeepSeek + 本地向量（轻量）",
                desc: "免本地 Rerank；知识库自动降级为本地关键词检索。",
              },
              {
                id: "pure_local",
                title: "模板 C：纯本地 Ollama / MLX",
                desc: "完全离线 0 外发，适合隐私极致要求场景。",
              },
            ] as const
          ).map((t) => (
            <button
              key={t.id}
              type="button"
              className={`template-card ${
                config.models.templateId === t.id ? "selected" : ""
              }`}
              onClick={() => void handleSelectTemplate(t.id)}
            >
              <div className="template-card-title">{t.title}</div>
              <div className="template-card-desc">{t.desc}</div>
            </button>
          ))}
        </div>

        {ollamaMsg && (
          <div className="panel-subtle" style={{ marginBottom: 14 }}>
            <div className="field-hint">{ollamaMsg}</div>
            {ollamaModels.length > 0 && (
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 8 }}>
                {ollamaModels.map((m) => (
                  <button
                    key={m.name}
                    type="button"
                    className="btn sm"
                    onClick={() => {
                      if (m.name.includes("embed") || m.name.includes("bge")) {
                        setConfig((p) => ({
                          ...p,
                          models: { ...p.models, embeddingModel: m.name },
                        }));
                      } else {
                        setConfig((p) => ({
                          ...p,
                          models: { ...p.models, llmModel: m.name },
                        }));
                      }
                    }}
                  >
                    {m.name}
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        {!config.models.llmUsesLocalEndpoint && (
          <div className="panel-subtle" style={{ marginBottom: 14 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 6, fontWeight: 600, fontSize: 13 }}>
                <KeyRound size={15} /> DeepSeek API Key
              </span>
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <span className={`badge ${hasKey ? "ok" : "warn"}`}>
                  {hasKey ? "已存入系统钥匙串" : "未配置"}
                </span>
                {hasKey && (
                  <button
                    type="button"
                    className="btn danger sm"
                    onClick={() => void handleClearKey()}
                  >
                    <Trash2 size={12} /> 清除
                  </button>
                )}
              </div>
            </div>
            <input
              id="settings-llm-key"
              type="password"
              className="input mono"
              value={apiKeyInput}
              onChange={(e) => setApiKeyInput(e.target.value)}
              placeholder={
                hasKey
                  ? "钥匙串中已有密钥（输入新值以替换，留空保持不变）"
                  : "输入 sk-... 后点击底部保存"
              }
            />
          </div>
        )}

        <div className="form-grid" style={{ marginBottom: 16 }}>
          <div className="field">
            <label>LLM Base URL</label>
            <input
              className="input mono"
              value={config.models.llmBaseUrl}
              onChange={(e) =>
                setConfig((p) => ({
                  ...p,
                  models: { ...p.models, llmBaseUrl: e.target.value },
                }))
              }
            />
          </div>
          <div className="field">
            <label>LLM Model</label>
            <input
              className="input mono"
              value={config.models.llmModel}
              onChange={(e) =>
                setConfig((p) => ({
                  ...p,
                  models: { ...p.models, llmModel: e.target.value },
                }))
              }
            />
          </div>

          <div className="field">
            <label>本地 Embedding Base URL</label>
            <input
              className="input mono"
              value={config.models.embeddingBaseUrl}
              onChange={(e) =>
                setConfig((p) => ({
                  ...p,
                  models: { ...p.models, embeddingBaseUrl: e.target.value },
                }))
              }
            />
          </div>
          <div className="field">
            <label>Embedding Model / Dim</label>
            <div style={{ display: "flex", gap: 8 }}>
              <input
                className="input mono"
                value={config.models.embeddingModel}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    models: { ...p.models, embeddingModel: e.target.value },
                  }))
                }
              />
              <input
                type="number"
                className="input mono"
                style={{ width: 92 }}
                value={config.models.embeddingDim}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    models: {
                      ...p.models,
                      embeddingDim: Number(e.target.value) || 1024,
                    },
                  }))
                }
              />
            </div>
          </div>

          <div className="field">
            <label>本地 Rerank 开关与端点（provider=vllm）</label>
            <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
              <input
                type="checkbox"
                checked={config.models.rerankEnabled}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    models: { ...p.models, rerankEnabled: e.target.checked },
                  }))
                }
              />
              <input
                className="input mono"
                disabled={!config.models.rerankEnabled}
                value={config.models.rerankBaseUrl}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    models: { ...p.models, rerankBaseUrl: e.target.value },
                  }))
                }
              />
            </div>
          </div>
          <div className="field">
            <label>Rerank Model</label>
            <input
              className="input mono"
              disabled={!config.models.rerankEnabled}
              value={config.models.rerankModel}
              onChange={(e) =>
                setConfig((p) => ({
                  ...p,
                  models: { ...p.models, rerankModel: e.target.value },
                }))
              }
            />
          </div>
        </div>

        {/* Data Egress Transparency */}
        <div className="panel-subtle" style={{ marginBottom: 16 }}>
          <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 8, color: "var(--ink-secondary)" }}>
            数据外发边界矩阵
          </div>
          <DataEgressTable activeTemplate={config.models.templateId} />
        </div>

        {/* Model Doctor Results */}
        {doctor && (
          <div style={{ display: "flex", flexDirection: "column", gap: 8, marginBottom: 16 }}>
            {[doctor.llm, doctor.embedding, doctor.rerank].map((p) => (
              <div
                key={p.name}
                className={`banner ${p.ok ? "ok" : p.enabled ? "error" : "warn"}`}
              >
                {p.ok ? (
                  <CheckCircle2 size={15} style={{ flexShrink: 0, marginTop: 2 }} />
                ) : (
                  <AlertTriangle size={15} style={{ flexShrink: 0, marginTop: 2 }} />
                )}
                <div>
                  <strong>{p.name}</strong>：{p.message}
                  {p.latencyMs > 0 && `（${p.latencyMs} ms）`}
                  {p.detail && <div style={{ fontSize: 12, opacity: 0.9 }}>{p.detail}</div>}
                </div>
              </div>
            ))}
          </div>
        )}

        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <button
            id="btn-model-doctor"
            type="button"
            className="btn"
            disabled={testing}
            onClick={() => void handleRunDoctor()}
          >
            <ShieldCheck size={15} />
            {testing ? "正在运行 Model Doctor..." : "运行 Model Doctor 诊断"}
          </button>

          <button
            id="btn-save-settings"
            type="button"
            className="btn accent"
            disabled={saving || (validation !== null && !validation.valid)}
            onClick={() => void handleSave()}
          >
            <Save size={15} />
            {saving ? "保存中..." : "保存配置"}
          </button>
        </div>
      </section>
    </div>
  );
}
