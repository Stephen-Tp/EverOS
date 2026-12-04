import { useEffect, useState } from "react";
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  HardDrive,
  KeyRound,
  Play,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { DataEgressTable } from "../components/DataEgressTable";
import { ipc, MODEL_TEMPLATES } from "../lib/ipc";
import type {
  DesktopConfig,
  ModelDoctorReport,
  ModelTemplateId,
  OllamaModelInfo,
  StorageValidationResult,
} from "../types/ipc";

interface OnboardingWizardProps {
  initialConfig: DesktopConfig;
  hasKeyInitially: boolean;
  onCompleted: (config: DesktopConfig) => void;
}

export function OnboardingWizard({
  initialConfig,
  hasKeyInitially,
  onCompleted,
}: OnboardingWizardProps) {
  const [step, setStep] = useState<1 | 2 | 3>(1);
  const [config, setConfig] = useState<DesktopConfig>({
    ...initialConfig,
    everosRoot:
      initialConfig.everosRoot || "/Volumes/SSD/EverOS-data",
  });
  const [validation, setValidation] = useState<StorageValidationResult | null>(
    null
  );
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [hasKey, setHasKey] = useState(hasKeyInitially);
  const [ollamaModels, setOllamaModels] = useState<OllamaModelInfo[]>([]);
  const [ollamaHint, setOllamaHint] = useState<string | null>(null);
  const [doctor, setDoctor] = useState<ModelDoctorReport | null>(null);
  const [testing, setTesting] = useState(false);
  const [launching, setLaunching] = useState(false);
  const [launchError, setLaunchError] = useState<string | null>(null);

  const runValidation = async (path: string) => {
    const res = await ipc.validateStorageRoot(path);
    setValidation(res);
  };

  useEffect(() => {
    void runValidation(config.everosRoot);
  }, []);

  const handleSelectTemplate = async (tpl: ModelTemplateId) => {
    const preset = await ipc.getModelTemplate(tpl);
    setConfig((prev) => ({ ...prev, models: preset }));
    setDoctor(null);
  };

  const handleDiscoverOllama = async () => {
    setOllamaHint("正在探测本地 Ollama (127.0.0.1:11434)...");
    try {
      const list = await ipc.listOllamaModels();
      setOllamaModels(list);
      setOllamaHint(
        list.length > 0
          ? `已发现 ${list.length} 个本地 Ollama 模型`
          : "Ollama 在线，但尚未拉取模型（可执行 ollama pull qwen3-embedding:0.6b）"
      );
    } catch (e) {
      setOllamaModels([]);
      setOllamaHint(String(e));
    }
  };

  const handleRunDoctor = async () => {
    setTesting(true);
    try {
      const report = await ipc.testModelConnectivity(config.models, apiKeyInput);
      setDoctor(report);
    } finally {
      setTesting(false);
    }
  };

  const handleFinishAndLaunch = async (startNow: boolean) => {
    setLaunching(true);
    setLaunchError(null);
    try {
      const finalConfig: DesktopConfig = {
        ...config,
        onboardingCompleted: true,
      };
      const saved = await ipc.saveConfig(finalConfig, apiKeyInput);
      setHasKey(saved.hasLlmApiKey);
      if (startNow) {
        try {
          await ipc.engineStart();
        } catch (err) {
          setLaunchError(String(err));
          setLaunching(false);
          return;
        }
      }
      onCompleted(saved.config);
    } catch (err) {
      setLaunchError(String(err));
    } finally {
      setLaunching(false);
    }
  };

  return (
    <div className="wizard-shell">
      <div className="wizard-card">
        <div>
          <div className="sidebar-brand" style={{ padding: 0, marginBottom: 14 }}>
            <div className="brand-mark">
              <div className="brand-mark-ring">
                <div className="brand-mark-dot" />
              </div>
            </div>
            <div>
              <div className="brand-title">欢迎使用「兽兽Ever」</div>
              <div className="brand-sub">
                基于开源 EverOS 的本地优先个人记忆中枢 · 首次初始化向导
              </div>
            </div>
          </div>

          <div className="wizard-steps">
            <span className={`wizard-step-pill ${step === 1 ? "active" : "done"}`}>
              1. 独立存储目录
            </span>
            <span
              className={`wizard-step-pill ${
                step === 2 ? "active" : step > 2 ? "done" : ""
              }`}
            >
              2. DeepSeek 与本地模型
            </span>
            <span className={`wizard-step-pill ${step === 3 ? "active" : ""}`}>
              3. 启动本地引擎
            </span>
          </div>
        </div>

        {step === 1 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <div className="field">
              <label htmlFor="wizard-root-input">
                独立运行数据目录（EVEROS_ROOT）
              </label>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  id="wizard-root-input"
                  className="input mono"
                  value={config.everosRoot}
                  onChange={(e) => {
                    const next = e.target.value;
                    setConfig((p) => ({ ...p, everosRoot: next }));
                    void runValidation(next);
                  }}
                  placeholder="/Volumes/SSD/EverOS-data"
                />
                <button
                  className="btn sm"
                  onClick={() => {
                    const v = "/Volumes/SSD/EverOS-data";
                    setConfig((p) => ({ ...p, everosRoot: v }));
                    void runValidation(v);
                  }}
                >
                  外置 SSD 推荐路径
                </button>
                <button
                  className="btn sm"
                  onClick={() => {
                    const v = "~/.everos";
                    setConfig((p) => ({ ...p, everosRoot: v }));
                    void runValidation(v);
                  }}
                >
                  ~/.everos
                </button>
              </div>
              <span className="field-hint">
                源码仓库位于 /Volumes/SSD/EverOS 时，运行数据必须放在平级独立目录（如 /Volumes/SSD/EverOS-data），绝不混入源码仓库的 data/ 目录。
              </span>
            </div>

            {validation && validation.errors.length > 0 && (
              <div className="banner error">
                <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 2 }} />
                <div>
                  {validation.errors.map((e, i) => (
                    <div key={i}>{e}</div>
                  ))}
                </div>
              </div>
            )}

            {validation && validation.valid && (
              <div className="banner ok">
                <CheckCircle2 size={16} style={{ flexShrink: 0, marginTop: 2 }} />
                <div>
                  <div>目录校验通过：{validation.resolvedPath}</div>
                  {validation.externalVolume && (
                    <div style={{ fontSize: 12, opacity: 0.9 }}>
                      已确认外置卷 /Volumes/{validation.externalVolume} 正常挂载。
                    </div>
                  )}
                  {validation.warnings.map((w, i) => (
                    <div key={i} style={{ fontSize: 12, opacity: 0.9 }}>
                      {w}
                    </div>
                  ))}
                </div>
              </div>
            )}

            <div className="form-grid">
              <div className="field">
                <label htmlFor="wizard-user-id">默认用户标识（user_id）</label>
                <input
                  id="wizard-user-id"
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
              <div className="field">
                <label htmlFor="wizard-port">首选本地端口（127.0.0.1）</label>
                <input
                  id="wizard-port"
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
            </div>
          </div>
        )}

        {step === 2 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            <div className="template-grid">
              {(
                [
                  {
                    id: "deepseek_local_full",
                    title: "模板 A：DeepSeek + 本地向量/重排",
                    desc: "推荐主力。DeepSeek 负责高质量抽取，向量化与重排全本地，知识库完整可用且搜索词不出本机。",
                  },
                  {
                    id: "deepseek_local_lite",
                    title: "模板 B：DeepSeek + 本地向量（轻量）",
                    desc: "省内存免装本地 Rerank。记忆库混合检索完整，知识库自动降级为本地关键词检索。",
                  },
                  {
                    id: "pure_local",
                    title: "模板 C：纯本地 Ollama / MLX",
                    desc: "0 字节外发，全离线运行。建议 Apple Silicon Mac 内存 ≥ 16GB。",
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

            {!config.models.llmUsesLocalEndpoint && (
              <div className="panel-subtle" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                  <span style={{ display: "inline-flex", alignItems: "center", gap: 6, fontWeight: 600, fontSize: 13 }}>
                    <KeyRound size={15} /> DeepSeek API Key（存入 macOS 钥匙串）
                  </span>
                  {hasKey && <span className="badge ok">钥匙串已保存</span>}
                </div>
                <input
                  id="wizard-deepseek-key"
                  type="password"
                  className="input mono"
                  value={apiKeyInput}
                  onChange={(e) => setApiKeyInput(e.target.value)}
                  placeholder={
                    hasKey
                      ? "已保存在系统钥匙串中（留空保持不变，输入则更新）"
                      : "sk-...（不会写入 everos.toml 明文，启动时通过 EVEROS_LLM__API_KEY 注入）"
                  }
                />
              </div>
            )}

            <div className="form-grid">
              <div className="field">
                <label>LLM 抽取模型</label>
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
                <label>
                  本地 Embedding 模型（dim={config.models.embeddingDim}）
                </label>
                <div style={{ display: "flex", gap: 6 }}>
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
                  <button
                    type="button"
                    className="btn sm"
                    onClick={() => void handleDiscoverOllama()}
                  >
                    <RefreshCw size={13} /> 探测 Ollama
                  </button>
                </div>
              </div>
            </div>

            {ollamaHint && (
              <div className="field-hint">
                {ollamaHint}
                {ollamaModels.length > 0 && (
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 6 }}>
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

            <div className="panel-subtle">
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 8, color: "var(--ink-secondary)" }}>
                数据外发边界对照（透明隐私声明）
              </div>
              <DataEgressTable activeTemplate={config.models.templateId} />
            </div>

            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <button
                type="button"
                className="btn"
                disabled={testing}
                onClick={() => void handleRunDoctor()}
              >
                <ShieldCheck size={15} />
                {testing ? "正在测试连通性..." : "Model Doctor 连通性测试"}
              </button>
              {doctor && (
                <span className={`badge ${doctor.llm.ok && doctor.embedding.ok ? "ok" : "warn"}`}>
                  LLM {doctor.llm.ok ? "✓" : "✗"} · Embed {doctor.embedding.ok ? "✓" : "✗"} · Rerank{" "}
                  {doctor.rerank.enabled ? (doctor.rerank.ok ? "✓" : "✗") : "已关闭(降级)"}
                </span>
              )}
            </div>
          </div>
        )}

        {step === 3 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <div className="panel-subtle" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div style={{ fontWeight: 600, display: "flex", alignItems: "center", gap: 7 }}>
                <HardDrive size={15} /> 即将写入以下本地配置并拉起 EverOS
              </div>
              <div className="field-hint">
                数据根目录：<code style={{ fontFamily: "var(--font-mono)" }}>{config.everosRoot}</code>
              </div>
              <div className="field-hint">
                模型预设：
                <code style={{ fontFamily: "var(--font-mono)" }}>
                  {config.models.templateId} ({config.models.llmModel} + {config.models.embeddingModel})
                </code>
              </div>
              <div className="field-hint">
                安全机制：<code>everos.toml</code> 不保存明文 Key，启动子进程时经环境变量注入；端口冲突时执行 3 重 Attach 校验或自动分配 18000+ 独立端口。
              </div>
            </div>

            {launchError && (
              <div className="banner error">
                <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 2 }} />
                <span>{launchError}</span>
              </div>
            )}
          </div>
        )}

        <div className="wizard-footer">
          <div>
            {step > 1 && (
              <button
                className="btn"
                onClick={() => setStep((s) => (s === 3 ? 2 : 1))}
              >
                上一步
              </button>
            )}
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            {step < 3 && (
              <button
                className="btn primary"
                disabled={step === 1 && validation !== null && !validation.valid}
                onClick={() => setStep((s) => (s === 1 ? 2 : 3))}
              >
                下一步 <ArrowRight size={14} />
              </button>
            )}
            {step === 3 && (
              <>
                <button
                  className="btn"
                  disabled={launching}
                  onClick={() => void handleFinishAndLaunch(false)}
                >
                  仅保存配置进入工作台
                </button>
                <button
                  className="btn accent"
                  disabled={launching}
                  onClick={() => void handleFinishAndLaunch(true)}
                >
                  <Play size={14} />
                  {launching ? "正在拉起 EverOS..." : "保存并启动 EverOS 引擎"}
                </button>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

// Keep reference for fallback template typing
void MODEL_TEMPLATES;
