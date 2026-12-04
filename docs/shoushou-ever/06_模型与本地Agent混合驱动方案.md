---
title: 兽兽Ever — 模型与本地 Agent 混合驱动方案
aliases:
  - 模型路由方案
  - Model Strategy
tags:
  - 兽兽Ever
  - DeepSeek
  - Ollama
  - MLX
  - 模型配置
status: draft
created: 2026-12-03
updated: 2026-12-04
---

# 06. 模型与本地 Agent 混合驱动方案

返回总览：[[00_索引与总览]] · 上一篇：[[05_连接器中心设计]] · 下一篇：[[07_研发路线图与开发规范]]

---

## 1. 核心结论：DeepSeek API + 本地模型，彻底摆脱 OpenRouter

阅读 EverOS 源码（`src/everos/component/llm/openai_provider.py` 与 `src/everos/config/default.toml`）可以确认：
- OpenRouter **只是默认配置模板中的占位选项**，EverOS 底层完全基于**标准 OpenAI 协议**。
- EverOS 将模型职责清晰拆分为 **4 个独立槽位**，并支持按 **12 个 LLM 子任务**（`[llm.<task>]`）精细路由。
- **DeepSeek API 的能力边界**：
  - DeepSeek 官方提供高性价比、标准 OpenAI 兼容的 Chat Completions 接口（`https://api.deepseek.com/v1`，支持 `deepseek-chat` / `deepseek-reasoner`），非常契合 EverOS 的记忆抽取、画像演化、反思合并与知识 Topic 拆分；
  - 但 DeepSeek 官方**不提供 Embedding 与 Rerank 接口**，且主流文本模型不覆盖多模态视觉解析。
- 因此「**DeepSeek API（负责 LLM 抽取）+ 本地模型（负责 Embedding 与 Rerank）**」是最天然、兼顾质量与隐私的黄金组合——**搜索词（Query）与检索候选正文全程留在 `127.0.0.1` 本机，不发往任何第三方 Rerank/Embedding 云服务！**

| 模型槽位 | EverOS 配置段 | 调用频次 | 推荐策略（DeepSeek + 本地混合） |
| :--- | :--- | :--- | :--- |
| **记忆与知识抽取 LLM** | `[llm]` 及 `[llm.<task>]` | 写入/反思时 | **DeepSeek API（`deepseek-chat`）**负责高质量抽取、画像与 Topic 拆分；可选将高频轻任务（`boundary` / `language`）下沉到本地 Ollama `qwen3:8b` |
| **向量化 Embedding** | `[embedding]` | 写入与每次搜索 | **纯本地 Ollama / MLX**（`qwen3-embedding:0.6b` 或 `bge-m3`，`dim = 1024`，零费用且搜索词不出本机） |
| **重排 Rerank** | `[rerank]` | 混合检索与知识库 | **纯本地 Rerank 服务**（`provider = "vllm"` 指向本地 OpenAI-compat `/rerank` 端点，如 `bge-reranker-v2-m3` / `Qwen3-Reranker-0.6B`），完整解锁 Knowledge 上传/搜索且候选正文不出本机 |
| **多模态解析** | `[multimodal]` | 仅解析图片/PDF/Office | 可选本地视觉模型（Ollama `qwen2.5vl` / MLX-VLM）；仅处理 Markdown/纯文本时无需配置 |

---

## 2. 数据外发边界矩阵（透明隐私承诺）

为避免“宣称本地检索却暗中把搜索词发给云端 Rerank”的隐私落差，桌面端在模型设置页强制展示每套模板的**真实数据外发边界**：

