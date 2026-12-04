//! Connector Hub:
//! 1. Local Codex & Antigravity session scanner + privacy-filtered batch importer
//! 2. Obsidian Vault / folder scanner + dual-mode importer (Knowledge Mode into
//!    a chosen Bot space OR Memory Mode for conversation notes), with canonical
//!    path loop protection
//! 3. Local Agent MCP auto-detection and one-click backup + config installer

use crate::config_mgr::MemoryScopeConfig;
use crate::everos_client::{EverosClient, HealthCapabilities};
use crate::governance::db::list_ingress_rules;
use crate::governance::git_ops::commit_snapshot;
use crate::governance::privacy::apply_ingress_rules;
use crate::knowledge_hub::{
    import_files_to_bot_knowledge, is_already_imported, record_import_history, sha256_hex,
    KnowledgeImportOutcome,
};
use crate::storage_guard::expand_tilde;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedSession {
    pub path: String,
    pub source_agent: String,
    pub title: String,
    pub message_count: usize,
    pub size_bytes: u64,
    pub modified_at: String,
    pub already_imported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionImportReport {
    pub imported: usize,
    pub skipped_already_imported: usize,
    pub blocked_by_privacy: usize,
    pub failed: Vec<String>,
    pub commit_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedObsidianFile {
    pub path: String,
    pub rel_path: String,
    pub title: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub already_imported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentMcpStatus {
    pub agent_id: String,
    pub name: String,
    pub detected: bool,
    pub config_path: String,
    pub everos_installed: bool,
    pub can_auto_install: bool,
    pub manual_snippet: String,
}

fn format_mtime(path: &Path) -> String {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .map(|st| {
            let dt: chrono::DateTime<Utc> = st.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        })
        .unwrap_or_default()
}

fn clean_user_path(raw: &str) -> PathBuf {
    let cleaned = raw
        .trim()
        .trim_matches('\'')
        .trim_matches('"')
        .replace("\\ ", " ");
    expand_tilde(&cleaned)
}

/// Extract readable `(role, text)` turns from a Codex or Antigravity JSONL session file.
pub fn parse_session_jsonl(raw: &str) -> Vec<(String, String)> {
    let mut turns: Vec<(String, String)> = Vec::new();
    let mut push_turn = |role: String, text: String| {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        // Codex often writes both `response_item` and `event_msg` (`user_message`)
        // for the exact same user message; skip consecutive duplicates.
        if let Some((prev_r, prev_t)) = turns.last() {
            if prev_r == &role && prev_t == &trimmed {
                return;
            }
        }
        turns.push((role, trimmed));
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };

        // Shape 1: Codex response_item { type: "response_item", payload: { type: "message", role, content: [...] } }
        let msg_obj = if val.get("payload").and_then(|p| p.get("role")).is_some() {
            val.get("payload")
        } else if val.get("role").is_some() {
            Some(&val)
        } else if val.get("message").and_then(|m| m.get("role")).is_some() {
            val.get("message")
        } else {
            None
        };

        if let Some(m) = msg_obj {
            let role = m
                .get("role")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            if role != "user" && role != "assistant" {
                continue;
            }
            let text = extract_content_text(m.get("content"));
            push_turn(role, text);
            continue;
        }

        // Shape 2: Codex event_msg { type: "event_msg", payload: { type: "user_message", message: "..." } }
        if let Some(payload) = val.get("payload") {
            let ptype = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if ptype == "user_message" {
                if let Some(msg) = payload.get("message").and_then(|v| v.as_str()) {
                    push_turn("user".to_string(), msg.to_string());
                }
            }
        }
    }
    turns
}

fn extract_content_text(val: Option<&serde_json::Value>) -> String {
    let Some(v) = val else {
        return String::new();
    };
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    if let Some(arr) = v.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|item| {
                item.get("text")
                    .or_else(|| item.get("input_text"))
                    .or_else(|| item.get("output_text"))
                    .and_then(|t| t.as_str())
                    .map(|s| s.to_string())
            })
            .collect();
        return parts.join("\n");
    }
    String::new()
}

