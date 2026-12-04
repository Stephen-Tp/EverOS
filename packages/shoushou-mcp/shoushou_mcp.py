#!/usr/bin/env python3
"""ShoushouEver MCP Server (stdio, zero third-party dependencies).

Exposes Multi-Bot persona spaces, Bot-isolated Knowledge Bases, and EverOS
Memory Hub to Codex CLI, Antigravity, Cursor, Claude Code, and any MCP client.

Environment variables:
  EVEROS_ROOT       Path to isolated EverOS data directory (e.g. /Volumes/SSD/EverOS-data)
  EVEROS_BASE_URL   Local EverOS HTTP server (default: http://127.0.0.1:8000)
  EVEROS_APP_ID     Scope app_id (default: personal)
  EVEROS_USER_ID    Scope user_id (default: default)
  SHOUSHOU_DEFAULT_BOT  Optional default bot_id (default: general)
"""

from __future__ import annotations

import json
import os
import re
import sqlite3
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

PROTOCOL_VERSION = "2024-11-05"
SERVER_INFO = {"name": "shoushou-ever-mcp", "version": "0.1.0"}

EVEROS_ROOT = Path(
    os.path.expanduser(os.environ.get("EVEROS_ROOT", "~/EverOS-data"))
).resolve()
EVEROS_BASE_URL = os.environ.get("EVEROS_BASE_URL", "http://127.0.0.1:8000").rstrip("/")
EVEROS_APP_ID = os.environ.get("EVEROS_APP_ID", "personal")
EVEROS_USER_ID = os.environ.get("EVEROS_USER_ID", "default")
DEFAULT_BOT_ID = os.environ.get("SHOUSHOU_DEFAULT_BOT", "general")


def _app_dir_name(app_id: str) -> str:
    return "default_app" if app_id == "default" else app_id


def _proj_dir_name(project_id: str) -> str:
    return "default_project" if project_id == "default" else project_id


def _load_bots() -> list[dict[str, Any]]:
    db_path = EVEROS_ROOT / ".shoushou" / "governance.db"
    if db_path.is_file():
        try:
            conn = sqlite3.connect(str(db_path))
            conn.row_factory = sqlite3.Row
            rows = conn.execute(
                "SELECT bot_id, name, avatar, tagline, persona_prompt, "
                "knowledge_project_id, agent_id, share_global_memory "
                "FROM bot_profiles ORDER BY created_at ASC"
            ).fetchall()
            conn.close()
            if rows:
                return [
                    {
                        "bot_id": r["bot_id"],
                        "name": r["name"],
                        "avatar": r["avatar"],
                        "tagline": r["tagline"],
                        "persona_prompt": r["persona_prompt"],
                        "knowledge_project_id": r["knowledge_project_id"],
                        "agent_id": r["agent_id"],
                        "share_global_memory": bool(r["share_global_memory"]),
                    }
                    for r in rows
                ]
        except Exception:
            pass
    return [
        {
            "bot_id": "general",
            "name": "通用记忆助手",
            "avatar": "🧠",
            "tagline": "共享全局个人画像与日常知识沉淀",
            "persona_prompt": "",
            "knowledge_project_id": "global",
            "agent_id": "bot_general",
            "share_global_memory": True,
        }
    ]


def _resolve_bot_project_id(bot_id: str | None) -> tuple[str, dict[str, Any] | None]:
    target = (bot_id or DEFAULT_BOT_ID or "general").strip()
    if target in ("global", "all", "*"):
        return target, None
    for bot in _load_bots():
        if bot["bot_id"] == target or bot["knowledge_project_id"] == target:
            return bot["knowledge_project_id"], bot
    if target.startswith("bot_"):
        return target, None
    return f"bot_{target}", None


def _tokenize(query: str) -> list[str]:
    parts = [p.strip().lower() for p in re.split(r"[\s,，。；;、/|]+", query) if p.strip()]
    if not parts and query.strip():
        parts = [query.strip().lower()]
    return parts


def _score_text(text: str, terms: list[str], raw_query: str) -> float:
    low = text.lower()
    score = 0.0
    if raw_query.strip().lower() in low:
        score += 5.0
    for t in terms:
        if len(t) >= 2 and t in low:
            score += 1.5
    return score


