---
title: 兽兽Ever — 模型与本地 Agent 混合驱动方案
aliases:
  - 模型路由方案
  - Model Strategy
tags:
  - 兽兽Ever
  - Ollama
  - MLX
  - DashScope
  - 模型配置
status: draft
created: 2026-12-03
updated: 2026-12-03
---

# 06. 模型与本地 Agent 混合驱动方案

返回总览：[[00_索引与总览]] · 上一篇：[[05_连接器中心设计]] · 下一篇：[[07_研发路线图与开发规范]]

---

## 1. 核心结论：彻底摆脱 OpenRouter 依赖

阅读 EverOS 源码（`src/everos/component/llm/openai_provider.py` 与 `src/everos/config/default.toml`）可以确认：
- OpenRouter **只是默认配置模板中的占位选项**，EverOS 底层完全基于**标准 OpenAI 协议**。
- EverOS 将模型职责清晰拆分为 **4 个独立模块**，甚至支持进一步细分到 **12 个 LLM 子任务**（`[llm.<task>]`），这让我们能够实现极致的「本地 + 低价云端」混合降本与隐私分级。

| 模型槽位 | EverOS 配置段 | 调用频次 | 推荐策略（混合模式） |
| :--- | :--- | :--- | :--- |
| **记忆抽取 LLM** | `[llm]` 及 `[llm.<task>]` | 较高（每次对话/反思） | 常规任务用**本地 Ollama/MLX（如 Qwen3）**或**阿里云百炼 `qwen-plus`**；深度画像/反思可单独指定强模型 |
| **向量化 Embedding** | `[embedding]` | 高（每次写入与搜索） | **优先纯本地 Ollama/MLX**（`qwen3-embedding` / `bge-m3`，1024 维，零延迟零费用），或百炼 `text-embedding-v4` |
| **重排 Rerank** | `[rerank]` | 中（混合检索与知识库） | 百炼原生 `gte-rerank-v2`（`provider = "dashscope"`）或本地 vLLM/MLX Reranker（`provider = "vllm"`） |
| **多模态解析** | `[multimodal]` | 低（仅解析 PDF/图片/Office） | 按需配置视觉模型（本地 Qwen-VL 或百炼 `qwen-vl-max`），未上传非文本文件时可不配置 |

---

## 2. 桌面端预置的 3 套模型配置模板

桌面端「设置 → 模型中心」提供 3 套开箱即用的可视化预设，后台自动生成合规的 `<EVEROS_ROOT>/everos.toml`：

### 模板 A：混合推荐模式（本地向量化 + 百炼高质量抽取，性价比最高）
适合日常主力使用：搜索与向量化全本地免费零延迟，复杂记忆抽取与重排用百炼低价高精度模型（中文效果极佳）。

```toml
[memory]
timezone = "Asia/Shanghai"

[tokenizer]
name = "jieba"

# 1. 记忆抽取主模型（百炼 DashScope）
[llm]
model = "qwen-plus"
api_key = "${DASHSCOPE_API_KEY}"   # 运行时由 macOS Keychain 注入环境变量
base_url = "https://dashscope.aliyuncs.com/compatible-mode/v1"
response_format_mode = "json_object"
timeout_seconds = 60.0

# 高频轻任务（切分边界 / 语种判断）可下沉到本地 Ollama 进一步省钱
[llm.boundary]
model = "qwen3:8b"
api_key = "ollama"
base_url = "http://127.0.0.1:11434/v1"
response_format_mode = "json_object"

[llm.language]
model = "qwen3:8b"
api_key = "ollama"
base_url = "http://127.0.0.1:11434/v1"
timeout_seconds = 10.0

# 2. 本地向量化（Ollama 零成本离线）
[embedding]
model = "qwen3-embedding:0.6b"     # 或 bge-m3，注意维度对齐 dim
api_key = "ollama"
base_url = "http://127.0.0.1:11434/v1"
dim = 1024

# 3. 重排（百炼原生支持）
[rerank]
provider = "dashscope"
model = "gte-rerank-v2"
api_key = "${DASHSCOPE_API_KEY}"
base_url = "https://dashscope.aliyuncs.com"
```

