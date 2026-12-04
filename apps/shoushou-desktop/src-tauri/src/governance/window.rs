//! Controlled OME governance window and Suggestion resolution.
//!
//! Aligns with docs/shoushou-ever/03_记忆库可视化与治理设计.md §3.2–3.3:
//! - Allows disabling silent background OME overwrites in `<EVEROS_ROOT>/ome.toml`
//!   so Profile/Skill/Reflection updates run inside a controlled window.
//! - Before triggering OME, snapshots governed files (`user.md`, `skills/*/SKILL.md`).
//! - After OME completes, reconciles changes against `memory_locks` and `ReviewMode`:
//!   - Locked targets are restored to their locked snapshot and the AI proposal is
//!     staged into `suggestions` for human review.
//!   - Under `strict_pre_approval`, all governed changes are staged into `suggestions`
//!     until explicitly approved.
//!   - Approved or unblocked updates commit cleanly to local Git.

use crate::config_mgr::MemoryScopeConfig;
use crate::everos_client::EverosClient;
use crate::governance::db::{
    create_suggestion, get_review_mode, get_suggestion, list_locks, mark_suggestion_status,
    upsert_ingress_rule, upsert_lock, MemorySuggestion, ReviewMode,
};
use crate::governance::git_ops::commit_snapshot;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlledRunReport {
    pub strategy: String,
    pub review_mode: ReviewMode,
    pub ome_status: String,
    pub auto_committed_files: Vec<String>,
    pub staged_suggestions: Vec<MemorySuggestion>,
    pub protected_locked_files: Vec<String>,
    pub commit_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolveAction {
    Accept,
    AcceptAndLock,
    EditAndAccept,
    Reject,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveSuggestionRequest {
    pub suggestion_id: String,
    pub action: ResolveAction,
    pub edited_content: Option<String>,
    pub lock_reason: Option<String>,
    pub add_ingress_block_pattern: Option<String>,
    pub add_do_not_record_topic: Option<String>,
}

const CONTROLLED_OME_TOML: &str = r#"# EverOS OME — Managed by 兽兽Ever Controlled Governance Mode.
# Silent background overwrites of Profile / Reflection / Skill are paused so
# updates run through 兽兽Ever's controlled governance window (Lock + Suggestion).
# Changes hot-reload within ~2 seconds.

[strategies.extract_user_profile]
enabled = false

[strategies.reflect_episodes]
enabled = false

[strategies.extract_agent_skill]
enabled = false
"#;

/// Check whether `ome.toml` currently disables silent background profile/skill overwrites.
pub fn is_controlled_ome_enabled(root: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(root.join("ome.toml")) else {
        return false;
    };
    let Ok(val) = toml::from_str::<toml::Value>(&raw) else {
        return false;
    };
    let strategies = val.get("strategies");
    let profile_off = strategies
        .and_then(|s| s.get("extract_user_profile"))
        .and_then(|t| t.get("enabled"))
        .and_then(|v| v.as_bool())
        == Some(false);
    let skill_off = strategies
        .and_then(|s| s.get("extract_agent_skill"))
        .and_then(|t| t.get("enabled"))
        .and_then(|v| v.as_bool())
        == Some(false);
    profile_off && skill_off
}

/// Toggle `<EVEROS_ROOT>/ome.toml` between controlled governance mode and default auto mode.
pub fn set_controlled_ome_mode(root: &Path, enabled: bool) -> Result<bool, String> {
    let ome_path = root.join("ome.toml");
    if enabled {
        fs::write(&ome_path, CONTROLLED_OME_TOML)
            .map_err(|e| format!("写入受控 ome.toml 失败: {e}"))?;
        Ok(true)
    } else {
        let default_auto = "\
# EverOS OME — Standard automatic mode.
# [strategies.extract_user_profile]
# enabled = true
# [strategies.reflect_episodes]
# enabled = false
";
        fs::write(&ome_path, default_auto)
            .map_err(|e| format!("恢复默认 ome.toml 失败: {e}"))?;
        Ok(false)
    }
}

/// Collect relative path -> content for all governed files (`user.md` and `skills/*/SKILL.md`).
pub fn snapshot_governed_files(
    root: &Path,
    scope: &MemoryScopeConfig,
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let (app_dir, proj_dir) = scope.disk_segments();
    let base = root.join(app_dir).join(proj_dir);
    if !base.is_dir() {
        return map;
    }

    let user_md = base.join("users").join(&scope.user_id).join("user.md");
    if let Ok(content) = fs::read_to_string(&user_md) {
        if let Ok(rel) = user_md.strip_prefix(root) {
            map.insert(rel.to_string_lossy().to_string(), content);
        }
    }

    let agents_dir = base.join("agents");
    if agents_dir.is_dir() {
        for entry in WalkDir::new(&agents_dir).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() && entry.file_name() == "SKILL.md" {
                if let Ok(content) = fs::read_to_string(entry.path()) {
                    if let Ok(rel) = entry.path().strip_prefix(root) {
                        map.insert(rel.to_string_lossy().to_string(), content);
                    }
                }
            }
        }
    }

    map
}

/// Pure reconciliation step (testable without a running HTTP server):
/// compares `before` and `after` snapshots of governed Markdown files against
/// `memory_locks` and `review_mode`, restores protected/unapproved files on disk,
/// creates pending `suggestions`, and commits allowed changes to local Git.
pub fn reconcile_governed_changes(
    root: &Path,
    strategy: &str,
    before: &HashMap<String, String>,
    after: &HashMap<String, String>,
) -> Result<ControlledRunReport, String> {
    let mode = get_review_mode(root)?;
    let locks = list_locks(root)?;

    let mut auto_committed_files = Vec::new();
    let mut staged_suggestions = Vec::new();
    let mut protected_locked_files = Vec::new();

    for (rel_path, new_content) in after {
        let old_content = before.get(rel_path).cloned().unwrap_or_default();
        if old_content == *new_content {
            continue;
        }

        let file_locks: Vec<_> = locks.iter().filter(|l| l.target_path == *rel_path).collect();
        let is_locked = !file_locks.is_empty();
        let is_new_skill = old_content.is_empty() && rel_path.ends_with("SKILL.md");

        let must_stage = is_locked || is_new_skill || mode == ReviewMode::StrictPreApproval;

        if must_stage {
            // Restore prior snapshot (or remove newly created unapproved file) before exposing
            let abs_path = root.join(rel_path);
            if old_content.is_empty() {
                let _ = fs::remove_file(&abs_path);
            } else {
                fs::write(&abs_path, &old_content)
                    .map_err(|e| format!("恢复受保护文件 {} 失败: {e}", rel_path))?;
            }

            if is_locked {
                protected_locked_files.push(rel_path.clone());
            }

            let title = if is_locked {
                format!("已锁定文件变更提议：{}", short_label(rel_path))
            } else if is_new_skill {
                format!("新蒸馏 Agent Skill 待审批：{}", short_label(rel_path))
            } else {
                format!("待审批画像/技能更新：{}", short_label(rel_path))
            };

            let evidence = if is_locked {
                Some("命中记忆锁（Lock Guard），已保留锁定版本并将 AI 新提议转入审批队列".to_string())
            } else {
                Some(format!("由受控治理窗口执行策略 `{strategy}` 产出"))
            };

            let suggestion = create_suggestion(
                root,
                rel_path,
                file_locks
                    .first()
                    .map(|l| l.entry_key.as_str())
                    .unwrap_or("file"),
                &title,
                &old_content,
                new_content,
                strategy,
                evidence.as_deref(),
            )?;
            staged_suggestions.push(suggestion);
        } else {
            auto_committed_files.push(rel_path.clone());
        }
    }

    let commit_hash = if !auto_committed_files.is_empty() {
        commit_snapshot(
            root,
            &format!("feat(memory): controlled OME {strategy} ({} files)", auto_committed_files.len()),
        )?
    } else {
        None
    };

    Ok(ControlledRunReport {
        strategy: strategy.to_string(),
        review_mode: mode,
        ome_status: "ok".to_string(),
        auto_committed_files,
        staged_suggestions,
        protected_locked_files,
        commit_hash,
    })
}

/// Run a live controlled OME strategy trigger against local EverOS and reconcile.
pub async fn run_controlled_ome_window(
    root: &Path,
    port: u16,
    scope: &MemoryScopeConfig,
    client: &EverosClient,
    strategy: &str,
) -> Result<ControlledRunReport, String> {
    let before = snapshot_governed_files(root, scope);
    let resp = client.trigger_ome(port, Some(strategy)).await?;
    let ome_status = resp
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("ok")
        .to_string();
    let after = snapshot_governed_files(root, scope);

    let mut report = reconcile_governed_changes(root, strategy, &before, &after)?;
    report.ome_status = ome_status;
    Ok(report)
}

/// Resolve a pending Suggestion (`Accept`, `AcceptAndLock`, `EditAndAccept`, `Reject`).
pub fn resolve_suggestion(
    root: &Path,
    scope: &MemoryScopeConfig,
    req: &ResolveSuggestionRequest,
) -> Result<Option<String>, String> {
    let suggestion = get_suggestion(root, &req.suggestion_id)?
        .ok_or_else(|| "未找到对应的审批建议".to_string())?;
    if suggestion.status != "pending" {
        return Err(format!("该建议已处理（当前状态：{}）", suggestion.status));
    }

    match req.action {
        ResolveAction::Accept | ResolveAction::AcceptAndLock | ResolveAction::EditAndAccept => {
            let content = match req.action {
                ResolveAction::EditAndAccept => req
                    .edited_content
                    .clone()
                    .unwrap_or_else(|| suggestion.after_content.clone()),
                _ => suggestion.after_content.clone(),
            };

            let abs_path: PathBuf = root.join(&suggestion.target_path);
            if let Some(parent) = abs_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
            }
            fs::write(&abs_path, &content)
                .map_err(|e| format!("写入审批内容到 {} 失败: {e}", suggestion.target_path))?;

            if matches!(req.action, ResolveAction::AcceptAndLock) {
                upsert_lock(
                    root,
                    "file",
                    &suggestion.target_path,
                    &suggestion.entry_key,
                    &content,
                    req.lock_reason.as_deref().or(Some("审批通过并锁定")),
                )?;
            }

            mark_suggestion_status(root, &req.suggestion_id, "accepted")?;
            commit_snapshot(
                root,
                &format!(
                    "feat(governance): accept suggestion for {}",
                    short_label(&suggestion.target_path)
                ),
            )
        }
        ResolveAction::Reject => {
            mark_suggestion_status(root, &req.suggestion_id, "rejected")?;

            if let Some(pat) = req
                .add_ingress_block_pattern
                .as_deref()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                let _ = upsert_ingress_rule(
                    root,
                    None,
                    &format!("审批拒绝拦截: {pat}"),
                    pat,
                    false,
                    "block",
                    true,
                );
            }

            if let Some(topic) = req
                .add_do_not_record_topic
                .as_deref()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                let _ = crate::memory_hub::add_do_not_record_topic(root, scope, topic);
            }

            Ok(None)
        }
    }
}