| 配置模板 | 发送给 DeepSeek API 的数据 | 100% 留在 `127.0.0.1` 本地的数据 | 知识库（Knowledge）完整能力 |
| :--- | :--- | :--- | :--- |
| **模板 A（推荐主力）：DeepSeek + 本地 Embedding + 本地 Rerank** | 经过入口脱敏过滤后的对话/笔记抽取正文（`add`/`flush`/OME/Topic 拆分）；若主动选用 `agentic`/`llm_multiround` 搜索则发送该次搜索上下文 | **常规 `hybrid` / `vector` / `keyword` 搜索词、向量化、重排候选正文**全部留在本地 | ✅ **完整可用**（`embed=true`, `rerank=true`） |
| **模板 B（轻量省内存）：DeepSeek + 本地 Embedding（无 Rerank）** | 同模板 A（仅抽取与反思正文） | 记忆库 `keyword`/`vector`/`user-hybrid` 搜索词与向量化全部留在本地 | ⚠️ **受限降级**（EverOS 原生 Knowledge 上传/搜索返回 HTTP 422，见 §4 降级方案） |
| **模板 C（纯本地零外发）：全本地 Ollama / MLX** | **无（0 字节外发）** | 所有对话、笔记、画像、搜索词、向量与重排 100% 本机离线 | 配合本地 Rerank ✅ 完整可用；无本地 Rerank ⚠️ 按 §4 降级 |

---

## 3. 凭据注入机制与 3 套可直接落盘的配置模板

> [!IMPORTANT]
> **EverOS 凭据注入硬性规则（源码实测）**：
> EverOS 的 TOML 加载器（`src/everos/config/settings.py` 中的 `TomlConfigSettingsSource`）**不会展开 `${VAR}` 环境变量占位符**！如果在 `everos.toml` 里写 `api_key = "${DEEPSEEK_API_KEY}"`，程序会把字面量字符串 `"${DEEPSEEK_API_KEY}"` 当成 Key 发出导致 401 报错。
>
> **正确做法**：`everos.toml` 中将 `api_key = ""` 留空（或省略），由 Tauri Rust Core 从 **macOS Keychain** 读取密钥，在拉起 EverOS 子进程时通过 EverOS 原生环境变量覆盖规则注入：
> - `EVEROS_LLM__API_KEY=<你的 DeepSeek Key>`（优先级高于 `everos.toml`）
> - 本机命令行手动启动测试时同理：`EVEROS_LLM__API_KEY="sk-xxx" everos server start --root /Volumes/SSD/EverOS-data`

### 模板 A：推荐主力模式（DeepSeek API + 纯本地 Embedding + 纯本地 Rerank）
兼顾高质量中文记忆抽取、**知识库全功能**与**检索零外发**（搜索词与召回片段不离开本机）：

```toml
# <EVEROS_ROOT>/everos.toml（不要在此文件写明文 API Key）
[memory]
timezone = "Asia/Shanghai"

[tokenizer]
name = "jieba"

# 1. 主抽取 LLM：DeepSeek API（api_key 留空，运行时通过 EVEROS_LLM__API_KEY 注入）
[llm]
model = "deepseek-chat"
api_key = ""
base_url = "https://api.deepseek.com/v1"
response_format_mode = "json_object"
timeout_seconds = 60.0

# 可选：深度画像演化使用推理更强的模型（继承 [llm] 的 base_url 与环境变量 Key）
# [llm.profile]
# model = "deepseek-reasoner"
# timeout_seconds = 180.0

# 可选：将高频轻任务（边界切分 / 语种判定）下沉到本地 Ollama 节省 Token 与延迟
# [llm.boundary]
# model = "qwen3:8b"
# api_key = "ollama"
# base_url = "http://127.0.0.1:11434/v1"
# response_format_mode = "json_object"

# 2. 纯本地向量化（Ollama，零费用、搜索词不出本机）
[embedding]
model = "qwen3-embedding:0.6b"     # 或 bge-m3（需确保输出维度 >= dim）
api_key = "ollama"
base_url = "http://127.0.0.1:11434/v1"
dim = 1024

# 3. 纯本地重排（OpenAI-compat /rerank 端点，如 llama.cpp server / MLX / 本地轻量 ONNX Rerank Sidecar）
[rerank]
provider = "vllm"                  # EverOS "vllm" 适配器对应标准 POST {base_url}/rerank
model = "bge-reranker-v2-m3"       # 或 Qwen3-Reranker-0.6B（仅占约 1-2GB 内存）
api_key = "local"
base_url = "http://127.0.0.1:11435/v1"
```

