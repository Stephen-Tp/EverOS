# 兽兽Ever Desktop（M1）

基于 **Tauri 2 + React 19 + TypeScript** 构建的 macOS 本地优先个人记忆中枢桌面端，底层托管开源 [EverOS](../../README.zh-CN.md) 运行时。

## 架构文档

完整设计规格见 [`docs/shoushou-ever/`](../../docs/shoushou-ever/00_索引与总览.md)。

## M1 已实现能力

- **独立数据目录与外置 SSD 保护（`storage_guard.rs`）**：校验 `/Volumes/<Vol>` 挂载状态，拒绝将 `EVEROS_ROOT` 设置在源码仓库或自带 `data/` 目录内。
- **EverOS 进程托管与安全 Attach（`everos_proc.rs`）**：通过 `<EVEROS_ROOT>/.shoushou/runtime.json` + `/health.pid` + 系统进程表三方校验安全复用，冲突时自动分配 `18000+` 独立端口；退出时自动调用 `POST /api/v2/cascade/quiesce` 排空队列再停止进程。
- **DeepSeek + 本地模型路由与钥匙串凭据（`config_mgr.rs`）**：支持三套预设模板（模板 A 完整混合 / 模板 B 轻量降级 / 模板 C 全本地离线）；`everos.toml` 不写入明文 API Key 或 `${VAR}` 占位符，密钥由 macOS Keychain 托管并经 `EVEROS_LLM__API_KEY` 注入；内置 Ollama 自动发现与 Model Doctor 连通测试。
- **全局 `⌘K` 联合检索（`everos_client.rs` + `CommandPalette.tsx`）**：并行检索记忆库与知识库；当 `capabilities.rerank == false` 时自动降级为本地 Markdown 关键词搜索，避免触发 HTTP 422。
- **macOS 菜单栏常驻托盘（`tray.rs`）**：一键打开窗口、触发 Reflection 反思、重启或安全关闭引擎。

## 本机 macOS 启动开发

```bash
# 1. 在源码根目录初始化 EverOS Python 环境
cd /Volumes/SSD/EverOS
uv sync

# 2. 启动桌面端开发模式
cd /Volumes/SSD/EverOS/apps/shoushou-desktop
pnpm install
pnpm tauri dev
```
