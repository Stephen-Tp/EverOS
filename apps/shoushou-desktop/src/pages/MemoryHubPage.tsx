import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Clock,
  Code2,
  Download,
  Eye,
  GitBranch,
  History,
  Inbox,
  Lock,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  Shield,
  ShieldAlert,
  Sparkles,
  Trash2,
  Unlock,
  X,
} from "lucide-react";
import { ipc } from "../lib/ipc";
import type {
  EngineStatus,
  GitCommitDiff,
  GitCommitSummary,
  GovernanceOverview,
  IngressFilterOutcome,
  IngressRule,
  MemoryCategoryKey,
  MemoryHubSnapshot,
  MemoryItem,
  MemorySuggestion,
  ReviewMode,
} from "../types/ipc";

type HubSection = MemoryCategoryKey | "suggestions" | "history" | "privacy";

interface MemoryHubPageProps {
  engineStatus: EngineStatus | null;
}

const CATEGORY_META: Array<{ key: MemoryCategoryKey; label: string; group: "user" | "agent" }> = [
  { key: "profile", label: "个人画像 (Profile)", group: "user" },
  { key: "behaviors", label: "行为习惯 (Behaviors)", group: "user" },
  { key: "episodic", label: "情景记忆 (Episodic)", group: "user" },
  { key: "foresights", label: "前瞻计划 (Foresights)", group: "user" },
  { key: "skills", label: "Agent 技能 (Skills)", group: "agent" },
  { key: "cases", label: "任务案例 (Cases)", group: "agent" },
];

