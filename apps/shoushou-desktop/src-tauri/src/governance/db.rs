//! SQLite governance database stored at `<EVEROS_ROOT>/.shoushou/governance.db`.
//!
//! Stores:
//! - `memory_locks`: user-locked entries protected against silent OME overwrite
//! - `suggestions`: AI update proposals awaiting human approval
//! - `ingress_rules`: hard pre-ingest block/redaction rules (preventing private
//!   content from ever reaching EverOS logs or external LLM APIs)
//! - `governance_meta`: key-value settings such as review mode

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReviewMode {
    /// Normal episodes auto-commit; locked items, conflicts, and new skills go to Suggestions.
    AutoWithLocks,
    /// Every controlled OME update to `user.md` / `SKILL.md` is staged as a Suggestion first.
    StrictPreApproval,
}

impl ReviewMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AutoWithLocks => "auto_with_locks",
            Self::StrictPreApproval => "strict_pre_approval",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "strict_pre_approval" => Self::StrictPreApproval,
            _ => Self::AutoWithLocks,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryLock {
    pub lock_id: String,
    pub target_type: String,
    pub target_path: String,
    pub entry_key: String,
    pub locked_content: String,
    pub locked_at: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySuggestion {
    pub suggestion_id: String,
    pub target_path: String,
    pub entry_key: String,
    pub title: String,
    pub before_content: String,
    pub after_content: String,
    pub source_strategy: String,
    pub evidence: Option<String>,
    pub status: String,
    pub created_at: String,
    pub resolved_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngressRule {
    pub rule_id: String,
    pub name: String,
    pub pattern: String,
    pub is_regex: bool,
    /// `"block"` (refuse ingest completely) or `"redact"` (replace match with `[REDACTED:<name>]`).
    pub action: String,
    pub enabled: bool,
    pub created_at: String,
}

pub fn governance_db_path(root: &Path) -> PathBuf {
    root.join(".shoushou").join("governance.db")
}

pub fn open_db(root: &Path) -> Result<Connection, String> {
    let path = governance_db_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("无法创建 .shoushou 目录: {e}"))?;
    }
    let conn = Connection::open(&path)
        .map_err(|e| format!("无法打开治理数据库 {}: {e}", path.display()))?;

    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS memory_locks (
            lock_id        TEXT PRIMARY KEY,
            target_type    TEXT NOT NULL,
            target_path    TEXT NOT NULL,
            entry_key      TEXT NOT NULL,
            locked_content TEXT NOT NULL,
            locked_at      TEXT NOT NULL,
            reason         TEXT,
            UNIQUE(target_path, entry_key)
        );

        CREATE TABLE IF NOT EXISTS suggestions (
            suggestion_id   TEXT PRIMARY KEY,
            target_path     TEXT NOT NULL,
            entry_key       TEXT NOT NULL,
            title           TEXT NOT NULL,
            before_content  TEXT NOT NULL,
            after_content   TEXT NOT NULL,
            source_strategy TEXT NOT NULL,
            evidence        TEXT,
            status          TEXT NOT NULL DEFAULT 'pending',
            created_at      TEXT NOT NULL,
            resolved_at     TEXT
        );

        CREATE TABLE IF NOT EXISTS ingress_rules (
            rule_id    TEXT PRIMARY KEY,
            name       TEXT NOT NULL,
            pattern    TEXT NOT NULL,
            is_regex   INTEGER NOT NULL DEFAULT 0,
            action     TEXT NOT NULL DEFAULT 'redact',
            enabled    INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS governance_meta (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS bot_profiles (
            bot_id               TEXT PRIMARY KEY,
            name                 TEXT NOT NULL,
            avatar               TEXT NOT NULL DEFAULT '🤖',
            tagline              TEXT NOT NULL DEFAULT '',
            persona_prompt       TEXT NOT NULL DEFAULT '',
            knowledge_project_id TEXT NOT NULL,
            agent_id             TEXT NOT NULL,
            share_global_memory  INTEGER NOT NULL DEFAULT 1,
            created_at           TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS import_history (
            source_path  TEXT NOT NULL,
            target_kind  TEXT NOT NULL,
            target_scope TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            everos_id    TEXT,
            imported_at  TEXT NOT NULL,
            PRIMARY KEY (source_path, target_kind, target_scope)
        );

        CREATE TABLE IF NOT EXISTS bot_chat_messages (
            message_id     TEXT PRIMARY KEY,
            bot_id         TEXT NOT NULL,
            role           TEXT NOT NULL,
            content        TEXT NOT NULL,
            citations_json TEXT NOT NULL DEFAULT '[]',
            created_at     TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_bot_chat_bot_time
            ON bot_chat_messages (bot_id, created_at);
        ",
    )
    .map_err(|e| format!("初始化治理数据库表失败: {e}"))?;

    // Seed built-in credential redaction rule once on first open
    let rule_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM ingress_rules", [], |r| r.get(0))
        .unwrap_or(0);
    if rule_count == 0 {
        let now = Utc::now().to_rfc3339();
        let _ = conn.execute(
            "INSERT INTO ingress_rules (rule_id, name, pattern, is_regex, action, enabled, created_at)
             VALUES (?1, ?2, ?3, 1, 'redact', 1, ?4)",
            params![
                Uuid::new_v4().to_string(),
                "API密钥自动脱敏",
                r"(sk-[A-Za-z0-9_\-]{16,}|ghp_[A-Za-z0-9]{20,})",
                now
            ],
        );
    }

    Ok(conn)
}

// ── Review Mode ──────────────────────────────────────────────────────────────

pub fn get_review_mode(root: &Path) -> Result<ReviewMode, String> {
    let conn = open_db(root)?;
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM governance_meta WHERE key = 'review_mode'",
            [],
            |r| r.get(0),
        )
        .ok();
    Ok(val
        .as_deref()
        .map(ReviewMode::from_str)
        .unwrap_or(ReviewMode::AutoWithLocks))
}

pub fn set_review_mode(root: &Path, mode: &ReviewMode) -> Result<(), String> {
    let conn = open_db(root)?;
    conn.execute(
        "INSERT INTO governance_meta (key, value) VALUES ('review_mode', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![mode.as_str()],
    )
    .map_err(|e| format!("保存审批模式失败: {e}"))?;
    Ok(())
}

// ── Locks ────────────────────────────────────────────────────────────────────

pub fn upsert_lock(
    root: &Path,
    target_type: &str,
    target_path: &str,
    entry_key: &str,
    locked_content: &str,
    reason: Option<&str>,
) -> Result<MemoryLock, String> {
    let conn = open_db(root)?;
    let now = Utc::now().to_rfc3339();
    let lock_id = Uuid::new_v4().to_string();

    conn.execute(
        "INSERT INTO memory_locks (lock_id, target_type, target_path, entry_key, locked_content, locked_at, reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(target_path, entry_key) DO UPDATE SET
           target_type = excluded.target_type,
           locked_content = excluded.locked_content,
           locked_at = excluded.locked_at,
           reason = excluded.reason",
        params![lock_id, target_type, target_path, entry_key, locked_content, now, reason],
    )
    .map_err(|e| format!("写入记忆锁失败: {e}"))?;

    find_lock(root, target_path, entry_key)?
        .ok_or_else(|| "记忆锁写入后读取失败".to_string())
}

pub fn remove_lock(root: &Path, target_path: &str, entry_key: &str) -> Result<bool, String> {
    let conn = open_db(root)?;
    let n = conn
        .execute(
            "DELETE FROM memory_locks WHERE target_path = ?1 AND entry_key = ?2",
            params![target_path, entry_key],
        )
        .map_err(|e| format!("解除记忆锁失败: {e}"))?;
    Ok(n > 0)
}

pub fn find_lock(
    root: &Path,
    target_path: &str,
    entry_key: &str,
) -> Result<Option<MemoryLock>, String> {
    let conn = open_db(root)?;
    let mut stmt = conn
        .prepare(
            "SELECT lock_id, target_type, target_path, entry_key, locked_content, locked_at, reason
             FROM memory_locks WHERE target_path = ?1 AND entry_key = ?2",
        )
        .map_err(|e| format!("查询锁失败: {e}"))?;
    let mut rows = stmt
        .query(params![target_path, entry_key])
        .map_err(|e| format!("查询锁失败: {e}"))?;
    if let Some(r) = rows.next().map_err(|e| e.to_string())? {
        Ok(Some(MemoryLock {
            lock_id: r.get(0).map_err(|e| e.to_string())?,
            target_type: r.get(1).map_err(|e| e.to_string())?,
            target_path: r.get(2).map_err(|e| e.to_string())?,
            entry_key: r.get(3).map_err(|e| e.to_string())?,
            locked_content: r.get(4).map_err(|e| e.to_string())?,
            locked_at: r.get(5).map_err(|e| e.to_string())?,
            reason: r.get(6).map_err(|e| e.to_string())?,
        }))
    } else {
        Ok(None)
    }
}

pub fn list_locks(root: &Path) -> Result<Vec<MemoryLock>, String> {
    let conn = open_db(root)?;
    let mut stmt = conn
        .prepare(
            "SELECT lock_id, target_type, target_path, entry_key, locked_content, locked_at, reason
             FROM memory_locks ORDER BY locked_at DESC",
        )
        .map_err(|e| format!("列出锁失败: {e}"))?;
    let iter = stmt
        .query_map([], |r| {
            Ok(MemoryLock {
                lock_id: r.get(0)?,
                target_type: r.get(1)?,
                target_path: r.get(2)?,
                entry_key: r.get(3)?,
                locked_content: r.get(4)?,
                locked_at: r.get(5)?,
                reason: r.get(6)?,
            })
        })
        .map_err(|e| format!("读取锁列表失败: {e}"))?;
    iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

// ── Suggestions ──────────────────────────────────────────────────────────────

pub fn create_suggestion(
    root: &Path,
    target_path: &str,
    entry_key: &str,
    title: &str,
    before_content: &str,
    after_content: &str,
    source_strategy: &str,
    evidence: Option<&str>,
) -> Result<MemorySuggestion, String> {
    let conn = open_db(root)?;
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO suggestions
         (suggestion_id, target_path, entry_key, title, before_content, after_content, source_strategy, evidence, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9)",
        params![
            id,
            target_path,
            entry_key,
            title,
            before_content,
            after_content,
            source_strategy,
            evidence,
            now
        ],
    )
    .map_err(|e| format!("写入审批建议失败: {e}"))?;

    get_suggestion(root, &id)?.ok_or_else(|| "审批建议创建后读取失败".to_string())
}

pub fn get_suggestion(root: &Path, suggestion_id: &str) -> Result<Option<MemorySuggestion>, String> {
    let conn = open_db(root)?;
    let mut stmt = conn
        .prepare(
            "SELECT suggestion_id, target_path, entry_key, title, before_content, after_content,
                    source_strategy, evidence, status, created_at, resolved_at
             FROM suggestions WHERE suggestion_id = ?1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query(params![suggestion_id]).map_err(|e| e.to_string())?;
    if let Some(r) = rows.next().map_err(|e| e.to_string())? {
        Ok(Some(MemorySuggestion {
            suggestion_id: r.get(0).map_err(|e| e.to_string())?,
            target_path: r.get(1).map_err(|e| e.to_string())?,
            entry_key: r.get(2).map_err(|e| e.to_string())?,
            title: r.get(3).map_err(|e| e.to_string())?,
            before_content: r.get(4).map_err(|e| e.to_string())?,
            after_content: r.get(5).map_err(|e| e.to_string())?,
            source_strategy: r.get(6).map_err(|e| e.to_string())?,
            evidence: r.get(7).map_err(|e| e.to_string())?,
            status: r.get(8).map_err(|e| e.to_string())?,
            created_at: r.get(9).map_err(|e| e.to_string())?,
            resolved_at: r.get(10).map_err(|e| e.to_string())?,
        }))
    } else {
        Ok(None)
    }
}

pub fn list_suggestions(
    root: &Path,
    status_filter: Option<&str>,
) -> Result<Vec<MemorySuggestion>, String> {
    let conn = open_db(root)?;
    let sql = match status_filter {
        Some(_) => {
            "SELECT suggestion_id, target_path, entry_key, title, before_content, after_content,
                    source_strategy, evidence, status, created_at, resolved_at
             FROM suggestions WHERE status = ?1 ORDER BY created_at DESC"
        }
        None => {
            "SELECT suggestion_id, target_path, entry_key, title, before_content, after_content,
                    source_strategy, evidence, status, created_at, resolved_at
             FROM suggestions ORDER BY created_at DESC LIMIT 100"
        }
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let mapper = |r: &rusqlite::Row<'_>| {
        Ok(MemorySuggestion {
            suggestion_id: r.get(0)?,
            target_path: r.get(1)?,
            entry_key: r.get(2)?,
            title: r.get(3)?,
            before_content: r.get(4)?,
            after_content: r.get(5)?,
            source_strategy: r.get(6)?,
            evidence: r.get(7)?,
            status: r.get(8)?,
            created_at: r.get(9)?,
            resolved_at: r.get(10)?,
        })
    };

    let rows = match status_filter {
        Some(st) => stmt
            .query_map(params![st], mapper)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>(),
        None => stmt
            .query_map([], mapper)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>(),
    };
    rows.map_err(|e| e.to_string())
}

pub fn mark_suggestion_status(
    root: &Path,
    suggestion_id: &str,
    new_status: &str,
) -> Result<(), String> {
    let conn = open_db(root)?;
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE suggestions SET status = ?1, resolved_at = ?2 WHERE suggestion_id = ?3",
        params![new_status, now, suggestion_id],
    )
    .map_err(|e| format!("更新审批状态失败: {e}"))?;
    Ok(())
}

// ── Ingress Rules ────────────────────────────────────────────────────────────

pub fn list_ingress_rules(root: &Path) -> Result<Vec<IngressRule>, String> {
    let conn = open_db(root)?;
    let mut stmt = conn
        .prepare(
            "SELECT rule_id, name, pattern, is_regex, action, enabled, created_at
             FROM ingress_rules ORDER BY created_at ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(IngressRule {
                rule_id: r.get(0)?,
                name: r.get(1)?,
                pattern: r.get(2)?,
                is_regex: r.get::<_, i64>(3)? != 0,
                action: r.get(4)?,
                enabled: r.get::<_, i64>(5)? != 0,
                created_at: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

pub fn upsert_ingress_rule(
    root: &Path,
    rule_id: Option<&str>,
    name: &str,
    pattern: &str,
    is_regex: bool,
    action: &str,
    enabled: bool,
) -> Result<IngressRule, String> {
    if name.trim().is_empty() || pattern.trim().is_empty() {
        return Err("规则名称与匹配模式不能为空".to_string());
    }
    if action != "block" && action != "redact" {
        return Err("action 仅支持 'block' 或 'redact'".to_string());
    }
    if is_regex {
        regex::Regex::new(pattern).map_err(|e| format!("正则表达式语法无效: {e}"))?;
    }

    let conn = open_db(root)?;
    let id = rule_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO ingress_rules (rule_id, name, pattern, is_regex, action, enabled, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(rule_id) DO UPDATE SET
           name = excluded.name,
           pattern = excluded.pattern,
           is_regex = excluded.is_regex,
           action = excluded.action,
           enabled = excluded.enabled",
        params![
            id,
            name.trim(),
            pattern.trim(),
            if is_regex { 1 } else { 0 },
            action,
            if enabled { 1 } else { 0 },
            now
        ],
    )
    .map_err(|e| format!("保存入口隐私规则失败: {e}"))?;

    list_ingress_rules(root)?
        .into_iter()
        .find(|r| r.rule_id == id)
        .ok_or_else(|| "规则保存后读取失败".to_string())
}

pub fn delete_ingress_rule(root: &Path, rule_id: &str) -> Result<bool, String> {
    let conn = open_db(root)?;
    let n = conn
        .execute("DELETE FROM ingress_rules WHERE rule_id = ?1", params![rule_id])
        .map_err(|e| format!("删除入口规则失败: {e}"))?;
    Ok(n > 0)
}