/// Scan local Codex (`~/.codex/sessions`) or Antigravity (`~/.gemini/jetski/brain`) session JSONL files.
pub fn scan_local_sessions(
    root: &Path,
    source_agent: &str,
    custom_dir: Option<&str>,
    target_scope_key: &str,
) -> Result<Vec<ScannedSession>, String> {
    let search_dir = match custom_dir.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(c) => clean_user_path(c),
        None => match source_agent {
            "antigravity" => expand_tilde("~/.gemini/jetski/brain"),
            _ => expand_tilde("~/.codex/sessions"),
        },
    };

    if !search_dir.is_dir() {
        return Ok(vec![]);
    }

    let mut files: Vec<PathBuf> = WalkDir::new(&search_dir)
        .max_depth(6)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_file()
                && e.path().extension().is_some_and(|ext| ext == "jsonl")
                && e.file_name().to_string_lossy() != "transcript_full.jsonl"
        })
        .map(|e| e.path().to_path_buf())
        .collect();

    // Sort newest first and cap scan preview at 120 recent sessions
    files.sort_by_key(|p| {
        std::cmp::Reverse(
            fs::metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH),
        )
    });
    files.truncate(120);

    let mut sessions = Vec::new();
    for path in files {
        let Ok(raw_bytes) = fs::read(&path) else {
            continue;
        };
        let size_bytes = raw_bytes.len() as u64;
        let hash = sha256_hex(&raw_bytes);
        let raw_text = String::from_utf8_lossy(&raw_bytes);
        let turns = parse_session_jsonl(&raw_text);
        if turns.is_empty() {
            continue;
        }

        let title = turns
            .iter()
            .find(|(r, _)| r == "user")
            .map(|(_, t)| t.lines().next().unwrap_or(t).chars().take(72).collect())
            .unwrap_or_else(|| {
                path.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "会话记录".into())
            });

        let path_str = path.to_string_lossy().to_string();
        let already_imported =
            is_already_imported(root, &path_str, "session", target_scope_key, &hash);

        sessions.push(ScannedSession {
            path: path_str,
            source_agent: source_agent.to_string(),
            title,
            message_count: turns.len(),
            size_bytes,
            modified_at: format_mtime(&path),
            already_imported,
        });
    }

    Ok(sessions)
}

