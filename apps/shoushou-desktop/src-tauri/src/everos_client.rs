//! Loopback HTTP proxy client to the local EverOS FastAPI server.
//!
//! All requests originate from Rust (`reqwest`) with no browser `Origin`
//! header, staying inside EverOS's loopback threat model without exposing CORS
//! to arbitrary websites. Also implements local Markdown keyword fallback for
//! Knowledge search when `capabilities.rerank == false` (avoiding HTTP 422).

use crate::config_mgr::MemoryScopeConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::Duration;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HealthCapabilities {
    pub embed: bool,
    pub rerank: bool,
    pub multimodal_llm: bool,
    pub parser: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EverosHealthResponse {
    pub status: String,
    pub version: String,
    pub pid: u32,
    pub capabilities: HealthCapabilities,
    #[serde(default)]
    pub disabled_features: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedMemoryHit {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub snippet: String,
    pub score: f64,
    pub source: Option<String>,
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedKnowledgeHit {
    pub topic_id: String,
    pub doc_id: String,
    pub doc_title: String,
    pub category_id: String,
    pub topic_name: String,
    pub snippet: String,
    pub score: f64,
    pub degraded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedSearchResponse {
    pub query: String,
    pub took_ms: u64,
    pub memory_hits: Vec<UnifiedMemoryHit>,
    pub knowledge_hits: Vec<UnifiedKnowledgeHit>,
    pub knowledge_degraded: bool,
    pub knowledge_degraded_reason: Option<String>,
    pub memory_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewCounts {
    pub knowledge_categories: usize,
    pub knowledge_documents: usize,
    pub local_markdown_files: usize,
}

pub struct EverosClient {
    http: reqwest::Client,
}

impl EverosClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    pub async fn health(&self, port: u16) -> Result<EverosHealthResponse, String> {
        let url = format!("http://127.0.0.1:{port}/health");
        let resp = self
            .http
            .get(&url)
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map_err(|e| format!("无法连接 EverOS ({url}): {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("EverOS /health 返回 HTTP {}", resp.status()));
        }
        resp.json::<EverosHealthResponse>()
            .await
            .map_err(|e| format!("解析 /health 失败: {e}"))
    }

    pub async fn quiesce(&self, port: u16) -> Result<(), String> {
        let url = format!("http://127.0.0.1:{port}/api/v2/cascade/quiesce");
        let _ = self
            .http
            .post(&url)
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| format!("cascade quiesce 请求失败: {e}"))?;
        Ok(())
    }

    pub async fn trigger_ome(
        &self,
        port: u16,
        strategy: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let url = format!("http://127.0.0.1:{port}/api/v2/ome/trigger");
        let name = strategy.unwrap_or("reflect_episodes");
        let body = build_ome_trigger_payload(name, true, 120.0);
        let resp = self
            .http
            .post(&url)
            .timeout(Duration::from_secs(130))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("触发 OME 失败: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("OME 触发返回 HTTP {status}: {txt}"));
        }
        resp.json::<serde_json::Value>()
            .await
            .map_err(|e| format!("解析 OME 响应失败: {e}"))
    }

    pub async fn add_and_flush_memory(
        &self,
        port: u16,
        scope: &MemoryScopeConfig,
        session_id: &str,
        content: &str,
    ) -> Result<(), String> {
        let turns = vec![("user".to_string(), content.to_string())];
        self.add_and_flush_turns(port, scope, session_id, &turns, false)
            .await
    }

    /// Persist structured `(role, content)` turns via `/api/v2/memory/add` and
    /// trigger `/api/v2/memory/flush`.
    ///
    /// When `async_queue` is true (used for batch Codex / Obsidian imports),
    /// sends `async_mode: true, defer_extraction: true` so EverOS queues the
    /// batch durably (HTTP 202) and runs extraction in its background worker
    /// without blocking or timing out the desktop UI.
    pub async fn add_and_flush_turns(
        &self,
        port: u16,
        scope: &MemoryScopeConfig,
        session_id: &str,
        turns: &[(String, String)],
        async_queue: bool,
    ) -> Result<(), String> {
        if turns.is_empty() {
            return Ok(());
        }
        let base_ms = chrono::Utc::now().timestamp_millis();
        let messages: Vec<serde_json::Value> = turns
            .iter()
            .enumerate()
            .filter(|(_, (_, text))| !text.trim().is_empty())
            .map(|(i, (role, text))| {
                let norm_role = if role == "assistant" { "assistant" } else { "user" };
                let sender_id = if norm_role == "assistant" {
                    "assistant"
                } else {
                    scope.user_id.as_str()
                };
                serde_json::json!({
                    "sender_id": sender_id,
                    "role": norm_role,
                    "timestamp": base_ms + (i as i64) * 1000,
                    "content": text,
                })
            })
            .collect();

        if messages.is_empty() {
            return Ok(());
        }

        let add_url = format!("http://127.0.0.1:{port}/api/v2/memory/add");
        let add_payload = serde_json::json!({
            "session_id": session_id,
            "app_id": scope.app_id,
            "project_id": scope.project_id,
            "messages": messages,
            "defer_extraction": true,
            "async_mode": async_queue,
        });

        let resp = self
            .http
            .post(&add_url)
            .timeout(Duration::from_secs(60))
            .json(&add_payload)
            .send()
            .await
            .map_err(|e| format!("写入记忆失败: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("POST /memory/add 返回 HTTP {status}: {txt}"));
        }

        let flush_url = format!("http://127.0.0.1:{port}/api/v2/memory/flush");
        let flush_payload = serde_json::json!({
            "session_id": session_id,
            "app_id": scope.app_id,
            "project_id": scope.project_id,
        });
        let f_resp = self
            .http
            .post(&flush_url)
            .timeout(Duration::from_secs(120))
            .json(&flush_payload)
            .send()
            .await
            .map_err(|e| format!("Flush 记忆抽取失败: {e}"))?;
        if !f_resp.status().is_success() {
            let status = f_resp.status();
            let txt = f_resp.text().await.unwrap_or_default();
            return Err(format!("POST /memory/flush 返回 HTTP {status}: {txt}"));
        }
        Ok(())
    }

    pub async fn overview_counts(&self, port: Option<u16>, root: &Path, scope: &MemoryScopeConfig) -> OverviewCounts {
        let local_markdown_files = count_markdown_files(root);
        let mut knowledge_categories = 0;
        let mut knowledge_documents = 0;

        if let Some(p) = port {
            let cat_url = format!(
                "http://127.0.0.1:{p}/api/v2/knowledge/categories?app_id={}&project_id={}",
                scope.app_id, scope.project_id
            );
            if let Ok(resp) = self.http.get(&cat_url).timeout(Duration::from_secs(3)).send().await {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = val.pointer("/data/categories").and_then(|v| v.as_array()) {
                        knowledge_categories = arr.len();
                        knowledge_documents = arr
                            .iter()
                            .filter_map(|c| c.get("document_count").and_then(|n| n.as_u64()))
                            .sum::<u64>() as usize;
                    }
                }
            }
        }

        OverviewCounts {
            knowledge_categories,
            knowledge_documents,
            local_markdown_files,
        }
    }

    /// Parallel unified search across Memory + Knowledge, automatically
    /// falling back to local Markdown keyword search when `rerank == false`.
    pub async fn unified_search(
        &self,
        port: u16,
        everos_root: &Path,
        scope: &MemoryScopeConfig,
        query: &str,
        top_k: usize,
        caps: &HealthCapabilities,
    ) -> UnifiedSearchResponse {
        let started = std::time::Instant::now();
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return UnifiedSearchResponse {
                query: String::new(),
                took_ms: 0,
                memory_hits: vec![],
                knowledge_hits: vec![],
                knowledge_degraded: !(caps.embed && caps.rerank),
                knowledge_degraded_reason: None,
                memory_error: None,
            };
        }

        let memory_method = if caps.embed { "hybrid" } else { "keyword" };
        let mem_fut = self.search_memory(port, scope, trimmed, memory_method, top_k);

        let can_use_knowledge_api = caps.embed && caps.rerank;
        let (mem_res, (know_hits, know_degraded, know_reason)) = if can_use_knowledge_api {
            let know_fut = self.search_knowledge_api(port, scope, trimmed, top_k);
            let (m, k) = tokio::join!(mem_fut, know_fut);
            match k {
                Ok(hits) => (m, (hits, false, None)),
                Err(err) => {
                    let fallback = local_knowledge_keyword_search(everos_root, scope, trimmed, top_k);
                    (
                        m,
                        (
                            fallback,
                            true,
                            Some(format!("知识库 API 暂不可用，已降级为本地关键词检索（{err}）")),
                        ),
                    )
                }
            }
        } else {
            let m = mem_fut.await;
            let fallback = local_knowledge_keyword_search(everos_root, scope, trimmed, top_k);
            let reason = if !caps.rerank {
                "当前未启用本地 Rerank，已按设计规范自动降级为本地 Markdown 关键词检索"
            } else {
                "当前未启用 Embedding，已自动降级为本地 Markdown 关键词检索"
            };
            (m, (fallback, true, Some(reason.to_string())))
        };

        let (memory_hits, memory_error) = match mem_res {
            Ok(h) => (h, None),
            Err(e) => (vec![], Some(e)),
        };

        UnifiedSearchResponse {
            query: trimmed.to_string(),
            took_ms: started.elapsed().as_millis() as u64,
            memory_hits,
            knowledge_hits: know_hits,
            knowledge_degraded: know_degraded,
            knowledge_degraded_reason: know_reason,
            memory_error,
        }
    }

    pub async fn search_memory(
        &self,
        port: u16,
        scope: &MemoryScopeConfig,
        query: &str,
        method: &str,
        top_k: usize,
    ) -> Result<Vec<UnifiedMemoryHit>, String> {
        let url = format!("http://127.0.0.1:{port}/api/v2/memory/search");
        let payload = serde_json::json!({
            "user_id": scope.user_id,
            "app_id": scope.app_id,
            "project_id": scope.project_id,
            "query": query,
            "method": method,
            "top_k": top_k
        });

        let resp = self
            .http
            .post(&url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("记忆搜索请求失败: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("HTTP {status}: {txt}"));
        }

        let val: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("解析记忆搜索响应失败: {e}"))?;

        let mut hits = Vec::new();
        let data = val.get("data").unwrap_or(&val);

        // Extract episodes / memories / profiles across EverOS response shapes
        for array_key in ["memories", "episodes", "results", "hits"] {
            if let Some(arr) = data.get(array_key).and_then(|v| v.as_array()) {
                for (idx, item) in arr.iter().enumerate() {
                    let id = item
                        .get("id")
                        .or_else(|| item.get("entry_id"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("{array_key}-{idx}"));
                    let kind = item
                        .get("memory_type")
                        .or_else(|| item.get("type"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("episodic")
                        .to_string();
                    let title = item
                        .get("subject")
                        .or_else(|| item.get("summary"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("记忆片段")
                        .to_string();
                    let snippet = item
                        .get("episode")
                        .or_else(|| item.get("content"))
                        .or_else(|| item.get("summary"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .chars()
                        .take(220)
                        .collect::<String>();
                    let score = item
                        .get("score")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let source = item
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let timestamp = item
                        .get("timestamp")
                        .map(|v| v.to_string());

                    hits.push(UnifiedMemoryHit {
                        id,
                        kind,
                        title,
                        snippet,
                        score,
                        source,
                        timestamp,
                    });
                }
            }
        }

        Ok(hits)
    }

    async fn search_knowledge_api(
        &self,
        port: u16,
        scope: &MemoryScopeConfig,
        query: &str,
        top_k: usize,
    ) -> Result<Vec<UnifiedKnowledgeHit>, String> {
        let url = format!("http://127.0.0.1:{port}/api/v2/knowledge/search");
        let payload = serde_json::json!({
            "query": query,
            "method": "hybrid",
            "top_k": top_k,
            "app_id": scope.app_id,
            "project_id": scope.project_id
        });
        let resp = self
            .http
            .post(&url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("知识库搜索请求失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }
        let val: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("解析知识库搜索失败: {e}"))?;

        let hits = val
            .pointer("/data/hits")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|h| UnifiedKnowledgeHit {
                        topic_id: h.get("topic_id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        doc_id: h.pointer("/document/doc_id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        doc_title: h.pointer("/document/title").and_then(|v| v.as_str()).unwrap_or("未命名文档").to_string(),
                        category_id: h.get("category_id").and_then(|v| v.as_str()).unwrap_or("Others").to_string(),
                        topic_name: h.get("topic_name").and_then(|v| v.as_str()).unwrap_or("章节").to_string(),
                        snippet: h
                            .get("summary")
                            .or_else(|| h.get("content"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .chars()
                            .take(220)
                            .collect(),
                        score: h.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        degraded: false,
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(hits)
    }
}

fn count_markdown_files(root: &Path) -> usize {
    if !root.is_dir() {
        return 0;
    }
    WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(name.as_ref(), ".index" | ".tmp" | ".git" | ".shoushou" | "_original")
        })
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|ext| ext == "md"))
        .count()
}

/// Local Markdown keyword search fallback for Knowledge Base when EverOS's
/// `/api/v2/knowledge/search` is gated (e.g. `rerank == false`).
pub fn local_knowledge_keyword_search(
    everos_root: &Path,
    scope: &MemoryScopeConfig,
    query: &str,
    top_k: usize,
) -> Vec<UnifiedKnowledgeHit> {
    let (app_dir, proj_dir) = scope.disk_segments();
    let knowledge_dir = everos_root.join(app_dir).join(proj_dir).join("knowledge");
    if !knowledge_dir.is_dir() {
        return Vec::new();
    }

    let terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    for entry in WalkDir::new(&knowledge_dir)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !name.starts_with('_') && name != ".taxonomy.md"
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
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        let lower = content.to_lowercase();
        let score: usize = terms.iter().map(|t| lower.matches(t.as_str()).count()).sum();
        if score == 0 {
            continue;
        }

        let rel = path.strip_prefix(&knowledge_dir).unwrap_or(path);
        let mut comps = rel.components();
        let category_id = comps
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .unwrap_or_else(|| "Others".to_string());
        let doc_folder = comps
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .unwrap_or_else(|| "Document".to_string());
        let topic_name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "index".to_string());

        let body_start = content
            .strip_prefix("---\n")
            .and_then(|rest| rest.find("\n---\n").map(|pos| pos + 9))
            .unwrap_or(0);
        let body = content.get(body_start..).unwrap_or(&content).trim();
        let snippet: String = body.chars().take(200).collect();

        matches.push(UnifiedKnowledgeHit {
            topic_id: rel.to_string_lossy().to_string(),
            doc_id: doc_folder.clone(),
            doc_title: doc_folder.replace('_', " "),
            category_id,
            topic_name: topic_name.replace('_', " "),
            snippet,
            score: score as f64,
            degraded: true,
        });
    }

    matches.sort_by(|a, b| b.score.total_cmp(&a.score));
    matches.truncate(top_k);
    matches
}

pub fn build_ome_trigger_payload(name: &str, force: bool, timeout: f64) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "force": force,
        "timeout": timeout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn ome_trigger_payload_matches_everos_trigger_request_schema() {
        let payload = build_ome_trigger_payload("reflect_episodes", true, 120.0);
        assert_eq!(payload["name"], "reflect_episodes");
        assert_eq!(payload["force"], true);
        assert_eq!(payload["timeout"], 120.0);
        assert!(payload.get("strategy").is_none());
    }

    #[test]
    fn degraded_local_knowledge_search_finds_matching_topics_and_skips_original() {
        let tmp = TempDir::new().unwrap();
        let scope = MemoryScopeConfig::default();
        let doc_dir = tmp
            .path()
            .join("personal/global/knowledge/Technology/Arch_d_123456789abc");
        fs::create_dir_all(doc_dir.join("_original")).unwrap();
        fs::write(
            doc_dir.join("1_DeepSeek_Strategy.md"),
            "---\ntype: knowledge_topic\n---\nDeepSeek API paired with local Ollama embeddings.",
        )
        .unwrap();
        fs::write(
            doc_dir.join("_original/raw.md"),
            "DeepSeek secret inside _original should be ignored.",
        )
        .unwrap();

        let hits = local_knowledge_keyword_search(tmp.path(), &scope, "DeepSeek Ollama", 5);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].degraded);
        assert_eq!(hits[0].category_id, "Technology");
        assert!(hits[0].snippet.contains("DeepSeek API"));
    }
}
