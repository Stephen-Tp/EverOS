import { useState } from "react";
import {
  AlertTriangle,
  Play,
  RefreshCw,
  RotateCw,
  Search,
  Sparkles,
  Square,
  Terminal,
} from "lucide-react";
import { ipc } from "../lib/ipc";
import type { DesktopConfig, EngineStatus, OverviewCounts } from "../types/ipc";

interface DashboardPageProps {
  config: DesktopConfig;
  engineStatus: EngineStatus | null;
  counts: OverviewCounts | null;
  onRefreshStatus: () => Promise<void>;
  onOpenSearch: () => void;
  onNavigate: (page: "settings" | "memory" | "knowledge" | "connectors") => void;
}

export function DashboardPage({
  config,
  engineStatus,
  counts,
  onRefreshStatus,
  onOpenSearch,
  onNavigate,
}: DashboardPageProps) {
  const [busy, setBusy] = useState<string | null>(null);
  const [actionMsg, setActionMsg] = useState<{ kind: "ok" | "error"; text: string } | null>(
    null
  );
  const [logs, setLogs] = useState<string[]>([]);
  const [showLogs, setShowLogs] = useState(false);

  const isOnline =
    engineStatus?.state === "running_managed" ||
    engineStatus?.state === "attached";

  const runAction = async (label: string, fn: () => Promise<unknown>) => {
    setBusy(label);
    setActionMsg(null);
    try {
      await fn();
      await onRefreshStatus();
      setActionMsg({ kind: "ok", text: `${label}已完成` });
    } catch (err) {
      setActionMsg({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const toggleLogs = async () => {
    if (!showLogs) {
      const list = await ipc.engineGetLogs();
      setLogs(list);
    }
    setShowLogs((v) => !v);
  };

  return (
    <div className="page-container">
      {engineStatus?.portReassigned && engineStatus.port && (
        <div className="banner info">
          <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 2 }} />
          <div>
            默认端口 {config.preferredPort} 已被非同源进程占用，为保护数据安全已拒绝盲目 Attach，当前运行在独立端口{" "}
            <code>127.0.0.1:{engineStatus.port}</code>（接入 MCP 时请使用此端口）。
          </div>
        </div>
      )}

      {isOnline && !engineStatus?.capabilities.rerank && (
        <div className="banner warn">
          <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 2 }} />
          <div style={{ flex: 1 }}>
            <strong>知识库处于轻量降级模式（未检测到本地 Rerank）</strong>：记忆库检索完整可用，知识库上传/语义搜索已按规范自动禁防 422 并降级为本地 Markdown 关键词检索。
          </div>
          <button className="btn sm" onClick={() => onNavigate("settings")}>
            去配置本地 Rerank
          </button>
        </div>
      )}

      {engineStatus?.lastError && (
        <div className="banner error">
          <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 2 }} />
          <span>{engineStatus.lastError}</span>
        </div>
      )}

      {actionMsg && (
        <div className={`banner ${actionMsg.kind}`}>{actionMsg.text}</div>
      )}

      {/* Runtime Control Panel */}
      <section className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">EverOS 本地引擎托管状态</h2>
            <p className="panel-desc">
              根目录：<code>{engineStatus?.resolvedRoot || config.everosRoot}</code>
              {" · "}作用域：<code>{config.memoryScope.appId}/{config.memoryScope.projectId}</code>
            </p>
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            {!isOnline ? (
              <button
                id="btn-engine-start"
                className="btn accent"
                disabled={busy !== null}
                onClick={() => void runAction("启动引擎", () => ipc.engineStart())}
              >
                <Play size={14} /> {busy === "启动引擎" ? "启动中..." : "启动 EverOS"}
              </button>
            ) : (
              <>
                <button
                  id="btn-trigger-reflection"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() =>
                    void runAction("触发离线反思", () => ipc.engineTriggerReflection())
                  }
                >
                  <Sparkles size={14} /> 触发反思
                </button>
                <button
                  id="btn-engine-restart"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() => void runAction("重启引擎", () => ipc.engineRestart())}
                >
                  <RotateCw size={14} /> 重启
                </button>
                <button
                  id="btn-engine-stop"
                  className="btn danger"
                  disabled={busy !== null}
                  onClick={() => void runAction("安全停止引擎", () => ipc.engineStop())}
                >
                  <Square size={13} /> 停止
                </button>
              </>
            )}
            <button
              id="btn-toggle-logs"
              className="btn"
              onClick={() => void toggleLogs()}
            >
              <Terminal size={14} /> {showLogs ? "隐藏日志" : "引擎日志"}
            </button>
          </div>
        </div>

        <div className="cap-grid">
          <div className="cap-item">
            <div className="cap-item-top">
              <span>运行模式</span>
              <span className={`badge ${isOnline ? "ok" : "warn"}`}>
                {engineStatus?.state === "running_managed"
                  ? "宿主托管"
                  : engineStatus?.state === "attached"
                    ? "安全复用"
                    : engineStatus?.state === "starting"
                      ? "启动中"
                      : "未运行"}
              </span>
            </div>
            <div className="field-hint" style={{ fontFamily: "var(--font-mono)" }}>
              {engineStatus?.port ? `127.0.0.1:${engineStatus.port}` : "—"}
              {engineStatus?.pid ? ` · PID ${engineStatus.pid}` : ""}
            </div>
          </div>

          <div className="cap-item">
            <div className="cap-item-top">
              <span>Embedding 向量</span>
              <span className={`badge ${engineStatus?.capabilities.embed ? "ok" : "warn"}`}>
                {engineStatus?.capabilities.embed ? "就绪" : "未就绪"}
              </span>
            </div>
            <div className="field-hint">{config.models.embeddingModel}</div>
          </div>

          <div className="cap-item">
            <div className="cap-item-top">
              <span>Rerank 重排</span>
              <span className={`badge ${engineStatus?.capabilities.rerank ? "ok" : "warn"}`}>
                {engineStatus?.capabilities.rerank ? "本地就绪" : "降级"}
              </span>
            </div>
            <div className="field-hint">
              {config.models.rerankEnabled ? config.models.rerankModel : "未启用"}
            </div>
          </div>

          <div className="cap-item">
            <div className="cap-item-top">
              <span>抽取 LLM</span>
              <span className="badge">{config.models.llmUsesLocalEndpoint ? "纯本地" : "DeepSeek"}</span>
            </div>
            <div className="field-hint">{config.models.llmModel}</div>
          </div>
        </div>

        {showLogs && (
          <div style={{ marginTop: 14 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
              <span className="field-hint">最近 200 行 EverOS 运行输出</span>
              <button
                className="btn sm"
                onClick={async () => setLogs(await ipc.engineGetLogs())}
              >
                <RefreshCw size={12} /> 刷新日志
              </button>
            </div>
            <div className="log-box">
              {logs.length > 0 ? logs.join("\n") : "（暂无日志输出）"}
            </div>
          </div>
        )}
      </section>

      {/* Metrics Summary */}
      <section className="metrics-row">
        <div className="metric-box">
          <div className="metric-label">本地 Markdown 真源文件</div>
          <div className="metric-value">{counts?.localMarkdownFiles ?? "—"}</div>
          <div className="metric-foot">users / agents / knowledge</div>
        </div>
        <div className="metric-box">
          <div className="metric-label">知识库分类（L0）</div>
          <div className="metric-value">{counts?.knowledgeCategories ?? "—"}</div>
          <div className="metric-foot">.taxonomy.md 热更新</div>
        </div>
        <div className="metric-box">
          <div className="metric-label">已入库知识文档（L1）</div>
          <div className="metric-value">{counts?.knowledgeDocuments ?? "—"}</div>
          <div className="metric-foot">
            {engineStatus?.capabilities.rerank ? "hybrid 混合检索可用" : "本地关键词降级"}
          </div>
        </div>
      </section>

      {/* Quick Actions */}
      <section className="panel">
        <div className="panel-header" style={{ marginBottom: 12 }}>
          <div>
            <h2 className="panel-title">快速入口</h2>
            <p className="panel-desc">按下 ⌘K 可随时唤出跨记忆库与知识库的本地联合检索。</p>
          </div>
        </div>
        <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
          <button className="btn primary" onClick={onOpenSearch}>
            <Search size={14} /> 全局联合检索（⌘K）
          </button>
          <button className="btn" onClick={() => onNavigate("settings")}>
            模型与钥匙串设置
          </button>
          <button className="btn" onClick={() => onNavigate("memory")}>
            记忆库治理（M2）
          </button>
          <button className="btn" onClick={() => onNavigate("connectors")}>
            连接器中心（M4）
          </button>
        </div>
      </section>
    </div>
  );
}
