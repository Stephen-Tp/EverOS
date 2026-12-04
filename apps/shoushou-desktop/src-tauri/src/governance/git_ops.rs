//! Implicit local Git version history, Diff viewer, and one-click rollback
//! over `<EVEROS_ROOT>` Markdown truth files.
//!
//! Uses `.gitignore` (created by `storage_guard`) so `.index/`, `.tmp/`,
//! `.shoushou/`, and `everos.toml` are never committed.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitSummary {
    pub hash: String,
    pub short_hash: String,
    pub message: String,
    pub timestamp: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDiffLine {
    /// `"add" | "del" | "hunk" | "meta" | "ctx"`
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitDiff {
    pub hash: String,
    pub message: String,
    pub lines: Vec<GitDiffLine>,
}

fn run_git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| format!("无法执行 git 命令: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("git {} 失败: {}", args.join(" "), stderr));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Ensure `<EVEROS_ROOT>/.git` exists and has local author identity configured.
pub fn ensure_git_repo(root: &Path) -> Result<(), String> {
    if !root.join(".git").exists() {
        run_git(root, &["init"])?;
        run_git(root, &["config", "user.name", "兽兽Ever"])?;
        run_git(root, &["config", "user.email", "local@shoushou.ever"])?;
        run_git(root, &["config", "core.quotepath", "false"])?;
    }
    Ok(())
}

/// Stage all tracked/untracked Markdown truth files (respecting `.gitignore`)
/// and create a commit if there are staged changes. Returns the commit hash if
/// a new commit was created.
pub fn commit_snapshot(root: &Path, message: &str) -> Result<Option<String>, String> {
    ensure_git_repo(root)?;
    run_git(root, &["add", "-A"])?;

    let status = run_git(root, &["status", "--porcelain"])?;
    if status.trim().is_empty() {
        return Ok(None);
    }

    run_git(
        root,
        &[
            "-c",
            "user.name=兽兽Ever",
            "-c",
            "user.email=local@shoushou.ever",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "--no-verify",
            "-m",
            message,
        ],
    )?;
    let hash = run_git(root, &["rev-parse", "HEAD"])?.trim().to_string();
    Ok(Some(hash))
}

/// List recent Git commits in `<EVEROS_ROOT>`.
pub fn list_commits(root: &Path, limit: usize) -> Result<Vec<GitCommitSummary>, String> {
    ensure_git_repo(root)?;
    // Empty repo with no HEAD yet
    if run_git(root, &["rev-parse", "--verify", "HEAD"]).is_err() {
        return Ok(vec![]);
    }

    let limit_arg = format!("-n{limit}");
    let out = run_git(
        root,
        &[
            "log",
            &limit_arg,
            "--name-only",
            "--pretty=format:===COMMIT===%n%H%n%h%n%aI%n%s",
        ],
    )?;

    let mut commits = Vec::new();
    for block in out.split("===COMMIT===\n").skip(1) {
        let mut lines = block.lines();
        let Some(hash) = lines.next() else { continue };
        let Some(short_hash) = lines.next() else { continue };
        let Some(timestamp) = lines.next() else { continue };
        let Some(message) = lines.next() else { continue };
        let files: Vec<String> = lines
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(|l| l.to_string())
            .collect();
        commits.push(GitCommitSummary {
            hash: hash.to_string(),
            short_hash: short_hash.to_string(),
            message: message.to_string(),
            timestamp: timestamp.to_string(),
            files,
        });
    }

    Ok(commits)
}

/// Return line-by-line unified diff for a specific commit.
pub fn get_commit_diff(root: &Path, commit_hash: &str) -> Result<GitCommitDiff, String> {
    ensure_git_repo(root)?;
    let message = run_git(root, &["show", "-s", "--format=%s", commit_hash])?
        .trim()
        .to_string();
    let raw = run_git(root, &["show", "--format=", "--unified=3", commit_hash])?;

    let lines = raw
        .lines()
        .map(|l| {
            let kind = if l.starts_with("+++")
                || l.starts_with("---")
                || l.starts_with("diff --git")
                || l.starts_with("index ")
                || l.starts_with("new file")
                || l.starts_with("deleted file")
            {
                "meta"
            } else if l.starts_with("@@") {
                "hunk"
            } else if l.starts_with('+') {
                "add"
            } else if l.starts_with('-') {
                "del"
            } else {
                "ctx"
            };
            GitDiffLine {
                kind: kind.to_string(),
                text: l.to_string(),
            }
        })
        .collect();

    Ok(GitCommitDiff {
        hash: commit_hash.to_string(),
        message,
        lines,
    })
}

/// Non-destructively restore either a single file or the entire Markdown tree
/// to its state at `target_commit`, then record a new `revert(...)` snapshot
/// commit so the rollback itself is traceable and reversible.
pub fn rollback_to_commit(
    root: &Path,
    target_commit: &str,
    rel_file: Option<&str>,
) -> Result<Option<String>, String> {
    ensure_git_repo(root)?;
    match rel_file.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(file) => {
            run_git(root, &["checkout", target_commit, "--", file])?;
            commit_snapshot(
                root,
                &format!(
                    "revert(memory): restore {file} to {}",
                    &target_commit[..target_commit.len().min(7)]
                ),
            )
        }
        None => {
            // Restore all tracked paths to `target_commit` snapshot cleanly
            run_git(root, &["checkout", target_commit, "--", "."])?;
            commit_snapshot(
                root,
                &format!(
                    "revert(memory): rollback snapshot to {}",
                    &target_commit[..target_commit.len().min(7)]
                ),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn commit_diff_and_rollback_roundtrip() {
        let tmp = TempDir::new().unwrap();
        fs::write(tmp.path().join(".gitignore"), ".index/\n.shoushou/\neveros.toml\n").unwrap();
        fs::create_dir_all(tmp.path().join("personal/global/users/stephen")).unwrap();
        let user_md = tmp.path().join("personal/global/users/stephen/user.md");

        fs::write(&user_md, "---\nsummary: 偏好 Rust 与 DeepSeek\n---\n偏好 Rust\n").unwrap();
        let c1 = commit_snapshot(tmp.path(), "feat(memory): initial user.md")
            .unwrap()
            .expect("c1 created");

        fs::write(&user_md, "---\nsummary: 被误改的画像\n---\n误改内容\n").unwrap();
        let c2 = commit_snapshot(tmp.path(), "feat(memory): erroneous update")
            .unwrap()
            .expect("c2 created");

        let diff = get_commit_diff(tmp.path(), &c2).unwrap();
        assert!(diff.lines.iter().any(|l| l.kind == "add" && l.text.contains("误改内容")));
        assert!(diff.lines.iter().any(|l| l.kind == "del" && l.text.contains("偏好 Rust")));

        let c3 = rollback_to_commit(tmp.path(), &c1, None).unwrap();
        assert!(c3.is_some());
        let restored = fs::read_to_string(&user_md).unwrap();
        assert!(restored.contains("偏好 Rust 与 DeepSeek"));

        let history = list_commits(tmp.path(), 10).unwrap();
        assert_eq!(history.len(), 3);
        assert!(history[0].message.starts_with("revert(memory):"));
    }
}
