//! Bot-isolated Knowledge Base manager with dual-mode ingestion:
//! - Full EverOS mode (`embed && rerank == true`): uploads documents via
//!   `POST /api/v2/knowledge/documents` and searches via `/api/v2/knowledge/search`.
//! - Local direct-ingest compatibility mode (`rerank == false`): ingests local
//!   Markdown / text files directly into EverOS's exact on-disk Knowledge layout
//!   (`index.md` + `N_<topic>.md` + `_original/`), splits Markdown headings into
//!   L2 Topic pages, applies Ingress privacy filters, commits to Git, and serves
//!   fast local keyword search without triggering HTTP 422.

use crate::config_mgr::MemoryScopeConfig;
use crate::everos_client::{local_knowledge_keyword_search, HealthCapabilities, UnifiedKnowledgeHit};
use crate::governance::db::{list_ingress_rules, open_db};
use crate::governance::git_ops::commit_snapshot;
use crate::governance::privacy::apply_ingress_rules;
use crate::memory_hub::split_frontmatter;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxonomyCategory {
    pub id: String,
    pub description: String,
    pub document_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeDocumentSummary {
    pub doc_id: String,
    pub category_id: String,
    pub title: String,
    pub summary: String,
    pub topic_count: usize,
    pub source_name: Option<String>,
    pub source_path: Option<String>,
    pub rel_dir: String,
    pub ingest_mode: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeTopicItem {
    pub topic_id: String,
    pub topic_name: String,
    pub topic_path: String,
    pub depth: usize,
    pub summary: String,
    pub content: String,
    pub rel_path: String,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeDocumentDetail {
    pub doc: KnowledgeDocumentSummary,
    pub topics: Vec<KnowledgeTopicItem>,
    pub original_file_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeImportOutcome {
    pub imported: usize,
    pub skipped_unchanged: usize,
    pub blocked_by_privacy: usize,
    pub failed: Vec<String>,
    pub mode: String,
    pub commit_hash: Option<String>,
}

pub fn default_cn_taxonomy() -> Vec<TaxonomyCategory> {
    vec![
        TaxonomyCategory {
            id: "Frontend".into(),
            description: "前端开发：React、TypeScript、CSS、Vite、浏览器与桌面 WebView".into(),
            document_count: 0,
        },
        TaxonomyCategory {
            id: "Architecture".into(),
            description: "后端与系统架构：Rust、Python、数据库、分布式与工程规范".into(),
            document_count: 0,
        },
        TaxonomyCategory {
            id: "AI_Agents".into(),
            description: "AI、LLM、Agent、MCP、记忆系统与 Prompt 工程".into(),
            document_count: 0,
        },
        TaxonomyCategory {
            id: "PersonalProjects".into(),
            description: "个人项目文档、PRD、路线图与复盘".into(),
            document_count: 0,
        },
        TaxonomyCategory {
            id: "Notes".into(),
            description: "读书笔记、日常思考与方法论沉淀".into(),
            document_count: 0,
        },
        TaxonomyCategory {
            id: "Others".into(),
            description: "未归类资料与通用文档".into(),
            document_count: 0,
        },
    ]
}

pub fn bot_knowledge_dir(root: &Path, app_id: &str, bot_project_id: &str) -> PathBuf {
    let scope = MemoryScopeConfig {
        app_id: app_id.to_string(),
        project_id: bot_project_id.to_string(),
        user_id: String::new(),
    };
    let (app_dir, proj_dir) = scope.disk_segments();
    root.join(app_dir).join(proj_dir).join("knowledge")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn sanitize_fs_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if (ch == ' ' || ch == '.' || ch == '/') && !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "Document".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

/// Load `.taxonomy.md` for a Bot knowledge space, seeding Chinese developer preset if absent.
pub fn load_taxonomy(
    root: &Path,
    app_id: &str,
    bot_project_id: &str,
) -> Result<Vec<TaxonomyCategory>, String> {
    let kdir = bot_knowledge_dir(root, app_id, bot_project_id);
    let tax_path = kdir.join(".taxonomy.md");

    let mut categories = if let Ok(raw) = fs::read_to_string(&tax_path) {
        let (fm, _) = split_frontmatter(&raw);
        fm.as_ref()
            .and_then(|v| v.get("categories"))
            .and_then(|v| v.as_sequence())
            .map(|seq| {
                seq.iter()
                    .filter_map(|item| {
                        let id = item.get("id")?.as_str()?.to_string();
                        let description = item
                            .get("description")
                            .and_then(|d| d.as_str())
                            .unwrap_or("")
                            .to_string();
                        Some(TaxonomyCategory {
                            id,
                            description,
                            document_count: 0,
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(default_cn_taxonomy)
    } else {
        default_cn_taxonomy()
    };

    // Count documents per category from disk
    let docs = list_knowledge_documents(root, app_id, bot_project_id, None)?;
    for cat in &mut categories {
        cat.document_count = docs.iter().filter(|d| d.category_id == cat.id).count();
    }
    // Include any extra directories present on disk that aren't in taxonomy yet
    for d in &docs {
        if !categories.iter().any(|c| c.id == d.category_id) {
            categories.push(TaxonomyCategory {
                id: d.category_id.clone(),
                description: "已存在目录分类".into(),
                document_count: docs.iter().filter(|x| x.category_id == d.category_id).count(),
            });
        }
    }

    Ok(categories)
}

pub fn save_taxonomy(
    root: &Path,
    app_id: &str,
    bot_project_id: &str,
    categories: &[TaxonomyCategory],
) -> Result<Vec<TaxonomyCategory>, String> {
    let kdir = bot_knowledge_dir(root, app_id, bot_project_id);
    fs::create_dir_all(&kdir).map_err(|e| format!("创建 knowledge 目录失败: {e}"))?;

    let yaml_cats: Vec<serde_yaml::Value> = categories
        .iter()
        .filter(|c| !c.id.trim().is_empty())
        .map(|c| {
            let mut m = serde_yaml::Mapping::new();
            m.insert("id".into(), c.id.trim().into());
            m.insert("description".into(), c.description.trim().into());
            serde_yaml::Value::Mapping(m)
        })
        .collect();

    let mut root_map = serde_yaml::Mapping::new();
    root_map.insert("kind".into(), "knowledge_taxonomy".into());
    root_map.insert("categories".into(), serde_yaml::Value::Sequence(yaml_cats));

    let yaml = serde_yaml::to_string(&serde_yaml::Value::Mapping(root_map))
        .map_err(|e| format!("序列化 .taxonomy.md 失败: {e}"))?;
    fs::write(kdir.join(".taxonomy.md"), format!("---\n{yaml}---\n"))
        .map_err(|e| format!("写入 .taxonomy.md 失败: {e}"))?;
    let _ = commit_snapshot(
        root,
        &format!("feat(knowledge): update taxonomy for {bot_project_id}"),
    );
    load_taxonomy(root, app_id, bot_project_id)
}

/// List all Knowledge documents on disk inside a Bot's isolated space.
pub fn list_knowledge_documents(
    root: &Path,
    app_id: &str,
    bot_project_id: &str,
    category_filter: Option<&str>,
) -> Result<Vec<KnowledgeDocumentSummary>, String> {
    let kdir = bot_knowledge_dir(root, app_id, bot_project_id);
    if !kdir.is_dir() {
        return Ok(vec![]);
    }

    let mut docs = Vec::new();
    for entry in WalkDir::new(&kdir)
        .min_depth(2)
        .max_depth(3)
        .into_iter()
        .filter_entry(|e| !e.file_name().to_string_lossy().starts_with('_'))
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() || entry.file_name() != "index.md" {
            continue;
        }
        let doc_dir = entry.path().parent().unwrap_or(&kdir);
        let rel_to_kdir = doc_dir.strip_prefix(&kdir).unwrap_or(doc_dir);
        let category_id = rel_to_kdir
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .unwrap_or_else(|| "Others".to_string());

        if let Some(cf) = category_filter.filter(|s| !s.is_empty() && *s != "ALL") {
            if category_id != cf {
                continue;
            }
        }

        let Ok(raw) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let (fm, body) = split_frontmatter(&raw);

        let folder_name = doc_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Document".to_string());
        let doc_id = fm
            .as_ref()
            .and_then(|v| v.get("doc_id").or_else(|| v.get("id")))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| folder_name.clone());
        let title = fm
            .as_ref()
            .and_then(|v| v.get("title"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| folder_name.replace('_', " "));
        let source_name = fm
            .as_ref()
            .and_then(|v| v.get("source_name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let source_path = fm
            .as_ref()
            .and_then(|v| v.get("source_path"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let ingest_mode = fm
            .as_ref()
            .and_then(|v| v.get("ingest_mode"))
            .and_then(|v| v.as_str())
            .unwrap_or("everos_native")
            .to_string();
        let updated_at = fm
            .as_ref()
            .and_then(|v| v.get("updated_at"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let topic_count = fs::read_dir(doc_dir)
            .ok()
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        e.path().is_file() && name.ends_with(".md") && name != "index.md"
                    })
                    .count()
            })
            .unwrap_or(0);

        let rel_dir = doc_dir
            .strip_prefix(root)
            .unwrap_or(doc_dir)
            .to_string_lossy()
            .to_string();

        docs.push(KnowledgeDocumentSummary {
            doc_id,
            category_id,
            title,
            summary: body.trim().chars().take(180).collect(),
            topic_count,
            source_name,
            source_path,
            rel_dir,
            ingest_mode,
            updated_at,
        });
    }

    docs.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.title.cmp(&b.title)));
    Ok(docs)
}

/// Load a document's L2 Topic tree and content from its directory on disk.
pub fn get_knowledge_document_detail(
    root: &Path,
    rel_dir: &str,
) -> Result<KnowledgeDocumentDetail, String> {
    if rel_dir.contains("..") || Path::new(rel_dir).is_absolute() {
        return Err("非法文档路径".to_string());
    }
    let doc_dir = root.join(rel_dir);
    let index_path = doc_dir.join("index.md");
    let raw_index = fs::read_to_string(&index_path)
        .map_err(|e| format!("读取文档 index.md 失败: {e}"))?;
    let (fm, body) = split_frontmatter(&raw_index);

    let category_id = fm
        .as_ref()
        .and_then(|v| v.get("category_id"))
        .and_then(|v| v.as_str())
        .unwrap_or("Others")
        .to_string();
    let doc_id = fm
        .as_ref()
        .and_then(|v| v.get("doc_id").or_else(|| v.get("id")))
        .and_then(|v| v.as_str())
        .unwrap_or("doc")
        .to_string();
    let title = fm
        .as_ref()
        .and_then(|v| v.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("未命名文档")
        .to_string();

    let mut topic_files: Vec<PathBuf> = fs::read_dir(&doc_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|x| x == "md")
                && p.file_name().is_some_and(|n| n != "index.md")
        })
        .collect();
    topic_files.sort();

    let mut topics = Vec::new();
    for (idx, tp) in topic_files.iter().enumerate() {
        let Ok(raw_t) = fs::read_to_string(tp) else {
            continue;
        };
        let (tfm, tbody) = split_frontmatter(&raw_t);
        let tname = tfm
            .as_ref()
            .and_then(|v| v.get("topic_name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                tp.file_stem()
                    .map(|s| s.to_string_lossy().replace('_', " "))
                    .unwrap_or_else(|| format!("章节 {}", idx + 1))
            });
        let tid = tfm
            .as_ref()
            .and_then(|v| v.get("node_id").or_else(|| v.get("id")))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("{doc_id}_{}", idx + 1));
        let tpath = tfm
            .as_ref()
            .and_then(|v| v.get("topic_path"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("{title} > {tname}"));
        let depth = tfm
            .as_ref()
            .and_then(|v| v.get("depth"))
            .and_then(|v| v.as_u64())
            .unwrap_or(1) as usize;
        let tsum = tfm
            .as_ref()
            .and_then(|v| v.get("summary"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| tbody.trim().chars().take(120).collect());
        let labels = tfm
            .as_ref()
            .and_then(|v| v.get("content_labels"))
            .and_then(|v| v.as_sequence())
            .map(|seq| {
                seq.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        let rel_path = tp
            .strip_prefix(root)
            .unwrap_or(tp)
            .to_string_lossy()
            .to_string();

        topics.push(KnowledgeTopicItem {
            topic_id: tid,
            topic_name: tname,
            topic_path: tpath,
            depth,
            summary: tsum,
            content: raw_t,
            rel_path,
            labels,
        });
    }

    let original_file_path = fs::read_dir(doc_dir.join("_original"))
        .ok()
        .and_then(|mut rd| rd.next())
        .and_then(|e| e.ok())
        .map(|e| e.path().to_string_lossy().to_string());

    let doc = KnowledgeDocumentSummary {
        doc_id,
        category_id,
        title,
        summary: body.trim().to_string(),
        topic_count: topics.len(),
        source_name: fm
            .as_ref()
            .and_then(|v| v.get("source_name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        source_path: fm
            .as_ref()
            .and_then(|v| v.get("source_path"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        rel_dir: rel_dir.to_string(),
        ingest_mode: fm
            .as_ref()
            .and_then(|v| v.get("ingest_mode"))
            .and_then(|v| v.as_str())
            .unwrap_or("everos_native")
            .to_string(),
        updated_at: fm
            .as_ref()
            .and_then(|v| v.get("updated_at"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
    };

    Ok(KnowledgeDocumentDetail {
        doc,
        topics,
        original_file_path,
    })
}

/// Split a Markdown body into structured heading sections (`## ` / `### `) for
/// local direct-ingest Topic creation when Rerank is disabled.
fn split_markdown_sections(title: &str, body: &str) -> Vec<(String, usize, String)> {
    let mut sections: Vec<(String, usize, String)> = Vec::new();
    let mut cur_title = format!("{title} 概览");
    let mut cur_depth = 1usize;
    let mut cur_lines: Vec<&str> = Vec::new();

    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(h2) = trimmed.strip_prefix("## ") {
            if !cur_lines.is_empty() && cur_lines.iter().any(|l| !l.trim().is_empty()) {
                sections.push((cur_title, cur_depth, cur_lines.join("\n").trim().to_string()));
            }
            cur_title = h2.trim().to_string();
            cur_depth = 1;
            cur_lines = Vec::new();
        } else if let Some(h3) = trimmed.strip_prefix("### ") {
            if !cur_lines.is_empty() && cur_lines.iter().any(|l| !l.trim().is_empty()) {
                sections.push((cur_title, cur_depth, cur_lines.join("\n").trim().to_string()));
            }
            cur_title = h3.trim().to_string();
            cur_depth = 2;
            cur_lines = Vec::new();
        } else {
            cur_lines.push(line);
        }
    }

    if !cur_lines.is_empty() && cur_lines.iter().any(|l| !l.trim().is_empty()) {
        sections.push((cur_title, cur_depth, cur_lines.join("\n").trim().to_string()));
    }

    if sections.is_empty() {
        sections.push((title.to_string(), 1, body.trim().to_string()));
    }
    sections
}

/// Check `import_history` to see if `source_path` with `content_hash` was already imported.
pub fn is_already_imported(
    root: &Path,
    source_path: &str,
    target_kind: &str,
    target_scope: &str,
    content_hash: &str,
) -> bool {
    let Ok(conn) = open_db(root) else {
        return false;
    };
    let existing: Option<String> = conn
        .query_row(
            "SELECT content_hash FROM import_history
             WHERE source_path = ?1 AND target_kind = ?2 AND target_scope = ?3",
            params![source_path, target_kind, target_scope],
            |r| r.get(0),
        )
        .ok();
    existing.as_deref() == Some(content_hash)
}

pub fn record_import_history(
    root: &Path,
    source_path: &str,
    target_kind: &str,
    target_scope: &str,
    content_hash: &str,
    everos_id: Option<&str>,
) -> Result<(), String> {
    let conn = open_db(root)?;
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO import_history (source_path, target_kind, target_scope, content_hash, everos_id, imported_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(source_path, target_kind, target_scope) DO UPDATE SET
           content_hash = excluded.content_hash,
           everos_id = excluded.everos_id,
           imported_at = excluded.imported_at",
        params![source_path, target_kind, target_scope, content_hash, everos_id, now],
    )
    .map_err(|e| format!("记录导入游标失败: {e}"))?;
    Ok(())
}

/// Ingest a single local Markdown/text file directly into EverOS's on-disk
/// Knowledge layout (works cleanly even when `capabilities.rerank == false`).
pub fn ingest_local_markdown_to_knowledge(
    root: &Path,
    app_id: &str,
    bot_project_id: &str,
    category_id: &str,
    source_file: &Path,
) -> Result<Option<String>, String> {
    let raw_bytes = fs::read(source_file)
        .map_err(|e| format!("读取源文件 {} 失败: {e}", source_file.display()))?;
    let content_hash = sha256_hex(&raw_bytes);
    let source_str = source_file.to_string_lossy().to_string();
    let scope_key = format!("{app_id}/{bot_project_id}/knowledge");

    if is_already_imported(root, &source_str, "knowledge", &scope_key, &content_hash) {
        return Ok(None); // unchanged
    }

    let raw_text = String::from_utf8_lossy(&raw_bytes).to_string();
    let rules = list_ingress_rules(root)?;
    let filtered = apply_ingress_rules(&raw_text, &rules);
    if filtered.blocked {
        return Err(format!(
            "PRIVACY_BLOCKED:{}",
            filtered.blocked_by.unwrap_or_else(|| "规则".into())
        ));
    }

    let (src_fm, src_body) = split_frontmatter(&filtered.sanitized_text);
    let file_name = source_file
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "note.md".to_string());
    let fallback_title = source_file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Document".to_string());
    let title = src_fm
        .as_ref()
        .and_then(|v| v.get("title"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or(fallback_title);

    // Deterministic doc_id from source_path so re-importing an edited note updates in place!
    let path_hash = &sha256_hex(source_str.as_bytes())[..12];
    let doc_id = format!("d_{path_hash}");
    let safe_cat = if category_id.trim().is_empty() {
        "Others"
    } else {
        category_id.trim()
    };
    let doc_folder = format!("{}_{}", sanitize_fs_name(&title), doc_id);
    let doc_dir = bot_knowledge_dir(root, app_id, bot_project_id)
        .join(safe_cat)
        .join(doc_folder);

    if doc_dir.exists() {
        let _ = fs::remove_dir_all(&doc_dir);
    }
    fs::create_dir_all(doc_dir.join("_original"))
        .map_err(|e| format!("创建知识文档目录失败: {e}"))?;

    // Preserve sanitized original copy
    fs::write(doc_dir.join("_original").join(&file_name), &filtered.sanitized_text)
        .map_err(|e| format!("保存原始文档副本失败: {e}"))?;

    let summary: String = src_body
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(3)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect();
    let now = Utc::now().to_rfc3339();

    let mut idx_fm = serde_yaml::Mapping::new();
    idx_fm.insert("type".into(), "knowledge_document".into());
    idx_fm.insert("id".into(), doc_id.clone().into());
    idx_fm.insert("doc_id".into(), doc_id.clone().into());
    idx_fm.insert("category_id".into(), safe_cat.into());
    idx_fm.insert("title".into(), title.clone().into());
    idx_fm.insert("schema_version".into(), 1.into());
    idx_fm.insert("source_name".into(), file_name.into());
    idx_fm.insert("source_path".into(), source_str.clone().into());
    idx_fm.insert("source_type".into(), "file".into());
    idx_fm.insert("ingest_mode".into(), "local_direct".into());
    idx_fm.insert("updated_at".into(), now.into());
    let idx_yaml = serde_yaml::to_string(&serde_yaml::Value::Mapping(idx_fm))
        .map_err(|e| e.to_string())?;
    fs::write(
        doc_dir.join("index.md"),
        format!("---\n{idx_yaml}---\n{summary}\n"),
    )
    .map_err(|e| format!("写入 index.md 失败: {e}"))?;

    // Split into L2 Topic files
    let sections = split_markdown_sections(&title, &src_body);
    let src_tags: Vec<serde_yaml::Value> = src_fm
        .as_ref()
        .and_then(|v| v.get("tags"))
        .and_then(|v| v.as_sequence())
        .cloned()
        .unwrap_or_default();

    for (idx, (sec_title, depth, sec_body)) in sections.into_iter().enumerate() {
        let num = idx + 1;
        let node_id = format!("{doc_id}_{num}");
        let fname = format!("{num}_{}.md", sanitize_fs_name(&sec_title));
        let mut tfm = serde_yaml::Mapping::new();
        tfm.insert("type".into(), "knowledge_topic".into());
        tfm.insert("id".into(), node_id.clone().into());
        tfm.insert("node_id".into(), node_id.into());
        tfm.insert("doc_id".into(), doc_id.clone().into());
        tfm.insert("category_id".into(), safe_cat.into());
        tfm.insert("topic_index".into(), (num as i64).into());
        tfm.insert("topic_name".into(), sec_title.clone().into());
        tfm.insert("topic_path".into(), format!("{title} > {sec_title}").into());
        tfm.insert("summary".into(), sec_body.chars().take(160).collect::<String>().into());
        tfm.insert("depth".into(), (depth as i64).into());
        tfm.insert("parent_node_id".into(), format!("{doc_id}_0").into());
        tfm.insert("children_node_ids".into(), serde_yaml::Value::Sequence(vec![]));
        tfm.insert("content_labels".into(), serde_yaml::Value::Sequence(src_tags.clone()));
        tfm.insert("schema_version".into(), 1.into());
        let tyaml = serde_yaml::to_string(&serde_yaml::Value::Mapping(tfm))
            .map_err(|e| e.to_string())?;
        fs::write(doc_dir.join(fname), format!("---\n{tyaml}---\n{sec_body}\n"))
            .map_err(|e| format!("写入 Topic 文件失败: {e}"))?;
    }

    record_import_history(
        root,
        &source_str,
        "knowledge",
        &scope_key,
        &content_hash,
        Some(&doc_id),
    )?;

    Ok(Some(doc_id))
}

/// Upload a single file to EverOS native `/api/v2/knowledge/documents` when
/// `embed && rerank == true`.
async fn upload_via_everos_knowledge_api(
    port: u16,
    app_id: &str,
    bot_project_id: &str,
    category_id: &str,
    source_file: &Path,
) -> Result<String, String> {
    let bytes = fs::read(source_file)
        .map_err(|e| format!("读取文件 {} 失败: {e}", source_file.display()))?;
    let fname = source_file
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "document.md".to_string());
    let raw_title = source_file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Document".to_string());
    // EverOS _FormTitle requires pattern `\w` (at least one word character)
    let title = if raw_title.chars().any(|c| c.is_alphanumeric() || c == '_') {
        raw_title
    } else {
        format!("Doc_{}", sanitize_fs_name(&raw_title))
    };

    let part = reqwest::multipart::Part::bytes(bytes).file_name(fname);
    let mut form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("title", title)
        .text("app_id", app_id.to_string())
        .text("project_id", bot_project_id.to_string());
    if !category_id.trim().is_empty() {
        form = form.text("category_id", category_id.trim().to_string());
    }

    let url = format!("http://127.0.0.1:{port}/api/v2/knowledge/documents");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&url)
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("上传文档失败: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        return Err(format!("EverOS Knowledge 上传返回 HTTP {status}: {txt}"));
    }
    let val: serde_json::Value = resp.json().await.unwrap_or_default();
    Ok(val
        .pointer("/data/doc_id")
        .and_then(|v| v.as_str())
        .unwrap_or("uploaded")
        .to_string())
}

fn clean_input_path(raw: &str) -> PathBuf {
    let trimmed = raw
        .trim()
        .trim_matches('\'')
        .trim_matches('"')
        .replace("\\ ", " ");
    crate::storage_guard::expand_tilde(&trimmed)
}

/// Dual-mode batch import of selected file paths into a Bot's Knowledge Space.
pub async fn import_files_to_bot_knowledge(
    root: &Path,
    app_id: &str,
    bot_project_id: &str,
    category_id: &str,
    file_paths: &[String],
    port: Option<u16>,
    caps: &HealthCapabilities,
) -> Result<KnowledgeImportOutcome, String> {
    let use_native_api = port.is_some() && caps.embed && caps.rerank;
    let mut mode = if use_native_api {
        "everos_native".to_string()
    } else {
        "local_direct".to_string()
    };

    let mut imported = 0usize;
    let mut skipped_unchanged = 0usize;
    let mut blocked_by_privacy = 0usize;
    let mut failed = Vec::new();

    for raw_path in file_paths {
        let p = clean_input_path(raw_path);
        if !p.is_file() {
            failed.push(format!("{raw_path}: 文件不存在"));
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let is_text_md = matches!(ext.as_str(), "md" | "markdown" | "txt");

        if use_native_api {
            match upload_via_everos_knowledge_api(
                port.unwrap(),
                app_id,
                bot_project_id,
                category_id,
                &p,
            )
            .await
            {
                Ok(_) => imported += 1,
                Err(api_err) => {
                    // If EverOS native Knowledge upload fails (for example, rerank
                    // configured in everos.toml but local vLLM rerank server on :11435
                    // is not running), seamlessly fall back to local Markdown direct ingest!
                    if is_text_md {
                        mode = "local_direct_fallback".to_string();
                        match ingest_local_markdown_to_knowledge(
                            root,
                            app_id,
                            bot_project_id,
                            category_id,
                            &p,
                        ) {
                            Ok(Some(_)) => imported += 1,
                            Ok(None) => skipped_unchanged += 1,
                            Err(e) if e.starts_with("PRIVACY_BLOCKED:") => {
                                blocked_by_privacy += 1
                            }
                            Err(e) => failed.push(format!(
                                "{}: 原生上传失败({api_err})，本地降级亦失败({e})",
                                p.display()
                            )),
                        }
                    } else {
                        failed.push(format!("{}: {api_err}", p.display()));
                    }
                }
            }
        } else {
            if !is_text_md {
                failed.push(format!(
                    "{}: 无本地 Rerank 时仅支持直接导入 .md / .txt 文件（PDF/Office 需启用 Rerank 与多模态解析）",
                    p.file_name().unwrap_or_default().to_string_lossy()
                ));
                continue;
            }
            match ingest_local_markdown_to_knowledge(root, app_id, bot_project_id, category_id, &p) {
                Ok(Some(_)) => imported += 1,
                Ok(None) => skipped_unchanged += 1,
                Err(e) if e.starts_with("PRIVACY_BLOCKED:") => blocked_by_privacy += 1,
                Err(e) => failed.push(format!("{}: {e}", p.display())),
            }
        }
    }

    let commit_hash = if imported > 0 {
        commit_snapshot(
            root,
            &format!("feat(knowledge): import {imported} docs into {bot_project_id}/{category_id}"),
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
        mode,
        commit_hash,
    })
}

pub fn update_knowledge_topic(
    root: &Path,
    rel_path: &str,
    new_content: &str,
) -> Result<Option<String>, String> {
    if rel_path.contains("..") || Path::new(rel_path).is_absolute() {
        return Err("非法相对路径".to_string());
    }
    let abs = root.join(rel_path);
    fs::write(&abs, new_content).map_err(|e| format!("保存 Topic 失败: {e}"))?;
    commit_snapshot(root, &format!("edit(knowledge): update {rel_path}"))
}

pub fn delete_knowledge_document(root: &Path, rel_dir: &str) -> Result<Option<String>, String> {
    if rel_dir.contains("..") || Path::new(rel_dir).is_absolute() {
        return Err("非法目录路径".to_string());
    }
    let abs = root.join(rel_dir);
    if abs.is_dir() {
        fs::remove_dir_all(&abs).map_err(|e| format!("删除文档目录失败: {e}"))?;
        commit_snapshot(root, &format!("chore(knowledge): delete {rel_dir}"))
    } else {
        Ok(None)
    }
}

pub async fn search_bot_knowledge(
    root: &Path,
    app_id: &str,
    bot_project_id: &str,
    query: &str,
    top_k: usize,
    port: Option<u16>,
    caps: &HealthCapabilities,
) -> (Vec<UnifiedKnowledgeHit>, bool) {
    let scope = MemoryScopeConfig {
        app_id: app_id.to_string(),
        project_id: bot_project_id.to_string(),
        user_id: String::new(),
    };

    if let Some(p) = port {
        if caps.embed && caps.rerank {
            let url = format!("http://127.0.0.1:{p}/api/v2/knowledge/search");
            let payload = serde_json::json!({
                "query": query,
                "method": "hybrid",
                "top_k": top_k,
                "app_id": app_id,
                "project_id": bot_project_id,
            });
            let client = reqwest::Client::new();
            if let Ok(resp) = client.post(&url).json(&payload).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<serde_json::Value>().await {
                        if let Some(arr) = val.pointer("/data/hits").and_then(|v| v.as_array()) {
                            let hits = arr
                                .iter()
                                .map(|h| UnifiedKnowledgeHit {
                                    topic_id: h.get("topic_id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                    doc_id: h.pointer("/document/doc_id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                    doc_title: h.pointer("/document/title").and_then(|v| v.as_str()).unwrap_or("文档").to_string(),
                                    category_id: h.get("category_id").and_then(|v| v.as_str()).unwrap_or("Others").to_string(),
                                    topic_name: h.get("topic_name").and_then(|v| v.as_str()).unwrap_or("章节").to_string(),
                                    snippet: h.get("summary").or_else(|| h.get("content")).and_then(|v| v.as_str()).unwrap_or("").chars().take(200).collect(),
                                    score: h.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0),
                                    degraded: false,
                                })
                                .collect();
                            return (hits, false);
                        }
                    }
                }
            }
        }
    }

    (local_knowledge_keyword_search(root, &scope, query, top_k), true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn local_direct_ingest_isolates_per_bot_and_splits_topics() {
        let tmp = TempDir::new().unwrap();
        let data_root = tmp.path().join("EverOS-data");
        fs::create_dir_all(data_root.join(".shoushou")).unwrap();
        fs::write(data_root.join(".gitignore"), ".shoushou/\n.index/\n").unwrap();

        let src_note = tmp.path().join("react_hooks_guide.md");
        fs::write(
            &src_note,
            "---\ntitle: React 19 Hooks 最佳实践\ntags: [react, frontend]\n---\n这是前端核心笔记。\n\n## useEffect 避坑\n避免不必要的依赖数组触发死循环。\n\n## 性能优化\n合理使用 useMemo 与 React Compiler。\n",
        )
        .unwrap();

        // Import into `bot_frontend` space
        let doc_id = ingest_local_markdown_to_knowledge(
            &data_root,
            "personal",
            "bot_frontend",
            "Frontend",
            &src_note,
        )
        .unwrap()
        .expect("should import");
        assert!(doc_id.starts_with("d_"));

        // Second import with unchanged content is deduplicated
        let dup = ingest_local_markdown_to_knowledge(
            &data_root,
            "personal",
            "bot_frontend",
            "Frontend",
            &src_note,
        )
        .unwrap();
        assert!(dup.is_none());

        // Visible in `bot_frontend` space, NOT in `global` space!
        let fe_docs = list_knowledge_documents(&data_root, "personal", "bot_frontend", None).unwrap();
        let global_docs = list_knowledge_documents(&data_root, "personal", "global", None).unwrap();
        assert_eq!(fe_docs.len(), 1);
        assert_eq!(global_docs.len(), 0);
        assert_eq!(fe_docs[0].topic_count, 3); // intro + 2 H2 sections

        let detail = get_knowledge_document_detail(&data_root, &fe_docs[0].rel_dir).unwrap();
        assert_eq!(detail.topics.len(), 3);
        assert!(detail.topics.iter().any(|t| t.topic_name.contains("useEffect")));
    }
}