### 模板 B：轻量省内存模式（DeepSeek API + 纯本地 Embedding，不部署本地 Rerank）
适合不想额外跑本地 Rerank 进程、主要聚焦**记忆库与 Codex/Antigravity MCP 同步**的场景（知识库能力按 §4 降级）：

```toml
# <EVEROS_ROOT>/everos.toml（运行时通过 EVEROS_LLM__API_KEY 注入 DeepSeek Key）
[memory]
timezone = "Asia/Shanghai"

[tokenizer]
name = "jieba"

[llm]
model = "deepseek-chat"
api_key = ""
base_url = "https://api.deepseek.com/v1"
response_format_mode = "json_object"
timeout_seconds = 60.0

[embedding]
model = "qwen3-embedding:0.6b"
api_key = "ollama"
base_url = "http://127.0.0.1:11434/v1"
dim = 1024

# 省略 [rerank]：记忆库支持 keyword + vector + user-hybrid；
# 知识库上传/语义检索将触发 EverOS HTTP 422 门禁，桌面端自动启用 §4 降级视图。
```

### 模板 C：纯本地完全离线模式（Ollama / Apple Silicon MLX，0 字节外发）
适合极高隐私要求或断网环境（建议 Apple Silicon Mac 内存 ≥ 24GB 跑 14B 量化模型，16GB 跑 8B 量化模型）：

```toml
# <EVEROS_ROOT>/everos.toml（完全离线，无需任何外部 API Key）
[memory]
timezone = "Asia/Shanghai"

[tokenizer]
name = "jieba"

[llm]
model = "qwen3:14b"                # 或 MLX Server 托管的 Qwen3-14B-4bit
api_key = "local"
base_url = "http://127.0.0.1:11434/v1"
response_format_mode = "json_object"
timeout_seconds = 180.0            # 本地推理调高超时，避免长上下文截断

[embedding]
model = "qwen3-embedding:4b"       # 16GB 内存机型建议换 qwen3-embedding:0.6b
api_key = "local"
base_url = "http://127.0.0.1:11434/v1"
dim = 1024

# 如需完整知识库功能，保留下面本地 Rerank 段；若未部署本地 Rerank，请注释掉本段并遵循 §4 降级规则：
[rerank]
provider = "vllm"
model = "bge-reranker-v2-m3"
api_key = "local"
base_url = "http://127.0.0.1:11435/v1"
```

> [!WARNING]
> **Embedding 维度锁定提醒**：EverOS 的 `[embedding] dim`（默认 `1024`）一旦入库后，如果切换了不同维度的 Embedding 模型，必须执行索引重建（桌面端提供一键「重建向量索引」按钮，底层调用 `everos cascade rebuild`）。切换模型时桌面端会弹出明确确认提示。

---

## 4. 无 Rerank 时的能力降级规格（知识库与检索）

根据 EverOS 源码 `src/everos/entrypoints/api/routes/knowledge.py` 的 `_require_knowledge_capabilities` 守卫逻辑：**EverOS 原生知识库的上传（`POST/PUT /knowledge/documents`）与检索（`POST /knowledge/search`）强制要求 `embed` 与 `rerank` 同时就绪**，缺少任一会返回 `HTTP 422`。

因此，当 `GET /health` 返回 `capabilities.rerank == false`（如模板 B 或未启动本地 Rerank 时的模板 C），「兽兽Ever」按以下明确规则降级：

