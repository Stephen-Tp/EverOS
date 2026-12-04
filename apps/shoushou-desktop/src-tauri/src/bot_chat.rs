//! EverMe-style Multi-Bot Chat engine.
//!
//! Combines:
//! 1. The selected Bot's persona prompt (`bot_profiles`)
//! 2. Recalled snippets from the Bot's isolated Knowledge Space (`bot_<slug>`)
//! 3. Recalled Personal Memories (shared `global` profile/episodes + Bot-scoped memories)
//! 4. Direct OpenAI-compatible chat completion via DeepSeek API (Keychain key) or local Ollama
//! 5. Persistent conversation history + citation cards in `.shoushou/governance.db`
//! 6. Optional auto-remember back into EverOS Memory Hub

use crate::bots::get_bot;
use crate::config_mgr::{get_llm_api_key, DesktopConfig, MemoryScopeConfig};
use crate::everos_client::{EverosClient, HealthCapabilities};
use crate::governance::db::open_db;
use crate::knowledge_hub::search_bot_knowledge;
use crate::memory_hub::load_memory_hub_for_project;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatCitation {
    /// `"knowledge" | "memory" | "profile"`
    pub kind: String,
    pub title: String,
    pub snippet: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotChatMessage {
    pub message_id: String,
    pub bot_id: String,
    /// `"user" | "assistant"`
    pub role: String,
    pub content: String,
    pub citations: Vec<ChatCitation>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotChatReply {
    pub user_message: BotChatMessage,
    pub assistant_message: BotChatMessage,
    pub remembered: bool,
    pub knowledge_degraded: bool,
}

pub fn list_bot_chat_messages(
    root: &Path,
    bot_id: &str,
    limit: usize,
) -> Result<Vec<BotChatMessage>, String> {
    let conn = open_db(root)?;
    let mut stmt = conn
        .prepare(
            "SELECT message_id, bot_id, role, content, citations_json, created_at
             FROM bot_chat_messages
             WHERE bot_id = ?1
             ORDER BY created_at DESC
             LIMIT ?2",
        )
        .map_err(|e| format!("查询对话记录失败: {e}"))?;

    let rows = stmt
        .query_map(params![bot_id, limit as i64], |r| {
            let cit_raw: String = r.get(4)?;
            let citations: Vec<ChatCitation> =
                serde_json::from_str(&cit_raw).unwrap_or_default();
            Ok(BotChatMessage {
                message_id: r.get(0)?,
                bot_id: r.get(1)?,
                role: r.get(2)?,
                content: r.get(3)?,
                citations,
                created_at: r.get(5)?,
            })
        })
        .map_err(|e| format!("读取对话记录失败: {e}"))?;

    let mut msgs: Vec<BotChatMessage> = rows.filter_map(|r| r.ok()).collect();
    msgs.reverse();
    Ok(msgs)
}

pub fn clear_bot_chat_messages(root: &Path, bot_id: &str) -> Result<usize, String> {
    let conn = open_db(root)?;
    let n = conn
        .execute("DELETE FROM bot_chat_messages WHERE bot_id = ?1", params![bot_id])
        .map_err(|e| format!("清空对话失败: {e}"))?;
    Ok(n)
}

fn insert_chat_message(root: &Path, msg: &BotChatMessage) -> Result<(), String> {
    let conn = open_db(root)?;
    let cit_json = serde_json::to_string(&msg.citations).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO bot_chat_messages (message_id, bot_id, role, content, citations_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            msg.message_id,
            msg.bot_id,
            msg.role,
            msg.content,
            cit_json,
            msg.created_at
        ],
    )
    .map_err(|e| format!("保存对话消息失败: {e}"))?;
    Ok(())
}

/// Build the system prompt with Bot persona + recalled Knowledge + recalled Personal Memories.
fn build_system_prompt(
    bot_name: &str,
    persona_prompt: &str,
    citations: &[ChatCitation],
) -> String {
    let mut parts = Vec::new();
    parts.push(format!(
        "你是「{bot_name}」，运行在用户本地个人记忆中枢「兽兽Ever」中的专属 AI 分身。"
    ));
    if !persona_prompt.trim().is_empty() {
        parts.push(format!("【你的性格与专业定位】\n{}", persona_prompt.trim()));
    }

    let profiles: Vec<&ChatCitation> = citations.iter().filter(|c| c.kind == "profile").collect();
    let memories: Vec<&ChatCitation> = citations.iter().filter(|c| c.kind == "memory").collect();
    let docs: Vec<&ChatCitation> = citations.iter().filter(|c| c.kind == "knowledge").collect();

    if !profiles.is_empty() {
        let block = profiles
            .iter()
            .map(|c| format!("- [{}] {}", c.title, c.snippet))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(format!("【关于用户的核心画像】\n{block}"));
    }

    if !memories.is_empty() {
        let block = memories
            .iter()
            .map(|c| format!("- [{}] {}", c.title, c.snippet))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(format!("【召回的相关历史记忆】\n{block}"));
    }

    if !docs.is_empty() {
        let block = docs
            .iter()
            .map(|c| format!("- 《{}》({}):\n  {}", c.title, c.source, c.snippet))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(format!("【当前 Bot 专属知识库参考资料】\n{block}"));
    }

    parts.push(
        "请优先基于上述用户的个人记忆与专属知识库资料作答，保持自然、准确、贴合人设；\
         如果知识库中有明确规范或文档结论，请在回答中自然引用；若资料未覆盖，请诚实说明并结合你的专业能力补充。"
            .to_string(),
    );

    parts.join("\n\n")
}

/// Send a user message to a Bot, perform live Knowledge + Memory RAG, call DeepSeek / Ollama,
/// persist history, and optionally queue the turn back into EverOS Memory Hub.
pub async fn send_bot_chat_message(
    root: &Path,
    cfg: &DesktopConfig,
    client: &EverosClient,
    port: Option<u16>,
    caps: &HealthCapabilities,
    bot_id: &str,
    user_text: &str,
    auto_remember: bool,
) -> Result<BotChatReply, String> {
    let trimmed = user_text.trim();
    if trimmed.is_empty() {
        return Err("消息内容不能为空".to_string());
    }

    let bot = get_bot(root, bot_id)?
        .ok_or_else(|| format!("未找到 Bot: {bot_id}"))?;

    let mut citations: Vec<ChatCitation> = Vec::new();

    // 1. Search Bot's isolated Knowledge Space
    let (kb_hits, knowledge_degraded) = search_bot_knowledge(
        root,
        &cfg.memory_scope.app_id,
        &bot.knowledge_project_id,
        trimmed,
        5,
        port,
        caps,
    )
    .await;
    for h in kb_hits.into_iter().take(4) {
        citations.push(ChatCitation {
            kind: "knowledge".to_string(),
            title: format!("{} · {}", h.doc_title, h.topic_name),
            snippet: h.snippet.chars().take(320).collect(),
            source: format!("{}/{}", bot.knowledge_project_id, h.category_id),
        });
    }

    // 2. Recall Personal Profile & Memories (shared global + Bot-scoped space)
    let mut mem_projects = vec![bot.knowledge_project_id.clone()];
    if bot.share_global_memory && !mem_projects.contains(&cfg.memory_scope.project_id) {
        mem_projects.push(cfg.memory_scope.project_id.clone());
    }

    // Load core profile snippet from disk (instant, works even if EverOS is offline)
    for proj in &mem_projects {
        let scope = MemoryScopeConfig {
            app_id: cfg.memory_scope.app_id.clone(),
            project_id: proj.clone(),
            user_id: cfg.memory_scope.user_id.clone(),
        };
        if let Ok(snap) = load_memory_hub_for_project(root, &scope, Some(proj)) {
            if let Some(prof) = snap.items.iter().find(|i| i.category == "profile") {
                if !citations.iter().any(|c| c.kind == "profile" && c.source == prof.rel_path) {
                    citations.push(ChatCitation {
                        kind: "profile".to_string(),
                        title: prof.title.clone(),
                        snippet: prof.summary.chars().take(280).collect(),
                        source: prof.rel_path.clone(),
                    });
                }
            }
            // If EverOS HTTP is offline, do lightweight local episode keyword match
            if port.is_none() {
                let q_low = trimmed.to_lowercase();
                for ep in snap
                    .items
                    .iter()
                    .filter(|i| i.category == "episodic" || i.category == "behaviors")
                {
                    if ep.title.to_lowercase().contains(&q_low)
                        || ep.content.to_lowercase().contains(&q_low)
                    {
                        citations.push(ChatCitation {
                            kind: "memory".to_string(),
                            title: ep.title.clone(),
                            snippet: ep.summary.chars().take(260).collect(),
                            source: format!("{proj} · {}", ep.traceability.channel),
                        });
                        if citations.iter().filter(|c| c.kind == "memory").count() >= 4 {
                            break;
                        }
                    }
                }
            }
        }
    }

    // Online EverOS hybrid memory search across Bot space + global
    if let Some(p) = port {
        let method = if caps.embed { "hybrid" } else { "keyword" };
        for proj in &mem_projects {
            let scope = MemoryScopeConfig {
                app_id: cfg.memory_scope.app_id.clone(),
                project_id: proj.clone(),
                user_id: cfg.memory_scope.user_id.clone(),
            };
            if let Ok(hits) = client.search_memory(p, &scope, trimmed, method, 4).await {
                for h in hits.into_iter().take(3) {
                    if !citations.iter().any(|c| c.title == h.title && c.kind == "memory") {
                        citations.push(ChatCitation {
                            kind: "memory".to_string(),
                            title: h.title,
                            snippet: h.snippet.chars().take(280).collect(),
                            source: format!("{proj} · {}", h.source.unwrap_or(h.kind)),
                        });
                    }
                }
            }
        }
    }

    // 3. Load recent chat history for context (last 10 messages)
    let history = list_bot_chat_messages(root, &bot.bot_id, 10).unwrap_or_default();
    let system_prompt = build_system_prompt(&bot.name, &bot.persona_prompt, &citations);

    let mut api_messages: Vec<serde_json::Value> = vec![serde_json::json!({
        "role": "system",
        "content": system_prompt
    })];
    for m in history {
        api_messages.push(serde_json::json!({
            "role": m.role,
            "content": m.content
        }));
    }
    api_messages.push(serde_json::json!({
        "role": "user",
        "content": trimmed
    }));

    // 4. Call configured LLM endpoint (DeepSeek API via Keychain or local Ollama)
    let api_key = if cfg.models.llm_uses_local_endpoint {
        "ollama".to_string()
    } else {
        get_llm_api_key().ok_or_else(|| {
            "尚未配置 DeepSeek API Key，请先在「设置与模型」页面填入并保存后再与 Bot 对话。"
                .to_string()
        })?
    };

    let base = cfg.models.llm_base_url.trim_end_matches('/');
    let url = format!("{base}/chat/completions");
    let body = serde_json::json!({
        "model": cfg.models.llm_model,
        "messages": api_messages,
        "temperature": 0.6
    });

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs((cfg.models.llm_timeout_seconds as u64).max(60)))
        .build()
        .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;

    let resp = http
        .post(&url)
        .bearer_auth(&api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("调用模型 {url} 失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        return Err(format!("模型接口返回 HTTP {status}: {txt}"));
    }

    let val: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("解析模型回复失败: {e}"))?;
    let reply_text = val
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("模型未返回有效回复内容：{val}"))?;

    // 5. Persist user & assistant messages
    let user_msg = BotChatMessage {
        message_id: Uuid::new_v4().to_string(),
        bot_id: bot.bot_id.clone(),
        role: "user".to_string(),
        content: trimmed.to_string(),
        citations: vec![],
        created_at: Utc::now().to_rfc3339(),
    };
    insert_chat_message(root, &user_msg)?;

    // Ensure strictly later timestamp for ordering
    let assistant_msg = BotChatMessage {
        message_id: Uuid::new_v4().to_string(),
        bot_id: bot.bot_id.clone(),
        role: "assistant".to_string(),
        content: reply_text.clone(),
        citations,
        created_at: (Utc::now() + chrono::Duration::milliseconds(10)).to_rfc3339(),
    };
    insert_chat_message(root, &assistant_msg)?;

    // 6. Optional auto-remember into EverOS Memory Hub (async queued, non-blocking)
    let mut remembered = false;
    if auto_remember {
        if let Some(p) = port {
            let mem_scope = MemoryScopeConfig {
                app_id: cfg.memory_scope.app_id.clone(),
                project_id: bot.knowledge_project_id.clone(),
                user_id: cfg.memory_scope.user_id.clone(),
            };
            let sid = format!("chat_{}_{}", bot.bot_id, Utc::now().format("%Y%m%d"));
            let turns = vec![
                ("user".to_string(), trimmed.to_string()),
                ("assistant".to_string(), reply_text),
            ];
            if client
                .add_and_flush_turns(p, &mem_scope, &sid, &turns, true)
                .await
                .is_ok()
            {
                remembered = true;
            }
        }
    }

    Ok(BotChatReply {
        user_message: user_msg,
        assistant_message: assistant_msg,
        remembered,
        knowledge_degraded,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn persists_and_clears_bot_chat_history() {
        let tmp = TempDir::new().unwrap();
        let m1 = BotChatMessage {
            message_id: "m1".into(),
            bot_id: "frontend".into(),
            role: "user".into(),
            content: "React 19 怎么管理状态？".into(),
            citations: vec![],
            created_at: "2026-12-04T10:00:00Z".into(),
        };
        let m2 = BotChatMessage {
            message_id: "m2".into(),
            bot_id: "frontend".into(),
            role: "assistant".into(),
            content: "建议区分服务端状态与本地 UI 状态。".into(),
            citations: vec![ChatCitation {
                kind: "knowledge".into(),
                title: "React 指南".into(),
                snippet: "使用 Query 管理服务端状态".into(),
                source: "bot_frontend/Frontend".into(),
            }],
            created_at: "2026-12-04T10:00:01Z".into(),
        };
        insert_chat_message(tmp.path(), &m1).unwrap();
        insert_chat_message(tmp.path(), &m2).unwrap();

        let listed = list_bot_chat_messages(tmp.path(), "frontend", 20).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[1].citations.len(), 1);

        let cleared = clear_bot_chat_messages(tmp.path(), "frontend").unwrap();
        assert_eq!(cleared, 2);
        assert!(list_bot_chat_messages(tmp.path(), "frontend", 20).unwrap().is_empty());
    }
}