> [!WARNING]
> **Embedding 维度锁定提醒**：EverOS 的 `[embedding] dim`（默认 `1024`）一旦入库后，如果切换了不同维度的 Embedding 模型，必须执行索引重建（桌面端提供一键「重建向量索引」按钮，底层调用 `everos cascade rebuild`）。切换模型时桌面端会弹出明确确认提示。

### 模板 B：纯本地零 API 离线模式（Ollama / Apple Silicon MLX）
适合极高隐私要求或断网环境（建议 Mac 内存 ≥ 24GB 跑 14B/32B 量化模型，16GB 可跑 8B 量化模型）：

```toml
[memory]
timezone = "Asia/Shanghai"

[llm]
model = "qwen3:14b"                # 或 MLX Server 托管的 Qwen3-14B-4bit
api_key = "local"
base_url = "http://127.0.0.1:11434/v1"
response_format_mode = "json_object"
timeout_seconds = 180.0            # 本地推理调高超时，避免长上下文截断

[embedding]
model = "qwen3-embedding:4b"
api_key = "local"
base_url = "http://127.0.0.1:11434/v1"
dim = 1024

# 本地未部署 Rerank 时，可留空 [rerank]：EverOS 会自动启用 keyword + vector + user-hybrid 检索
# 若本地起 vLLM / Xinference / MLX-rerank，可配置 provider = "vllm"
```

### 模板 C：单一百炼 DashScope 极简模式（免装本地模型）
最省本机内存与电量的方案——只需一个阿里云百炼 API Key 覆盖 LLM + Embedding + Rerank（与 EverOS 官方中文 README 推荐一致）。

---

## 3. 关于「直接用本地 Agent（Codex / Antigravity / Claude Code）替代底层 LLM」的技术评估

你最初问到：**“是否可以直接使用本地的 Agent 来替代 OpenRouter API Key？”** 这里把两种思路的技术真相与结论明确沉淀进架构文档：

### 3.1 为什么不建议把本地 CLI Agent 包装成 EverOS 的后台抽取 LLM？
EverOS 在执行一次对话记忆入库时，内部会自动并发触发多阶段严格 JSON Schema 调用：
`boundary（边界切分） → language（语种判定） → episode（情景叙事） → atomic_fact（原子事实） → profile（画像演化） → reflection（离线合并）`

如果强行写一个本地 OpenAI Proxy 把这些请求转发给 Codex CLI 或 Claude Code CLI：
1. **延迟与资源开销大**：CLI Agent 每次调用会加载自身系统提示词与工具环境，单次请求可能耗费数秒到十几秒且占用大量 Token。
2. **结构化 JSON 稳定性差**：EverOS 依赖严格的 Pydantic JSON 校验，Agent 工具倾向于输出自然语言解释或主动调用工具，极易触发 `invalid_reply_retries` 失败。
3. **合规与限流风险**：把订阅制 Coding Agent 当作后台批处理 API 网关容易触发账号速率限制或违反服务条款。

### 3.2 正确分工：混合协作模式（本项目采用）
- **后台记忆工厂（EverOS Engine）**：交给**本地 Ollama/MLX 模型**或**低价合规 API（百炼 DashScope）**，专注高吞吐、低成本、稳定输出结构化 Markdown 记忆。
- **前台超级大脑（Codex / Antigravity / Claude Code）**：通过 **MCP 协议**接入本地 EverOS，零配置获取你的长期记忆、用户画像、历史决策与 Obsidian 知识库，专注于写代码、架构设计与深度思考，并在任务结束时把关键决策和可复用 Skill 沉淀回 EverOS。

---

## 4. 桌面端「模型健康检测（Model Doctor）」规格

用户在设置页修改任意 Provider 后，点击「测试连通性」，Rust Core 依次验证：
1. **LLM 连通 + JSON 输出能力测试**：发一条极简中文 JSON 抽取测试请求，验证 `response_format_mode`（自动探测是否支持 `json_schema`，不支持则自动建议降级为 `json_object`）。
2. **Embedding 连通 + 维度探测**：请求 `/embeddings` 并检查返回向量长度是否 ≥ `dim`（若小于则阻止保存并提示修改 `dim`）。
3. **Rerank 连通性测试**（可选）：验证 Rerank 接口返回分数排序是否正常。
4. **本地 Ollama 自动发现**：自动请求 `http://127.0.0.1:11434/api/tags`，把你本机已下载好的模型直接列在下拉框中供点选，无需手敲模型名。
