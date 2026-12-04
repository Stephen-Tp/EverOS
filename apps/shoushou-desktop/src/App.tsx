import { useCallback, useEffect, useState } from "react";
import {
  BookOpen,
  Brain,
  LayoutDashboard,
  Plug,
  Search,
  Settings,
} from "lucide-react";
import { CommandPalette } from "./components/CommandPalette";
import { ipc, isTauriRuntime } from "./lib/ipc";
import { DashboardPage } from "./pages/DashboardPage";
import { OnboardingWizard } from "./pages/OnboardingWizard";
import { RoadmapPlaceholderPage } from "./pages/RoadmapPlaceholderPage";
import { SettingsPage } from "./pages/SettingsPage";
import type {
  DesktopConfig,
  EngineStatus,
  OverviewCounts,
} from "./types/ipc";

type PageKey = "dashboard" | "memory" | "knowledge" | "connectors" | "settings";

const PAGE_META: Record<PageKey, { title: string; subtitle: string }> = {
  dashboard: {
    title: "概览",
    subtitle: "EverOS 本地引擎托管状态、能力探测与快捷检索",
  },
  memory: {
    title: "记忆库",
    subtitle: "四分类记忆树、溯源链、受控锁保护与 Git Diff 回滚",
  },
  knowledge: {
    title: "知识库",
    subtitle: "L0 Taxonomy 分类、L1 文档与 L2 Topic 树混合检索",
  },
  connectors: {
    title: "连接器中心",
    subtitle: "Codex / Antigravity MCP 一键接入、历史会话导入与 Obsidian 增量同步",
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
            id="nav-memory"
            className={`nav-item ${page === "memory" ? "active" : ""}`}
            onClick={() => setPage("memory")}
          >
            <span className="nav-item-left">
              <Brain size={15} /> 记忆库
            </span>
            <span className="nav-tag">M2</span>
          </button>

          <button
            id="nav-knowledge"
            className={`nav-item ${page === "knowledge" ? "active" : ""}`}
            onClick={() => setPage("knowledge")}
          >
            <span className="nav-item-left">
              <BookOpen size={15} /> 知识库
            </span>
            <span className="nav-tag">M3</span>
          </button>

          <button
            id="nav-connectors"
            className={`nav-item ${page === "connectors" ? "active" : ""}`}
            onClick={() => setPage("connectors")}
          >
            <span className="nav-item-left">
              <Plug size={15} /> 连接器
            </span>
            <span className="nav-tag">M4</span>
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

          {page === "memory" && (
            <RoadmapPlaceholderPage
              milestone="M2"
              title="记忆库可视化与治理"
              subtitle="对齐 EverMe 透明可控体验：4+2 记忆树、溯源链、受控锁保护与 Git Diff 回滚"
              specFile="docs/shoushou-ever/03_记忆库可视化与治理设计.md"
              engineStatus={engineStatus}
              features={[
                "个人画像（Profile）、行为习惯（Behaviors）、情景记忆（Episodic）、前瞻计划（Foresights）+ Agent Skills/Cases 视图",
                "受控 OME 治理调度窗口 + Lock Guard 锁定防覆盖 + Suggestion 审批队列",
                "本地 .git 自动快照、红绿 Diff 对比与一键回滚（联动 Cascade 索引刷新）",
                "入口前置硬拦截/脱敏规则与画像忽略主题（do_not_record）分层管理",
              ]}
            />
          )}

          {page === "knowledge" && (
            <RoadmapPlaceholderPage
              milestone="M3"
              title="知识库管理工作台"
              subtitle="基于 EverOS Knowledge v2 的 L0/L1/L2 结构化知识管理与多模态解析"
              specFile="docs/shoushou-ever/04_知识库管理设计.md"
              engineStatus={engineStatus}
              features={[
                ".taxonomy.md 分类体系可视化编辑与热更新（个人中文分类预设）",
                "多模态文档拖拽上传、任务队列进度条与 LibreOffice 系统依赖自动检测",
                "严格对齐 TopicOverviewDTO / TopicDetailResponse 的大纲树阅览与在线修订",
                "无本地 Rerank 时自动展示能力提示并无缝降级为本地 Markdown 关键词检索",
              ]}
            />
          )}

          {page === "connectors" && (
            <RoadmapPlaceholderPage
              milestone="M4"
              title="连接器中心"
              subtitle="一键打通 Codex、Antigravity、Claude Code、Cursor 与 Obsidian Vault"
              specFile="docs/shoushou-ever/05_连接器中心设计.md"
              engineStatus={engineStatus}
              features={[
                "自动探测本机 Codex / Antigravity / Claude Code / Cursor，写入前自动备份并一键配置 MCP",
                "历史会话扫描 + 隐私勾选预览 + 限速批量抽取入库",
                "Obsidian Vault 多目录规则（对话记忆模式 / 知识库模式 / 忽略规则）+ 入口前置脱敏 + 30 秒防抖增量同步",
                "作用域一致且默认只读的 Obsidian 反向映射（防循环 canonicalize 保护）",
              ]}
            />
          )}
        </div>
      </main>

      <CommandPalette
        open={searchOpen}
        onClose={() => setSearchOpen(false)}
        engineStatus={engineStatus}
      />
    </div>
  );
}