| 功能域 | `rerank == true`（模板 A / 带本地 Rerank 的模板 C） | `rerank == false`（模板 B / 精简本地模式） |
| :--- | :--- | :--- |
| **记忆库检索** | 完整支持 `keyword`、`vector`、`hybrid`、`agentic`、`llm_multiround` | 自动使用 `keyword` + `vector` + `user-hybrid` 检索；隐藏依赖 Rerank 的 `agentic` 选项 |
| **知识库上传 / 更新** | 完整调用 `/api/v2/knowledge/documents` 自动拆解 L2 Topic 树 | UI 顶部展示「需启用本地 Rerank 以解锁知识库解析」提示条，禁用上传按钮并提供一键安装/启动本地轻量 Rerank Sidecar 引导（不盲目发请求触发 422） |
| **知识库浏览与搜索** | 调用 `/api/v2/knowledge/search` 混合检索 + L0/L1/L2 完整浏览 | 保留已有知识库 Markdown 的只读浏览（`GET /categories`、`/documents`、`/topics`），搜索自动降级为 Rust Core 本地 BM25/全文关键词检索，并在结果栏显式标注「关键词降级模式」 |

---

## 5. 关于「直接用本地 Agent（Codex / Antigravity）替代底层 LLM」的技术评估

### 5.1 为什么不建议把本地 CLI Agent 包装成 EverOS 的后台抽取 LLM？
EverOS 在执行一次对话记忆入库时，内部会自动并发触发多阶段严格 JSON Schema 调用：
`boundary（边界切分） → language（语种判定） → episode（情景叙事） → atomic_fact（原子事实） → profile（画像演化） → reflection（离线合并）`

如果强行写一个本地 OpenAI Proxy 把这些请求转发给 Codex CLI 或 Claude Code CLI：
1. **延迟与资源开销大**：CLI Agent 每次调用会加载自身系统提示词与工具环境，单次请求耗费数秒到十几秒且额外消耗大量 Token。
2. **结构化 JSON 稳定性差**：EverOS 依赖严格的 Pydantic JSON 校验，Agent 工具倾向于输出自然语言解释或主动调用工具，极易触发 `invalid_reply_retries` 失败。
3. **合规与限流风险**：把订阅制 Coding Agent 当作后台批处理 API 网关容易触发账号速率限制或违反服务条款。

### 5.2 正确分工：混合协作模式（本项目采用）
- **后台记忆工厂（EverOS Engine）**：交给 **DeepSeek API（LLM）+ 本地 Ollama/MLX（Embedding & Rerank）**，专注高吞吐、低成本、稳定输出结构化 Markdown 记忆，同时把搜索词与候选正文留在本地。
- **前台超级大脑（Codex / Antigravity / Claude Code）**：通过 **MCP 协议**接入本地 EverOS，零配置获取你的长期记忆、用户画像、历史决策与 Obsidian 知识库，专注于写代码、架构设计与深度思考，并在任务结束时把关键决策和可复用 Skill 沉淀回 EverOS。

---

## 6. 桌面端「模型健康检测（Model Doctor）」规格

用户在设置页修改任意 Provider 后，点击「测试连通性」，Rust Core 依次验证：
1. **LLM 连通 + JSON 输出能力测试**：向 DeepSeek / 本地端点发一条极简中文 JSON 抽取测试请求，验证 `response_format_mode`（自动探测是否支持 `json_schema` / `json_object`）。
2. **Embedding 连通 + 维度探测**：请求 `/embeddings` 并检查返回向量长度是否 ≥ `dim`（若小于则阻止保存并提示修改 `dim`）。
3. **Rerank 连通性测试**（可选）：探测本地 `POST {base_url}/rerank` 返回分数排序是否正常，未配置时清晰告知将进入 §4 知识库降级模式。
4. **本地 Ollama 自动发现**：自动请求 `http://127.0.0.1:11434/api/tags`，把本机已下载模型直接列在下拉框中供点选，无需手敲模型名。