export function MemoryHubPage({ engineStatus }: MemoryHubPageProps) {
  const [section, setSection] = useState<HubSection>("profile");
  const [snapshot, setSnapshot] = useState<MemoryHubSnapshot | null>(null);
  const [govOverview, setGovOverview] = useState<GovernanceOverview | null>(null);
  const [suggestions, setSuggestions] = useState<MemorySuggestion[]>([]);
  const [commits, setCommits] = useState<GitCommitSummary[]>([]);
  const [selectedCommit, setSelectedCommit] = useState<string | null>(null);
  const [commitDiff, setCommitDiff] = useState<GitCommitDiff | null>(null);
  const [ingressRules, setIngressRules] = useState<IngressRule[]>([]);

  // Selection & Filters
  const [selectedItemId, setSelectedItemId] = useState<string | null>(null);
  const [searchFilter, setSearchFilter] = useState("");
  const [channelFilter, setChannelFilter] = useState("全部");
  const [onlyLocked, setOnlyLocked] = useState(false);

  // Editor state
  const [viewMode, setViewMode] = useState<"rendered" | "source">("rendered");
  const [draftContent, setDraftContent] = useState("");
  const [dirty, setDirty] = useState(false);

  // Modals & action feedback
  const [quickAddOpen, setQuickAddOpen] = useState(false);
  const [quickAddText, setQuickAddText] = useState("");
  const [quickAddChannel, setQuickAddChannel] = useState("shoushou");
  const [busy, setBusy] = useState<string | null>(null);
  const [toast, setToast] = useState<{ kind: "ok" | "warn" | "error"; text: string } | null>(
    null
  );

  // Suggestion edit draft
  const [editingSuggestionId, setEditingSuggestionId] = useState<string | null>(null);
  const [suggestionDraft, setSuggestionDraft] = useState("");

  // Privacy forms
  const [newRuleName, setNewRuleName] = useState("");
  const [newRulePattern, setNewRulePattern] = useState("");
  const [newRuleRegex, setNewRuleRegex] = useState(false);
  const [newRuleAction, setNewRuleAction] = useState<"block" | "redact">("block");
  const [testSample, setTestSample] = useState("");
  const [testOutcome, setTestOutcome] = useState<IngressFilterOutcome | null>(null);
  const [newDnrTopic, setNewDnrTopic] = useState("");

  const isEngineOnline =
    engineStatus?.state === "running_managed" ||
    engineStatus?.state === "attached";

  const refreshAll = useCallback(async () => {
    try {
      const [hub, gov, suggs, hist, rules] = await Promise.all([
        ipc.memoryLoadHub(),
        ipc.governanceGetOverview(),
        ipc.governanceListSuggestions("pending"),
        ipc.governanceListCommits(30),
        ipc.governanceListIngressRules(),
      ]);
      setSnapshot(hub);
      setGovOverview(gov);
      setSuggestions(suggs);
      setCommits(hist);
      setIngressRules(rules);
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    }
  }, []);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  const isCategorySection = (s: HubSection): s is MemoryCategoryKey =>
    s !== "suggestions" && s !== "history" && s !== "privacy";

  const filteredItems = useMemo(() => {
    if (!snapshot || !isCategorySection(section)) return [];
    return snapshot.items.filter((item) => {
      if (item.category !== section) return false;
      if (onlyLocked && !item.locked) return false;
      if (channelFilter !== "全部" && item.traceability.channel !== channelFilter) {
        return false;
      }
      if (searchFilter.trim()) {
        const q = searchFilter.trim().toLowerCase();
        const hit =
          item.title.toLowerCase().includes(q) ||
          item.summary.toLowerCase().includes(q) ||
          item.content.toLowerCase().includes(q);
        if (!hit) return false;
      }
      return true;
    });
  }, [snapshot, section, onlyLocked, channelFilter, searchFilter]);

  const selectedItem: MemoryItem | null = useMemo(() => {
    if (!isCategorySection(section)) return null;
    const found = filteredItems.find((i) => i.id === selectedItemId);
    return found ?? filteredItems[0] ?? null;
  }, [filteredItems, selectedItemId, section]);

  useEffect(() => {
    if (selectedItem) {
      setDraftContent(selectedItem.content);
      setDirty(false);
    }
  }, [selectedItem?.id, selectedItem?.content]);

  // Load diff when a commit is selected
  useEffect(() => {
    if (section !== "history") return;
    const target = selectedCommit ?? commits[0]?.hash ?? null;
    if (!target) {
      setCommitDiff(null);
      return;
    }
    if (selectedCommit !== target) setSelectedCommit(target);
    void ipc.governanceGetCommitDiff(target).then(setCommitDiff).catch(() => {});
  }, [section, commits, selectedCommit]);

  const handleSaveMarkdown = async () => {
    if (!selectedItem) return;
    setBusy("save");
    setToast(null);
    try {
      const hash = await ipc.memoryUpdateMarkdown(
        selectedItem.relPath,
        selectedItem.entryKey,
        draftContent,
        false
      );
      setDirty(false);
      await refreshAll();
      setToast({
        kind: "ok",
        text: hash
          ? `已保存并生成 Git 快照 (${hash.slice(0, 7)})，EverOS Cascade 将自动同步索引。`
          : "内容无变化。",
      });
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const handleToggleLock = async () => {
    if (!selectedItem) return;
    setBusy("lock");
    setToast(null);
    try {
      if (selectedItem.locked) {
        await ipc.governanceUnlockEntry(selectedItem.relPath, selectedItem.entryKey);
        setToast({ kind: "ok", text: "已解除该记忆条目的锁定保护。" });
      } else {
        await ipc.governanceLockEntry(
          selectedItem.entryKey === "file" ? "file" : "entry",
          selectedItem.relPath,
          selectedItem.entryKey,
          selectedItem.content,
          "用户手动锁定"
        );
        setToast({
          kind: "ok",
          text: "已锁定！受控治理窗口运行 OME 时将保留此版本，AI 的新改动将自动转入审批队列。",
        });
      }
      await refreshAll();
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const handleCreateCustomDoc = async (kind: "behaviors" | "foresights") => {
    setBusy("create_doc");
    try {
      const template =
        kind === "behaviors"
          ? "# 行为习惯与工作准则\n\n- 偏好中文回复，技术术语保留英文原名\n- 写代码前先给出清晰架构边界与测试计划\n"
          : "# 个人目标与前瞻计划\n\n- [ ] 完成「兽兽Ever」M2 记忆治理与 M3 知识库工作台\n- [ ] 打通 Codex / Antigravity / Obsidian 三端同步\n";
      await ipc.memorySaveCustomDoc(kind, template);
      await refreshAll();
      setToast({ kind: "ok", text: `已创建 ${kind}.md 并记录初始 Git 快照。` });
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const handleQuickAddSubmit = async () => {
    if (!quickAddText.trim()) return;
    setBusy("quick_add");
    setToast(null);
    try {
      const res = await ipc.memoryQuickAdd(quickAddText.trim(), quickAddChannel);
      if (res.blocked) {
        setToast({
          kind: "warn",
          text: `已被入口隐私硬拦截规则「${res.blockedBy}」阻止：原始文本未写入 EverOS，也未发送给 DeepSeek API。`,
        });
      } else {
        setQuickAddText("");
        setQuickAddOpen(false);
        await refreshAll();
        const redactNote =
          res.appliedRedactions.length > 0
            ? `（已自动脱敏：${res.appliedRedactions.join("、")}）`
            : "";
        setToast({
          kind: "ok",
          text: `记忆已抽取落盘并生成 Git 快照${redactNote}。`,
        });
      }
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const handleRunControlledOme = async (strategy: string) => {
    setBusy("ome");
    setToast(null);
    try {
      const report = await ipc.governanceRunControlledOme(strategy);
      await refreshAll();
      setToast({
        kind: report.stagedSuggestions.length > 0 ? "warn" : "ok",
        text: `受控治理执行完成（${report.strategy}）：自动提交 ${report.autoCommittedFiles.length} 个文件，拦截保护 ${report.protectedLockedFiles.length} 个锁定文件，生成 ${report.stagedSuggestions.length} 条待审批建议。`,
      });
      if (report.stagedSuggestions.length > 0) {
        setSection("suggestions");
      }
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const handleResolveSuggestion = async (
    s: MemorySuggestion,
    action: "accept" | "accept_and_lock" | "edit_and_accept" | "reject"
  ) => {
    setBusy(s.suggestionId);
    setToast(null);
    try {
      await ipc.governanceResolveSuggestion({
        suggestionId: s.suggestionId,
        action,
        editedContent: action === "edit_and_accept" ? suggestionDraft : null,
      });
      setEditingSuggestionId(null);
      await refreshAll();
      setToast({
        kind: "ok",
        text:
          action === "reject"
            ? "已拒绝该变更建议，原文件保持不变。"
            : "已合入正式 Markdown 并记录 Git 快照，Cascade 将自动刷新索引。",
      });
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const handleRollback = async (hash: string) => {
    setBusy("rollback");
    setToast(null);
    try {
      const newHash = await ipc.governanceRollbackCommit(hash);
      await refreshAll();
      setToast({
        kind: "ok",
        text: newHash
          ? `已一键回滚至 ${hash.slice(0, 7)}（新提交 ${newHash.slice(0, 7)}），EverOS Cascade 正在刷新索引。`
          : "当前内容与目标快照一致，无需回滚。",
      });
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const handleExport = async (format: "md" | "json") => {
    setBusy("export");
    try {
      const res = await ipc.memoryExportAll(format);
      setToast({
        kind: "ok",
        text: `已导出 ${res.itemCount} 条记忆到 ${res.outputPath}`,
      });
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusy(null);
    }
  };

  const availableChannels = useMemo(() => {
    const set = new Set<string>(["全部"]);
    snapshot?.items.forEach((i) => set.add(i.traceability.channel));
    return Array.from(set);
  }, [snapshot]);

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%", minHeight: 0 }}>
      {toast && (
        <div style={{ padding: "10px 18px 0" }}>
          <div className={`banner ${toast.kind}`} style={{ justifyContent: "space-between" }}>
            <span>{toast.text}</span>
            <button className="btn sm" onClick={() => setToast(null)}>
              <X size={12} />
            </button>
          </div>
        </div>
      )}

      <div className="hub-shell">
        {/* ── Left Pane: 4 + 2 Memory Tree & Governance Nav ── */}
        <aside className="hub-tree">
          <div className="nav-section-label" style={{ paddingTop: 2 }}>
            个人记忆（4 分类）
          </div>
          {CATEGORY_META.filter((c) => c.group === "user").map((c) => (
            <button
              key={c.key}
              className={`nav-item ${section === c.key ? "active" : ""}`}
              onClick={() => {
                setSection(c.key);
                setSelectedItemId(null);
              }}
            >
              <span>{c.label}</span>
              <span className="count-pill">{snapshot?.counts[c.key] ?? 0}</span>
            </button>
          ))}

          <div className="nav-section-label">Agent 经验（2 扩展）</div>
          {CATEGORY_META.filter((c) => c.group === "agent").map((c) => (
            <button
              key={c.key}
              className={`nav-item ${section === c.key ? "active" : ""}`}
              onClick={() => {
                setSection(c.key);
                setSelectedItemId(null);
              }}
            >
              <span>{c.label}</span>
              <span className="count-pill">{snapshot?.counts[c.key] ?? 0}</span>
            </button>
          ))}

          <div className="nav-section-label">记忆治理</div>
          <button
            className={`nav-item ${section === "suggestions" ? "active" : ""}`}
            onClick={() => setSection("suggestions")}
          >
            <span className="nav-item-left">
              <Inbox size={14} /> 待审批队列
            </span>
            <span
              className={`count-pill ${
                (govOverview?.pendingSuggestionCount ?? 0) > 0 ? "alert" : ""
              }`}
            >
              {govOverview?.pendingSuggestionCount ?? 0}
            </span>
          </button>

          <button
            className={`nav-item ${section === "history" ? "active" : ""}`}
            onClick={() => setSection("history")}
          >
            <span className="nav-item-left">
              <History size={14} /> Git 版本历史
            </span>
            <span className="count-pill">{commits.length}</span>
          </button>

          <button
            className={`nav-item ${section === "privacy" ? "active" : ""}`}
            onClick={() => setSection("privacy")}
          >
            <span className="nav-item-left">
              <Shield size={14} /> 隐私过滤规则
            </span>
            <span className="count-pill">{ingressRules.length}</span>
          </button>

          <div
            style={{
              marginTop: "auto",
              paddingTop: 12,
              borderTop: "1px solid var(--border-subtle)",
              display: "flex",
              flexDirection: "column",
              gap: 6,
            }}
          >
            <button
              className="btn sm"
              disabled={busy !== null}
              onClick={() => void handleExport("md")}
            >
              <Download size={13} /> 导出 Markdown
            </button>
            <button
              className="btn sm"
              disabled={busy !== null}
              onClick={() => void handleExport("json")}
            >
              <Download size={13} /> 导出 JSON
            </button>
          </div>
        </aside>

        {/* ── Middle & Right Panes: Category Explorer ── */}
        {isCategorySection(section) && (
          <>
            <section className="hub-list">
              <div className="hub-list-head">
                <div style={{ display: "flex", gap: 6 }}>
                  <button
                    id="btn-quick-add-memory"
                    className="btn primary sm"
                    style={{ flex: 1 }}
                    onClick={() => setQuickAddOpen(true)}
                  >
                    <Plus size={13} /> 记一条记忆
                  </button>
                  <button
                    className="btn sm"
                    title="刷新磁盘记忆"
                    onClick={() => void refreshAll()}
                  >
                    <RefreshCw size={13} />
                  </button>
                </div>

                <input
                  className="input"
                  placeholder="筛选标题、摘要或正文..."
                  value={searchFilter}
                  onChange={(e) => setSearchFilter(e.target.value)}
                />

                <div className="chip-row">
                  {availableChannels.map((ch) => (
                    <button
                      key={ch}
                      className={`chip ${channelFilter === ch ? "active" : ""}`}
                      onClick={() => setChannelFilter(ch)}
                    >
                      {ch}
                    </button>
                  ))}
                  <button
                    className={`chip ${onlyLocked ? "active" : ""}`}
                    onClick={() => setOnlyLocked((v) => !v)}
                  >
                    🔒 已锁定
                  </button>
                </div>
              </div>

              <div className="hub-list-scroll">
                {filteredItems.length === 0 && (
                  <div className="panel-subtle" style={{ margin: 6 }}>
                    <div style={{ fontWeight: 600, fontSize: 13, marginBottom: 4 }}>
                      当前分类暂无记忆条目
                    </div>
                    <div className="field-hint" style={{ marginBottom: 10 }}>
                      {section === "behaviors" || section === "foresights"
                        ? `你可以点击下方按钮创建个人 ${section}.md，或先记一条情景记忆让 EverOS 自动抽取。`
                        : "点击上方「记一条记忆」或通过 MCP 连接 Codex / Antigravity 写入对话后即可在此浏览。"}
                    </div>
                    {(section === "behaviors" || section === "foresights") && (
                      <button
                        className="btn sm"
                        onClick={() => void handleCreateCustomDoc(section)}
                      >
                        <Plus size={13} /> 新建 {section}.md
                      </button>
                    )}
                  </div>
                )}

                {filteredItems.map((item) => (
                  <button
                    key={item.id}
                    className={`mem-card ${
                      selectedItem?.id === item.id ? "selected" : ""
                    }`}
                    onClick={() => setSelectedItemId(item.id)}
                  >
                    <div className="mem-card-title">
                      <span
                        style={{
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {item.title}
                      </span>
                      {item.locked && <Lock size={12} color="#b45309" style={{ flexShrink: 0 }} />}
                    </div>
                    <div className="mem-card-summary">{item.summary}</div>
                    <div className="mem-card-meta">
                      <span>{item.traceability.channel}</span>
                      {item.subGroup && <span>· {item.subGroup}</span>}
                      {item.timestamp && <span>· {item.timestamp}</span>}
                    </div>
                  </button>
                ))}
              </div>
            </section>

            <section className="hub-detail">
              {!selectedItem ? (
                <div className="hub-detail-scroll">
                  <div className="field-hint">从左侧列表选择一条记忆查看详情、编辑或锁定。</div>
                </div>
              ) : (
                <>
                  <div className="hub-detail-toolbar">
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontWeight: 650, fontSize: 14.5 }}>
                        {selectedItem.title}
                      </div>
                      <div
                        className="field-hint"
                        style={{ fontFamily: "var(--font-mono)", fontSize: 11 }}
                      >
                        {selectedItem.relPath} ({selectedItem.entryKey})
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                      {selectedItem.editable && (
                        <>
                          <button
                            className="btn sm"
                            onClick={() =>
                              setViewMode((v) =>
                                v === "rendered" ? "source" : "rendered"
                              )
                            }
                          >
                            {viewMode === "rendered" ? (
                              <>
                                <Code2 size={13} /> 编辑 Markdown
                              </>
                            ) : (
                              <>
                                <Eye size={13} /> 预览视图
                              </>
                            )}
                          </button>

                          {viewMode === "source" && (
                            <button
                              id="btn-save-memory-md"
                              className="btn accent sm"
                              disabled={!dirty || busy !== null}
                              onClick={() => void handleSaveMarkdown()}
                            >
                              <Save size={13} /> {busy === "save" ? "保存中..." : "保存并快照"}
                            </button>
                          )}
                        </>
                      )}

                      <button
                        id="btn-toggle-lock"
                        className={`btn sm ${selectedItem.locked ? "danger" : ""}`}
                        disabled={busy !== null}
                        onClick={() => void handleToggleLock()}
                      >
                        {selectedItem.locked ? (
                          <>
                            <Unlock size={13} /> 解锁
                          </>
                        ) : (
                          <>
                            <Lock size={13} /> 锁定防覆盖
                          </>
                        )}
                      </button>
                    </div>
                  </div>

                  <div className="hub-detail-scroll">
                    {selectedItem.locked && (
                      <div className="banner warn">
                        <Lock size={15} style={{ flexShrink: 0, marginTop: 2 }} />
                        <span>
                          <strong>已锁定</strong>（{selectedItem.lockReason || "手动锁定"}）：受控治理窗口运行 OME 时不会覆盖此内容，AI 提出的修改将自动转入「待审批队列」。如需手动编辑，请先点击右上角「解锁」。
                        </span>
                      </div>
                    )}

                    {viewMode === "source" && selectedItem.editable ? (
                      <textarea
                        className="md-editor"
                        value={draftContent}
                        disabled={selectedItem.locked}
                        onChange={(e) => {
                          setDraftContent(e.target.value);
                          setDirty(true);
                        }}
                        onKeyDown={(e) => {
                          if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
                            e.preventDefault();
                            if (dirty && !selectedItem.locked) {
                              void handleSaveMarkdown();
                            }
                          }
                        }}
                      />
                    ) : (
                      <div className="md-rendered">{selectedItem.content}</div>
                    )}

                    {/* Traceability Card */}
                    <div className="panel-subtle" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                      <div style={{ fontSize: 12.5, fontWeight: 600, display: "flex", alignItems: "center", gap: 6 }}>
                        <GitBranch size={14} /> 来源溯源（Traceability）
                      </div>
                      <div className="chip-row">
                        <span className="badge">来源渠道：{selectedItem.traceability.channel}</span>
                        {selectedItem.traceability.sessionId && (
                          <span className="badge">
                            session_id: {selectedItem.traceability.sessionId}
                          </span>
                        )}
                        {selectedItem.traceability.parentId && (
                          <span className="badge">
                            parent_id: {selectedItem.traceability.parentId}
                          </span>
                        )}
                      </div>
                      {selectedItem.traceability.evidence && (
                        <div className="field-hint">
                          原始证据：{selectedItem.traceability.evidence}
                        </div>
                      )}
                      {selectedItem.traceability.atomicFacts.length > 0 && (
                        <div>
                          <div className="field-hint" style={{ marginBottom: 4 }}>
                            关联原子事实（.atomic_facts）：
                          </div>
                          <ul style={{ margin: 0, paddingLeft: 18, fontSize: 12.5, color: "var(--ink-secondary)" }}>
                            {selectedItem.traceability.atomicFacts.map((f, idx) => (
                              <li key={idx}>{f}</li>
                            ))}
                          </ul>
                        </div>
                      )}
                    </div>
                  </div>
                </>
              )}
            </section>
          </>
        )}

        {/* ── Suggestions Review Queue ── */}
        {section === "suggestions" && (
          <section className="hub-detail" style={{ gridColumn: "2 / 4" }}>
            <div className="hub-detail-toolbar">
              <div>
                <div style={{ fontWeight: 650, fontSize: 15 }}>
                  受控 OME 治理与待审批队列（Suggestions）
                </div>
                <div className="field-hint">
                  关闭后台静默覆盖后，通过受控治理窗口运行画像/技能进化，命中锁定项或严格模式将先进入本队列审阅。
                </div>
              </div>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button
                  className="btn sm"
                  disabled={!isEngineOnline || busy !== null}
                  onClick={() => void handleRunControlledOme("extract_user_profile")}
                >
                  <Sparkles size={13} /> 受控更新画像
                </button>
                <button
                  className="btn sm"
                  disabled={!isEngineOnline || busy !== null}
                  onClick={() => void handleRunControlledOme("reflect_episodes")}
                >
                  <Sparkles size={13} /> 受控触发反思
                </button>
              </div>
            </div>

            <div className="hub-detail-scroll">
              {/* Governance Mode Controls */}
              <div className="panel-subtle" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
                  <div>
                    <div style={{ fontWeight: 600, fontSize: 13 }}>
                      受控 OME 模式（ome.toml 暂停静默自动覆盖）
                    </div>
                    <div className="field-hint">
                      开启后将在 ome.toml 中关闭后台静默改写 user.md / SKILL.md，改为由上方受控治理窗口触发并对锁定项做隔离保护。
                    </div>
                  </div>
                  <button
                    className={`btn sm ${govOverview?.controlledOmeEnabled ? "primary" : ""}`}
                    onClick={async () => {
                      const next = !(govOverview?.controlledOmeEnabled ?? false);
                      await ipc.governanceSetControlledOme(next);
                      await refreshAll();
                      setToast({
                        kind: "ok",
                        text: next
                          ? "已开启受控 OME 模式（ome.toml 将在 ~2 秒内热重载生效）。"
                          : "已恢复 EverOS 默认自动 OME 模式。",
                      });
                    }}
                  >
                    {govOverview?.controlledOmeEnabled ? "已开启受控模式" : "点击开启受控模式"}
                  </button>
                </div>

                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
                  <div>
                    <div style={{ fontWeight: 600, fontSize: 13 }}>变更审批策略</div>
                    <div className="field-hint">
                      选择「严格先审后合」时，每次受控窗口产出的 user.md / SKILL.md 变动全部先进入审批队列。
                    </div>
                  </div>
                  <select
                    className="select"
                    style={{ width: 260 }}
                    value={govOverview?.reviewMode ?? "auto_with_locks"}
                    onChange={async (e) => {
                      const mode = e.target.value as ReviewMode;
                      await ipc.governanceSetReviewMode(mode);
                      await refreshAll();
                    }}
                  >
                    <option value="auto_with_locks">默认：自动合入 + 锁定项/新Skill进审批</option>
                    <option value="strict_pre_approval">严格先审后合：所有画像/技能变动进审批</option>
                  </select>
                </div>
              </div>

              {suggestions.length === 0 ? (
                <div className="panel-subtle" style={{ textAlign: "center", padding: 32 }}>
                  <CheckCircle2 size={24} color="#059669" style={{ marginBottom: 8 }} />
                  <div style={{ fontWeight: 600 }}>当前没有待审批的记忆变更建议</div>
                  <div className="field-hint" style={{ marginTop: 4 }}>
                    当受控治理窗口检测到对已锁定记忆的修改、新蒸馏 Agent Skill，或处于严格审阅模式时，AI 建议将出现在这里供你审阅 Diff。
                  </div>
                </div>
              ) : (
                suggestions.map((s) => (
                  <div key={s.suggestionId} className="panel" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                    <div style={{ display: "flex", justifyContent: "space-between", gap: 10 }}>
                      <div>
                        <div style={{ fontWeight: 650, fontSize: 14 }}>{s.title}</div>
                        <div className="field-hint" style={{ fontFamily: "var(--font-mono)" }}>
                          {s.targetPath} · 策略: {s.sourceStrategy}
                        </div>
                        {s.evidence && <div className="field-hint">{s.evidence}</div>}
                      </div>
                      <span className="badge warn">待审批</span>
                    </div>

                    {editingSuggestionId === s.suggestionId ? (
                      <textarea
                        className="md-editor"
                        value={suggestionDraft}
                        onChange={(e) => setSuggestionDraft(e.target.value)}
                      />
                    ) : (
                      <div className="form-grid">
                        <div>
                          <div className="field-hint" style={{ marginBottom: 4 }}>变更前（当前生效）</div>
                          <div className="diff-box" style={{ maxHeight: 220, overflowY: "auto" }}>
                            {s.beforeContent.split("\n").map((line, i) => (
                              <div key={i} className="diff-line del">- {line}</div>
                            ))}
                          </div>
                        </div>
                        <div>
                          <div className="field-hint" style={{ marginBottom: 4 }}>AI 建议变更后</div>
                          <div className="diff-box" style={{ maxHeight: 220, overflowY: "auto" }}>
                            {s.afterContent.split("\n").map((line, i) => (
                              <div key={i} className="diff-line add">+ {line}</div>
                            ))}
                          </div>
                        </div>
                      </div>
                    )}

                    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                      {editingSuggestionId === s.suggestionId ? (
                        <>
                          <button
                            className="btn accent sm"
                            disabled={busy !== null}
                            onClick={() => void handleResolveSuggestion(s, "edit_and_accept")}
                          >
                            <Check size={13} /> 保存编辑并合入
                          </button>
                          <button
                            className="btn sm"
                            onClick={() => setEditingSuggestionId(null)}
                          >
                            取消编辑
                          </button>
                        </>
                      ) : (
                        <>
                          <button
                            className="btn accent sm"
                            disabled={busy !== null}
                            onClick={() => void handleResolveSuggestion(s, "accept")}
                          >
                            <Check size={13} /> 接受合入
                          </button>
                          <button
                            className="btn primary sm"
                            disabled={busy !== null}
                            onClick={() => void handleResolveSuggestion(s, "accept_and_lock")}
                          >
                            <Lock size={13} /> 接受并锁定
                          </button>
                          <button
                            className="btn sm"
                            onClick={() => {
                              setEditingSuggestionId(s.suggestionId);
                              setSuggestionDraft(s.afterContent);
                            }}
                          >
                            编辑后接受
                          </button>
                          <button
                            className="btn danger sm"
                            disabled={busy !== null}
                            onClick={() => void handleResolveSuggestion(s, "reject")}
                          >
                            <X size={13} /> 拒绝
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                ))
              )}
            </div>
          </section>
        )}

        {/* ── Git Version History & Rollback ── */}
        {section === "history" && (
          <>
            <section className="hub-list">
              <div className="hub-list-head">
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <span style={{ fontWeight: 600, fontSize: 13 }}>本地 Git 快照历史</span>
                  <button className="btn sm" onClick={() => void refreshAll()}>
                    <RefreshCw size={12} />
                  </button>
                </div>
                <span className="field-hint">
                  仅追踪 Markdown 真源，已自动排除 .index/、.shoushou/ 与 everos.toml。
                </span>
              </div>

              <div className="hub-list-scroll">
                {commits.length === 0 && (
                  <div className="field-hint" style={{ padding: 12 }}>
                    暂无提交记录。编辑、保存或新增任意记忆后将自动生成 Git 快照。
                  </div>
                )}
                {commits.map((c) => (
                  <button
                    key={c.hash}
                    className={`mem-card ${selectedCommit === c.hash ? "selected" : ""}`}
                    onClick={() => setSelectedCommit(c.hash)}
                  >
                    <div className="mem-card-title">
                      <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {c.message}
                      </span>
                    </div>
                    <div className="mem-card-meta">
                      <span style={{ fontFamily: "var(--font-mono)" }}>{c.shortHash}</span>
                      <span>· {c.files.length} 文件</span>
                      <span>· <Clock size={10} style={{ display: "inline" }} /> {c.timestamp.slice(0, 16).replace("T", " ")}</span>
                    </div>
                  </button>
                ))}
              </div>
            </section>

            <section className="hub-detail">
              <div className="hub-detail-toolbar">
                <div>
                  <div style={{ fontWeight: 650, fontSize: 14 }}>
                    {commitDiff?.message ?? "选择一个快照查看 Diff"}
                  </div>
                  {commitDiff && (
                    <div className="field-hint" style={{ fontFamily: "var(--font-mono)" }}>
                      Commit {commitDiff.hash}
                    </div>
                  )}
                </div>
                {commitDiff && (
                  <button
                    id="btn-rollback-commit"
                    className="btn danger sm"
                    disabled={busy !== null}
                    onClick={() => void handleRollback(commitDiff.hash)}
                  >
                    <RotateCcw size={13} /> {busy === "rollback" ? "回滚中..." : "一键回滚到此快照"}
                  </button>
                )}
              </div>

              <div className="hub-detail-scroll">
                {!commitDiff ? (
                  <div className="field-hint">从左侧选择一个历史快照查看红绿 Diff。</div>
                ) : (
                  <div className="diff-box">
                    {commitDiff.lines.map((line, i) => (
                      <div key={i} className={`diff-line ${line.kind}`}>
                        {line.text || " "}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </section>
          </>
        )}

        {/* ── Layered Privacy Control ── */}
        {section === "privacy" && (
          <section className="hub-detail" style={{ gridColumn: "2 / 4" }}>
            <div className="hub-detail-toolbar">
              <div>
                <div style={{ fontWeight: 650, fontSize: 15 }}>分层隐私过滤控制</div>
                <div className="field-hint">
                  严格区分「入口硬拦截/脱敏（绝不入库也不外发 DeepSeek）」与「画像忽略主题（仅不写入 user.md）」。
                </div>
              </div>
            </div>

            <div className="hub-detail-scroll">
              {/* Layer 1: Hard Ingress Blocklist & Redaction */}
              <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <ShieldAlert size={16} color="#dc2626" />
                  <div>
                    <div style={{ fontWeight: 650, fontSize: 14 }}>
                      第一层：入口前置硬拦截 / 自动脱敏（Ingress Rules）
                    </div>
                    <div className="field-hint">
                      在任何对话或笔记调用 EverOS `/memory/add` 与发送给 DeepSeek API 之前，在本地 Rust 层立即执行。
                    </div>
                  </div>
                </div>

                <div className="form-grid">
                  <div className="field">
                    <label>规则名称</label>
                    <input
                      className="input"
                      placeholder="例如：银行卡隐私 / 公司内部代号"
                      value={newRuleName}
                      onChange={(e) => setNewRuleName(e.target.value)}
                    />
                  </div>
                  <div className="field">
                    <label>匹配关键词或正则</label>
                    <input
                      className="input mono"
                      placeholder="关键词或正则表达式"
                      value={newRulePattern}
                      onChange={(e) => setNewRulePattern(e.target.value)}
                    />
                  </div>
                  <div className="field">
                    <label>动作</label>
                    <select
                      className="select"
                      value={newRuleAction}
                      onChange={(e) => setNewRuleAction(e.target.value as "block" | "redact")}
                    >
                      <option value="block">硬拦截（Block：拒绝整条入库与外发）</option>
                      <option value="redact">自动脱敏（Redact：替换为 [REDACTED] 后入库）</option>
                    </select>
                  </div>
                  <div className="field" style={{ justifyContent: "flex-end" }}>
                    <label style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                      <input
                        type="checkbox"
                        checked={newRuleRegex}
                        onChange={(e) => setNewRuleRegex(e.target.checked)}
                      />
                      按正则表达式匹配
                    </label>
                    <button
                      className="btn primary sm"
                      onClick={async () => {
                        try {
                          await ipc.governanceUpsertIngressRule({
                            name: newRuleName,
                            pattern: newRulePattern,
                            isRegex: newRuleRegex,
                            action: newRuleAction,
                            enabled: true,
                          });
                          setNewRuleName("");
                          setNewRulePattern("");
                          await refreshAll();
                          setToast({ kind: "ok", text: "已添加入口隐私过滤规则。" });
                        } catch (err) {
                          setToast({ kind: "error", text: String(err) });
                        }
                      }}
                    >
                      <Plus size={13} /> 添加入口规则
                    </button>
                  </div>
                </div>

                <table className="data-table">
                  <thead>
                    <tr>
                      <th>名称</th>
                      <th>模式</th>
                      <th>类型</th>
                      <th>操作</th>
                    </tr>
                  </thead>
                  <tbody>
                    {ingressRules.map((r) => (
                      <tr key={r.ruleId}>
                        <td style={{ fontWeight: 500 }}>{r.name}</td>
                        <td style={{ fontFamily: "var(--font-mono)" }}>
                          {r.pattern} {r.isRegex && <span className="badge">regex</span>}
                        </td>
                        <td>
                          <span className={`badge ${r.action === "block" ? "error" : "warn"}`}>
                            {r.action === "block" ? "硬拦截" : "脱敏"}
                          </span>
                        </td>
                        <td>
                          <button
                            className="btn danger sm"
                            onClick={async () => {
                              await ipc.governanceDeleteIngressRule(r.ruleId);
                              await refreshAll();
                            }}
                          >
                            <Trash2 size={12} />
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>

                {/* Live Filter Sandbox */}
                <div className="panel-subtle" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                  <div style={{ fontSize: 12.5, fontWeight: 600 }}>实时测试入口过滤效果</div>
                  <div style={{ display: "flex", gap: 8 }}>
                    <input
                      className="input"
                      placeholder="输入一段测试文本（如含 sk-1234567890abcdef1234 或拦截词）..."
                      value={testSample}
                      onChange={(e) => setTestSample(e.target.value)}
                    />
                    <button
                      className="btn sm"
                      onClick={async () => {
                        const res = await ipc.governanceTestIngressFilter(testSample);
                        setTestOutcome(res);
                      }}
                    >
                      测试过滤
                    </button>
                  </div>
                  {testOutcome && (
                    <div className={`banner ${testOutcome.blocked ? "error" : "ok"}`}>
                      {testOutcome.blocked
                        ? `已硬拦截（命中规则：${testOutcome.blockedBy}）—— 不会发送给 EverOS 或 DeepSeek`
                        : `允许入库，实际发送文本：${testOutcome.sanitizedText}`}
                    </div>
                  )}
                </div>
              </div>

              {/* Layer 2: Soft Profile do_not_record */}
              <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <AlertTriangle size={16} color="#b45309" />
                  <div>
                    <div style={{ fontWeight: 650, fontSize: 14 }}>
                      第二层：画像忽略主题（user.md `do_not_record`）
                    </div>
                    <div className="field-hint">
                      软约束：仅告知 EverOS 画像抽取器不要将某主题写入长期画像 `user.md`，不会阻止原始消息入库或发往 LLM。需要彻底阻止入库请使用上方第一层「入口硬拦截」。
                    </div>
                  </div>
                </div>

                <div style={{ display: "flex", gap: 8 }}>
                  <input
                    className="input"
                    placeholder="输入不希望写入个人画像的主题..."
                    value={newDnrTopic}
                    onChange={(e) => setNewDnrTopic(e.target.value)}
                  />
                  <button
                    className="btn sm"
                    onClick={async () => {
                      if (!newDnrTopic.trim()) return;
                      await ipc.memoryAddDoNotRecord(newDnrTopic.trim());
                      setNewDnrTopic("");
                      await refreshAll();
                    }}
                  >
                    <Plus size={13} /> 添加忽略主题
                  </button>
                </div>

                <div className="chip-row">
                  {(snapshot?.doNotRecord ?? []).length === 0 && (
                    <span className="field-hint">当前未设置画像忽略主题。</span>
                  )}
                  {snapshot?.doNotRecord.map((item) => (
                    <span key={item.topic} className="badge">
                      {item.topic}
                      <button
                        style={{
                          border: "none",
                          background: "transparent",
                          cursor: "pointer",
                          padding: 0,
                          display: "inline-flex",
                        }}
                        onClick={async () => {
                          await ipc.memoryRemoveDoNotRecord(item.topic);
                          await refreshAll();
                        }}
                      >
                        <X size={11} />
                      </button>
                    </span>
                  ))}
                </div>
              </div>
            </div>
          </section>
        )}
      </div>

      {/* ── Quick Add Memory Modal ── */}
      {quickAddOpen && (
        <div
          className="modal-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setQuickAddOpen(false);
          }}
        >
          <div className="cmdk-modal" style={{ width: "min(560px, calc(100vw - 32px))", padding: 20, gap: 14 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <div style={{ fontWeight: 650, fontSize: 15 }}>记一条新记忆（经入口隐私过滤 → EverOS 抽取）</div>
              <button className="btn sm" onClick={() => setQuickAddOpen(false)}>
                <X size={14} />
              </button>
            </div>

            {!isEngineOnline && (
              <div className="banner warn">
                EverOS 引擎未运行，请先到「概览」启动引擎后再写入记忆。
              </div>
            )}

            <div className="field">
              <label>来源标签（用于溯源分组）</label>
              <select
                className="select"
                value={quickAddChannel}
                onChange={(e) => setQuickAddChannel(e.target.value)}
              >
                <option value="shoushou">手动记录 (shoushou)</option>
                <option value="codex">模拟 Codex 来源 (codex)</option>
                <option value="antigravity">模拟 Antigravity 来源 (antigravity)</option>
                <option value="obsidian">模拟 Obsidian 来源 (obsidian)</option>
              </select>
            </div>

            <div className="field">
              <label>记忆内容</label>
              <textarea
                className="md-editor"
                style={{ minHeight: 130 }}
                placeholder="例如：我决定下周开始把 Obsidian 里的项目文档全部同步到兽兽Ever 知识库，长期偏好 Rust + Tauri 开发本地工具。"
                value={quickAddText}
                onChange={(e) => setQuickAddText(e.target.value)}
              />
              <span className="field-hint">
                提交前会自动执行本地「入口硬拦截/脱敏规则」，随后调用 EverOS `/memory/add` + `/flush` 并自动生成 Git 快照。
              </span>
            </div>

            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button className="btn" onClick={() => setQuickAddOpen(false)}>
                取消
              </button>
              <button
                className="btn accent"
                disabled={!isEngineOnline || !quickAddText.trim() || busy === "quick_add"}
                onClick={() => void handleQuickAddSubmit()}
              >
                {busy === "quick_add" ? "抽取写入中..." : "写入并抽取记忆"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
