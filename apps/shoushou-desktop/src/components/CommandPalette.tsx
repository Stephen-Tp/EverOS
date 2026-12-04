import { useEffect, useRef, useState } from "react";
import { AlertTriangle, BookOpen, Brain, Search, X } from "lucide-react";
import { ipc } from "../lib/ipc";
import type { EngineStatus, UnifiedSearchResponse } from "../types/ipc";

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  engineStatus: EngineStatus | null;
}

export function CommandPalette({
  open,
  onClose,
  engineStatus,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<UnifiedSearchResponse | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const isRunning =
    engineStatus?.state === "running_managed" ||
    engineStatus?.state === "attached";

  const handleSearch = async () => {
    const q = query.trim();
    if (!q) return;
    setLoading(true);
    setError(null);
    try {
      const res = await ipc.unifiedSearch(q, 8);
      setResult(res);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="全局联合搜索"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="cmdk-modal">
        <div className="cmdk-input-bar">
          <Search size={17} color="#71717a" />
          <input
            ref={inputRef}
            id="cmdk-search-input"
            className="cmdk-input"
            placeholder="搜索个人记忆与知识库（回车执行混合检索）..."
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleSearch();
            }}
          />
          <button
            id="cmdk-submit-btn"
            className="btn primary sm"
            disabled={loading || !query.trim() || !isRunning}
            onClick={() => void handleSearch()}
          >
            {loading ? "检索中..." : "搜索"}
          </button>
          <button
            id="cmdk-close-btn"
            className="btn sm"
            onClick={onClose}
            aria-label="关闭搜索面板"
          >
            <X size={14} />
          </button>
        </div>

        {!isRunning && (
          <div style={{ padding: "12px 16px" }}>
            <div className="banner warn">
              <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 2 }} />
              <span>EverOS 本地引擎尚未运行，请先在概览页启动引擎后再执行联合检索。</span>
            </div>
          </div>
        )}

        {error && (
          <div style={{ padding: "12px 16px" }}>
            <div className="banner error">{error}</div>
          </div>
        )}

        {result?.knowledgeDegraded && result.knowledgeDegradedReason && (
          <div style={{ padding: "10px 16px 0" }}>
            <div className="banner warn">
              <AlertTriangle size={15} style={{ flexShrink: 0, marginTop: 2 }} />
              <span>{result.knowledgeDegradedReason}</span>
            </div>
          </div>
        )}

        <div className="cmdk-body">
          <div className="cmdk-col">
            <div className="cmdk-col-header">
              <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <Brain size={14} /> 记忆库命中
              </span>
              <span>{result ? `${result.memoryHits.length} 条` : "—"}</span>
            </div>

            {result?.memoryError && (
              <div className="banner error">{result.memoryError}</div>
            )}

            {!result && (
              <div className="field-hint" style={{ paddingTop: 18 }}>
                输入关键词并按回车，例如：架构决策、存储路径、DeepSeek。
              </div>
            )}

            {result && result.memoryHits.length === 0 && !result.memoryError && (
              <div className="field-hint" style={{ paddingTop: 18 }}>
                未命中相关记忆条目。
              </div>
            )}

            {result?.memoryHits.map((hit) => (
              <div key={hit.id} className="hit-card">
                <div className="hit-title">{hit.title}</div>
                <div className="hit-snippet">{hit.snippet}</div>
                <div className="hit-meta">
                  <span>{hit.kind}</span>
                  {hit.source && <span>· {hit.source}</span>}
                  {hit.score > 0 && <span>· {hit.score.toFixed(2)}</span>}
                </div>
              </div>
            ))}
          </div>

          <div className="cmdk-col">
            <div className="cmdk-col-header">
              <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <BookOpen size={14} /> 知识库命中
                {result?.knowledgeDegraded && (
                  <span className="badge warn">关键词降级</span>
                )}
              </span>
              <span>{result ? `${result.knowledgeHits.length} 条` : "—"}</span>
            </div>

            {!result && (
              <div className="field-hint" style={{ paddingTop: 18 }}>
                当本地 Embedding 与 Rerank 均就绪时使用 hybrid 混合检索；无 Rerank 时自动降级为本地 Markdown 关键词检索，不触发 422。
              </div>
            )}

            {result && result.knowledgeHits.length === 0 && (
              <div className="field-hint" style={{ paddingTop: 18 }}>
                未命中相关知识章节。
              </div>
            )}

            {result?.knowledgeHits.map((hit) => (
              <div key={hit.topicId} className="hit-card">
                <div className="hit-title">{hit.topicName}</div>
                <div className="hit-snippet">{hit.snippet}</div>
                <div className="hit-meta">
                  <span>{hit.categoryId}</span>
                  <span>· {hit.docTitle}</span>
                </div>
              </div>
            ))}
          </div>
        </div>

        {result && (
          <div
            style={{
              padding: "8px 16px",
              borderTop: "1px solid var(--border-subtle)",
              fontSize: 11.5,
              color: "var(--ink-muted)",
              display: "flex",
              justifyContent: "space-between",
            }}
          >
            <span>检索耗时：{result.tookMs} ms（检索词与重排正文均留在 127.0.0.1）</span>
            <span>ESC 关闭</span>
          </div>
        )}
      </div>
    </div>
  );
}