/// Import selected local Codex / Antigravity sessions into EverOS Memory Hub,
/// applying Ingress privacy rules and deduplicating via `import_history`.
/// When `also_archive_to_knowledge` is true, also saves a structured Markdown
/// session digest into the target space's `ImportedSessions` Knowledge category
/// so it is immediately browsable and searchable in the Bot and Bot Chat.
pub async fn import_local_sessions(
    root: &Path,
    port: u16,
    scope: &MemoryScopeConfig,
    client: &EverosClient,
    source_agent: &str,
    session_paths: &[String],
    also_archive_to_knowledge: bool,
) -> Result<SessionImportReport, String> {
    let rules = list_ingress_rules(root)?;
    let scope_key = format!("{}/{}/memory", scope.app_id, scope.project_id);

    let mut imported = 0usize;
    let mut skipped_already_imported = 0usize;
    let mut blocked_by_privacy = 0usize;
    let mut failed = Vec::new();

    for path_str in session_paths {
        let path = PathBuf::from(path_str);
        let Ok(raw_bytes) = fs::read(&path) else {
            failed.push(format!("{path_str}: 无法读取文件"));
            continue;
        };
        let hash = sha256_hex(&raw_bytes);
        if is_already_imported(root, path_str, "session", &scope_key, &hash) {
            skipped_already_imported += 1;
            continue;
        }

        let turns = parse_session_jsonl(&String::from_utf8_lossy(&raw_bytes));
        if turns.is_empty() {
            failed.push(format!(
                "{}: 未解析到有效的 user/assistant 对话轮次",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
            continue;
        }

        // Apply privacy rules across bounded structured turns (max 24 turns, 900 chars/turn)
        let mut sanitized_turns: Vec<(String, String)> = Vec::new();
        let mut was_blocked = false;
        for (role, text) in turns.iter().take(24) {
            let clipped: String = text.chars().take(900).collect();
            let filtered = apply_ingress_rules(&clipped, &rules);
            if filtered.blocked {
                was_blocked = true;
                break;
            }
            if !filtered.sanitized_text.trim().is_empty() {
                sanitized_turns.push((role.clone(), filtered.sanitized_text));
            }
        }
        if was_blocked {
            blocked_by_privacy += 1;
            continue;
        }
        if sanitized_turns.is_empty() {
            continue;
        }

        let session_id = format!("{source_agent}_{}", &hash[..12]);
        let title: String = sanitized_turns
            .iter()
            .find(|(r, _)| r == "user")
            .map(|(_, t)| t.lines().next().unwrap_or(t).chars().take(64).collect())
            .unwrap_or_else(|| format!("{source_agent} 会话 {}", &hash[..8]));

        // Optional immediate Knowledge archive so the Bot has instant searchable context
        if also_archive_to_knowledge {
            let tmp_dir = root.join(".shoushou").join("session_archives");
            if fs::create_dir_all(&tmp_dir).is_ok() {
                let mut md = format!(
                    "---\ntitle: \"{}\"\nsource_agent: {}\nsession_id: {}\n---\n\n",
                    title.replace('"', "'"),
                    source_agent,
                    session_id
                );
                for (idx, (role, content)) in sanitized_turns.iter().enumerate() {
                    let heading = if role == "user" {
                        format!("## 第 {} 轮 · 用户提问", idx + 1)
                    } else {
                        format!("## 第 {} 轮 · AI 回复", idx + 1)
                    };
                    md.push_str(&format!("{heading}\n\n{content}\n\n"));
                }
                let archive_file = tmp_dir.join(format!("{session_id}.md"));
                if fs::write(&archive_file, &md).is_ok() {
                    let _ = crate::knowledge_hub::ingest_local_markdown_to_knowledge(
                        root,
                        &scope.app_id,
                        &scope.project_id,
                        "ImportedSessions",
                        &archive_file,
                    );
                }
            }
        }

        match client
            .add_and_flush_turns(port, scope, &session_id, &sanitized_turns, true)
            .await
        {
            Ok(()) => {
                let _ = record_import_history(
                    root,
                    path_str,
                    "session",
                    &scope_key,
                    &hash,
                    Some(&session_id),
                );
                imported += 1;
            }
            Err(e) => failed.push(format!(
                "{}: {e}",
                path.file_name().unwrap_or_default().to_string_lossy()
            )),
        }
    }

    let commit_hash = if imported > 0 {
        commit_snapshot(
            root,
            &format!("feat(connector): import {imported} {source_agent} sessions"),
        )
        .ok()
        .flatten()
    } else {
        None
    };

    Ok(SessionImportReport {
        imported,
        skipped_already_imported,
        blocked_by_privacy,
        failed,
        commit_hash,
    })
}

/// Scan an Obsidian Vault or subfolder for Markdown files, enforcing canonical
/// loop protection so `<EVEROS_ROOT>` is never scanned back into itself.
pub fn scan_obsidian_folder(
    everos_root: &Path,
    folder_path: &str,
    target_kind: &str,
    target_scope_key: &str,
) -> Result<Vec<ScannedObsidianFile>, String> {
    let dir = clean_user_path(folder_path);
    if !dir.is_dir() {
        return Err(format!("目录不存在：{}", dir.display()));
    }

    let canonical_everos = everos_root
        .canonicalize()
        .unwrap_or_else(|_| everos_root.to_path_buf());
    let canonical_dir = dir.canonicalize().unwrap_or_else(|_| dir.clone());
    if canonical_dir.starts_with(&canonical_everos) {
        return Err("防循环保护：禁止扫描指向 EVEROS_ROOT 内部的目录！".to_string());
    }

    let mut results = Vec::new();
    for entry in WalkDir::new(&canonical_dir)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            if matches!(
                name.as_ref(),
                ".obsidian" | ".trash" | ".git" | "node_modules" | "_EverMemory"
            ) {
                return false;
            }
            if let Ok(canon) = e.path().canonicalize() {
                if canon.starts_with(&canonical_everos) {
                    return false;
                }
            }
            true
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let hash = sha256_hex(&bytes);
        let path_str = path.to_string_lossy().to_string();
        let rel_path = path
            .strip_prefix(&canonical_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "note".into());
        let already_imported =
            is_already_imported(everos_root, &path_str, target_kind, target_scope_key, &hash);

        results.push(ScannedObsidianFile {
            path: path_str,
            rel_path,
            title,
            size_bytes: bytes.len() as u64,
            modified_at: format_mtime(path),
            already_imported,
        });
        if results.len() >= 300 {
            break;
        }
    }

    results.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(results)
}

/// Import selected Obsidian Markdown files either into a Bot's Knowledge Space
/// (`mode == "knowledge"`) or into Memory Hub as conversation memories (`mode == "memory"`).
pub async fn import_obsidian_files(
    everos_root: &Path,
    app_id: &str,
    target_project_id: &str,
    user_id: &str,
    mode: &str,
    category_id: &str,
    file_paths: &[String],
    port: Option<u16>,
    caps: &HealthCapabilities,
    client: &EverosClient,
) -> Result<KnowledgeImportOutcome, String> {
    if mode == "knowledge" {
        return import_files_to_bot_knowledge(
            everos_root,
            app_id,
            target_project_id,
            category_id,
            file_paths,
            port,
            caps,
        )
        .await;
    }

    // Memory mode: send Obsidian conversation notes to EverOS /memory/add + /flush
    let p = port.ok_or_else(|| "EverOS 引擎未运行，无法将 Obsidian 对话抽取到记忆库".to_string())?;
    let scope = MemoryScopeConfig {
        app_id: app_id.to_string(),
        project_id: target_project_id.to_string(),
        user_id: user_id.to_string(),
    };
    let rules = list_ingress_rules(everos_root)?;
    let scope_key = format!("{app_id}/{target_project_id}/memory");

    let mut imported = 0usize;
    let mut skipped_unchanged = 0usize;
    let mut blocked_by_privacy = 0usize;
    let mut failed = Vec::new();

    for path_str in file_paths {
        let path = PathBuf::from(path_str);
        let Ok(bytes) = fs::read(&path) else {
            failed.push(format!("{path_str}: 读取失败"));
            continue;
        };
        let hash = sha256_hex(&bytes);
        if is_already_imported(everos_root, path_str, "memory", &scope_key, &hash) {
            skipped_unchanged += 1;
            continue;
        }
        let text: String = String::from_utf8_lossy(&bytes).chars().take(12000).collect();
        let filtered = apply_ingress_rules(&text, &rules);
        if filtered.blocked {
            blocked_by_privacy += 1;
            continue;
        }

        let sid = format!("obsidian_{}", &hash[..12]);
        let turns = vec![("user".to_string(), filtered.sanitized_text)];
        match client
            .add_and_flush_turns(p, &scope, &sid, &turns, true)
            .await
        {
            Ok(()) => {
                let _ = record_import_history(
                    everos_root,
                    path_str,
                    "memory",
                    &scope_key,
                    &hash,
                    Some(&sid),
                );
                imported += 1;
            }
            Err(e) => failed.push(format!(
                "{}: {e}",
                path.file_name().unwrap_or_default().to_string_lossy()
            )),
        }
    }

    let commit_hash = if imported > 0 {
        commit_snapshot(
            everos_root,
            &format!("feat(connector): import {imported} Obsidian notes to memory"),
        )
        .ok()
        .flatten()
    } else {
        None
    };

    Ok(KnowledgeImportOutcome {
        imported,
        skipped_unchanged,
        blocked_by_privacy,
        failed,
        mode: "memory_extraction".to_string(),
        commit_hash,
    })
}

// ── Agent MCP Detection & Safe One-Click Config Installer ────────────────────

const EMBEDDED_SHOUSHOU_MCP: &str =
    include_str!("../../../../packages/shoushou-mcp/shoushou_mcp.py");

/// Materialize the zero-dependency `shoushou_mcp.py` bridge inside `<EVEROS_ROOT>/.shoushou/`
/// so Codex, Antigravity, Cursor, and Claude Code can query all Bot knowledge spaces and
/// EverOS memories directly via `python3` without needing external packages or `uvx`.
pub fn ensure_shoushou_mcp_script(everos_root: &Path) -> Result<PathBuf, String> {
    let dir = everos_root.join(".shoushou");
    fs::create_dir_all(&dir).map_err(|e| format!("创建 .shoushou 目录失败: {e}"))?;
    let script_path = dir.join("shoushou_mcp.py");
    fs::write(&script_path, EMBEDDED_SHOUSHOU_MCP)
        .map_err(|e| format!("写入 shoushou_mcp.py 失败: {e}"))?;
    Ok(script_path)
}

pub fn detect_agents_mcp(
    everos_root: &Path,
    port: u16,
    scope: &MemoryScopeConfig,
) -> Vec<AgentMcpStatus> {
    let base_url = format!("http://127.0.0.1:{port}");
    let script_path = everos_root
        .join(".shoushou")
        .join("shoushou_mcp.py")
        .to_string_lossy()
        .to_string();
    let root_str = everos_root.to_string_lossy().to_string();

    let json_snippet = serde_json::to_string_pretty(&serde_json::json!({
        "mcpServers": {
            "shoushou-ever": {
                "command": "python3",
                "args": [script_path],
                "env": {
                    "EVEROS_ROOT": root_str,
                    "EVEROS_BASE_URL": base_url,
                    "EVEROS_APP_ID": scope.app_id,
                    "EVEROS_USER_ID": scope.user_id
                }
            }
        }
    }))
    .unwrap_or_default();

    let codex_path = expand_tilde("~/.codex/config.toml");
    let codex_raw = fs::read_to_string(&codex_path).unwrap_or_default();
    let codex_snippet = format!(
        "[mcp_servers.shoushou_ever]\ncommand = \"python3\"\nargs = [\"{script_path}\"]\n\n[mcp_servers.shoushou_ever.env]\nEVEROS_ROOT = \"{root_str}\"\nEVEROS_BASE_URL = \"{base_url}\"\nEVEROS_APP_ID = \"{}\"\nEVEROS_USER_ID = \"{}\"\n",
        scope.app_id, scope.user_id
    );

    let cursor_path = expand_tilde("~/.cursor/mcp.json");
    let cursor_raw = fs::read_to_string(&cursor_path).unwrap_or_default();

    let claude_path = expand_tilde("~/.claude.json");
    let claude_raw = fs::read_to_string(&claude_path).unwrap_or_default();

    let agy_dir = expand_tilde("~/.gemini/antigravity");
    let agy_cfg = expand_tilde("~/.gemini/antigravity/mcp_config.json");
    let agy_raw = fs::read_to_string(&agy_cfg).unwrap_or_default();

    vec![
        AgentMcpStatus {
            agent_id: "codex".into(),
            name: "Codex (CLI / App)".into(),
            detected: expand_tilde("~/.codex").is_dir(),
            config_path: codex_path.to_string_lossy().to_string(),
            everos_installed: codex_raw.contains("[mcp_servers.shoushou_ever]")
                || codex_raw.contains("[mcp_servers.everos]"),
            can_auto_install: true,
            manual_snippet: codex_snippet,
        },
        AgentMcpStatus {
            agent_id: "antigravity".into(),
            name: "Antigravity".into(),
            detected: agy_dir.is_dir() || expand_tilde("~/.gemini/jetski").is_dir(),
            config_path: agy_cfg.to_string_lossy().to_string(),
            everos_installed: agy_raw.contains("\"shoushou-ever\"")
                || agy_raw.contains("\"everos\""),
            can_auto_install: true,
            manual_snippet: json_snippet.clone(),
        },
        AgentMcpStatus {
            agent_id: "cursor".into(),
            name: "Cursor".into(),
            detected: expand_tilde("~/.cursor").is_dir(),
            config_path: cursor_path.to_string_lossy().to_string(),
            everos_installed: cursor_raw.contains("\"shoushou-ever\"")
                || cursor_raw.contains("\"everos\""),
            can_auto_install: true,
            manual_snippet: json_snippet.clone(),
        },
        AgentMcpStatus {
            agent_id: "claude_code".into(),
            name: "Claude Code".into(),
            detected: claude_path.is_file() || expand_tilde("~/.claude").is_dir(),
            config_path: claude_path.to_string_lossy().to_string(),
            everos_installed: claude_raw.contains("\"shoushou-ever\"")
                || claude_raw.contains("\"everos\""),
            can_auto_install: false,
            manual_snippet: format!(
                "claude mcp add shoushou-ever -e EVEROS_ROOT=\"{root_str}\" -e EVEROS_BASE_URL={base_url} -e EVEROS_APP_ID={} -e EVEROS_USER_ID={} -- python3 \"{script_path}\"",
                scope.app_id, scope.user_id
            ),
        },
    ]
}

fn backup_file_before_write(everos_root: &Path, target: &Path, label: &str) {
    if target.is_file() {
        let backup_dir = everos_root.join(".shoushou").join("backups");
        let _ = fs::create_dir_all(&backup_dir);
        let ts = Utc::now().format("%Y%m%d-%H%M%S");
        let _ = fs::copy(target, backup_dir.join(format!("{label}-{ts}.bak")));
    }
}

/// Safely install `shoushou-ever` MCP server (exposing ALL Bots' Knowledge Bases +
/// EverOS Memories) into Codex, Antigravity, or Cursor config, backing up first.
pub fn install_agent_mcp(
    everos_root: &Path,
    agent_id: &str,
    port: u16,
    scope: &MemoryScopeConfig,
) -> Result<String, String> {
    let script_path = ensure_shoushou_mcp_script(everos_root)?
        .to_string_lossy()
        .to_string();
    let root_str = everos_root.to_string_lossy().to_string();
    let base_url = format!("http://127.0.0.1:{port}");

    match agent_id {
        "codex" => {
            let path = expand_tilde("~/.codex/config.toml");
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            backup_file_before_write(everos_root, &path, "codex-config.toml");
            let mut root_val: toml::Value = if let Ok(raw) = fs::read_to_string(&path) {
                toml::from_str(&raw).unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()))
            } else {
                toml::Value::Table(toml::map::Map::new())
            };

            let table = root_val
                .as_table_mut()
                .ok_or_else(|| "Codex config.toml 格式异常".to_string())?;
            let mcp_servers = table
                .entry("mcp_servers")
                .or_insert_with(|| toml::Value::Table(toml::map::Map::new()))
                .as_table_mut()
                .ok_or_else(|| "mcp_servers 字段不是表".to_string())?;

            let mut env_tbl = toml::map::Map::new();
            env_tbl.insert("EVEROS_ROOT".into(), toml::Value::String(root_str));
            env_tbl.insert("EVEROS_BASE_URL".into(), toml::Value::String(base_url));
            env_tbl.insert("EVEROS_APP_ID".into(), toml::Value::String(scope.app_id.clone()));
            env_tbl.insert("EVEROS_USER_ID".into(), toml::Value::String(scope.user_id.clone()));

            let mut srv_tbl = toml::map::Map::new();
            srv_tbl.insert("command".into(), toml::Value::String("python3".into()));
            srv_tbl.insert(
                "args".into(),
                toml::Value::Array(vec![toml::Value::String(script_path)]),
            );
            srv_tbl.insert("env".into(), toml::Value::Table(env_tbl));
            mcp_servers.insert("shoushou_ever".into(), toml::Value::Table(srv_tbl));

            let serialized = toml::to_string_pretty(&root_val).map_err(|e| e.to_string())?;
            fs::write(&path, serialized).map_err(|e| format!("写入 Codex 配置失败: {e}"))?;
            Ok(format!(
                "已部署 shoushou_mcp.py 并备份写入 {}（重启 Codex 新会话即可调用 list_bots / search_bot_knowledge / search_memory）",
                path.display()
            ))
        }
        "cursor" | "antigravity" => {
            let path = if agent_id == "cursor" {
                expand_tilde("~/.cursor/mcp.json")
            } else {
                expand_tilde("~/.gemini/antigravity/mcp_config.json")
            };
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            backup_file_before_write(everos_root, &path, &format!("{agent_id}-mcp.json"));
            let mut root_val: serde_json::Value = if let Ok(raw) = fs::read_to_string(&path) {
                serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}))
            } else {
                serde_json::json!({})
            };
            if root_val.get("mcpServers").is_none() {
                root_val["mcpServers"] = serde_json::json!({});
            }
            root_val["mcpServers"]["shoushou-ever"] = serde_json::json!({
                "command": "python3",
                "args": [script_path],
                "env": {
                    "EVEROS_ROOT": root_str,
                    "EVEROS_BASE_URL": base_url,
                    "EVEROS_APP_ID": scope.app_id,
                    "EVEROS_USER_ID": scope.user_id
                }
            });
            let pretty = serde_json::to_string_pretty(&root_val).map_err(|e| e.to_string())?;
            fs::write(&path, pretty).map_err(|e| format!("写入 {agent_id} MCP 配置失败: {e}"))?;
            Ok(format!(
                "已部署 shoushou_mcp.py 并备份写入 {}（重启/刷新 MCP 后即可直接检索全部 Bot 知识库与个人记忆）",
                path.display()
            ))
        }
        _ => Err("该 Agent 请复制右侧命令手动安装".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_codex_jsonl_session_turns() {
        let sample = r#"
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"帮我设计前端组件库"}]}}
{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"建议使用 React 19 + CSS Tokens"}]}}
"#;
        let turns = parse_session_jsonl(sample);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].0, "user");
        assert!(turns[0].1.contains("前端组件库"));
    }

    #[test]
    fn obsidian_scanner_prevents_scanning_everos_root_loop() {
        let tmp = TempDir::new().unwrap();
        let everos_root = tmp.path().join("EverOS-data");
        fs::create_dir_all(&everos_root).unwrap();

        let err = scan_obsidian_folder(&everos_root, everos_root.to_str().unwrap(), "knowledge", "k")
            .unwrap_err();
        assert!(err.contains("防循环保护"));
    }
}
