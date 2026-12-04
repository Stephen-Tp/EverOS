import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  BookOpen,
  Check,
  CheckCircle2,
  Copy,
  Download,
  FolderSearch,
  MessageSquare,
  Plug,
  RefreshCw,
  ShieldCheck,
  Terminal,
} from "lucide-react";
import { ipc } from "../lib/ipc";
import type {
  AgentMcpStatus,
  BotProfile,
  EngineStatus,
  ScannedObsidianFile,
  ScannedSession,
  TaxonomyCategory,
} from "../types/ipc";

export type ConnectorTab = "sessions" | "obsidian" | "mcp";

interface ConnectorsPageProps {
  engineStatus: EngineStatus | null;
  initialTab?: ConnectorTab;
  initialBotId?: string | null;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function ConnectorsPage({
  engineStatus,
  initialTab = "sessions",
  initialBotId = null,
}: ConnectorsPageProps) {
  const [tab, setTab] = useState<ConnectorTab>(initialTab);
  const [bots, setBots] = useState<BotProfile[]>([]);

  // Tab 1: Sessions state
  const [sessionAgent, setSessionAgent] = useState<"codex" | "antigravity">("codex");
  const [sessionCustomDir, setSessionCustomDir] = useState("");
  const [sessionTargetProject, setSessionTargetProject] = useState("global");
  const [archiveSessionsToKb, setArchiveSessionsToKb] = useState(true);
  const [scannedSessions, setScannedSessions] = useState<ScannedSession[]>([]);
  const [selectedSessionPaths, setSelectedSessionPaths] = useState<Set<string>>(new Set());

  // Tab 2: Obsidian state
  const [obsidianFolder, setObsidianFolder] = useState("");
  const [obsidianMode, setObsidianMode] = useState<"knowledge" | "memory">("knowledge");
  const [obsidianBotId, setObsidianBotId] = useState<string>(initialBotId || "frontend");
  const [obsidianCategories, setObsidianCategories] = useState<TaxonomyCategory[]>([]);
  const [obsidianCategoryId, setObsidianCategoryId] = useState("General");
  const [scannedObsidian, setScannedObsidian] = useState<ScannedObsidianFile[]>([]);
  const [selectedObsidianPaths, setSelectedObsidianPaths] = useState<Set<string>>(new Set());

  // Tab 3: Agent MCP state
  const [agents, setAgents] = useState<AgentMcpStatus[]>([]);
  const [copiedAgent, setCopiedAgent] = useState<string | null>(null);

  const [busy, setBusy] = useState<string | null>(null);
  const [toast, setToast] = useState<{ kind: "ok" | "warn" | "error"; text: string } | null>(
    null
  );
  const [sessionErrors, setSessionErrors] = useState<string[]>([]);
  const [obsidianErrors, setObsidianErrors] = useState<string[]>([]);

  const showToast = useCallback((kind: "ok" | "warn" | "error", text: string) => {
    setToast({ kind, text });
    if (kind === "ok") {
      window.setTimeout(() => {
        setToast((prev) => (prev?.text === text ? null : prev));
      }, 6000);
    }
  }, []);

  const isEngineOnline =
    engineStatus?.state === "running_managed" ||
    engineStatus?.state === "attached";

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    if (initialBotId) {
      setObsidianBotId(initialBotId);
    }
  }, [initialBotId]);

  const loadInitial = useCallback(async () => {
    try {
      const [botList, agentList] = await Promise.all([
        ipc.botList(),
        ipc.connectorDetectAgents(),
      ]);
      setBots(botList);
      setAgents(agentList);
      setObsidianBotId((prev) => {
        if (botList.some((b) => b.botId === prev)) return prev;
        return botList[0]?.botId ?? "general";
      });
    } catch (e) {
      showToast("error", `初始化连接器失败: ${String(e)}`);
    }
  }, [showToast]);

  useEffect(() => {
    void loadInitial();
  }, [loadInitial]);

  const selectedObsidianBot = useMemo(
    () => bots.find((b) => b.botId === obsidianBotId) ?? bots[0] ?? null,
    [bots, obsidianBotId]
  );

  useEffect(() => {
    if (!selectedObsidianBot) return;
    let cancelled = false;
    (async () => {
      try {
        const cats = await ipc.knowledgeGetTaxonomy(selectedObsidianBot.knowledgeProjectId);
        if (cancelled) return;
        setObsidianCategories(cats);
        setObsidianCategoryId((prev) =>
          cats.some((c) => c.id === prev) ? prev : cats[0]?.id ?? "General"
        );
      } catch {
        // Ignore transient taxonomy load error
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [selectedObsidianBot]);

  // ── Session Actions ───────────────────────────────────────────────────────

  const handleScanSessions = async () => {
    setBusy("scan_sessions");
    setSessionErrors([]);
    try {
      const list = await ipc.connectorScanSessions(
        sessionAgent,
        sessionCustomDir,
        sessionTargetProject
      );
      setScannedSessions(list);
      const unimported = new Set(
        list.filter((s) => !s.alreadyImported).map((s) => s.path)
      );
      setSelectedSessionPaths(unimported);
      if (list.length === 0) {
        showToast(
          "warn",
          `未在默认或指定目录中扫描到 ${sessionAgent} 会话文件，可手动填入目录路径重试。`
        );
      } else {
        showToast(
          "ok",
          `扫描到 ${list.length} 个会话，已自动勾选 ${unimported.size} 个尚未导入的会话。`
        );
      }
    } catch (e) {
      const msg = `扫描会话失败: ${String(e)}`;
      setSessionErrors([msg]);
      showToast("error", msg);
    } finally {
      setBusy(null);
    }
  };

  const handleImportSessions = async () => {
    const paths = Array.from(selectedSessionPaths);
    if (paths.length === 0) {
      showToast("warn", "请先勾选至少一个会话");
      return;
    }
    setBusy("import_sessions");
    setSessionErrors([]);
    try {
      const report = await ipc.connectorImportSessions(
        sessionAgent,
        paths,
        sessionTargetProject,
        archiveSessionsToKb
      );
      setSessionErrors(report.failed);
      showToast(
        report.failed.length > 0 ? "warn" : "ok",
        `会话导入完成：已入队/成功 ${report.imported}，已跳过重复 ${report.skippedAlreadyImported}，隐私拦截 ${report.blockedByPrivacy}${
          report.failed.length > 0 ? `，失败 ${report.failed.length}（详见下方错误明细）` : ""
        }。EverOS 后台抽取完成后可在「记忆库」查看。`
      );
      const refreshed = await ipc.connectorScanSessions(
        sessionAgent,
        sessionCustomDir,
        sessionTargetProject
      );
      setScannedSessions(refreshed);
      setSelectedSessionPaths(
        new Set(refreshed.filter((s) => !s.alreadyImported).map((s) => s.path))
      );
    } catch (e) {
      const msg = `导入会话失败: ${String(e)}`;
      setSessionErrors([msg]);
      showToast("error", msg);
    } finally {
      setBusy(null);
    }
  };

  // ── Obsidian Actions ──────────────────────────────────────────────────────

  const handleScanObsidian = async () => {
    const folder = obsidianFolder.trim();
    if (!folder) {
      showToast("warn", "请先填入本机 Obsidian 目录或 Markdown 文件夹绝对路径");
      return;
    }
    const targetProjectId =
      obsidianMode === "knowledge"
        ? selectedObsidianBot?.knowledgeProjectId ?? "global"
        : "global";
    setBusy("scan_obsidian");
    setObsidianErrors([]);
    try {
      const files = await ipc.connectorScanObsidian(folder, obsidianMode, targetProjectId);
      setScannedObsidian(files);
      const unimported = new Set(
        files.filter((f) => !f.alreadyImported).map((f) => f.path)
      );
      setSelectedObsidianPaths(unimported);
      showToast(
        files.length === 0 ? "warn" : "ok",
        files.length === 0
          ? "该目录下未找到 .md 文档"
          : `扫描到 ${files.length} 篇 Markdown 文档，已自动勾选 ${unimported.size} 篇新增/已变更文档。`
      );
    } catch (e) {
      const msg = `扫描 Obsidian 目录失败: ${String(e)}`;
      setObsidianErrors([msg]);
      showToast("error", msg);
    } finally {
      setBusy(null);
    }
  };

  const handleImportObsidian = async () => {
    const paths = Array.from(selectedObsidianPaths);
    if (paths.length === 0) {
      showToast("warn", "请先勾选至少一篇 Markdown 文档");
      return;
    }
    const targetProjectId =
      obsidianMode === "knowledge"
        ? selectedObsidianBot?.knowledgeProjectId ?? "global"
        : "global";
    setBusy("import_obsidian");
    setObsidianErrors([]);
    try {
      const outcome = await ipc.connectorImportObsidian(
        obsidianMode,
        targetProjectId,
        obsidianCategoryId || "General",
        paths
      );
      setObsidianErrors(outcome.failed);
      showToast(
        outcome.failed.length > 0 ? "warn" : "ok",
        `Obsidian 批量导入完成：成功 ${outcome.imported}，未变更跳过 ${outcome.skippedUnchanged}，隐私拦截 ${outcome.blockedByPrivacy}${
          outcome.failed.length > 0 ? `，失败 ${outcome.failed.length}（详见下方错误明细）` : ""
        }（${
          outcome.mode === "memory_extraction" || outcome.mode === "everos_memory"
            ? "记忆库异步抽取模式"
            : outcome.mode === "everos_native"
              ? "EverOS 原生知识库"
              : outcome.mode === "local_direct_fallback"
                ? "本地 Markdown 自动降级直写"
                : "本地 Markdown 直写知识库"
        }）`
      );
      const refreshed = await ipc.connectorScanObsidian(
        obsidianFolder.trim(),
        obsidianMode,
        targetProjectId
      );
      setScannedObsidian(refreshed);
      setSelectedObsidianPaths(
        new Set(refreshed.filter((f) => !f.alreadyImported).map((f) => f.path))
      );
    } catch (e) {
      const msg = `Obsidian 导入失败: ${String(e)}`;
      setObsidianErrors([msg]);
      showToast("error", msg);
    } finally {
      setBusy(null);
    }
  };

  // ── MCP Actions ───────────────────────────────────────────────────────────

  const handleInstallMcp = async (agentId: string) => {
    setBusy(`mcp_${agentId}`);
    try {
      const msg = await ipc.connectorInstallMcp(agentId);
      showToast("ok", msg);
      const updated = await ipc.connectorDetectAgents();
      setAgents(updated);
    } catch (e) {
      showToast("error", `安装 MCP 失败: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const handleCopySnippet = async (agentId: string, snippet: string) => {
    try {
      await navigator.clipboard.writeText(snippet);
      setCopiedAgent(agentId);
      window.setTimeout(() => setCopiedAgent(null), 2000);
    } catch {
      showToast("warn", "复制失败，请手动选中代码片段复制");
    }
  };

  return (
    <div className="page-container">
      {/* Top Segmented Switcher */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 12,
          flexWrap: "wrap",
        }}
      >
        <div className="seg-tabs" role="tablist">
          <button
            role="tab"
            aria-selected={tab === "sessions"}
            className={`seg-tab ${tab === "sessions" ? "active" : ""}`}
            onClick={() => setTab("sessions")}
          >
            <MessageSquare size={14} /> Codex / Antigravity 会话导入
          </button>
          <button
            role="tab"
            aria-selected={tab === "obsidian"}
            className={`seg-tab ${tab === "obsidian" ? "active" : ""}`}
            onClick={() => setTab("obsidian")}
          >
            <BookOpen size={14} /> Obsidian 文档库导入
          </button>
          <button
            role="tab"
            aria-selected={tab === "mcp"}
            className={`seg-tab ${tab === "mcp" ? "active" : ""}`}
            onClick={() => setTab("mcp")}
          >
            <Plug size={14} /> Agent MCP 一键接入
          </button>
        </div>

        <span className="badge ok">
          <ShieldCheck size={12} /> 导入前自动执行本地隐私脱敏与去重
        </span>
      </div>

      {toast && (
        <div className={`banner ${toast.kind}`}>
          <span>{toast.text}</span>
        </div>
      )}

      {/* TAB 1: Codex / Antigravity Local Sessions */}
      {tab === "sessions" && (
        <section className="panel">
          <div className="panel-header">
            <div>
              <h2 className="panel-title">本地 AI 会话批量导入（Codex / Antigravity）</h2>
              <p className="panel-desc">
                扫描本机 JSONL 历史会话记录，自动提取对话轮次、经过隐私拦截/脱敏后写入 EverOS 记忆引擎。
              </p>
            </div>
            {!isEngineOnline && (
              <span className="badge warn">
                <AlertTriangle size={12} /> 需先在「概览」启动 EverOS 引擎
              </span>
            )}
          </div>

          <div className="form-grid" style={{ marginBottom: 14 }}>
            <div className="field">
              <label>会话来源 Agent</label>
              <select
                className="select"
                value={sessionAgent}
                onChange={(e) => {
                  setSessionAgent(e.target.value as "codex" | "antigravity");
                  setScannedSessions([]);
                }}
              >
                <option value="codex">Codex CLI（默认 ~/.codex/sessions）</option>
                <option value="antigravity">
                  Antigravity（默认 ~/.gemini/jetski/brain）
                </option>
              </select>
            </div>

            <div className="field">
              <label>写入目标记忆空间</label>
              <select
                className="select"
                value={sessionTargetProject}
                onChange={(e) => setSessionTargetProject(e.target.value)}
              >
                <option value="global">全局个人记忆池（推荐 · personal/global）</option>
                {bots
                  .filter((b) => b.knowledgeProjectId !== "global")
                  .map((b) => (
                    <option key={b.botId} value={b.knowledgeProjectId}>
                      {b.avatar} {b.name} 专属空间（{b.knowledgeProjectId}）
                    </option>
                  ))}
              </select>
            </div>

            <div className="field full">
              <label>自定义扫描目录（留空使用系统默认路径）</label>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="input mono"
                  placeholder={
                    sessionAgent === "codex"
                      ? "~/.codex/sessions"
                      : "~/.gemini/jetski/brain"
                  }
                  value={sessionCustomDir}
                  onChange={(e) => setSessionCustomDir(e.target.value)}
                />
                <button
                  className="btn primary"
                  disabled={busy === "scan_sessions"}
                  onClick={() => void handleScanSessions()}
                >
                  <FolderSearch size={14} />{" "}
                  {busy === "scan_sessions" ? "扫描中..." : "扫描会话"}
                </button>
              </div>
              <label
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  marginTop: 6,
                  cursor: "pointer",
                  fontSize: 12.5,
                  color: "var(--ink-secondary)",
                }}
              >
                <input
                  type="checkbox"
                  checked={archiveSessionsToKb}
                  onChange={(e) => setArchiveSessionsToKb(e.target.checked)}
                />
                <span>
                  同时将对话纪要归档到目标空间的知识库（<code>ImportedSessions</code> 分类，立即可在「多 Bot 知识库」与「Bot 对话」中查到，无需等待后台 LLM 抽取）
                </span>
              </label>
            </div>
          </div>

          {scannedSessions.length > 0 && (
            <>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  marginBottom: 8,
                  flexWrap: "wrap",
                  gap: 8,
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <span className="field-hint">
                    已选 {selectedSessionPaths.size} / {scannedSessions.length} 个会话
                  </span>
                  <button
                    className="btn sm"
                    onClick={() =>
                      setSelectedSessionPaths(
                        new Set(
                          scannedSessions.filter((s) => !s.alreadyImported).map((s) => s.path)
                        )
                      )
                    }
                  >
                    仅选未导入
                  </button>
                  <button
                    className="btn sm"
                    onClick={() =>
                      setSelectedSessionPaths(new Set(scannedSessions.map((s) => s.path)))
                    }
                  >
                    全选
                  </button>
                  <button
                    className="btn sm"
                    onClick={() => setSelectedSessionPaths(new Set())}
                  >
                    清空
                  </button>
                </div>

                <button
                  className="btn accent"
                  disabled={
                    !isEngineOnline ||
                    selectedSessionPaths.size === 0 ||
                    busy === "import_sessions"
                  }
                  onClick={() => void handleImportSessions()}
                >
                  <Download size={14} />{" "}
                  {busy === "import_sessions"
                    ? "正在导入..."
                    : `批量导入选中的 ${selectedSessionPaths.size} 个会话`}
                </button>
              </div>

              <div className="scan-list">
                {scannedSessions.map((s) => {
                  const checked = selectedSessionPaths.has(s.path);
                  return (
                    <label key={s.path} className="scan-row">
                      <div className="scan-row-main">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => {
                            setSelectedSessionPaths((prev) => {
                              const next = new Set(prev);
                              if (next.has(s.path)) next.delete(s.path);
                              else next.add(s.path);
                              return next;
                            });
                          }}
                        />
                        <div style={{ minWidth: 0 }}>
                          <div className="scan-row-title">{s.title}</div>
                          <div className="scan-row-sub">
                            {s.messageCount} 条消息 · {formatBytes(s.sizeBytes)} · {s.modifiedAt}
                          </div>
                        </div>
                      </div>
                      {s.alreadyImported ? (
                        <span className="badge ok">已导入</span>
                      ) : (
                        <span className="badge">待导入</span>
                      )}
                    </label>
                  );
                })}
              </div>
            </>
          )}

          {sessionErrors.length > 0 && (
            <div className="banner error" style={{ marginTop: 12, flexDirection: "column" }}>
              <strong>导入失败明细（共 {sessionErrors.length} 条）：</strong>
              <ul style={{ margin: "4px 0 0", paddingLeft: 18, fontFamily: "var(--font-mono)", fontSize: 12 }}>
                {sessionErrors.slice(0, 12).map((err, i) => (
                  <li key={i}>{err}</li>
                ))}
              </ul>
            </div>
          )}
        </section>
      )}

      {/* TAB 2: Obsidian / Local Markdown Folder Import */}
      {tab === "obsidian" && (
        <section className="panel">
          <div className="panel-header">
            <div>
              <h2 className="panel-title">Obsidian 文档库 / 本地 Markdown 目录批量导入</h2>
              <p className="panel-desc">
                支持将你的前端、后端、读书笔记等 Obsidian 文件夹导入到指定 Bot 的专属知识库，或作为对话记忆抽取。内置 SHA-256 增量去重与防循环路径保护。
              </p>
            </div>
          </div>

          <div className="form-grid" style={{ marginBottom: 14 }}>
            <div className="field full">
              <label>Obsidian Vault 或任意本地 Markdown 目录绝对路径</label>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="input mono"
                  placeholder="/Users/stephen/Documents/obsidian/FrontendDocs"
                  value={obsidianFolder}
                  onChange={(e) => setObsidianFolder(e.target.value)}
                />
                <button
                  className="btn primary"
                  disabled={busy === "scan_obsidian"}
                  onClick={() => void handleScanObsidian()}
                >
                  <FolderSearch size={14} />{" "}
                  {busy === "scan_obsidian" ? "扫描中..." : "扫描目录"}
                </button>
              </div>
              <span className="field-hint">
                安全保护：若该路径指向或位于 EVEROS_ROOT 内部，系统将自动拒绝扫描以防递归导入死循环。
              </span>
            </div>

            <div className="field">
              <label>导入模式</label>
              <select
                className="select"
                value={obsidianMode}
                onChange={(e) => {
                  setObsidianMode(e.target.value as "knowledge" | "memory");
                  setScannedObsidian([]);
                }}
              >
                <option value="knowledge">
                  知识库模式（推荐 · 导入到指定 Bot 专属知识库，无 Rerank 也可用）
                </option>
                <option value="memory">
                  记忆抽取模式（交给 EverOS LLM 提炼为个人画像/情景记忆）
                </option>
              </select>
            </div>

            {obsidianMode === "knowledge" ? (
              <>
                <div className="field">
                  <label>目标 Bot 知识空间</label>
                  <select
                    className="select"
                    value={obsidianBotId}
                    onChange={(e) => {
                      setObsidianBotId(e.target.value);
                      setScannedObsidian([]);
                    }}
                  >
                    {bots.map((b) => (
                      <option key={b.botId} value={b.botId}>
                        {b.avatar} {b.name}（{b.knowledgeProjectId}）
                      </option>
                    ))}
                  </select>
                </div>

                <div className="field full">
                  <label>写入 L0 知识分类</label>
                  <select
                    className="select"
                    value={obsidianCategoryId}
                    onChange={(e) => setObsidianCategoryId(e.target.value)}
                  >
                    {obsidianCategories.length === 0 ? (
                      <option value="General">General</option>
                    ) : (
                      obsidianCategories.map((c) => (
                        <option key={c.id} value={c.id}>
                          {c.id} — {c.description}
                        </option>
                      ))
                    )}
                  </select>
                </div>
              </>
            ) : (
              <div className="field">
                <label>目标记忆空间</label>
                <input className="input mono" value="personal / global" disabled />
              </div>
            )}
          </div>

          {scannedObsidian.length > 0 && (
            <>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  marginBottom: 8,
                  flexWrap: "wrap",
                  gap: 8,
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <span className="field-hint">
                    已选 {selectedObsidianPaths.size} / {scannedObsidian.length} 篇文档
                  </span>
                  <button
                    className="btn sm"
                    onClick={() =>
                      setSelectedObsidianPaths(
                        new Set(
                          scannedObsidian.filter((f) => !f.alreadyImported).map((f) => f.path)
                        )
                      )
                    }
                  >
                    仅选新增/变更
                  </button>
                  <button
                    className="btn sm"
                    onClick={() =>
                      setSelectedObsidianPaths(new Set(scannedObsidian.map((f) => f.path)))
                    }
                  >
                    全选
                  </button>
                  <button
                    className="btn sm"
                    onClick={() => setSelectedObsidianPaths(new Set())}
                  >
                    清空
                  </button>
                </div>

                <button
                  className="btn accent"
                  disabled={
                    selectedObsidianPaths.size === 0 ||
                    busy === "import_obsidian" ||
                    (obsidianMode === "memory" && !isEngineOnline)
                  }
                  onClick={() => void handleImportObsidian()}
                >
                  <Download size={14} />{" "}
                  {busy === "import_obsidian"
                    ? "导入中..."
                    : obsidianMode === "knowledge"
                      ? `导入 ${selectedObsidianPaths.size} 篇到「${selectedObsidianBot?.name ?? "Bot"}」`
                      : `抽取 ${selectedObsidianPaths.size} 篇到记忆库`}
                </button>
              </div>

              <div className="scan-list">
                {scannedObsidian.map((f) => {
                  const checked = selectedObsidianPaths.has(f.path);
                  return (
                    <label key={f.path} className="scan-row">
                      <div className="scan-row-main">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => {
                            setSelectedObsidianPaths((prev) => {
                              const next = new Set(prev);
                              if (next.has(f.path)) next.delete(f.path);
                              else next.add(f.path);
                              return next;
                            });
                          }}
                        />
                        <div style={{ minWidth: 0 }}>
                          <div className="scan-row-title">{f.title}</div>
                          <div className="scan-row-sub">
                            {f.relPath} · {formatBytes(f.sizeBytes)} · {f.modifiedAt}
                          </div>
                        </div>
                      </div>
                      {f.alreadyImported ? (
                        <span className="badge ok">未变更(已入库)</span>
                      ) : (
                        <span className="badge">待导入</span>
                      )}
                    </label>
                  );
                })}
              </div>
            </>
          )}

          {obsidianErrors.length > 0 && (
            <div className="banner error" style={{ marginTop: 12, flexDirection: "column" }}>
              <strong>导入失败明细（共 {obsidianErrors.length} 条）：</strong>
              <ul style={{ margin: "4px 0 0", paddingLeft: 18, fontFamily: "var(--font-mono)", fontSize: 12 }}>
                {obsidianErrors.slice(0, 12).map((err, i) => (
                  <li key={i}>{err}</li>
                ))}
              </ul>
            </div>
          )}
        </section>
      )}

      {/* TAB 3: Agent MCP Auto-Detect & One-Click Install */}
      {tab === "mcp" && (
        <section className="panel">
          <div className="panel-header">
            <div>
              <h2 className="panel-title">本地 AI Agent MCP 一键接入（多 Bot 知识库 + 个人记忆）</h2>
              <p className="panel-desc">
                点击安装会自动在 <code>.shoushou/shoushou_mcp.py</code> 部署零依赖本地 MCP Bridge（无需联网或 <code>uvx</code>），并备份原配置后写入 Codex / Antigravity / Cursor。
              </p>
            </div>
            <button
              className="btn sm"
              onClick={async () => {
                const updated = await ipc.connectorDetectAgents();
                setAgents(updated);
                showToast("ok", "已重新探测本机 Agent 配置状态");
              }}
            >
              <RefreshCw size={13} /> 重新探测
            </button>
          </div>

          <div className="banner info" style={{ marginBottom: 14, flexDirection: "column", gap: 4 }}>
            <strong>接入后，Codex / Antigravity 可直接调用以下 6 个工具共享你的 Bot 知识与记忆：</strong>
            <div style={{ fontSize: 12.5, lineHeight: 1.55 }}>
              <code>list_bots</code>（查看全部 Bot 与人设）·{" "}
              <code>search_bot_knowledge(bot_id=&quot;frontend&quot;, query=...)</code>（查前端 Bot 知识库）·{" "}
              <code>read_bot_document</code>（读完整章节）·{" "}
              <code>get_user_profile</code>（读个人画像）·{" "}
              <code>search_memory</code> / <code>save_memory</code>（读写长期记忆）
            </div>
          </div>

          <div className="agent-grid">
            {agents.map((ag) => (
              <div
                key={ag.agentId}
                className="panel-subtle"
                style={{ display: "flex", flexDirection: "column", gap: 10 }}
              >
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <Terminal size={15} />
                    <strong>{ag.name}</strong>
                  </div>
                  {ag.everosInstalled ? (
                    <span className="badge ok">
                      <CheckCircle2 size={12} /> 已接入 MCP
                    </span>
                  ) : ag.detected ? (
                    <span className="badge warn">已检测到 · 未接入</span>
                  ) : (
                    <span className="badge">未检测到配置</span>
                  )}
                </div>

                <div className="field-hint" style={{ fontFamily: "var(--font-mono)" }}>
                  配置文件：{ag.configPath}
                </div>

                <pre className="code-snippet">{ag.manualSnippet}</pre>

                <div style={{ display: "flex", alignItems: "center", gap: 8, marginTop: "auto" }}>
                  {ag.canAutoInstall && (
                    <button
                      className={`btn sm ${ag.everosInstalled ? "" : "primary"}`}
                      disabled={busy === `mcp_${ag.agentId}`}
                      onClick={() => void handleInstallMcp(ag.agentId)}
                    >
                      <Plug size={12} />{" "}
                      {busy === `mcp_${ag.agentId}`
                        ? "写入中..."
                        : ag.everosInstalled
                          ? "重新写入并覆盖更新"
                          : "备份并一键安装 MCP"}
                    </button>
                  )}
                  <button
                    className="btn sm"
                    onClick={() => void handleCopySnippet(ag.agentId, ag.manualSnippet)}
                  >
                    {copiedAgent === ag.agentId ? (
                      <>
                        <Check size={12} /> 已复制
                      </>
                    ) : (
                      <>
                        <Copy size={12} /> 复制配置
                      </>
                    )}
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
