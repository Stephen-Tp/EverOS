import type { EngineStatus } from "../types/ipc";

interface RoadmapPlaceholderPageProps {
  milestone: "M2" | "M3" | "M4";
  title: string;
  subtitle: string;
  specFile: string;
  features: string[];
  engineStatus: EngineStatus | null;
}

export function RoadmapPlaceholderPage({
  milestone,
  title,
  subtitle,
  specFile,
  features,
  engineStatus,
}: RoadmapPlaceholderPageProps) {
  return (
    <div className="page-container">
      <section className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">
              {title}{" "}
              <span className="badge" style={{ marginLeft: 8 }}>
                {milestone} 迭代模块
              </span>
            </h2>
            <p className="panel-desc">{subtitle}</p>
          </div>
        </div>

        <div className="panel-subtle" style={{ marginBottom: 16 }}>
          <div style={{ fontSize: 12.5, fontWeight: 600, marginBottom: 8 }}>
            本模块设计契约已就绪（{specFile}），待 {milestone} 阶段接入：
          </div>
          <ul style={{ margin: 0, paddingLeft: 18, color: "var(--ink-secondary)", fontSize: 13 }}>
            {features.map((f, i) => (
              <li key={i} style={{ marginBottom: 5 }}>
                {f}
              </li>
            ))}
          </ul>
        </div>

        <div className="field-hint">
          当前底层引擎状态：
          <code>{engineStatus?.state ?? "unknown"}</code>
          {engineStatus?.port ? ` · http://127.0.0.1:${engineStatus.port}` : ""}
        </div>
      </section>
    </div>
  );
}
