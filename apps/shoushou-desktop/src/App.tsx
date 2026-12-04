import { useCallback, useEffect, useState } from "react";
import {
  BookOpen,
  Brain,
  LayoutDashboard,
  MessageSquare,
  Plug,
  Search,
  Settings,
} from "lucide-react";
import { CommandPalette } from "./components/CommandPalette";
import { ipc, isTauriRuntime } from "./lib/ipc";
import { BotChatPage } from "./pages/BotChatPage";
import { DashboardPage } from "./pages/DashboardPage";
import { KnowledgeBasePage } from "./pages/KnowledgeBasePage";
import { MemoryHubPage } from "./pages/MemoryHubPage";
import { OnboardingWizard } from "./pages/OnboardingWizard";
import { ConnectorsPage, type ConnectorTab } from "./pages/ConnectorsPage";
import { SettingsPage } from "./pages/SettingsPage";
import type {
  DesktopConfig,
  EngineStatus,
  OverviewCounts,
} from "./types/ipc";

type PageKey = "dashboard" | "chat" | "memory" | "knowledge" | "connectors" | "settings";

const PAGE_META: Record<PageKey, { title: string; subtitle: string }> = {
  dashboard: {
    title: "概览",
    subtitle: "EverOS 本地引擎托管状态、能力探测与快捷检索",
  },
  chat: {
    title: "Bot 对话",
    subtitle: "类似 EverMe 的多性格分身对话：自动召回 Bot 专属知识库与个人长期记忆",
  },
  memory: {
    title: "记忆库",
    subtitle: "跨空间四分类记忆树（全局 + 全部 Bot）、溯源链、受控锁保护与 Git Diff 回滚",
  },
  knowledge: {
    title: "多 Bot 知识库",
    subtitle: "按 Bot 性格隔离的 L0/L1/L2 知识空间（支持无 Rerank 本地直写降级）",
  },
  connectors: {
    title: "连接器与导入",
    subtitle: "Codex / Antigravity 历史会话导入、Obsidian 批量导入与多 Bot MCP 一键接入",
  },
  settings: {
    title: "设置与模型中心",
    subtitle: "独立数据目录校验、DeepSeek + 本地模型路由与钥匙串凭据管理",
  },
};

