import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BookOpen,
  Brain,
  ChevronDown,
  ChevronRight,
  Send,
  Sparkles,
  Trash2,
  User,
} from "lucide-react";
import { ipc } from "../lib/ipc";
import type { BotChatMessage, BotProfile, EngineStatus } from "../types/ipc";

interface BotChatPageProps {
  engineStatus: EngineStatus | null;
  onOpenBotKnowledge: () => void;
}

export function BotChatPage({ engineStatus, onOpenBotKnowledge }: BotChatPageProps) {
  const [bots, setBots] = useState<BotProfile[]>([]);
  const [activeBotId, setActiveBotId] = useState<string>("frontend");
  const [messages, setMessages] = useState<BotChatMessage[]>([]);
  const [docCount, setDocCount] = useState<number>(0);
  const [memoryCount, setMemoryCount] = useState<number>(0);

  const [input, setInput] = useState("");
  const [autoRemember, setAutoRemember] = useState(true);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [expandedCits, setExpandedCits] = useState<Record<string, boolean>>({});

  const bottomRef = useRef<HTMLDivElement | null>(null);

  const activeBot = useMemo(
    () => bots.find((b) => b.botId === activeBotId) ?? bots[0] ?? null,
    [bots, activeBotId]
  );

  const isEngineOnline =
    engineStatus?.state === "running_managed" ||
    engineStatus?.state === "attached";

  const loadBots = useCallback(async () => {
    const list = await ipc.botList();
    setBots(list);
    setActiveBotId((prev) =>
      list.some((b) => b.botId === prev) ? prev : list[0]?.botId ?? "general"
    );
  }, []);

  useEffect(() => {
    void loadBots();
  }, [loadBots]);

  useEffect(() => {
    if (!activeBot) return;
    let cancelled = false;
    setError(null);
    (async () => {
      try {
        const [hist, docs, memSnap] = await Promise.all([
          ipc.botChatList(activeBot.botId, 60),
          ipc.knowledgeListDocuments(activeBot.knowledgeProjectId, null),
          ipc.memoryLoadHub(
            activeBot.shareGlobalMemory ? "ALL" : activeBot.knowledgeProjectId
          ),
        ]);
        if (cancelled) return;
        setMessages(hist);
        setDocCount(docs.length);
        setMemoryCount(memSnap.items.length);
      } catch (e) {
        if (!cancelled) setError(`加载 Bot 对话上下文失败: ${String(e)}`);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [activeBot]);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages, sending]);

  const handleSend = async () => {
    if (!activeBot || !input.trim() || sending) return;
    const text = input.trim();
    setInput("");
    setError(null);
    setSending(true);

    // Optimistic user bubble
    const tempId = `temp-${Date.now()}`;
    setMessages((prev) => [
      ...prev,
      {
        messageId: tempId,
        botId: activeBot.botId,
        role: "user",
        content: text,
        citations: [],
        createdAt: new Date().toISOString(),
      },
    ]);

    try {
      const reply = await ipc.botChatSend(activeBot.botId, text, autoRemember);
      setMessages((prev) => [
        ...prev.filter((m) => m.messageId !== tempId),
        reply.userMessage,
        reply.assistantMessage,
      ]);
      if (reply.assistantMessage.citations.length > 0) {
        setExpandedCits((prev) => ({
          ...prev,
          [reply.assistantMessage.messageId]: true,
        }));
      }
    } catch (e) {
      setMessages((prev) => prev.filter((m) => m.messageId !== tempId));
      setInput(text);
      setError(String(e));
    } finally {
      setSending(false);
    }
  };

  const handleClear = async () => {
    if (!activeBot) return;
    await ipc.botChatClear(activeBot.botId);
    setMessages([]);
  };

  return (
    <div className="kb-wrapper">
      {/* Top Bot Switcher */}
      <div className="bot-bar">
        <div className="bot-strip">
          {bots.map((bot) => (
            <button
              key={bot.botId}
              className={`bot-pill ${activeBot?.botId === bot.botId ? "active" : ""}`}
              onClick={() => setActiveBotId(bot.botId)}
            >
              <span className="bot-pill-avatar">{bot.avatar}</span>
              <span>{bot.name}</span>
            </button>
          ))}
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <button className="btn sm" onClick={onOpenBotKnowledge}>
            <BookOpen size={13} /> 管理 Bot 知识库
          </button>
          <button
            className="btn sm"
            onClick={() => void handleClear()}
            disabled={messages.length === 0 || sending}
          >
            <Trash2 size={13} /> 清空对话
          </button>
        </div>
      </div>

      {/* Active Bot Context Strip */}
      {activeBot && (
        <div className="bot-meta-strip">
          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <strong style={{ color: "var(--ink-primary)" }}>
              {activeBot.avatar} {activeBot.name}
            </strong>
            <span>{activeBot.tagline}</span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <span className="badge">
              <BookOpen size={11} /> 专属知识文档 {docCount} 篇
            </span>
            <span className="badge">
              <Brain size={11} /> 可召回记忆 {memoryCount} 条
            </span>
            <span className={`badge ${isEngineOnline ? "ok" : "warn"}`}>
              <Sparkles size={11} />
              {isEngineOnline ? "EverOS 语义记忆在线" : "本地 Markdown 离线召回"}
            </span>
          </div>
        </div>
      )}

      {/* Chat Stream */}
      <div className="chat-stream">
        <div className="chat-inner">
          {messages.length === 0 && activeBot && (
            <div className="chat-empty">
              <div style={{ fontSize: 32, marginBottom: 8 }}>{activeBot.avatar}</div>
              <div style={{ fontSize: 16, fontWeight: 650, color: "var(--ink-primary)" }}>
                开始与「{activeBot.name}」对话
              </div>
              <p style={{ margin: "6px 0 14px", color: "var(--ink-secondary)", maxWidth: 520 }}>
                {activeBot.personaPrompt ||
                  "我会结合你的长期个人记忆与本 Bot 的专属知识库为你作答。"}
              </p>
              <div className="chip-row" style={{ justifyContent: "center" }}>
                {[
                  "总结一下我导入到这个 Bot 知识库里的核心内容",
                  "结合你对我的了解，给我一个接下来的行动建议",
                  "我在之前的会话里定过哪些架构规范？",
                ].map((prompt) => (
                  <button
                    key={prompt}
                    className="chip"
                    onClick={() => setInput(prompt)}
                  >
                    {prompt}
                  </button>
                ))}
              </div>
            </div>
          )}

          {messages.map((msg) => {
            const isUser = msg.role === "user";
            const citOpen = Boolean(expandedCits[msg.messageId]);
            return (
              <div key={msg.messageId} className={`chat-row ${isUser ? "user" : "assistant"}`}>
                <div className="chat-avatar">
                  {isUser ? <User size={15} /> : activeBot?.avatar ?? "🤖"}
                </div>
                <div className="chat-bubble-wrap">
                  <div className={`chat-bubble ${isUser ? "user" : "assistant"}`}>
                    {msg.content}
                  </div>

                  {!isUser && msg.citations.length > 0 && (
                    <div className="cit-box">
                      <button
                        className="cit-toggle"
                        onClick={() =>
                          setExpandedCits((prev) => ({
                            ...prev,
                            [msg.messageId]: !prev[msg.messageId],
                          }))
                        }
                      >
                        {citOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                        <span>本次引用了 {msg.citations.length} 条记忆与知识</span>
                      </button>

                      {citOpen && (
                        <div className="cit-list">
                          {msg.citations.map((c, idx) => (
                            <div key={idx} className="cit-item">
                              <div className="cit-item-head">
                                <span className={`badge ${c.kind === "knowledge" ? "ok" : ""}`}>
                                  {c.kind === "knowledge"
                                    ? "Bot 知识库"
                                    : c.kind === "profile"
                                      ? "个人画像"
                                      : "历史记忆"}
                                </span>
                                <strong>{c.title}</strong>
                                <span
                                  className="field-hint"
                                  style={{ fontFamily: "var(--font-mono)", marginLeft: "auto" }}
                                >
                                  {c.source}
                                </span>
                              </div>
                              <div className="cit-item-snippet">{c.snippet}</div>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              </div>
            );
          })}

          {sending && (
            <div className="chat-row assistant">
              <div className="chat-avatar">{activeBot?.avatar ?? "🤖"}</div>
              <div className="chat-bubble assistant" style={{ color: "var(--ink-muted)" }}>
                正在检索个人记忆与 Bot 知识库并生成回复...
              </div>
            </div>
          )}

          {error && (
            <div className="banner error" style={{ marginTop: 8 }}>
              <span>{error}</span>
            </div>
          )}
          <div ref={bottomRef} />
        </div>
      </div>

      {/* Composer */}
      <div className="chat-composer-bar">
        <div className="chat-composer-inner">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              marginBottom: 8,
              fontSize: 12,
              color: "var(--ink-secondary)",
            }}
          >
            <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={autoRemember}
                onChange={(e) => setAutoRemember(e.target.checked)}
              />
              <span>自动将本轮对话沉淀到该 Bot 记忆库（EverOS 后台抽取）</span>
            </label>
            <span className="field-hint">Enter 发送 · Shift + Enter 换行</span>
          </div>

          <div style={{ display: "flex", gap: 10, alignItems: "flex-end" }}>
            <textarea
              className="input"
              rows={2}
              style={{ resize: "none", lineHeight: 1.5 }}
              placeholder={
                activeBot
                  ? `向「${activeBot.name}」提问，自动挂载它的知识库与你的个人记忆...`
                  : "输入消息..."
              }
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  void handleSend();
                }
              }}
            />
            <button
              className="btn primary"
              style={{ height: 42, padding: "0 18px", flexShrink: 0 }}
              disabled={sending || !input.trim() || !activeBot}
              onClick={() => void handleSend()}
            >
              <Send size={14} /> 发送
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
