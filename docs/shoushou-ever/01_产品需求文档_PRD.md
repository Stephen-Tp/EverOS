---
title: 兽兽Ever — 产品需求文档（PRD）
aliases:
  - 兽兽Ever PRD
  - 产品需求文档
tags:
  - 兽兽Ever
  - PRD
  - 需求设计
status: draft
created: 2026-12-03
updated: 2026-12-03
---

# 01. 产品需求文档（PRD）

返回总览：[[00_索引与总览]] · 下一篇：[[02_系统架构设计]]

---

## 1. 背景与核心痛点

在日常深度使用多个 AI 工具与笔记系统（**Codex、Antigravity、Claude Code、Cursor、ChatGPT、Obsidian**）的过程中，存在四个显著痛点：

1. **记忆孤岛与频繁失忆**：每个 Agent 的上下文局限在各自会话窗口内，换一个工具或开一个新窗口就要重新介绍项目背景、个人偏好、历史架构决策。
2. **黑盒记忆不可控**：大多数云端记忆服务将记忆锁在数据库里，用户不知道 AI 到底记住了什么、是否记错，更无法直接修正、锁定或回滚。
3. **笔记与对话割裂**：Obsidian 里沉淀了大量个人思考、项目文档与历史 ChatGPT 对话记录，却无法自动转化为 Coding Agent 可按需召回的结构化长期记忆与知识库。
4. **费用与隐私焦虑**：商业记忆产品按订阅/积分收费且核心个人数据上云；而开源 EverOS 虽然实现了本地 Markdown-first 记忆引擎，但缺少桌面可视化界面、人工治理能力与开箱即用的多工具连接器。

---

## 2. 产品目标与设计原则

### 2.1 产品愿景
打造一款运行在 macOS 本机的**个人记忆中枢与知识桌面软件——「兽兽Ever」**：
- **一份记忆，全 Agent 共享**：Codex、Antigravity 等 Agent 共享同一份本地记忆池，无缝接力。
- **可见、可改、可锁、可回滚**：每一条记忆都有 Markdown 真源、可追溯来源对话、可手动修正与锁定，AI 改坏可一键 Diff 回滚。
- **笔记与记忆融合**：Obsidian 既是知识输入源，也可以直接查看 EverOS 沉淀出的结构化记忆。
- **低成本与高隐私**：全部数据默认存储在本地（支持外置 SSD 独立数据目录 `/Volumes/SSD/EverOS-data`），推理模型支持 **DeepSeek API + 本地 Ollama/MLX** 自由组合，并明确标注每套方案的数据外发边界。

### 2.2 核心设计原则
1. **Markdown-First**：继承 EverOS 哲学，Markdown 文件永远是唯一事实来源（Source of Truth），SQLite / LanceDB 仅为可随时重建的派生索引。
2. **Non-Invasive（非侵入式接入）**：对接 Codex / Antigravity / Obsidian 时不破坏原有配置与笔记目录结构，写入任何配置文件前自动备份。
3. **Human-in-the-Loop（人在回路治理）**：AI 自动抽取记忆，但关键画像与偏好支持人工审批（Suggestion）、锁定防覆盖（Lock）和 Git 版本回滚。
4. **Upstream-Friendly（友好跟随上游）**：尽量不魔改 EverOS 核心引擎源码，增量能力通过独立桌面层、Sidecar/BFF 层与扩展插件实现，便于后续拉取上游 `EverMind-AI/EverOS` 更新。

---

## 3. 版本范围规划（MVP vs 二期）

### 3.1 一期（MVP）核心范围

| 模块 | 核心能力 | 详细设计文档 |
| :--- | :--- | :--- |
| **桌面壳与运行托管** | macOS 原生菜单栏 + 主窗口（Tauri 2）；首次引导向导（选择存储根目录、配置模型 Provider、健康检查）；内嵌拉起/重启本地 EverOS 服务与状态监控 | [[02_系统架构设计]] |
| **记忆库可视化与治理** | 对齐 EverMe 的四分类记忆树（Profile / Behaviors / Episodic / Foresights）+ Agent Skills/Cases 视图；记忆全文与混合搜索；记忆溯源卡片；Markdown 内联编辑；**手动锁定（Lock）**；**AI 变更建议审批（Suggestion）**；**Git 快照 Diff 对比与一键回滚**；一键导出 | [[03_记忆库可视化与治理设计]] |
| **知识库管理** | L0 分类（`.taxonomy.md` 可视化增删改）→ L1 文档列表 → L2 Topic 树三级浏览；拖拽上传 MD/PDF/Office/图片等文档；Topic 内容查看与编辑；混合检索与原文跳转 | [[04_知识库管理设计]] |
| **连接器中心** | **Agent 连接器**：自动探测本机 Codex、Antigravity（及 Claude Code/Cursor），一键安装/卸载 `everos-mcp` 配置与诊断（Doctor）；**历史会话导入器**：扫描本机历史会话，预览勾选后分批抽取记忆；**Obsidian 连接器**：配置 Vault 指定目录监听增量同步入库，支持将 EverOS 记忆区反向映射至 Obsidian 查看 | [[05_连接器中心设计]] |
| **模型与成本中心** | 图形化管理 `everos.toml` 与 `ome.toml`；预置「DeepSeek + 本地向量/重排（推荐）」「DeepSeek + 纯本地向量（轻量降级）」「纯本地 Ollama/MLX 离线」模板；按任务粒度配置模型、数据外发提示与连接测试 | [[06_模型与本地Agent混合驱动方案]] |

