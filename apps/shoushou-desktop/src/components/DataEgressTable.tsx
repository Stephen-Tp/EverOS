import type { ModelTemplateId } from "../types/ipc";

interface DataEgressTableProps {
  activeTemplate: ModelTemplateId;
}

const ROWS: Array<{
  id: ModelTemplateId;
  label: string;
  egress: string;
  localOnly: string;
  knowledge: string;
}> = [
  {
    id: "deepseek_local_full",
    label: "模板 A：DeepSeek + 本地向量/重排（推荐）",
    egress: "脱敏后的对话/笔记抽取正文发往 DeepSeek API",
    localOnly: "常规 hybrid/vector/keyword 搜索词、向量化、重排候选正文 100% 本机",
    knowledge: "完整可用（embed + rerank）",
  },
  {
    id: "deepseek_local_lite",
    label: "模板 B：DeepSeek + 本地向量（轻量无重排）",
    egress: "脱敏后的对话/笔记抽取正文发往 DeepSeek API",
    localOnly: "记忆库检索词与向量化 100% 本机",
    knowledge: "自动降级为本地只读/关键词检索（避免 422）",
  },
  {
    id: "pure_local",
    label: "模板 C：全本地 Ollama / MLX",
    egress: "无（0 字节外发）",
    localOnly: "全部对话、画像、搜索词、向量与重排 100% 离线本机",
    knowledge: "配本地 Rerank 完整可用；否则自动降级",
  },
];

export function DataEgressTable({ activeTemplate }: DataEgressTableProps) {
  return (
    <table className="data-table">
      <thead>
        <tr>
          <th>方案</th>
          <th>外发至外部 API</th>
          <th>100% 留在 127.0.0.1 本机</th>
          <th>知识库能力</th>
        </tr>
      </thead>
      <tbody>
        {ROWS.map((row) => (
          <tr
            key={row.id}
            style={{
              background:
                row.id === activeTemplate ? "var(--accent-soft)" : undefined,
            }}
          >
            <td style={{ fontWeight: row.id === activeTemplate ? 600 : 400 }}>
              {row.label}
            </td>
            <td>{row.egress}</td>
            <td>{row.localOnly}</td>
            <td>{row.knowledge}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
