import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  BookOpen,
  Code2,
  Eye,
  FileText,
  FolderInput,
  FolderPlus,
  Plus,
  RefreshCw,
  Save,
  Search,
  Settings2,
  Sparkles,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { ipc } from "../lib/ipc";
import type {
  BotKnowledgeSearchResult,
  BotProfile,
  EngineStatus,
  KnowledgeDocumentDetail,
  KnowledgeDocumentSummary,
  TaxonomyCategory,
} from "../types/ipc";

interface KnowledgeBasePageProps {
  engineStatus: EngineStatus | null;
  onJumpToObsidianImport: (botId: string) => void;
}

const AVATAR_PRESETS = ["🧠", "⚛️", "🦀", "📚", "🎨", "🧭", "🛠️", "✨"];

export function KnowledgeBasePage({
  engineStatus,
  onJumpToObsidianImport,
}: KnowledgeBasePageProps) {
  const [bots, setBots] = useState<BotProfile[]>([]);
  const [activeBotId, setActiveBotId] = useState<string>("frontend");
  const [categories, setCategories] = useState<TaxonomyCategory[]>([]);
  const [selectedCategory, setSelectedCategory] = useState<string | null>(null);
  const [documents, setDocuments] = useState<KnowledgeDocumentSummary[]>([]);
  const [selectedDocRelDir, setSelectedDocRelDir] = useState<string | null>(null);
  const [docDetail, setDocDetail] = useState<KnowledgeDocumentDetail | null>(null);
  const [selectedTopicRelPath, setSelectedTopicRelPath] = useState<string | null>(null);

  // Editor
  const [viewMode, setViewMode] = useState<"rendered" | "source">("rendered");
  const [draftContent, setDraftContent] = useState("");
  const [dirty, setDirty] = useState(false);

  // In-Bot Search
  const [searchQuery, setSearchQuery] = useState("");
  const [searchResult, setSearchResult] = useState<BotKnowledgeSearchResult | null>(null);

  // Modals
  const [botModalOpen, setBotModalOpen] = useState(false);
  const [editingBotId, setEditingBotId] = useState<string | null>(null);
  const [botName, setBotName] = useState("");
  const [botAvatar, setBotAvatar] = useState("🤖");
  const [botTagline, setBotTagline] = useState("");
  const [botPersonaPrompt, setBotPersonaPrompt] = useState("");
  const [botShareGlobal, setBotShareGlobal] = useState(true);

  const [taxModalOpen, setTaxModalOpen] = useState(false);
  const [taxDraft, setTaxDraft] = useState<TaxonomyCategory[]>([]);
  const [newCatId, setNewCatId] = useState("");
  const [newCatDesc, setNewCatDesc] = useState("");

  const [importModalOpen, setImportModalOpen] = useState(false);
  const [importCategory, setImportCategory] = useState("");
  const [importPathsText, setImportPathsText] = useState("");

  const [busy, setBusy] = useState<string | null>(null);
  const [toast, setToast] = useState<{ kind: "ok" | "warn" | "error"; text: string } | null>(
    null
  );

  const showToast = useCallback((kind: "ok" | "warn" | "error", text: string) => {
    setToast({ kind, text });
    window.setTimeout(() => {
      setToast((prev) => (prev?.text === text ? null : prev));
    }, 5500);
  }, []);

  const activeBot = useMemo(
    () => bots.find((b) => b.botId === activeBotId) ?? bots[0] ?? null,
    [bots, activeBotId]
  );

  const activeTopic = useMemo(() => {
    if (!docDetail || docDetail.topics.length === 0) return null;
    return (
      docDetail.topics.find((t) => t.relPath === selectedTopicRelPath) ??
      docDetail.topics[0]
    );
  }, [docDetail, selectedTopicRelPath]);

  const knowledgeNativeReady = Boolean(
    engineStatus?.capabilities.embed && engineStatus?.capabilities.rerank
  );

  const loadBots = useCallback(async () => {
    const list = await ipc.botList();
    setBots(list);
    setActiveBotId((prev) => {
      if (list.some((b) => b.botId === prev)) return prev;
      return list[0]?.botId ?? "general";
    });
  }, []);

  const loadBotSpace = useCallback(
    async (projectId: string, catFilter: string | null) => {
      try {
        const [cats, docs] = await Promise.all([
          ipc.knowledgeGetTaxonomy(projectId),
          ipc.knowledgeListDocuments(projectId, catFilter),
        ]);
        setCategories(cats);
        setDocuments(docs);
        setSelectedDocRelDir((prev) => {
          if (prev && docs.some((d) => d.relDir === prev)) return prev;
          return docs[0]?.relDir ?? null;
        });
      } catch (e) {
        showToast("error", `加载知识库空间失败: ${String(e)}`);
      }
    },
    [showToast]
  );

  useEffect(() => {
    void loadBots();
  }, [loadBots]);

  useEffect(() => {
    if (!activeBot) return;
    setSearchResult(null);
    setSearchQuery("");
    void loadBotSpace(activeBot.knowledgeProjectId, selectedCategory);
  }, [activeBot, selectedCategory, loadBotSpace]);

  useEffect(() => {
    if (!selectedDocRelDir) {
      setDocDetail(null);
      setSelectedTopicRelPath(null);
      setDraftContent("");
      setDirty(false);
      return;
    }
    let cancelled = false;
    (async () => {
      try {
        const detail = await ipc.knowledgeGetDocumentDetail(selectedDocRelDir);
        if (cancelled) return;
        setDocDetail(detail);
        const firstTopic = detail.topics[0] ?? null;
        setSelectedTopicRelPath(firstTopic?.relPath ?? null);
        setDraftContent(firstTopic?.content ?? "");
        setDirty(false);
      } catch (e) {
        if (!cancelled) {
          showToast("error", `读取文档详情失败: ${String(e)}`);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [selectedDocRelDir, showToast]);

  const handleSelectTopic = (relPath: string, content: string) => {
    setSelectedTopicRelPath(relPath);
    setDraftContent(content);
    setDirty(false);
  };

  const handleSaveTopic = useCallback(async () => {
    if (!activeTopic || !dirty) return;
    setBusy("save_topic");
    try {
      const commit = await ipc.knowledgeUpdateTopic(activeTopic.relPath, draftContent);
      setDirty(false);
      if (selectedDocRelDir) {
        const detail = await ipc.knowledgeGetDocumentDetail(selectedDocRelDir);
        setDocDetail(detail);
      }
      showToast(
        "ok",
        commit ? `已保存 Topic 修改并记录快照 (${commit.slice(0, 7)})` : "已保存 Topic 修改"
      );
    } catch (e) {
      showToast("error", `保存失败: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  }, [activeTopic, dirty, draftContent, selectedDocRelDir, showToast]);

  // Cmd+S shortcut
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        if (dirty && activeTopic) {
          e.preventDefault();
          void handleSaveTopic();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [dirty, activeTopic, handleSaveTopic]);

  const handleDeleteDocument = async () => {
    if (!docDetail || !activeBot) return;
    setBusy("delete_doc");
    try {
      await ipc.knowledgeDeleteDocument(docDetail.doc.relDir);
      showToast("ok", `已删除文档「${docDetail.doc.title}」`);
      await loadBotSpace(activeBot.knowledgeProjectId, selectedCategory);
    } catch (e) {
      showToast("error", `删除失败: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const handleSearch = async () => {
    if (!activeBot) return;
    const q = searchQuery.trim();
    if (!q) {
      setSearchResult(null);
      return;
    }
    setBusy("search");
    try {
      const res = await ipc.knowledgeSearchInBot(activeBot.knowledgeProjectId, q, 12);
      setSearchResult(res);
    } catch (e) {
      showToast("error", `检索失败: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const openCreateBotModal = () => {
    setEditingBotId(null);
    setBotName("");
    setBotAvatar("🤖");
    setBotTagline("");
    setBotPersonaPrompt("");
    setBotShareGlobal(true);
    setBotModalOpen(true);
  };

  const openEditBotModal = (bot: BotProfile) => {
    setEditingBotId(bot.botId);
    setBotName(bot.name);
    setBotAvatar(bot.avatar);
    setBotTagline(bot.tagline);
    setBotPersonaPrompt(bot.personaPrompt);
    setBotShareGlobal(bot.shareGlobalMemory);
    setBotModalOpen(true);
  };

  const handleSaveBot = async () => {
    if (!botName.trim()) {
      showToast("warn", "请输入 Bot 名称");
      return;
    }
    setBusy("save_bot");
    try {
      const saved = await ipc.botUpsert({
        botId: editingBotId,
        name: botName.trim(),
        avatar: botAvatar.trim() || "🤖",
        tagline: botTagline.trim(),
        personaPrompt: botPersonaPrompt.trim(),
        shareGlobalMemory: botShareGlobal,
      });
      await loadBots();
      setActiveBotId(saved.botId);
      setSelectedCategory(null);
      setBotModalOpen(false);
      showToast("ok", `已保存 Bot「${saved.name}」（空间 ${saved.knowledgeProjectId}）`);
    } catch (e) {
      showToast("error", `保存 Bot 失败: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const handleDeleteBot = async (bot: BotProfile) => {
    setBusy("delete_bot");
    try {
      await ipc.botDelete(bot.botId);
      setBotModalOpen(false);
      await loadBots();
      showToast("ok", `已移除 Bot「${bot.name}」（磁盘上的知识库文档已保留）`);
    } catch (e) {
      showToast("error", `删除 Bot 失败: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const openTaxModal = () => {
    setTaxDraft(categories.map((c) => ({ ...c })));
    setNewCatId("");
    setNewCatDesc("");
    setTaxModalOpen(true);
  };

  const handleSaveTaxonomy = async () => {
    if (!activeBot) return;
    setBusy("save_tax");
    try {
      const saved = await ipc.knowledgeSaveTaxonomy(activeBot.knowledgeProjectId, taxDraft);
      setCategories(saved);
      setTaxModalOpen(false);
      showToast("ok", `已更新「${activeBot.name}」的分类体系 (.taxonomy.md)`);
    } catch (e) {
      showToast("error", `保存分类失败: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const openImportFilesModal = () => {
    setImportCategory(selectedCategory ?? categories[0]?.id ?? "General");
    setImportPathsText("");
    setImportModalOpen(true);
  };

  const handleImportFiles = async () => {
    if (!activeBot) return;
    const paths = importPathsText
      .split(/\r?\n/)
      .map((line) => line.trim().replace(/^['"]|['"]$/g, ""))
      .filter(Boolean);
    if (paths.length === 0) {
      showToast("warn", "请输入至少一个本地文件绝对路径");
      return;
    }
    setBusy("import_files");
    try {
      const outcome = await ipc.knowledgeImportFiles(
        activeBot.knowledgeProjectId,
        importCategory || "General",
        paths
      );
      setImportModalOpen(false);
      await loadBotSpace(activeBot.knowledgeProjectId, selectedCategory);
      const summary = `导入完成：新增 ${outcome.imported}，未变更跳过 ${outcome.skippedUnchanged}，隐私拦截 ${outcome.blockedByPrivacy}${
        outcome.failed.length > 0 ? `，失败 ${outcome.failed.length}` : ""
      }（模式：${outcome.mode === "everos_native" ? "EverOS 语义入库" : "本地 Markdown 直写"}）`;
      showToast(outcome.failed.length > 0 ? "warn" : "ok", summary);
    } catch (e) {
      showToast("error", `导入失败: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const totalDocs = useMemo(
    () => categories.reduce((acc, c) => acc + c.documentCount, 0),
    [categories]
  );

  return (
    <div className="kb-wrapper">
      {/* Top Bot Persona Switcher */}
      <div className="bot-bar">
        <div className="bot-strip">
          {bots.map((bot) => (
            <button
              key={bot.botId}
              className={`bot-pill ${activeBot?.botId === bot.botId ? "active" : ""}`}
              onClick={() => {
                setActiveBotId(bot.botId);
                setSelectedCategory(null);
              }}
            >
              <span className="bot-pill-avatar">{bot.avatar}</span>
              <span>{bot.name}</span>
            </button>
          ))}
          <button className="btn sm" onClick={openCreateBotModal}>
            <Plus size={13} /> 新建 Bot
          </button>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          {activeBot && (
            <>
              <button className="btn sm" onClick={() => openEditBotModal(activeBot)}>
                <Settings2 size={13} /> Bot 人设
              </button>
              <button
                className="btn sm accent"
                onClick={() => onJumpToObsidianImport(activeBot.botId)}
              >
                <FolderInput size={13} /> 从 Obsidian 导入到此 Bot
              </button>
            </>
          )}
        </div>
      </div>

      {/* Active Bot Space Info Strip */}
      {activeBot && (
        <div className="bot-meta-strip">
          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <strong style={{ color: "var(--ink-primary)" }}>
              {activeBot.avatar} {activeBot.name}
            </strong>
            <span>{activeBot.tagline || "专属独立知识库空间"}</span>
            <span className="badge" style={{ fontFamily: "var(--font-mono)" }}>
              project_id={activeBot.knowledgeProjectId}
            </span>
            <span className="badge">
              {activeBot.shareGlobalMemory ? "共享全局个人画像" : "完全隔离"}
            </span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span className={`badge ${knowledgeNativeReady ? "ok" : "warn"}`}>
              {knowledgeNativeReady ? (
                <>
                  <Sparkles size={11} /> EverOS 原生语义模式
                </>
              ) : (
                <>
                  <AlertTriangle size={11} /> 本地 Markdown 直写降级（未启 Rerank，仍可直接导入）
                </>
              )}
            </span>
          </div>
        </div>
      )}

      {toast && (
        <div style={{ padding: "8px 18px 0" }}>
          <div className={`banner ${toast.kind}`}>
            <span>{toast.text}</span>
          </div>
        </div>
      )}

      {/* 3-Pane Knowledge Base Workspace */}
      <div className="hub-shell" style={{ flex: 1 }}>
        {/* Pane 1: L0 Taxonomy */}
        <aside className="hub-tree">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              padding: "2px 6px 8px",
            }}
          >
            <span className="nav-section-label" style={{ padding: 0 }}>
              L0 知识分类
            </span>
            <button className="btn sm" onClick={openTaxModal} title="编辑 .taxonomy.md">
              <FolderPlus size={12} /> 分类
            </button>
          </div>

          <button
            className={`nav-item ${selectedCategory === null ? "active" : ""}`}
            onClick={() => setSelectedCategory(null)}
          >
            <span className="nav-item-left">
              <BookOpen size={14} /> 全部文档
            </span>
            <span className="count-pill">{totalDocs}</span>
          </button>

          {categories.map((cat) => (
            <button
              key={cat.id}
              className={`nav-item ${selectedCategory === cat.id ? "active" : ""}`}
              onClick={() => setSelectedCategory(cat.id)}
              title={cat.description}
            >
              <span
                className="nav-item-left"
                style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
              >
                <FileText size={13} /> {cat.id}
              </span>
              <span className="count-pill">{cat.documentCount}</span>
            </button>
          ))}

          {activeBot?.personaPrompt && (
            <div
              className="panel-subtle"
              style={{ marginTop: "auto", padding: "10px 11px", fontSize: 11.5 }}
            >
              <div style={{ fontWeight: 600, color: "var(--ink-primary)", marginBottom: 4 }}>
                当前 Bot 性格设定
              </div>
              <div style={{ color: "var(--ink-secondary)", lineHeight: 1.45 }}>
                {activeBot.personaPrompt}
              </div>
            </div>
          )}
        </aside>

        {/* Pane 2: L1 Document List & In-Bot Search */}
        <section className="hub-list">
          <div className="hub-list-head">
            <div style={{ display: "flex", gap: 6 }}>
              <input
                className="input"
                placeholder="检索当前 Bot 知识库（回车）..."
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleSearch();
                }}
              />
              <button
                className="btn sm"
                onClick={() => void handleSearch()}
                disabled={busy === "search"}
                title="检索"
              >
                <Search size={13} />
              </button>
            </div>
            <div style={{ display: "flex", justifyContent: "space-between", gap: 6 }}>
              <button className="btn sm primary" onClick={openImportFilesModal}>
                <Upload size={12} /> 导入文件
              </button>
              <button
                className="btn sm"
                onClick={() =>
                  activeBot && void loadBotSpace(activeBot.knowledgeProjectId, selectedCategory)
                }
              >
                <RefreshCw size={12} /> 刷新
              </button>
            </div>
          </div>

          <div className="hub-list-scroll">
            {searchResult ? (
              <>
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    padding: "2px 4px 6px",
                    fontSize: 12,
                    color: "var(--ink-muted)",
                  }}
                >
                  <span>
                    检索命中 {searchResult.hits.length} 条
                    {searchResult.degraded ? "（本地关键词降级）" : "（语义+重排）"}
                  </span>
                  <button
                    className="btn sm"
                    onClick={() => {
                      setSearchResult(null);
                      setSearchQuery("");
                    }}
                  >
                    清除
                  </button>
                </div>
                {searchResult.hits.length === 0 ? (
                  <div className="field-hint" style={{ padding: 14 }}>
                    未在当前 Bot 知识库中找到匹配内容。
                  </div>
                ) : (
                  searchResult.hits.map((hit) => (
                    <div key={`${hit.docId}-${hit.topicId}`} className="hit-card">
                      <div className="hit-title">{hit.topicName}</div>
                      <div className="hit-snippet">{hit.snippet}</div>
                      <div className="hit-meta">
                        <span>{hit.categoryId}</span>
                        <span>{hit.docTitle}</span>
                      </div>
                    </div>
                  ))
                )}
              </>
            ) : documents.length === 0 ? (
              <div className="panel-subtle" style={{ margin: 6, fontSize: 12.5 }}>
                <div style={{ fontWeight: 600, marginBottom: 6 }}>
                  当前 Bot 知识库暂无文档
                </div>
                <div style={{ color: "var(--ink-secondary)", marginBottom: 10 }}>
                  你可以点击上方「导入文件」直接粘贴 Markdown/TXT 路径，或点击右上角「从
                  Obsidian 导入到此 Bot」整目录批量导入。
                </div>
                {activeBot && (
                  <button
                    className="btn sm accent"
                    onClick={() => onJumpToObsidianImport(activeBot.botId)}
                  >
                    <FolderInput size={12} /> 去批量导入 Obsidian 目录
                  </button>
                )}
              </div>
            ) : (
              documents.map((doc) => (
                <button
                  key={doc.relDir}
                  className={`mem-card ${selectedDocRelDir === doc.relDir ? "selected" : ""}`}
                  onClick={() => setSelectedDocRelDir(doc.relDir)}
                >
                  <div className="mem-card-title">
                    <span
                      style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
                    >
                      {doc.title}
                    </span>
                    <span className="count-pill">{doc.topicCount} 节</span>
                  </div>
                  {doc.summary && <div className="mem-card-summary">{doc.summary}</div>}
                  <div className="mem-card-meta">
                    <span>{doc.categoryId}</span>
                    <span>
                      {doc.ingestMode === "local_direct" ? "本地直写" : "EverOS解析"}
                    </span>
                    {doc.updatedAt && <span>{doc.updatedAt}</span>}
                  </div>
                </button>
              ))
            )}
          </div>
        </section>

        {/* Pane 3: L2 Topic Outline + Editor */}
        <section className="hub-detail">
          {!docDetail ? (
            <div
              style={{
                flex: 1,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                color: "var(--ink-muted)",
                padding: 24,
              }}
            >
              在左侧选择一篇文档查看章节大纲与正文，或导入本地文档到此 Bot。
            </div>
          ) : (
            <>
              <div className="hub-detail-toolbar">
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontWeight: 650, fontSize: 15 }}>{docDetail.doc.title}</div>
                  <div className="field-hint" style={{ fontFamily: "var(--font-mono)" }}>
                    {docDetail.doc.categoryId} · {docDetail.doc.sourceName ?? docDetail.doc.docId}
                  </div>
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <div className="seg-tabs" style={{ padding: 2 }}>
                    <button
                      className={`seg-tab ${viewMode === "rendered" ? "active" : ""}`}
                      style={{ padding: "4px 9px", fontSize: 12 }}
                      onClick={() => setViewMode("rendered")}
                    >
                      <Eye size={12} /> 阅读
                    </button>
                    <button
                      className={`seg-tab ${viewMode === "source" ? "active" : ""}`}
                      style={{ padding: "4px 9px", fontSize: 12 }}
                      onClick={() => setViewMode("source")}
                    >
                      <Code2 size={12} /> 编辑
                    </button>
                  </div>

                  <button
                    className="btn sm primary"
                    disabled={!dirty || busy === "save_topic"}
                    onClick={() => void handleSaveTopic()}
                  >
                    <Save size={12} /> {dirty ? "保存 (⌘S)" : "已保存"}
                  </button>

                  <button
                    className="btn sm danger"
                    disabled={busy === "delete_doc"}
                    onClick={() => void handleDeleteDocument()}
                  >
                    <Trash2 size={12} /> 删除文档
                  </button>
                </div>
              </div>

              <div className="hub-detail-scroll">
                {/* L2 Topics Outline */}
                <div>
                  <div className="nav-section-label" style={{ padding: "0 0 6px" }}>
                    L2 章节大纲 ({docDetail.topics.length})
                  </div>
                  <div className="chip-row">
                    {docDetail.topics.map((topic) => (
                      <button
                        key={topic.relPath}
                        className={`chip ${activeTopic?.relPath === topic.relPath ? "active" : ""}`}
                        onClick={() => handleSelectTopic(topic.relPath, topic.content)}
                      >
                        {topic.topicName}
                      </button>
                    ))}
                  </div>
                </div>

                {activeTopic && (
                  <div>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        marginBottom: 8,
                      }}
                    >
                      <strong style={{ fontSize: 14 }}>{activeTopic.topicName}</strong>
                      <span className="field-hint" style={{ fontFamily: "var(--font-mono)" }}>
                        {activeTopic.relPath}
                      </span>
                    </div>

                    {viewMode === "rendered" ? (
                      <div className="md-rendered">{draftContent || "(空白内容)"}</div>
                    ) : (
                      <textarea
                        className="md-editor"
                        value={draftContent}
                        onChange={(e) => {
                          setDraftContent(e.target.value);
                          setDirty(true);
                        }}
                      />
                    )}
                  </div>
                )}

                {docDetail.doc.sourcePath && (
                  <div className="field-hint" style={{ fontFamily: "var(--font-mono)" }}>
                    原始来源：{docDetail.doc.sourcePath}
                  </div>
                )}
              </div>
            </>
          )}
        </section>
      </div>

      {/* Create / Edit Bot Modal */}
      {botModalOpen && (
        <div className="modal-backdrop" onClick={() => setBotModalOpen(false)}>
          <div className="dialog-card" onClick={(e) => e.stopPropagation()}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <h3 className="panel-title">{editingBotId ? "编辑 Bot 人设与空间" : "新建专属 Bot"}</h3>
              <button className="btn sm" onClick={() => setBotModalOpen(false)}>
                <X size={13} />
              </button>
            </div>

            <div className="form-grid">
              <div className="field">
                <label>Bot 名称</label>
                <input
                  className="input"
                  placeholder="例如：前端专家 Bot / 论文精读 Bot"
                  value={botName}
                  onChange={(e) => setBotName(e.target.value)}
                />
              </div>
              <div className="field">
                <label>图标 Avatar</label>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  {AVATAR_PRESETS.map((emoji) => (
                    <button
                      key={emoji}
                      type="button"
                      className={`chip ${botAvatar === emoji ? "active" : ""}`}
                      onClick={() => setBotAvatar(emoji)}
                    >
                      {emoji}
                    </button>
                  ))}
                </div>
              </div>
              <div className="field full">
                <label>一句话定位</label>
                <input
                  className="input"
                  placeholder="例如：专注 React / TypeScript / CSS 与工程化知识沉淀"
                  value={botTagline}
                  onChange={(e) => setBotTagline(e.target.value)}
                />
              </div>
              <div className="field full">
                <label>性格与回答偏好（System Persona Prompt）</label>
                <textarea
                  className="input"
                  rows={3}
                  placeholder="描述这个 Bot 的性格、语气以及如何结合它的专属知识库为你工作..."
                  value={botPersonaPrompt}
                  onChange={(e) => setBotPersonaPrompt(e.target.value)}
                />
              </div>
              <div className="field full">
                <label style={{ display: "flex", alignItems: "center", gap: 8, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={botShareGlobal}
                    onChange={(e) => setBotShareGlobal(e.target.checked)}
                  />
                  <span>共享全局个人记忆池（推荐：让该 Bot 了解你的个人画像，同时保持知识库隔离）</span>
                </label>
              </div>
            </div>

            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                paddingTop: 8,
                borderTop: "1px solid var(--border-subtle)",
              }}
            >
              {editingBotId && editingBotId !== "general" ? (
                <button
                  className="btn sm danger"
                  disabled={busy === "delete_bot"}
                  onClick={() => {
                    const target = bots.find((b) => b.botId === editingBotId);
                    if (target) void handleDeleteBot(target);
                  }}
                >
                  <Trash2 size={13} /> 移除此 Bot
                </button>
              ) : (
                <span className="field-hint">
                  将自动创建独立 EverOS project_id 知识空间
                </span>
              )}

              <div style={{ display: "flex", gap: 8 }}>
                <button className="btn" onClick={() => setBotModalOpen(false)}>
                  取消
                </button>
                <button
                  className="btn primary"
                  disabled={busy === "save_bot"}
                  onClick={() => void handleSaveBot()}
                >
                  保存 Bot
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Taxonomy Editor Modal */}
      {taxModalOpen && (
        <div className="modal-backdrop" onClick={() => setTaxModalOpen(false)}>
          <div className="dialog-card" onClick={(e) => e.stopPropagation()}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <h3 className="panel-title">编辑分类体系 (.taxonomy.md)</h3>
              <button className="btn sm" onClick={() => setTaxModalOpen(false)}>
                <X size={13} />
              </button>
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              {taxDraft.map((cat, idx) => (
                <div
                  key={`${cat.id}-${idx}`}
                  style={{ display: "grid", gridTemplateColumns: "140px 1fr auto", gap: 8 }}
                >
                  <input
                    className="input mono"
                    value={cat.id}
                    onChange={(e) =>
                      setTaxDraft((prev) =>
                        prev.map((c, i) => (i === idx ? { ...c, id: e.target.value } : c))
                      )
                    }
                  />
                  <input
                    className="input"
                    value={cat.description}
                    onChange={(e) =>
                      setTaxDraft((prev) =>
                        prev.map((c, i) =>
                          i === idx ? { ...c, description: e.target.value } : c
                        )
                      )
                    }
                  />
                  <button
                    className="btn sm danger"
                    onClick={() => setTaxDraft((prev) => prev.filter((_, i) => i !== idx))}
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              ))}
            </div>

            <div
              style={{
                display: "grid",
                gridTemplateColumns: "140px 1fr auto",
                gap: 8,
                paddingTop: 8,
                borderTop: "1px solid var(--border-subtle)",
              }}
            >
              <input
                className="input mono"
                placeholder="新分类英文ID"
                value={newCatId}
                onChange={(e) => setNewCatId(e.target.value)}
              />
              <input
                className="input"
                placeholder="中文说明（如 React 组件库文档）"
                value={newCatDesc}
                onChange={(e) => setNewCatDesc(e.target.value)}
              />
              <button
                className="btn sm"
                onClick={() => {
                  const id = newCatId.trim();
                  if (!id) return;
                  setTaxDraft((prev) => [
                    ...prev,
                    { id, description: newCatDesc.trim() || id, documentCount: 0 },
                  ]);
                  setNewCatId("");
                  setNewCatDesc("");
                }}
              >
                <Plus size={12} /> 添加
              </button>
            </div>

            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button className="btn" onClick={() => setTaxModalOpen(false)}>
                取消
              </button>
              <button
                className="btn primary"
                disabled={busy === "save_tax"}
                onClick={() => void handleSaveTaxonomy()}
              >
                保存分类
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Quick Import Local Files Modal */}
      {importModalOpen && (
        <div className="modal-backdrop" onClick={() => setImportModalOpen(false)}>
          <div className="dialog-card" onClick={(e) => e.stopPropagation()}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <h3 className="panel-title">
                导入本地文档到「{activeBot?.name ?? "当前 Bot"}」
              </h3>
              <button className="btn sm" onClick={() => setImportModalOpen(false)}>
                <X size={13} />
              </button>
            </div>

            <div className="field">
              <label>目标 L0 分类</label>
              <select
                className="select"
                value={importCategory}
                onChange={(e) => setImportCategory(e.target.value)}
              >
                {categories.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.id} — {c.description}
                  </option>
                ))}
              </select>
            </div>

            <div className="field">
              <label>本地文件路径（每行一个绝对路径，支持 .md / .txt，开启 Rerank 后支持 PDF/Word）</label>
              <textarea
                className="input mono"
                rows={5}
                placeholder={"/Users/stephen/Documents/obsidian/Frontend/react19-notes.md\n/Users/stephen/Documents/obsidian/Frontend/css-grid.md"}
                value={importPathsText}
                onChange={(e) => setImportPathsText(e.target.value)}
              />
              <span className="field-hint">
                提示：所有内容都会先经过 Rust 隐私过滤规则（敏感词拦截 / API Key 自动脱敏）再入库。
              </span>
            </div>

            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button className="btn" onClick={() => setImportModalOpen(false)}>
                取消
              </button>
              <button
                className="btn primary"
                disabled={busy === "import_files"}
                onClick={() => void handleImportFiles()}
              >
                {busy === "import_files" ? "导入中..." : "开始导入"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