def _search_local_markdown(base_dir: Path, query: str, top_k: int) -> list[dict[str, Any]]:
    if not base_dir.is_dir():
        return []
    terms = _tokenize(query)
    hits: list[dict[str, Any]] = []
    for p in base_dir.rglob("*.md"):
        if any(part.startswith("_") or part.startswith(".") for part in p.relative_to(base_dir).parts):
            continue
        if p.name == "index.md":
            continue
        try:
            text = p.read_text(encoding="utf-8", errors="ignore")
        except Exception:
            continue
        sc = _score_text(text, terms, query)
        if sc <= 0:
            continue
        rel = str(p.relative_to(EVEROS_ROOT))
        # Extract snippet around first match
        idx = -1
        low = text.lower()
        for t in [query.strip().lower(), *terms]:
            if t:
                idx = low.find(t)
                if idx >= 0:
                    break
        start = max(0, idx - 120) if idx >= 0 else 0
        snippet = text[start : start + 420].strip()
        hits.append(
            {
                "rel_path": rel,
                "file_name": p.name,
                "score": round(sc, 2),
                "snippet": snippet,
            }
        )
    hits.sort(key=lambda x: x["score"], reverse=True)
    return hits[:top_k]


def _http_post_json(path: str, payload: dict[str, Any], timeout: int = 15) -> dict[str, Any] | None:
    url = f"{EVEROS_BASE_URL}{path}"
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=data,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except Exception:
        return None


def tool_list_bots(_args: dict[str, Any]) -> str:
    bots = _load_bots()
    app_dir = _app_dir_name(EVEROS_APP_ID)
    enriched = []
    for b in bots:
        kdir = EVEROS_ROOT / app_dir / _proj_dir_name(b["knowledge_project_id"]) / "knowledge"
        doc_count = sum(1 for p in kdir.rglob("index.md")) if kdir.is_dir() else 0
        enriched.append({**b, "knowledge_document_count": doc_count})
    return json.dumps({"everos_root": str(EVEROS_ROOT), "bots": enriched}, ensure_ascii=False, indent=2)


def tool_get_user_profile(args: dict[str, Any]) -> str:
    proj_id, bot = _resolve_bot_project_id(args.get("bot_id"))
    projects = ["global"] if proj_id in ("all", "*", "global") else [proj_id, "global"]
    app_dir = _app_dir_name(EVEROS_APP_ID)
    chunks: list[str] = []
    if bot and bot.get("persona_prompt"):
        chunks.append(f"## Bot 人设 ({bot['name']})\n{bot['persona_prompt']}")
    seen: set[Path] = set()
    for proj in projects:
        users_root = EVEROS_ROOT / app_dir / _proj_dir_name(proj) / "users"
        if not users_root.is_dir():
            continue
        for udir in sorted(users_root.iterdir()):
            if not udir.is_dir():
                continue
            for fname in ("user.md", "behaviors.md", "foresights.md"):
                fp = udir / fname
                if fp.is_file() and fp not in seen:
                    seen.add(fp)
                    content = fp.read_text(encoding="utf-8", errors="ignore").strip()
                    if content:
                        chunks.append(f"## [{proj}/{udir.name}/{fname}]\n{content[:3000]}")
    if not chunks:
        return "当前尚未生成个人画像文件（user.md）。你可以先在兽兽Ever 中导入会话或触发一次 OME 画像抽取。"
    return "\n\n---\n\n".join(chunks)


def tool_search_bot_knowledge(args: dict[str, Any]) -> str:
    query = str(args.get("query", "")).strip()
    if not query:
        return "query 不能为空"
    top_k = max(1, min(int(args.get("top_k", 6)), 20))
    bot_id = args.get("bot_id", "all")
    app_dir = _app_dir_name(EVEROS_APP_ID)

    proj_id, bot = _resolve_bot_project_id(bot_id)
    if proj_id in ("all", "*"):
        project_ids = list({b["knowledge_project_id"] for b in _load_bots()} | {"global"})
    else:
        project_ids = [proj_id]

    all_hits: list[dict[str, Any]] = []
    for pid in project_ids:
        # Try EverOS native Knowledge search first
        api_res = _http_post_json(
            "/api/v2/knowledge/search",
            {
                "app_id": EVEROS_APP_ID,
                "project_id": pid,
                "query": query,
                "method": "hybrid",
                "top_k": top_k,
            },
            timeout=6,
        )
        if api_res and isinstance(api_res.get("data"), dict):
            for h in api_res["data"].get("hits", []) or api_res["data"].get("results", []):
                all_hits.append(
                    {
                        "project_id": pid,
                        "source": "everos_knowledge_api",
                        "title": h.get("topic_name") or h.get("doc_title") or "",
                        "snippet": (h.get("content") or h.get("summary") or "")[:500],
                        "score": h.get("score", 0),
                    }
                )
        # Local Markdown fallback / supplement (crucial when rerank is disabled)
        kdir = EVEROS_ROOT / app_dir / _proj_dir_name(pid) / "knowledge"
        for lh in _search_local_markdown(kdir, query, top_k):
            all_hits.append({"project_id": pid, "source": "local_markdown", **lh})

    all_hits.sort(key=lambda x: float(x.get("score", 0)), reverse=True)
    result: dict[str, Any] = {
        "query": query,
        "bot": bot["name"] if bot else proj_id,
        "persona_prompt": bot["persona_prompt"] if bot else "",
        "hits": all_hits[:top_k],
    }
    return json.dumps(result, ensure_ascii=False, indent=2)


