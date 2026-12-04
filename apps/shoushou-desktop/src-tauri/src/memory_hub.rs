//! Memory Hub reader, writer, traceability resolver, `do_not_record` manager,
//! and Markdown/JSON exporter over EverOS's on-disk Markdown truth files.
//!
//! Maps EverOS's dual-track layout to the 4 + 2 Memory Hub categories:
//! - `profile`    -> `users/<uid>/user.md` (`summary` + `explicit_info`)
//! - `behaviors`  -> `user.md` (`implicit_traits` + `pending`) + `users/<uid>/behaviors.md`
//! - `episodic`   -> `users/<uid>/episodes/episode-YYYY-MM-DD.md` (+ linked `.atomic_facts/`)
//! - `foresights` -> future/plan signals extracted from episodes/facts + `users/<uid>/foresights.md`
//! - `skills`     -> `agents/<aid>/skills/skill_<name>/SKILL.md`
//! - `cases`      -> `agents/<aid>/.cases/agent_case-YYYY-MM-DD.md`

use crate::config_mgr::MemoryScopeConfig;
use crate::governance::db::{find_lock, list_locks};
use crate::governance::git_ops::commit_snapshot;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryTraceability {
    pub channel: String,
    pub session_id: Option<String>,
    pub parent_id: Option<String>,
    pub evidence: Option<String>,
    pub atomic_facts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryItem {
    pub id: String,
    /// `"profile" | "behaviors" | "episodic" | "foresights" | "skills" | "cases"`
    pub category: String,
    pub sub_group: Option<String>,
    pub title: String,
    pub summary: String,
    pub content: String,
    /// Full file relative path under `EVEROS_ROOT`
    pub rel_path: String,
    /// Entry key inside file (`"file"` for whole-file items, or `ep_...` entry id)
    pub entry_key: String,
    pub timestamp: Option<String>,
    pub locked: bool,
    pub lock_reason: Option<String>,
    pub editable: bool,
    pub traceability: MemoryTraceability,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCategoryCounts {
    pub profile: usize,
    pub behaviors: usize,
    pub episodic: usize,
    pub foresights: usize,
    pub skills: usize,
    pub cases: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoNotRecordItem {
    pub topic: String,
    pub observed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryHubSnapshot {
    pub counts: MemoryCategoryCounts,
    pub items: Vec<MemoryItem>,
    pub do_not_record: Vec<DoNotRecordItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub format: String,
    pub output_path: String,
    pub item_count: usize,
}

fn scope_base_dir(root: &Path, scope: &MemoryScopeConfig) -> PathBuf {
    let (app_dir, proj_dir) = scope.disk_segments();
    root.join(app_dir).join(proj_dir)
}

fn infer_channel(session_id: Option<&str>, fallback: &str) -> String {
    let Some(sid) = session_id else {
        return fallback.to_string();
    };
    let lower = sid.to_lowercase();
    if lower.starts_with("codex:") || lower.contains("codex") {
        "Codex".to_string()
    } else if lower.starts_with("antigravity:") || lower.contains("antigravity") {
        "Antigravity".to_string()
    } else if lower.starts_with("obsidian:") || lower.contains("obsidian") {
        "Obsidian".to_string()
    } else if lower.starts_with("shoushou:") || lower.starts_with("manual:") {
        "手动记录".to_string()
    } else if lower.starts_with("claude:") {
        "Claude Code".to_string()
    } else if lower.starts_with("cursor:") {
        "Cursor".to_string()
    } else {
        "EverOS".to_string()
    }
}

/// Split YAML frontmatter (`---\n...\n---\n`) and body from a Markdown string.
pub fn split_frontmatter(raw: &str) -> (Option<serde_yaml::Value>, String) {
    let normalized = raw.replace("\r\n", "\n");
    if let Some(rest) = normalized.strip_prefix("---\n") {
        if let Some(end_idx) = rest.find("\n---\n") {
            let yaml_str = &rest[..end_idx];
            let body = rest[end_idx + 5..].to_string();
            let parsed = serde_yaml::from_str::<serde_yaml::Value>(yaml_str).ok();
            return (parsed, body);
        }
        if let Some(yaml_str) = rest.strip_suffix("\n---") {
            let parsed = serde_yaml::from_str::<serde_yaml::Value>(yaml_str).ok();
            return (parsed, String::new());
        }
    }
    (None, normalized)
}

struct RawEntry {
    entry_id: String,
    body: String,
}

/// Parse EverOS `<!-- entry:<id> --> ... <!-- /entry:<id> -->` spans from a daily-log body.
fn parse_entry_spans(body: &str) -> Vec<RawEntry> {
    let mut entries = Vec::new();
    let mut cursor = body;
    while let Some(start) = cursor.find("<!-- entry:") {
        let after_open = &cursor[start + "<!-- entry:".len()..];
        let Some(end_tag) = after_open.find("-->") else {
            break;
        };
        let entry_id = after_open[..end_tag].trim().to_string();
        let content_start = &after_open[end_tag + 3..];
        let close_marker = format!("<!-- /entry:{entry_id} -->");
        if let Some(close_pos) = content_start.find(&close_marker) {
            let inner = content_start[..close_pos].trim().to_string();
            entries.push(RawEntry {
                entry_id,
                body: inner,
            });
            cursor = &content_start[close_pos + close_marker.len()..];
        } else {
            break;
        }
    }
    entries
}

fn extract_inline_field(body: &str, key: &str) -> Option<String> {
    let prefix = format!("**{key}**:");
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(&prefix) {
            let v = rest.trim();
            if !v.is_empty() && v != "None" && v != "null" {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn extract_markdown_section(body: &str, heading: &str) -> Option<String> {
    let target_h3 = format!("### {heading}");
    let target_h2 = format!("## {heading}");
    let mut collecting = false;
    let mut lines = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case(&target_h3) || trimmed.eq_ignore_ascii_case(&target_h2) {
            collecting = true;
            continue;
        }
        if collecting {
            if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
                break;
            }
            lines.push(line);
        }
    }
    let joined = lines.join("\n").trim().to_string();
    if joined.is_empty() {
        None
    } else {
        Some(joined)
    }
}

fn extract_heading_or_first_line(body: &str, fallback: &str) -> String {
    if let Some(subj) = extract_markdown_section(body, "Subject") {
        if let Some(first) = subj.lines().find(|l| !l.trim().is_empty()) {
            return first.trim().chars().take(72).collect();
        }
    }
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("**") {
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("### ") {
            let clean = h.trim();
            if !matches!(clean, "Subject" | "Summary" | "Content") {
                return clean.to_string();
            }
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("## ") {
            if !h.trim().starts_with("ep_") && !h.trim().starts_with("af_") {
                return h.trim().to_string();
            }
            continue;
        }
        return trimmed.chars().take(60).collect();
    }
    fallback.to_string()
}

fn looks_like_foresight(text: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "计划", "打算", "准备", "目标", "待办", "下周", "下个月", "明天", "即将", "路线图",
        "TODO", "plan", "roadmap", "milestone", "next week", "upcoming", "will ",
    ];
    let lower = text.to_lowercase();
    KEYWORDS.iter().any(|k| lower.contains(&k.to_lowercase()))
}

/// Load the full 4 + 2 Memory Hub snapshot across all project spaces (`global` + all Bots).
pub fn load_memory_hub(
    root: &Path,
    scope: &MemoryScopeConfig,
) -> Result<MemoryHubSnapshot, String> {
    load_memory_hub_for_project(root, scope, None)
}

/// Load the 4 + 2 Memory Hub snapshot for a specific `project_id` or across
/// all discovered spaces (`project_filter == None || Some("ALL")`).
pub fn load_memory_hub_for_project(
    root: &Path,
    scope: &MemoryScopeConfig,
    project_filter: Option<&str>,
) -> Result<MemoryHubSnapshot, String> {
    let filter_proj = project_filter
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"));

    let mut scope_bases: Vec<(String, PathBuf)> = Vec::new();
    let (app_dir_name, default_proj_dir) = scope.disk_segments();
    let app_root = root.join(&app_dir_name);

    if let Some(pid) = filter_proj {
        let mut s = scope.clone();
        s.project_id = pid.to_string();
        scope_bases.push((pid.to_string(), scope_base_dir(root, &s)));
    } else {
        // Discover all project directories under `<app_dir>` (e.g. `global`, `bot_frontend`, ...)
        if app_root.is_dir() {
            if let Ok(rd) = fs::read_dir(&app_root) {
                let mut dirs: Vec<(String, PathBuf)> = rd
                    .filter_map(|e| e.ok())
                    .filter(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        e.path().is_dir() && !name.starts_with('.')
                    })
                    .map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        let logical = if name == "default_project" {
                            "default".to_string()
                        } else {
                            name
                        };
                        (logical, e.path())
                    })
                    .collect();
                dirs.sort_by(|a, b| a.0.cmp(&b.0));
                scope_bases.extend(dirs);
            }
        }
        // Always include the configured default scope if not yet in list
        let default_base = app_root.join(&default_proj_dir);
        if !scope_bases.iter().any(|(_, p)| p == &default_base) {
            scope_bases.push((scope.project_id.clone(), default_base));
        }
        // Also check `default_app/default_project` in case everos-mcp wrote with defaults
        let fallback_default = root.join("default_app").join("default_project");
        if fallback_default.is_dir() && !scope_bases.iter().any(|(_, p)| p == &fallback_default) {
            scope_bases.push(("default".to_string(), fallback_default));
        }
    }

    let locks = list_locks(root).unwrap_or_default();
    let lock_map: HashMap<(String, String), (bool, Option<String>)> = locks
        .into_iter()
        .map(|l| ((l.target_path, l.entry_key), (true, l.reason)))
        .collect();

    let mut items = Vec::new();
    let mut do_not_record = Vec::new();

    for (proj_label, base) in scope_bases {
        load_single_scope_base(
            root,
            &base,
            &proj_label,
            &scope.user_id,
            &lock_map,
            &mut items,
            &mut do_not_record,
        );
    }

    let counts = MemoryCategoryCounts {
        profile: items.iter().filter(|i| i.category == "profile").count(),
        behaviors: items.iter().filter(|i| i.category == "behaviors").count(),
        episodic: items.iter().filter(|i| i.category == "episodic").count(),
        foresights: items.iter().filter(|i| i.category == "foresights").count(),
        skills: items.iter().filter(|i| i.category == "skills").count(),
        cases: items.iter().filter(|i| i.category == "cases").count(),
    };

    Ok(MemoryHubSnapshot {
        counts,
        items,
        do_not_record,
    })
}

fn load_single_scope_base(
    root: &Path,
    base: &Path,
    proj_label: &str,
    primary_user_id: &str,
    lock_map: &HashMap<(String, String), (bool, Option<String>)>,
    items: &mut Vec<MemoryItem>,
    do_not_record: &mut Vec<DoNotRecordItem>,
) {
    let lookup_lock = |rel: &str, key: &str| -> (bool, Option<String>) {
        lock_map
            .get(&(rel.to_string(), key.to_string()))
            .or_else(|| lock_map.get(&(rel.to_string(), "file".to_string())))
            .cloned()
            .unwrap_or((false, None))
    };

    // Collect all user directories under `base/users/` (so `stephen`, `default`, `default-user`, etc. all appear)
    let mut user_dirs: Vec<(String, PathBuf)> = Vec::new();
    let users_root = base.join("users");
    if users_root.is_dir() {
        if let Ok(rd) = fs::read_dir(&users_root) {
            for e in rd.filter_map(|x| x.ok()) {
                let name = e.file_name().to_string_lossy().to_string();
                if e.path().is_dir() && !name.starts_with('.') {
                    user_dirs.push((name, e.path()));
                }
            }
        }
    }
    if user_dirs.is_empty() {
        user_dirs.push((primary_user_id.to_string(), users_root.join(primary_user_id)));
    }
    user_dirs.sort_by(|a, b| a.0.cmp(&b.0));

    for (uid, user_dir) in user_dirs {
        let space_tag = if proj_label == "global" || proj_label == "default" {
            String::new()
        } else {
            format!("[{proj_label}] ")
        };

    // 1. Profile & Behaviors from `user.md`
    let user_md_path = user_dir.join("user.md");
    if let Ok(raw) = fs::read_to_string(&user_md_path) {
        let rel = user_md_path
            .strip_prefix(root)
            .unwrap_or(&user_md_path)
            .to_string_lossy()
            .to_string();
        let (fm, _body) = split_frontmatter(&raw);
        let (locked, lock_reason) = lookup_lock(&rel, "file");

        let summary = fm
            .as_ref()
            .and_then(|v| v.get("summary"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // Main Profile document item (editable full Markdown)
        items.push(MemoryItem {
            id: format!("profile_main_{proj_label}_{uid}"),
            category: "profile".to_string(),
            sub_group: Some(format!("{space_tag}核心画像 (user.md)")),
            title: format!("{space_tag}{uid} 的个人核心画像"),
            summary: if summary.is_empty() {
                "点击查看或编辑 user.md 完整画像文件".to_string()
            } else {
                summary.chars().take(120).collect()
            },
            content: raw.clone(),
            rel_path: rel.clone(),
            entry_key: "file".to_string(),
            timestamp: fm
                .as_ref()
                .and_then(|v| v.get("profile_timestamp_ms"))
                .and_then(|v| v.as_i64())
                .filter(|&ms| ms > 0)
                .and_then(|ms| chrono::DateTime::from_timestamp_millis(ms))
                .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string()),
            locked,
            lock_reason,
            editable: true,
            traceability: MemoryTraceability {
                channel: "EverOS Profile".to_string(),
                session_id: None,
                parent_id: None,
                evidence: Some("由 EverOS 画像抽取器维护，支持直接编辑与 Lock 锁保护".to_string()),
                atomic_facts: vec![],
            },
        });

        // Explicit facts inside `user.md`
        if let Some(arr) = fm
            .as_ref()
            .and_then(|v| v.get("explicit_info"))
            .and_then(|v| v.as_sequence())
        {
            for (idx, item) in arr.iter().enumerate() {
                let desc = item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .or_else(|| item.as_str())
                    .unwrap_or("")
                    .to_string();
                if desc.is_empty() {
                    continue;
                }
                let cat = item
                    .get("category")
                    .and_then(|v| v.as_str())
                    .unwrap_or("个人事实")
                    .to_string();
                let evidence = item
                    .get("evidence")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let observed = item
                    .get("observed_at")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let key = format!("explicit_{idx}");
                let (lck, rsn) = lookup_lock(&rel, &key);
                items.push(MemoryItem {
                    id: format!("prof_exp_{idx}"),
                    category: "profile".to_string(),
                    sub_group: Some(cat.clone()),
                    title: desc.chars().take(48).collect(),
                    summary: desc.clone(),
                    content: format!("**分类**：{cat}\n\n**内容**：{desc}\n\n{}", evidence.as_deref().map(|e| format!("**来源证据**：{e}")).unwrap_or_default()),
                    rel_path: rel.clone(),
                    entry_key: key,
                    timestamp: observed,
                    locked: lck,
                    lock_reason: rsn,
                    editable: false,
                    traceability: MemoryTraceability {
                        channel: "EverOS Profile".to_string(),
                        session_id: None,
                        parent_id: None,
                        evidence,
                        atomic_facts: vec![],
                    },
                });
            }
        }

        // Implicit traits & pending habits -> `behaviors`
        if let Some(arr) = fm
            .as_ref()
            .and_then(|v| v.get("implicit_traits"))
            .and_then(|v| v.as_sequence())
        {
            for (idx, item) in arr.iter().enumerate() {
                let trait_name = item
                    .get("trait")
                    .and_then(|v| v.as_str())
                    .unwrap_or("隐式偏好")
                    .to_string();
                let desc = item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .or_else(|| item.as_str())
                    .unwrap_or("")
                    .to_string();
                if desc.is_empty() {
                    continue;
                }
                let basis = item
                    .get("basis")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let key = format!("trait_{idx}");
                let (lck, rsn) = lookup_lock(&rel, &key);
                items.push(MemoryItem {
                    id: format!("beh_trait_{idx}"),
                    category: "behaviors".to_string(),
                    sub_group: Some(trait_name.clone()),
                    title: trait_name,
                    summary: desc.clone(),
                    content: format!("{desc}\n\n{}", basis.as_deref().map(|b| format!("**推断依据**：{b}")).unwrap_or_default()),
                    rel_path: rel.clone(),
                    entry_key: key,
                    timestamp: item.get("observed_at").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    locked: lck,
                    lock_reason: rsn,
                    editable: false,
                    traceability: MemoryTraceability {
                        channel: "EverOS Profile".to_string(),
                        session_id: None,
                        parent_id: None,
                        evidence: basis,
                        atomic_facts: vec![],
                    },
                });
            }
        }

        // `do_not_record` list
        if let Some(arr) = fm
            .as_ref()
            .and_then(|v| v.get("do_not_record"))
            .and_then(|v| v.as_sequence())
        {
            for item in arr {
                if let Some(topic) = item.get("topic").and_then(|v| v.as_str()) {
                    do_not_record.push(DoNotRecordItem {
                        topic: topic.to_string(),
                        observed_at: item
                            .get("observed_at")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                    });
                }
            }
        }
    }

    // 1b. User-editable `behaviors.md` & `foresights.md`
    for (fname, cat, title) in [
        ("behaviors.md", "behaviors", "自定义行为准则与工作偏好 (behaviors.md)"),
        ("foresights.md", "foresights", "个人目标与前瞻计划 (foresights.md)"),
    ] {
        let p = user_dir.join(fname);
        if let Ok(raw) = fs::read_to_string(&p) {
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().to_string();
            let (lck, rsn) = lookup_lock(&rel, "file");
            items.push(MemoryItem {
                id: format!("custom_{cat}"),
                category: cat.to_string(),
                sub_group: Some("手动维护".to_string()),
                title: title.to_string(),
                summary: raw.lines().find(|l| !l.trim().is_empty() && !l.starts_with("---")).unwrap_or(title).chars().take(110).collect(),
                content: raw,
                rel_path: rel,
                entry_key: "file".to_string(),
                timestamp: None,
                locked: lck,
                lock_reason: rsn,
                editable: true,
                traceability: MemoryTraceability {
                    channel: "手动编辑".to_string(),
                    session_id: None,
                    parent_id: None,
                    evidence: None,
                    atomic_facts: vec![],
                },
            });
        }
    }

    // 2. Load `.atomic_facts/` indexed by date & parent_id for traceability
    let mut facts_by_parent: HashMap<String, Vec<String>> = HashMap::new();
    let facts_dir = user_dir.join(".atomic_facts");
    if facts_dir.is_dir() {
        for entry in WalkDir::new(&facts_dir).into_iter().filter_map(|e| e.ok()) {
            if !entry.file_type().is_file() {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(entry.path()) {
                let (_, body) = split_frontmatter(&raw);
                for span in parse_entry_spans(&body) {
                    let parent = extract_inline_field(&span.body, "parent_id")
                        .or_else(|| extract_inline_field(&span.body, "session_id"))
                        .unwrap_or_default();
                    let text = extract_heading_or_first_line(&span.body, &span.entry_id);
                    if !parent.is_empty() {
                        facts_by_parent.entry(parent).or_default().push(text);
                    }
                }
            }
        }
    }

    // 3. Episodic memories (`users/<uid>/episodes/episode-YYYY-MM-DD.md`)
    let episodes_dir = user_dir.join("episodes");
    if episodes_dir.is_dir() {
        let mut ep_files: Vec<PathBuf> = WalkDir::new(&episodes_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "md"))
            .map(|e| e.path().to_path_buf())
            .collect();
        ep_files.sort();
        ep_files.reverse(); // newest dates first

        for ep_path in ep_files {
            let Ok(raw) = fs::read_to_string(&ep_path) else {
                continue;
            };
            let rel = ep_path
                .strip_prefix(root)
                .unwrap_or(&ep_path)
                .to_string_lossy()
                .to_string();
            let (fm, body) = split_frontmatter(&raw);
            let file_date = fm
                .as_ref()
                .and_then(|v| v.get("date"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    ep_path
                        .file_stem()
                        .map(|s| s.to_string_lossy().replace("episode-", ""))
                });

            let spans = parse_entry_spans(&body);
            if spans.is_empty() && !body.trim().is_empty() {
                let (lck, rsn) = lookup_lock(&rel, "file");
                items.push(MemoryItem {
                    id: format!("ep_file_{}", file_date.clone().unwrap_or_default()),
                    category: "episodic".to_string(),
                    sub_group: file_date.clone(),
                    title: format!("情景记录 {}", file_date.clone().unwrap_or_default()),
                    summary: body.trim().chars().take(120).collect(),
                    content: raw.clone(),
                    rel_path: rel.clone(),
                    entry_key: "file".to_string(),
                    timestamp: file_date.clone(),
                    locked: lck,
                    lock_reason: rsn,
                    editable: true,
                    traceability: MemoryTraceability {
                        channel: "EverOS".to_string(),
                        session_id: None,
                        parent_id: None,
                        evidence: None,
                        atomic_facts: vec![],
                    },
                });
            }

            for span in spans {
                let session_id = extract_inline_field(&span.body, "session_id");
                let parent_id = extract_inline_field(&span.body, "parent_id");
                let subject = extract_inline_field(&span.body, "subject")
                    .unwrap_or_else(|| extract_heading_or_first_line(&span.body, &span.entry_id));
                let summary = extract_inline_field(&span.body, "summary")
                    .unwrap_or_else(|| span.body.chars().take(130).collect());
                let ts = extract_inline_field(&span.body, "timestamp")
                    .or_else(|| file_date.clone());
                let channel = infer_channel(session_id.as_deref(), "EverOS");

                let mut linked_facts = Vec::new();
                if let Some(pid) = &parent_id {
                    if let Some(f) = facts_by_parent.get(pid) {
                        linked_facts.extend(f.clone());
                    }
                }
                if let Some(sid) = &session_id {
                    if let Some(f) = facts_by_parent.get(sid) {
                        for item in f {
                            if !linked_facts.contains(item) {
                                linked_facts.push(item.clone());
                            }
                        }
                    }
                }

                let (lck, rsn) = lookup_lock(&rel, &span.entry_id);
                let parsed_summary = extract_markdown_section(&span.body, "Summary")
                    .unwrap_or_else(|| summary.clone());
                let item = MemoryItem {
                    id: format!("ep_{proj_label}_{}", span.entry_id),
                    category: "episodic".to_string(),
                    sub_group: file_date.clone(),
                    title: format!("{space_tag}{subject}"),
                    summary: parsed_summary.chars().take(160).collect(),
                    content: span.body.clone(),
                    rel_path: rel.clone(),
                    entry_key: span.entry_id.clone(),
                    timestamp: ts.clone(),
                    locked: lck,
                    lock_reason: rsn,
                    editable: true,
                    traceability: MemoryTraceability {
                        channel: channel.clone(),
                        session_id: session_id.clone(),
                        parent_id: parent_id.clone(),
                        evidence: None,
                        atomic_facts: linked_facts.clone(),
                    },
                };

                // Also surface future/plan episodes inside `foresights` view
                if looks_like_foresight(&subject) || looks_like_foresight(&span.body) {
                    let mut fs_item = item.clone();
                    fs_item.id = format!("fore_{proj_label}_{}", span.entry_id);
                    fs_item.category = "foresights".to_string();
                    fs_item.sub_group = Some("自动提取前瞻".to_string());
                    items.push(fs_item);
                }
                items.push(item);
            }
        }
    }
    } // end for (uid, user_dir)

    // 4. Agent Skills & Cases (`agents/<aid>/skills/skill_*/SKILL.md`, `.cases/`)
    let agents_dir = base.join("agents");
    if agents_dir.is_dir() {
        for entry in WalkDir::new(&agents_dir).into_iter().filter_map(|e| e.ok()) {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .to_string();

            if entry.file_name() == "SKILL.md" {
                if let Ok(raw) = fs::read_to_string(path) {
                    let (fm, _) = split_frontmatter(&raw);
                    let name = fm
                        .as_ref()
                        .and_then(|v| v.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("unnamed_skill")
                        .to_string();
                    let desc = fm
                        .as_ref()
                        .and_then(|v| v.get("description"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let (lck, rsn) = lookup_lock(&rel, "file");
                    items.push(MemoryItem {
                        id: format!("skill_{proj_label}_{name}"),
                        category: "skills".to_string(),
                        sub_group: Some("Agent Skill".to_string()),
                        title: name,
                        summary: desc,
                        content: raw,
                        rel_path: rel,
                        entry_key: "file".to_string(),
                        timestamp: fm
                            .as_ref()
                            .and_then(|v| v.get("created_at"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                        locked: lck,
                        lock_reason: rsn,
                        editable: true,
                        traceability: MemoryTraceability {
                            channel: "EverOS Skill Engine".to_string(),
                            session_id: None,
                            parent_id: fm
                                .as_ref()
                                .and_then(|v| v.get("cluster_id"))
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string()),
                            evidence: None,
                            atomic_facts: vec![],
                        },
                    });
                }
            } else if rel.contains("/.cases/")
                && path.extension().is_some_and(|x| x == "md")
            {
                if let Ok(raw) = fs::read_to_string(path) {
                    let (_, body) = split_frontmatter(&raw);
                    for span in parse_entry_spans(&body) {
                        let sid = extract_inline_field(&span.body, "session_id");
                        let (lck, rsn) = lookup_lock(&rel, &span.entry_id);
                        items.push(MemoryItem {
                            id: format!("case_{proj_label}_{}", span.entry_id),
                            category: "cases".to_string(),
                            sub_group: Some("Agent 轨迹案例".to_string()),
                            title: extract_heading_or_first_line(&span.body, &span.entry_id),
                            summary: span.body.chars().take(120).collect(),
                            content: span.body,
                            rel_path: rel.clone(),
                            entry_key: span.entry_id,
                            timestamp: None,
                            locked: lck,
                            lock_reason: rsn,
                            editable: false,
                            traceability: MemoryTraceability {
                                channel: infer_channel(sid.as_deref(), "Agent Case"),
                                session_id: sid,
                                parent_id: None,
                                evidence: None,
                                atomic_facts: vec![],
                            },
                        });
                    }
                }
            }
        }
    }
}

/// Update either a whole Markdown file (`entry_key == "file"`) or a specific
/// `<!-- entry:<id> -->` block inside a daily-log file, committing to local Git.
pub fn update_memory_markdown(
    root: &Path,
    rel_path: &str,
    entry_key: &str,
    new_content: &str,
    force_unlock: bool,
) -> Result<Option<String>, String> {
    if rel_path.contains("..") || Path::new(rel_path).is_absolute() {
        return Err("非法相对路径".to_string());
    }

    if !force_unlock && find_lock(root, rel_path, entry_key)?.is_some() {
        return Err("该记忆条目已锁定，请先解锁后再保存修改。".to_string());
    }

    let abs_path = root.join(rel_path);
    if let Some(parent) = abs_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }

    if entry_key == "file" {
        fs::write(&abs_path, new_content)
            .map_err(|e| format!("写入文件 {} 失败: {e}", rel_path))?;
    } else {
        let existing = fs::read_to_string(&abs_path)
            .map_err(|e| format!("读取文件 {} 失败: {e}", rel_path))?;
        let open_tag = format!("<!-- entry:{entry_key} -->");
        let close_tag = format!("<!-- /entry:{entry_key} -->");
        let start = existing
            .find(&open_tag)
            .ok_or_else(|| format!("未在文件中找到条目 {entry_key}"))?;
        let end = existing[start..]
            .find(&close_tag)
            .map(|offset| start + offset + close_tag.len())
            .ok_or_else(|| format!("条目 {entry_key} 缺少闭合标记"))?;

        let replacement = format!("{open_tag}\n{}\n{close_tag}", new_content.trim());
        let updated = format!("{}{}{}", &existing[..start], replacement, &existing[end..]);
        fs::write(&abs_path, updated)
            .map_err(|e| format!("更新条目 {} 失败: {e}", entry_key))?;
    }

    commit_snapshot(root, &format!("edit(memory): manual update {rel_path} ({entry_key})"))
}

/// Create or update custom `behaviors.md` or `foresights.md` for the active user.
pub fn save_custom_memory_doc(
    root: &Path,
    scope: &MemoryScopeConfig,
    kind: &str,
    content: &str,
) -> Result<Option<String>, String> {
    let fname = match kind {
        "behaviors" => "behaviors.md",
        "foresights" => "foresights.md",
        _ => return Err("仅支持 behaviors 或 foresights".to_string()),
    };
    let (app_dir, proj_dir) = scope.disk_segments();
    let rel = format!("{app_dir}/{proj_dir}/users/{}/{fname}", scope.user_id);
    update_memory_markdown(root, &rel, "file", content, false)
}

/// Add a topic to `user.md` frontmatter `do_not_record` (Profile extractor soft constraint).
pub fn add_do_not_record_topic(
    root: &Path,
    scope: &MemoryScopeConfig,
    topic: &str,
) -> Result<Vec<DoNotRecordItem>, String> {
    let trimmed = topic.trim();
    if trimmed.is_empty() {
        return Err("主题不能为空".to_string());
    }
    let user_md = scope_base_dir(root, scope)
        .join("users")
        .join(&scope.user_id)
        .join("user.md");

    let mut fm_map = if let Ok(raw) = fs::read_to_string(&user_md) {
        let (fm, _) = split_frontmatter(&raw);
        fm.and_then(|v| v.as_mapping().cloned())
            .unwrap_or_default()
    } else {
        let mut m = serde_yaml::Mapping::new();
        m.insert("id".into(), format!("profile_{}", scope.user_id).into());
        m.insert("type".into(), "user_profile".into());
        m.insert("schema_version".into(), 1.into());
        m.insert("user_id".into(), scope.user_id.clone().into());
        m.insert("track".into(), "user".into());
        m.insert("summary".into(), "".into());
        m
    };

    let body = if let Ok(raw) = fs::read_to_string(&user_md) {
        split_frontmatter(&raw).1
    } else {
        String::new()
    };

    let dnr_key = serde_yaml::Value::String("do_not_record".to_string());
    let mut list = fm_map
        .get(&dnr_key)
        .and_then(|v| v.as_sequence().cloned())
        .unwrap_or_default();

    let exists = list
        .iter()
        .any(|v| v.get("topic").and_then(|t| t.as_str()) == Some(trimmed));
    if !exists {
        let mut item = serde_yaml::Mapping::new();
        item.insert("topic".into(), trimmed.into());
        item.insert("observed_at".into(), Utc::now().to_rfc3339().into());
        list.push(serde_yaml::Value::Mapping(item));
    }
    fm_map.insert(dnr_key, serde_yaml::Value::Sequence(list.clone()));

    let yaml = serde_yaml::to_string(&serde_yaml::Value::Mapping(fm_map))
        .map_err(|e| format!("序列化 user.md frontmatter 失败: {e}"))?;
    let updated = format!("---\n{yaml}---\n{body}");

    if let Some(parent) = user_md.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&user_md, updated).map_err(|e| format!("写入 user.md 失败: {e}"))?;
    let _ = commit_snapshot(root, &format!("feat(privacy): add do_not_record topic '{trimmed}'"));

    Ok(list
        .into_iter()
        .filter_map(|v| {
            Some(DoNotRecordItem {
                topic: v.get("topic")?.as_str()?.to_string(),
                observed_at: v
                    .get("observed_at")
                    .and_then(|o| o.as_str())
                    .map(|s| s.to_string()),
            })
        })
        .collect())
}

/// Remove a topic from `user.md` frontmatter `do_not_record`.
pub fn remove_do_not_record_topic(
    root: &Path,
    scope: &MemoryScopeConfig,
    topic: &str,
) -> Result<Vec<DoNotRecordItem>, String> {
    let user_md = scope_base_dir(root, scope)
        .join("users")
        .join(&scope.user_id)
        .join("user.md");
    let Ok(raw) = fs::read_to_string(&user_md) else {
        return Ok(vec![]);
    };
    let (fm, body) = split_frontmatter(&raw);
    let mut fm_map = fm.and_then(|v| v.as_mapping().cloned()).unwrap_or_default();
    let dnr_key = serde_yaml::Value::String("do_not_record".to_string());
    let list: Vec<serde_yaml::Value> = fm_map
        .get(&dnr_key)
        .and_then(|v| v.as_sequence().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|v| v.get("topic").and_then(|t| t.as_str()) != Some(topic))
        .collect();

    if list.is_empty() {
        fm_map.remove(&dnr_key);
    } else {
        fm_map.insert(dnr_key, serde_yaml::Value::Sequence(list.clone()));
    }

    let yaml = serde_yaml::to_string(&serde_yaml::Value::Mapping(fm_map))
        .map_err(|e| format!("序列化 user.md 失败: {e}"))?;
    fs::write(&user_md, format!("---\n{yaml}---\n{body}"))
        .map_err(|e| format!("写入 user.md 失败: {e}"))?;
    let _ = commit_snapshot(root, &format!("feat(privacy): remove do_not_record topic '{topic}'"));

    Ok(list
        .into_iter()
        .filter_map(|v| {
            Some(DoNotRecordItem {
                topic: v.get("topic")?.as_str()?.to_string(),
                observed_at: v
                    .get("observed_at")
                    .and_then(|o| o.as_str())
                    .map(|s| s.to_string()),
            })
        })
        .collect())
}

/// Export the entire Memory Hub to `<EVEROS_ROOT>/.shoushou/exports/` as JSON or Markdown.
pub fn export_memory_hub(
    root: &Path,
    scope: &MemoryScopeConfig,
    format: &str,
) -> Result<ExportResult, String> {
    let snapshot = load_memory_hub(root, scope)?;
    let export_dir = root.join(".shoushou").join("exports");
    fs::create_dir_all(&export_dir).map_err(|e| format!("创建导出目录失败: {e}"))?;
    let ts = Utc::now().format("%Y%m%d-%H%M%S");

    let (ext, payload) = match format {
        "json" => (
            "json",
            serde_json::to_string_pretty(&snapshot)
                .map_err(|e| format!("JSON 序列化失败: {e}"))?,
        ),
        _ => {
            let mut md = format!(
                "# 兽兽Ever 记忆库导出\n\n- 导出时间：{}\n- 作用域：{}/{}\n- 用户：{}\n- 总条目数：{}\n\n---\n\n",
                Utc::now().to_rfc3339(),
                scope.app_id,
                scope.project_id,
                scope.user_id,
                snapshot.items.len()
            );
            for item in &snapshot.items {
                md.push_str(&format!(
                    "## [{}] {}\n\n- 路径：`{}`\n- 来源：{}\n- 锁定：{}\n\n{}\n\n---\n\n",
                    item.category,
                    item.title,
                    item.rel_path,
                    item.traceability.channel,
                    if item.locked { "已锁定" } else { "未锁定" },
                    item.content
                ));
            }
            ("md", md)
        }
    };

    let out_path = export_dir.join(format!("shoushou-memory-export-{ts}.{ext}"));
    fs::write(&out_path, payload).map_err(|e| format!("写入导出文件失败: {e}"))?;

    Ok(ExportResult {
        format: ext.to_string(),
        output_path: out_path.to_string_lossy().to_string(),
        item_count: snapshot.items.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn loads_profile_episodes_skills_and_exports() {
        let tmp = TempDir::new().unwrap();
        let scope = MemoryScopeConfig::default();
        let user_dir = tmp.path().join("personal/global/users/stephen");
        fs::create_dir_all(user_dir.join("episodes")).unwrap();
        fs::create_dir_all(tmp.path().join("personal/global/agents/default/skills/skill_rust_dbg")).unwrap();

        fs::write(
            user_dir.join("user.md"),
            "---\nid: profile_stephen\ntype: user_profile\nschema_version: 1\nuser_id: stephen\ntrack: user\nsummary: 喜欢用 Rust 和 DeepSeek 构建本地工具\nexplicit_info:\n  - category: 技术栈\n    description: 偏好 DeepSeek API 配合本地 Ollama\n    evidence: 用户明确提出不走百炼\nimplicit_traits:\n  - trait: 重视数据主权\n    description: 要求运行数据与源码仓库隔离\n    basis: 选择独立 SSD 目录\n---\n喜欢用 Rust 和 DeepSeek 构建本地工具\n",
        )
        .unwrap();

        fs::write(
            user_dir.join("episodes/episode-2026-12-04.md"),
            "---\nid: ep_log\ntype: episode_daily\ndate: '2026-12-04'\n---\n<!-- entry:ep_20261204_00000001 -->\n**session_id**: codex:sess-42\n**subject**: 计划下周完成 M2 治理闭环\n\n决定先实现 Lock Guard 和 Git Diff 一键回滚。\n<!-- /entry:ep_20261204_00000001 -->\n",
        )
        .unwrap();

        fs::write(
            tmp.path().join("personal/global/agents/default/skills/skill_rust_dbg/SKILL.md"),
            "---\ntype: agent_skill\nname: rust_dbg\ndescription: 诊断 Tauri Rust 编译问题\nconfidence: 0.92\nmaturity_score: 0.8\n---\n# Rust 调试步骤\n",
        )
        .unwrap();

        let snap = load_memory_hub(tmp.path(), &scope).unwrap();
        assert_eq!(snap.counts.profile, 2); // main user.md + 1 explicit_info
        assert_eq!(snap.counts.behaviors, 1); // 1 implicit_trait
        assert_eq!(snap.counts.episodic, 1);
        assert_eq!(snap.counts.foresights, 1); // auto-detected from "计划下周"
        assert_eq!(snap.counts.skills, 1);

        let ep = snap.items.iter().find(|i| i.category == "episodic").unwrap();
        assert_eq!(ep.traceability.channel, "Codex");

        let exported = export_memory_hub(tmp.path(), &scope, "json").unwrap();
        assert!(Path::new(&exported.output_path).is_file());
        assert_eq!(exported.item_count, snap.items.len());
    }
}