### 3.2 二期（Post-MVP）演进规划

| 模块 | 规划能力 | 预留扩展点 |
| :--- | :--- | :--- |
| **数字分身对话工作台（Twin & Chat）** | 内置本地 Chat 界面，自动注入用户 Profile + 相关 Episodic 记忆 + Knowledge Topic 引用；支持多 Persona 角色切换（工作助手、写作搭档、代码架构师） | 一期底层已备齐检索 API、用户画像与技能库，二期仅需增加 Chat Session 存储与 Prompt Orchestrator |
| **IM 渠道连接器** | 将个人记忆与分身接入飞书、Telegram、微信等通道，支持指定风格草拟回复或私聊问答 | 复用一期插件化 Connector 框架，新增 Channel Adapter 类型 |
| **多设备加密同步** | 通过私有 Git 仓库、iCloud Drive 或 Syncthing 同步 Markdown 真源目录，新设备自动触发 `everos cascade rebuild` 重建本地索引 | 一期即内置 Git 仓库管理与 `.gitignore` 规则（排除 `.index/` 二进制索引） |

---

## 4. 核心用户旅程（User Journeys）

### 旅程 A：首次冷启动（5 分钟跑通）
1. 用户打开「兽兽Ever」macOS 应用。
2. **步骤 1（存储路径）**：选择记忆根目录（默认 `~/.everos`，可选外置 SSD 独立数据目录如 `/Volumes/SSD/EverOS-data`，禁止选在源码仓库目录内）。
3. **步骤 2（模型配置）**：选择预设模板（如「DeepSeek API + 本地 Ollama 向量/重排」或「纯本地 Ollama 离线模式」），点击「测试连通性」，验证 LLM / Embedding / Rerank 状态。
4. **步骤 3（连接器自动发现）**：应用自动检测本机已安装的 Codex、Antigravity 与常用 Obsidian 路径，用户勾选需要接入的对象，一键完成 MCP 注册与 Obsidian 目录绑定。
5. **完成**：自动启动本地 EverOS 服务并进入主工作台，顶部状态栏显示绿色 `Engine Online`。

### 旅程 B：跨 Agent 无缝记忆流转
1. 用户在 **Obsidian** 中整理了「兽兽Ever 架构想法.md」，Obsidian 连接器检测到变更并增量同步到知识库。
2. 用户在 **Antigravity** 中讨论数据库选型并敲定采用 SQLite + LanceDB，Antigravity 通过 MCP 将关键决策写入 EverOS。
3. 稍后用户打开 **Codex** 写代码，Codex 启动时通过 MCP 自动读取用户画像与近期项目记忆，无需重复解释即按既定架构开始编码。
4. 用户在「兽兽Ever」桌面端看到刚才自动沉淀的 Episodic 记忆与 Profile 更新建议，点击「确认合入」并锁定核心技术偏好。

### 旅程 C：发现 AI 记错，溯源并一键回滚
1. 用户在「记忆库 → 画像（Profile）」中发现一条偏好被 AI 误判（例如把临时测试用的框架记成长期偏好）。
2. 点击该条目查看「来源溯源」，定位到对应日期的原始会话记录。
3. 直接在线编辑修正内容，或点击「版本历史」查看 Git Diff，一键回滚到修改前快照。
4. 如不希望后续 Reflection 再次改写，点击「锁定（Lock）」图标，EverOS 索引在 2 秒内自动级联刷新。

---

## 5. 功能需求与验收标准（MVP）

### 5.1 桌面端导航结构（信息架构）
采用 macOS 原生三栏/双栏侧边栏布局（类似 EverMe / Linear / Obsidian 融合体验）：
- **左侧一级导航**：
  1. `概览 (Dashboard)`：记忆总量、今日新增、连接器在线状态、OME 反思任务队列、快捷搜索入口（`⌘K`）。
  2. `记忆库 (Memory Hub)`：四分类记忆树 + Agent Skills 视图 + 审批队列 + Diff 历史。
  3. `知识库 (Knowledge)`：分类 Taxonomy + 文档卡片/列表 + Topic 树阅览器 + 上传入口。
  4. `连接器 (Connectors)`：Agent MCP 接入卡片、历史会话导入、Obsidian 同步任务与日志。
  5. `设置 (Settings)`：存储根目录、模型路由（LLM/Embedding/Rerank/Multimodal）、OME 定时策略、数据导出与备份。
- **macOS 菜单栏常驻图标（Tray）**：
  - 快速查看 EverOS 服务运行状态与待审批记忆数
  - 一键触发手动同步（Obsidian / Reflection）
  - 快速打开全局搜索浮窗或主窗口

### 5.2 非功能性需求（NFR）

| 维度 | 指标要求 |
| :--- | :--- |
| **启动性能** | 桌面端冷启动进入主界面 < 2 秒；后台 EverOS 服务异步就绪并在状态栏提示 |
| **检索响应** | 本地混合检索（`hybrid`）P95 延迟 < 500ms（遵循 EverOS 基准） |
| **资源占用** | 桌面端 Tauri 壳常驻内存 < 150MB（不含 Python EverOS 与本地模型进程） |
| **数据安全** | API Key 存入 macOS Keychain 或 `0600` 权限配置文件；严禁将本地笔记/记忆上传至未配置的第三方服务；默认仅绑定 `127.0.0.1` |
| **容错与可恢复** | 任意 `.index/`（SQLite/LanceDB）损坏时，桌面端提供「一键重建索引」按钮从 Markdown 真源完整恢复 |