def tool_read_bot_document(args: dict[str, Any]) -> str:
    rel_path = str(args.get("rel_path", "")).strip()
    if not rel_path or ".." in rel_path or Path(rel_path).is_absolute():
        return "非法 rel_path，请传入 search_bot_knowledge / search_memory 返回的相对路径。"
    target = (EVEROS_ROOT / rel_path).resolve()
    try:
        target.relative_to(EVEROS_ROOT)
    except ValueError:
        return "路径越界，已拒绝读取。"
    if not target.is_file():
        return f"文件不存在: {rel_path}"
    return target.read_text(encoding="utf-8", errors="ignore")[:16000]


def tool_search_memory(args: dict[str, Any]) -> str:
    query = str(args.get("query", "")).strip()
    if not query:
        return "query 不能为空"
    top_k = max(1, min(int(args.get("top_k", 6)), 20))
    proj_id, bot = _resolve_bot_project_id(args.get("bot_id", "global"))
    app_dir = _app_dir_name(EVEROS_APP_ID)

    project_ids = [proj_id] if proj_id not in ("all", "*") else list({b["knowledge_project_id"] for b in _load_bots()} | {"global"})
    if bot and bot.get("share_global_memory") and "global" not in project_ids:
        project_ids.append("global")

    hits: list[dict[str, Any]] = []
    for pid in project_ids:
        api_res = _http_post_json(
            "/api/v2/memory/search",
            {
                "user_id": EVEROS_USER_ID,
                "app_id": EVEROS_APP_ID,
                "project_id": pid,
                "query": query,
                "method": "hybrid",
                "top_k": top_k,
            },
            timeout=10,
        )
        if api_res and isinstance(api_res.get("data"), dict):
            data = api_res["data"]
            for key in ("episodes", "memories", "results", "hits"):
                for item in data.get(key) or []:
                    if not isinstance(item, dict):
                        continue
                    hits.append(
                        {
                            "project_id": pid,
                            "source": "everos_memory_api",
                            "title": item.get("subject") or item.get("title") or item.get("id") or "",
                            "snippet": (item.get("content") or item.get("summary") or item.get("episode") or "")[:500],
                            "score": item.get("score", 0.5),
                        }
                    )
        # Always include local markdown episode/profile matches as safety net
        users_dir = EVEROS_ROOT / app_dir / _proj_dir_name(pid) / "users"
        for lh in _search_local_markdown(users_dir, query, top_k):
            hits.append({"project_id": pid, "source": "local_memory_md", **lh})

    hits.sort(key=lambda x: float(x.get("score", 0)), reverse=True)
    return json.dumps({"query": query, "projects_searched": project_ids, "hits": hits[:top_k]}, ensure_ascii=False, indent=2)


def tool_save_memory(args: dict[str, Any]) -> str:
    content = str(args.get("content", "")).strip()
    if not content:
        return "content 不能为空"
    proj_id, _ = _resolve_bot_project_id(args.get("bot_id", "global"))
    if proj_id in ("all", "*"):
        proj_id = "global"
    session_id = str(args.get("session_id") or f"mcp_{int(time.time())}")
    now_ms = int(time.time() * 1000)

    add_res = _http_post_json(
        "/api/v2/memory/add",
        {
            "session_id": session_id,
            "app_id": EVEROS_APP_ID,
            "project_id": proj_id,
            "messages": [
                {
                    "sender_id": EVEROS_USER_ID,
                    "role": "user",
                    "timestamp": now_ms,
                    "content": content,
                }
            ],
            "defer_extraction": True,
            "async_mode": True,
        },
        timeout=15,
    )
    if add_res is None:
        return f"无法连接本地 EverOS 服务 ({EVEROS_BASE_URL})，请先在「兽兽Ever」概览页启动引擎。"
    _http_post_json(
        "/api/v2/memory/flush",
        {
            "session_id": session_id,
            "app_id": EVEROS_APP_ID,
            "project_id": proj_id,
        },
        timeout=15,
    )
    return f"已成功写入并排队抽取到 EverOS 空间 {EVEROS_APP_ID}/{proj_id} (session_id={session_id})。"