export function App() {
  const [loading, setLoading] = useState(true);
  const [config, setConfig] = useState<DesktopConfig | null>(null);
  const [hasKey, setHasKey] = useState(false);
  const [engineStatus, setEngineStatus] = useState<EngineStatus | null>(null);
  const [counts, setCounts] = useState<OverviewCounts | null>(null);
  const [page, setPage] = useState<PageKey>("dashboard");
  const [searchOpen, setSearchOpen] = useState(false);
  const [forceWizard, setForceWizard] = useState(false);
  const [connectorTab, setConnectorTab] = useState<ConnectorTab>("sessions");
  const [connectorBotId, setConnectorBotId] = useState<string | null>(null);

  const refreshStatus = useCallback(async () => {
    try {
      const [status, ov] = await Promise.all([
        ipc.engineGetStatus(),
        ipc.getOverviewCounts(),
      ]);
      setEngineStatus(status);
      setCounts(ov);
    } catch {
      // Keep previous status if probe fails transiently
    }
  }, []);

  useEffect(() => {
    (async () => {
      try {
        const loaded = await ipc.loadConfig();
        setConfig(loaded.config);
        setHasKey(loaded.hasLlmApiKey);
        await refreshStatus();
      } finally {
        setLoading(false);
      }
    })();
  }, [refreshStatus]);

  // Periodic health refresh every 8 seconds
  useEffect(() => {
    const timer = window.setInterval(() => {
      void refreshStatus();
    }, 8000);
    return () => window.clearInterval(timer);
  }, [refreshStatus]);

  // Global Cmd+K / Ctrl+K shortcut
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setSearchOpen((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  if (loading || !config) {
    return (
      <div className="wizard-shell">
        <div className="field-hint">正在加载「兽兽Ever」本地配置...</div>
      </div>
    );
  }

  if (!config.onboardingCompleted || forceWizard) {
    return (
      <OnboardingWizard
        initialConfig={config}
        hasKeyInitially={hasKey}
        onCompleted={(savedCfg) => {
          setConfig(savedCfg);
          setForceWizard(false);
          void refreshStatus();
        }}
      />
    );
  }

  const isOnline =
    engineStatus?.state === "running_managed" ||
    engineStatus?.state === "attached";
  const statusDotClass = isOnline
    ? "ok"
    : engineStatus?.state === "starting"
      ? "warn"
      : engineStatus?.state === "error"
        ? "error"
        : "idle";

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="sidebar-brand">
          <div className="brand-mark">
            <div className="brand-mark-ring">
              <div className="brand-mark-dot" />
            </div>
          </div>
          <div>
            <div className="brand-title">兽兽Ever</div>
            <div className="brand-sub">
              {isTauriRuntime() ? "macOS Local-First" : "Browser Preview"}
            </div>
          </div>
        </div>

        <button
          id="sidebar-search-trigger"
          className="search-trigger"
          onClick={() => setSearchOpen(true)}
        >
          <span className="search-trigger-left">
            <Search size={14} />
            <span>联合检索...</span>
          </span>
          <span className="kbd">⌘K</span>
        </button>

        <div className="nav-section-label">工作台</div>
        <nav className="nav-list" aria-label="主导航">
          <button
            id="nav-dashboard"
            className={`nav-item ${page === "dashboard" ? "active" : ""}`}
            onClick={() => setPage("dashboard")}
          >
            <span className="nav-item-left">
              <LayoutDashboard size={15} /> 概览
            </span>
          </button>

          <button
            id="nav-chat"
            className={`nav-item ${page === "chat" ? "active" : ""}`}
            onClick={() => setPage("chat")}
          >
            <span className="nav-item-left">
              <MessageSquare size={15} /> Bot 对话
            </span>
          </button>

          <button
            id="nav-memory"
            className={`nav-item ${page === "memory" ? "active" : ""}`}
            onClick={() => setPage("memory")}
          >
            <span className="nav-item-left">
              <Brain size={15} /> 记忆库
            </span>
          </button>

          <button
            id="nav-knowledge"
            className={`nav-item ${page === "knowledge" ? "active" : ""}`}
            onClick={() => setPage("knowledge")}
          >
            <span className="nav-item-left">
              <BookOpen size={15} /> 多 Bot 知识库
            </span>
          </button>

          <button
            id="nav-connectors"
            className={`nav-item ${page === "connectors" ? "active" : ""}`}
            onClick={() => setPage("connectors")}
          >
            <span className="nav-item-left">
              <Plug size={15} /> 连接器与导入
            </span>
          </button>
        </nav>

        <div className="nav-section-label">系统</div>
        <nav className="nav-list" aria-label="系统导航">
          <button
            id="nav-settings"
            className={`nav-item ${page === "settings" ? "active" : ""}`}
            onClick={() => setPage("settings")}
          >
            <span className="nav-item-left">
              <Settings size={15} /> 设置与模型
            </span>
          </button>
        </nav>

        <div className="sidebar-footer">
          <div className="engine-pill">
            <span className="engine-pill-left">
              <span className={`status-dot ${statusDotClass}`} />
              <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {isOnline
                  ? `EverOS :${engineStatus?.port}`
                  : engineStatus?.state === "starting"
                    ? "EverOS 启动中"
                    : "EverOS 未运行"}
              </span>
            </span>
            <span style={{ fontSize: 11, color: "var(--ink-muted)", fontFamily: "var(--font-mono)" }}>
              {engineStatus?.version ?? "v1"}
            </span>
          </div>
        </div>
      </aside>

      <main className="main-area">
        <header className="topbar">
          <div className="topbar-title-group">
            <h1>{PAGE_META[page].title}</h1>
            <p>{PAGE_META[page].subtitle}</p>
          </div>
          <div className="topbar-actions">
            <button className="btn sm" onClick={() => setSearchOpen(true)}>
              <Search size={13} /> 检索 <span className="kbd">⌘K</span>
            </button>
          </div>
        </header>

        {page === "chat" || page === "memory" || page === "knowledge" ? (
          <div style={{ flex: 1, minHeight: 0, overflow: "hidden" }}>
            {page === "chat" ? (
              <BotChatPage
                engineStatus={engineStatus}
                onOpenBotKnowledge={() => setPage("knowledge")}
              />
            ) : page === "memory" ? (
              <MemoryHubPage engineStatus={engineStatus} />
            ) : (
              <KnowledgeBasePage
                engineStatus={engineStatus}
                onJumpToObsidianImport={(botId) => {
                  setConnectorTab("obsidian");
                  setConnectorBotId(botId);
                  setPage("connectors");
                }}
              />
            )}
          </div>
        ) : (
          <div className="page-scroll">
            {page === "dashboard" && (
              <DashboardPage
                config={config}
                engineStatus={engineStatus}
                counts={counts}
                onRefreshStatus={refreshStatus}
                onOpenSearch={() => setSearchOpen(true)}
                onNavigate={(target) => setPage(target)}
              />
            )}

            {page === "settings" && (
              <SettingsPage
                initialConfig={config}
                initialHasKey={hasKey}
                onConfigSaved={(savedCfg, savedHasKey) => {
                  setConfig(savedCfg);
                  setHasKey(savedHasKey);
                }}
                onReopenWizard={() => setForceWizard(true)}
              />
            )}

            {page === "connectors" && (
              <ConnectorsPage
                engineStatus={engineStatus}
                initialTab={connectorTab}
                initialBotId={connectorBotId}
              />
            )}
          </div>
        )}
      </main>

      <CommandPalette
        open={searchOpen}
        onClose={() => setSearchOpen(false)}
        engineStatus={engineStatus}
      />
    </div>
  );
}