fn short_label(rel_path: &str) -> String {
    Path::new(rel_path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| rel_path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governance::db::set_review_mode;
    use tempfile::TempDir;

    #[test]
    fn locked_file_is_restored_and_ai_change_routed_to_suggestions() {
        let tmp = TempDir::new().unwrap();
        let scope = MemoryScopeConfig::default();
        fs::write(tmp.path().join(".gitignore"), ".shoushou/\n.index/\n").unwrap();
        let rel = "personal/global/users/stephen/user.md";
        let abs = tmp.path().join(rel);
        fs::create_dir_all(abs.parent().unwrap()).unwrap();

        let original = "---\nsummary: 坚定使用 DeepSeek + 本地向量\n---\n原始锁定内容\n";
        fs::write(&abs, original).unwrap();
        upsert_lock(tmp.path(), "file", rel, "file", original, Some("核心技术栈")).unwrap();

        let before = snapshot_governed_files(tmp.path(), &scope);

        // Simulate OME overwriting user.md
        let ai_rewrite = "---\nsummary: 改用其他服务\n---\nAI 误改内容\n";
        fs::write(&abs, ai_rewrite).unwrap();
        let after = snapshot_governed_files(tmp.path(), &scope);

        let report =
            reconcile_governed_changes(tmp.path(), "extract_user_profile", &before, &after)
                .unwrap();

        // Locked file restored immediately on disk, AI change queued as Suggestion
        assert_eq!(fs::read_to_string(&abs).unwrap(), original);
        assert_eq!(report.protected_locked_files, vec![rel.to_string()]);
        assert_eq!(report.staged_suggestions.len(), 1);
        assert_eq!(report.staged_suggestions[0].after_content, ai_rewrite);
    }

    #[test]
    fn strict_pre_approval_stages_even_unlocked_profile_updates() {
        let tmp = TempDir::new().unwrap();
        let scope = MemoryScopeConfig::default();
        fs::write(tmp.path().join(".gitignore"), ".shoushou/\n.index/\n").unwrap();
        set_review_mode(tmp.path(), &ReviewMode::StrictPreApproval).unwrap();

        let rel = "personal/global/users/stephen/user.md";
        let abs = tmp.path().join(rel);
        fs::create_dir_all(abs.parent().unwrap()).unwrap();
        let v1 = "---\nsummary: v1\n---\nv1\n";
        let v2 = "---\nsummary: v2\n---\nv2\n";
        fs::write(&abs, v1).unwrap();
        let before = snapshot_governed_files(tmp.path(), &scope);
        fs::write(&abs, v2).unwrap();
        let after = snapshot_governed_files(tmp.path(), &scope);

        let report =
            reconcile_governed_changes(tmp.path(), "extract_user_profile", &before, &after)
                .unwrap();
        assert_eq!(fs::read_to_string(&abs).unwrap(), v1);
        assert_eq!(report.staged_suggestions.len(), 1);

        // Accepting the suggestion writes v2 and commits to Git
        let sid = report.staged_suggestions[0].suggestion_id.clone();
        let commit = resolve_suggestion(
            tmp.path(),
            &scope,
            &ResolveSuggestionRequest {
                suggestion_id: sid,
                action: ResolveAction::AcceptAndLock,
                edited_content: None,
                lock_reason: Some("确认后锁定".into()),
                add_ingress_block_pattern: None,
                add_do_not_record_topic: None,
            },
        )
        .unwrap();
        assert!(commit.is_some());
        assert_eq!(fs::read_to_string(&abs).unwrap(), v2);
        assert_eq!(list_locks(tmp.path()).unwrap().len(), 1);
    }
}