TOOLS = [
    {
        "name": "list_bots",
        "description": "列出兽兽Ever 中配置的所有个人 Bot（如通用记忆助手、前端专家 Bot 及自定义 Bot），包含它们的性格 Prompt、project_id 和知识库文档数。",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "get_user_profile",
        "description": "读取用户的长期个人画像（user.md）、行为习惯（behaviors.md）和前瞻计划，可选传入 bot_id 同时加载该 Bot 的人设 Prompt。",
        "inputSchema": {
            "type": "object",
            "properties": {
                "bot_id": {
                    "type": "string",
                    "description": "可选，例如 general、frontend 或自定义 bot_id",
                }
            },
        },
    },
    {
        "name": "search_bot_knowledge",
        "description": "检索指定 Bot 专属知识库（例如前端专家 Bot 导入的 Obsidian 前端文档）或检索全部 Bot 知识库。",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "搜索关键词或问题"},
                "bot_id": {
                    "type": "string",
                    "description": "目标 Bot ID（如 frontend、general，默认 all 搜索所有 Bot）",
                },
                "top_k": {"type": "integer", "description": "返回条数，默认 6"},
            },
            "required": ["query"],
        },
    },
    {
        "name": "read_bot_document",
        "description": "读取 search_bot_knowledge 或 search_memory 返回的某个 Markdown 相对路径的完整内容。",
        "inputSchema": {
            "type": "object",
            "properties": {
                "rel_path": {"type": "string", "description": "相对于 EVEROS_ROOT 的 Markdown 路径"}
            },
            "required": ["rel_path"],
        },
    },
    {
        "name": "search_memory",
        "description": "检索 EverOS 个人长期记忆（情景记忆、决策历史、个人偏好），支持按 bot_id 检索全局或特定 Bot 记忆空间。",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "检索关键词或问题"},
                "bot_id": {"type": "string", "description": "默认 global，也可传 frontend / all"},
                "top_k": {"type": "integer", "description": "返回条数，默认 6"},
            },
            "required": ["query"],
        },
    },
    {
        "name": "save_memory",
        "description": "将当前 Codex / Antigravity 对话中的重要结论、架构决策或用户偏好写入 EverOS 长期记忆库。",
        "inputSchema": {
            "type": "object",
            "properties": {
                "content": {"type": "string", "description": "需要记住的事实、决策或对话摘要"},
                "bot_id": {"type": "string", "description": "目标空间，默认 global，也可指定某 Bot ID"},
                "session_id": {"type": "string", "description": "可选会话标识"},
            },
            "required": ["content"],
        },
    },
]

TOOL_HANDLERS = {
    "list_bots": tool_list_bots,
    "get_user_profile": tool_get_user_profile,
    "search_bot_knowledge": tool_search_bot_knowledge,
    "read_bot_document": tool_read_bot_document,
    "search_memory": tool_search_memory,
    "save_memory": tool_save_memory,
}


def _send(obj: dict[str, Any]) -> None:
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def handle_request(req: dict[str, Any]) -> None:
    req_id = req.get("id")
    method = req.get("method")
    params = req.get("params") or {}

    if method == "initialize":
        _send(
            {
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {"tools": {}},
                    "serverInfo": SERVER_INFO,
                    "instructions": (
                        "你已连接到用户的本地个人记忆与多 Bot 知识库「兽兽Ever」。"
                        "开始任务前可先调用 get_user_profile 或 list_bots 了解用户偏好与可用领域 Bot；"
                        "遇到特定领域问题（如前端开发）可调用 search_bot_knowledge(bot_id='frontend', query=...)；"
                        "得出重要架构结论后可调用 save_memory 沉淀到 EverOS。"
                    ),
                },
            }
        )
        return

    if method == "notifications/initialized":
        return

    if method == "ping":
        _send({"jsonrpc": "2.0", "id": req_id, "result": {}})
        return

    if method == "tools/list":
        _send({"jsonrpc": "2.0", "id": req_id, "result": {"tools": TOOLS}})
        return

    if method == "tools/call":
        name = params.get("name", "")
        arguments = params.get("arguments") or {}
        handler = TOOL_HANDLERS.get(name)
        if not handler:
            _send(
                {
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {"code": -32601, "message": f"Unknown tool: {name}"},
                }
            )
            return
        try:
            text = handler(arguments)
            _send(
                {
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {"content": [{"type": "text", "text": text}]},
                }
            )
        except Exception as exc:
            _send(
                {
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{"type": "text", "text": f"Tool error: {exc}"}],
                        "isError": True,
                    },
                }
            )
        return

    if req_id is not None:
        _send(
            {
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {"code": -32601, "message": f"Method not found: {method}"},
            }
        )


def main() -> None:
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except json.JSONDecodeError:
            continue
        if isinstance(req, dict):
            handle_request(req)


if __name__ == "__main__":
    main()
