//! Storage root validation and initialization guards.
//!
//! Enforces two non-negotiable safety invariants from the ShoushouEver specs:
//! 1. External macOS volumes (`/Volumes/<Vol>/...`) must be mounted before use,
//!    preventing the app from accidentally creating an empty folder shadowing a
//!    mount point.
//! 2. `EVEROS_ROOT` must never point inside an EverOS Git source repository or
//!    its shipped `data/` directory.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageValidationResult {
    pub valid: bool,
    pub resolved_path: String,
    pub exists: bool,
    pub external_volume: Option<String>,
    pub volume_mounted: Option<bool>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Expand leading `~` to the current user's home directory.
pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(trimmed));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

/// Extract the macOS external volume name if `path` starts with `/Volumes/<name>`.
pub fn extract_macos_volume(path: &Path) -> Option<String> {
    let mut comps = path.components();
    match (comps.next(), comps.next(), comps.next()) {
        (Some(Component::RootDir), Some(Component::Normal(v)), Some(Component::Normal(name)))
            if v == "Volumes" =>
        {
            Some(name.to_string_lossy().to_string())
        }
        _ => None,
    }
}

/// Returns `true` if `path` is equal to or nested inside a Git repository that
/// looks like an EverOS (or general source) checkout.
pub fn find_enclosing_source_repo(path: &Path) -> Option<PathBuf> {
    let mut cursor = Some(path);
    while let Some(dir) = cursor {
        let has_git = dir.join(".git").exists();
        let is_everos_repo =
            dir.join("pyproject.toml").exists() && dir.join("src").join("everos").exists();
        if is_everos_repo || (has_git && (dir.join("pyproject.toml").exists() || dir.join("Cargo.toml").exists())) {
            return Some(dir.to_path_buf());
        }
        cursor = dir.parent();
    }
    None
}

/// Validate a candidate `EVEROS_ROOT` path before initializing or starting EverOS.
pub fn validate_everos_root(raw_path: &str) -> StorageValidationResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if raw_path.trim().is_empty() {
        return StorageValidationResult {
            valid: false,
            resolved_path: String::new(),
            exists: false,
            external_volume: None,
            volume_mounted: None,
            errors: vec!["存储目录不能为空".to_string()],
            warnings,
        };
    }

    let expanded = expand_tilde(raw_path);
    let normalized = if expanded.exists() {
        expanded.canonicalize().unwrap_or_else(|_| expanded.clone())
    } else {
        expanded.clone()
    };

    if !normalized.is_absolute() {
        errors.push("存储目录必须为绝对路径（可使用 ~ 开头）".to_string());
    }

    // 1. External volume mount check (`/Volumes/<name>/...`)
    let external_volume = extract_macos_volume(&normalized);
    let volume_mounted = external_volume.as_ref().map(|vol| {
        let mount_path = Path::new("/Volumes").join(vol);
        let mounted = mount_path.is_dir();
        if !mounted {
            errors.push(format!(
                "外置磁盘卷 /Volumes/{vol} 当前未挂载，已阻止启动以避免覆盖挂载点。请先接入外置 SSD 或切换存储目录。"
            ));
        }
        mounted
    });

    // 2. Reject any path inside an EverOS / source Git repository
    if let Some(repo_root) = find_enclosing_source_repo(&normalized) {
        errors.push(format!(
            "运行数据目录不能位于源码仓库内部（检测到源码仓库：{}）。请改用独立平级目录，例如 /Volumes/SSD/EverOS-data。",
            repo_root.display()
        ));
    }

    let exists = normalized.exists();
    if exists && !normalized.is_dir() {
        errors.push("所选路径已存在但不是文件夹".to_string());
    }

    if !exists && errors.is_empty() {
        warnings.push("该目录尚不存在，保存或启动时将自动创建。".to_string());
    }

    StorageValidationResult {
        valid: errors.is_empty(),
        resolved_path: normalized.to_string_lossy().to_string(),
        exists,
        external_volume,
        volume_mounted,
        errors,
        warnings,
    }
}

/// Ensure `<EVEROS_ROOT>` and `<EVEROS_ROOT>/.shoushou/` exist along with a
/// privacy-safe `.gitignore` (excluding `everos.toml`, `.index/`, `.tmp/`, `.shoushou/`).
pub fn ensure_data_root_initialized(raw_path: &str) -> Result<PathBuf, String> {
    let check = validate_everos_root(raw_path);
    if !check.valid {
        return Err(check.errors.join("；"));
    }

    let root = PathBuf::from(&check.resolved_path);
    fs::create_dir_all(root.join(".shoushou").join("backups"))
        .map_err(|e| format!("无法创建运行数据目录 {}: {e}", root.display()))?;

    let gitignore_path = root.join(".gitignore");
    if !gitignore_path.exists() {
        let content = "\
# Managed by 兽兽Ever — keep only Markdown truth files in Git history
.index/
.tmp/
.shoushou/
everos.toml
*.db
*.db-wal
*.db-shm
.DS_Store
";
        fs::write(&gitignore_path, content)
            .map_err(|e| format!("无法写入 .gitignore: {e}"))?;
    }

    Ok(root.canonicalize().unwrap_or(root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn rejects_everos_source_repo_and_its_data_subdir() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("EverOS");
        fs::create_dir_all(repo.join("src").join("everos")).unwrap();
        fs::create_dir_all(repo.join("data")).unwrap();
        fs::write(repo.join("pyproject.toml"), "[project]\nname = 'everos'\n").unwrap();

        let root_check = validate_everos_root(repo.to_str().unwrap());
        assert!(!root_check.valid);
        assert!(root_check.errors.iter().any(|e| e.contains("源码仓库内部")));

        let data_sub = repo.join("data");
        let sub_check = validate_everos_root(data_sub.to_str().unwrap());
        assert!(!sub_check.valid);
        assert!(sub_check.errors.iter().any(|e| e.contains("源码仓库内部")));

        // Sibling EverOS-data directory must be accepted
        let sibling_data = tmp.path().join("EverOS-data");
        let sibling_check = validate_everos_root(sibling_data.to_str().unwrap());
        assert!(sibling_check.valid, "errors: {:?}", sibling_check.errors);
    }

    #[test]
    fn detects_unmounted_macos_volume() {
        let vol = extract_macos_volume(Path::new("/Volumes/NonExistentSSD999/EverOS-data"));
        assert_eq!(vol.as_deref(), Some("NonExistentSSD999"));

        let res = validate_everos_root("/Volumes/NonExistentSSD999/EverOS-data");
        assert!(!res.valid);
        assert_eq!(res.volume_mounted, Some(false));
        assert!(res.errors.iter().any(|e| e.contains("未挂载")));
    }

    #[test]
    fn initializes_data_root_with_safe_gitignore() {
        let tmp = TempDir::new().unwrap();
        let data_root = tmp.path().join("EverOS-data");
        let created = ensure_data_root_initialized(data_root.to_str().unwrap()).unwrap();
        assert!(created.join(".shoushou").join("backups").is_dir());
        let gi = fs::read_to_string(created.join(".gitignore")).unwrap();
        assert!(gi.contains("everos.toml"));
        assert!(gi.contains(".index/"));
        assert!(gi.contains(".shoushou/"));
    }
}
