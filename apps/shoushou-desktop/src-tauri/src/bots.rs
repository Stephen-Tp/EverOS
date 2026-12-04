//! Multi-Bot Persona & Isolated Knowledge Space manager.
//!
//! Aligns EverMe's multi-role concept with EverOS's native orthogonal scopes:
//! - All Bots can share the user's core personal memory (`personal/global`),
//!   while each Bot owns an isolated Knowledge Space (`project_id = bot_<slug>`)
//!   and dedicated Agent Skills/Cases track (`agent_id = bot_<slug>`).

use crate::governance::db::open_db;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotProfile {
    pub bot_id: String,
    pub name: String,
    pub avatar: String,
    pub tagline: String,
    pub persona_prompt: String,
    pub knowledge_project_id: String,
    pub agent_id: String,
    pub share_global_memory: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertBotRequest {
    pub bot_id: Option<String>,
    pub name: String,
    pub avatar: Option<String>,
    pub tagline: Option<String>,
    pub persona_prompt: Option<String>,
    pub share_global_memory: Option<bool>,
}

/// Ensure default starter Bots exist once on first load.
pub fn ensure_default_bots(root: &Path) -> Result<(), String> {
    let conn = open_db(root)?;
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM bot_profiles", [], |r| r.get(0))
        .unwrap_or(0);
    if count > 0 {
        return Ok(());
    }

    let now = Utc::now().to_rfc3339();
    let defaults = [
        (
            "bot_general",
            "通用记忆助手",
            "🧠",
            "共享个人全局记忆与通用知识库",
            "你是用户的个人长期记忆助手，熟悉用户的项目背景、偏好与历史决策，回答务实简洁。",
            "global",
            "default",
        ),
        (
            "bot_frontend",
            "前端专家 Bot",
            "🎨",
            "专属前端工程、React/TS、CSS 与性能优化知识库",
            "你是一位资深前端架构师，精通 React、TypeScript、CSS 设计系统与桌面端 WebView 性能调优，优先引用本空间沉淀的前端知识文档作答。",
            "bot_frontend",
            "bot_frontend",
        ),
    ];

    for (id, name, avatar, tagline, prompt, proj_id, agent_id) in defaults {
        conn.execute(
            "INSERT INTO bot_profiles
             (bot_id, name, avatar, tagline, persona_prompt, knowledge_project_id, agent_id, share_global_memory, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
            params![id, name, avatar, tagline, prompt, proj_id, agent_id, now],
        )
        .map_err(|e| format!("初始化默认 Bot 失败: {e}"))?;
    }
    Ok(())
}

pub fn list_bots(root: &Path) -> Result<Vec<BotProfile>, String> {
    ensure_default_bots(root)?;
    let conn = open_db(root)?;
    let mut stmt = conn
        .prepare(
            "SELECT bot_id, name, avatar, tagline, persona_prompt, knowledge_project_id,
                    agent_id, share_global_memory, created_at
             FROM bot_profiles ORDER BY CASE WHEN bot_id = 'bot_general' THEN 0 ELSE 1 END, created_at ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(BotProfile {
                bot_id: r.get(0)?,
                name: r.get(1)?,
                avatar: r.get(2)?,
                tagline: r.get(3)?,
                persona_prompt: r.get(4)?,
                knowledge_project_id: r.get(5)?,
                agent_id: r.get(6)?,
                share_global_memory: r.get::<_, i64>(7)? != 0,
                created_at: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

pub fn get_bot(root: &Path, bot_id: &str) -> Result<Option<BotProfile>, String> {
    Ok(list_bots(root)?.into_iter().find(|b| b.bot_id == bot_id))
}

fn sanitize_slug(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        format!(
            "custom_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..6]
        )
    } else {
        trimmed
    }
}

pub fn upsert_bot(root: &Path, req: &UpsertBotRequest) -> Result<BotProfile, String> {
    ensure_default_bots(root)?;
    let name = req.name.trim();
    if name.is_empty() {
        return Err("Bot 名称不能为空".to_string());
    }

    let existing = req
        .bot_id
        .as_deref()
        .and_then(|id| get_bot(root, id).ok().flatten());

    let (bot_id, project_id, agent_id, created_at) = if let Some(prev) = existing {
        (
            prev.bot_id,
            prev.knowledge_project_id,
            prev.agent_id,
            prev.created_at,
        )
    } else {
        let slug = sanitize_slug(name);
        let id = format!("bot_{slug}");
        (id.clone(), id.clone(), id, Utc::now().to_rfc3339())
    };

    let avatar = req
        .avatar
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("🤖");
    let tagline = req.tagline.as_deref().unwrap_or("").trim();
    let persona_prompt = req.persona_prompt.as_deref().unwrap_or("").trim();
    let share_global = req.share_global_memory.unwrap_or(true);

    let conn = open_db(root)?;
    conn.execute(
        "INSERT INTO bot_profiles
         (bot_id, name, avatar, tagline, persona_prompt, knowledge_project_id, agent_id, share_global_memory, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(bot_id) DO UPDATE SET
           name = excluded.name,
           avatar = excluded.avatar,
           tagline = excluded.tagline,
           persona_prompt = excluded.persona_prompt,
           share_global_memory = excluded.share_global_memory",
        params![
            bot_id,
            name,
            avatar,
            tagline,
            persona_prompt,
            project_id,
            agent_id,
            if share_global { 1 } else { 0 },
            created_at
        ],
    )
    .map_err(|e| format!("保存 Bot 配置失败: {e}"))?;

    get_bot(root, &bot_id)?.ok_or_else(|| "Bot 保存后读取失败".to_string())
}

pub fn delete_bot(root: &Path, bot_id: &str) -> Result<bool, String> {
    if bot_id == "bot_general" {
        return Err("默认「通用记忆助手」不可删除".to_string());
    }
    let conn = open_db(root)?;
    let n = conn
        .execute("DELETE FROM bot_profiles WHERE bot_id = ?1", params![bot_id])
        .map_err(|e| format!("删除 Bot 失败: {e}"))?;
    Ok(n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn seeds_starter_bots_and_isolates_custom_bot_spaces() {
        let tmp = TempDir::new().unwrap();
        let bots = list_bots(tmp.path()).unwrap();
        assert_eq!(bots.len(), 2);
        assert_eq!(bots[0].bot_id, "bot_general");
        assert_eq!(bots[1].bot_id, "bot_frontend");
        assert_eq!(bots[1].knowledge_project_id, "bot_frontend");

        let custom = upsert_bot(
            tmp.path(),
            &UpsertBotRequest {
                bot_id: None,
                name: "Rust 架构师".into(),
                avatar: Some("🦀".into()),
                tagline: Some("系统设计与并发优化".into()),
                persona_prompt: Some("专注 Rust 与 Tauri 架构".into()),
                share_global_memory: Some(true),
            },
        )
        .unwrap();
        assert!(custom.knowledge_project_id.starts_with("bot_"));
        assert!(delete_bot(tmp.path(), "bot_general").is_err());
        assert!(delete_bot(tmp.path(), &custom.bot_id).unwrap());
    }
}
