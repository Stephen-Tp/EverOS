//! Local EverOS Python process lifecycle manager.
//!
//! Safety invariants (see docs/shoushou-ever/02):
//! - Never blindly Attach to an existing server on port 8000 because `/health`
//!   does not return `EVEROS_ROOT`. Instead, perform a 3-way check:
//!     1. `<EVEROS_ROOT>/.shoushou/runtime.json` exists & matches `canonical_root`
//!     2. `GET /health` returns `pid` equal to `runtime.json.pid`
//!     3. OS process table (`sysinfo`) confirms `pid` command line references the
//!        same `canonical_root`
//!   If any check fails, allocate a clean free port (`18000+`) instead.
//! - Graceful shutdown always calls `POST /api/v2/cascade/quiesce` before
//!   terminating the managed child process and removing `runtime.json`.

use crate::config_mgr::{build_everos_env, ensure_ome_toml_exists, DesktopConfig};
use crate::everos_client::{EverosClient, EverosHealthResponse, HealthCapabilities};
use crate::storage_guard::ensure_data_root_initialized;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

const MAX_LOG_LINES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLockFile {
    pub pid: u32,
    pub port: u16,
    pub canonical_root: String,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EngineStateKind {
    Stopped,
    Starting,
    RunningManaged,
    Attached,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: EngineStateKind,
    pub pid: Option<u32>,
    pub port: Option<u16>,
    pub port_reassigned: bool,
    pub resolved_root: String,
    pub version: Option<String>,
    pub capabilities: HealthCapabilities,
    pub disabled_features: Vec<String>,
    pub last_error: Option<String>,
    pub detected_binary: Option<String>,
}

pub struct EverosProcessManager {
    child: Option<Child>,
    pub state: EngineStateKind,
    pub pid: Option<u32>,
    pub port: Option<u16>,
    pub port_reassigned: bool,
    pub resolved_root: Option<PathBuf>,
    pub version: Option<String>,
    pub capabilities: HealthCapabilities,
    pub disabled_features: Vec<String>,
    pub last_error: Option<String>,
    logs: Arc<Mutex<VecDeque<String>>>,
}

impl EverosProcessManager {
    pub fn new() -> Self {
        Self {
            child: None,
            state: EngineStateKind::Stopped,
            pid: None,
            port: None,
            port_reassigned: false,
            resolved_root: None,
            version: None,
            capabilities: HealthCapabilities::default(),
            disabled_features: Vec::new(),
            last_error: None,
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES))),
        }
    }

    pub fn push_log_line(logs: &Arc<Mutex<VecDeque<String>>>, line: String) {
        if let Ok(mut guard) = logs.lock() {
            if guard.len() >= MAX_LOG_LINES {
                guard.pop_front();
            }
            guard.push_back(line);
        }
    }

    pub fn get_logs(&self) -> Vec<String> {
        self.logs
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn status_snapshot(&self, cfg: &DesktopConfig) -> EngineStatus {
        let detected_binary = detect_everos_binary(cfg.everos_bin.as_deref())
            .map(|(cmd, args)| {
                if args.is_empty() {
                    cmd
                } else {
                    format!("{cmd} {}", args.join(" "))
                }
            });
        EngineStatus {
            state: self.state.clone(),
            pid: self.pid,
            port: self.port,
            port_reassigned: self.port_reassigned,
            resolved_root: self
                .resolved_root
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| cfg.everos_root.clone()),
            version: self.version.clone(),
            capabilities: self.capabilities.clone(),
            disabled_features: self.disabled_features.clone(),
            last_error: self.last_error.clone(),
            detected_binary,
        }
    }

    /// Refresh live health if a port is active.
    pub async fn refresh_health(&mut self, client: &EverosClient) {
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(exit)) = child.try_wait() {
                self.child = None;
                self.pid = None;
                self.state = EngineStateKind::Error;
                self.last_error = Some(format!("EverOS 子进程已异常退出（{exit}）"));
                if let Some(root) = &self.resolved_root {
                    remove_runtime_lock(root);
                }
                return;
            }
        }

        if let Some(port) = self.port {
            match client.health(port).await {
                Ok(h) => {
                    self.version = Some(h.version);
                    self.pid = Some(h.pid);
                    self.capabilities = h.capabilities;
                    self.disabled_features = h.disabled_features;
                    if self.state == EngineStateKind::Starting || self.state == EngineStateKind::Error {
                        self.state = if self.child.is_some() {
                            EngineStateKind::RunningManaged
                        } else {
                            EngineStateKind::Attached
                        };
                    }
                    self.last_error = None;
                }
                Err(err) => {
                    if self.state == EngineStateKind::RunningManaged || self.state == EngineStateKind::Attached {
                        self.state = EngineStateKind::Error;
                        self.last_error = Some(format!("引擎心跳中断：{err}"));
                    }
                }
            }
        }
    }

    /// Start (or safely Attach to) EverOS for `cfg.everos_root`.
    pub async fn start(
        &mut self,
        cfg: &DesktopConfig,
        client: &EverosClient,
    ) -> Result<EngineStatus, String> {
        // Already running?
        if matches!(
            self.state,
            EngineStateKind::RunningManaged | EngineStateKind::Attached
        ) {
            self.refresh_health(client).await;
            if matches!(
                self.state,
                EngineStateKind::RunningManaged | EngineStateKind::Attached
            ) {
                return Ok(self.status_snapshot(cfg));
            }
        }

        let canonical_root = ensure_data_root_initialized(&cfg.everos_root)?;
        ensure_ome_toml_exists(&canonical_root)?;
        self.resolved_root = Some(canonical_root.clone());
        self.last_error = None;
        self.port_reassigned = false;

        let preferred_port = cfg.preferred_port;

        // Step 1: Check whether preferred_port is already occupied
        let target_port = if is_port_free(preferred_port) {
            preferred_port
        } else {
            // Attempt 3-way safe Attach verification
            if let Some(health) = verify_safe_attach(&canonical_root, preferred_port, client).await {
                self.state = EngineStateKind::Attached;
                self.pid = Some(health.pid);
                self.port = Some(preferred_port);
                self.version = Some(health.version);
                self.capabilities = health.capabilities;
                self.disabled_features = health.disabled_features;
                Self::push_log_line(
                    &self.logs,
                    format!(
                        "[shoushou] 安全复用已有 EverOS 实例 (pid={}, port={}, root={})",
                        health.pid,
                        preferred_port,
                        canonical_root.display()
                    ),
                );
                return Ok(self.status_snapshot(cfg));
            }

            // Cannot safely attach -> pick clean free port in 18000..18100
            let fallback = find_free_port(18000, 18100)
                .ok_or_else(|| "默认端口已被其他进程占用，且 18000-18100 无可用端口".to_string())?;
            self.port_reassigned = true;
            Self::push_log_line(
                &self.logs,
                format!(
                    "[shoushou] 端口 {preferred_port} 已被非同源进程占用，拒绝盲目 Attach，自动改用独立端口 {fallback}"
                ),
            );
            fallback
        };

        // Step 2: Locate EverOS executable
        let (bin, mut prefix_args) = detect_everos_binary(cfg.everos_bin.as_deref()).ok_or_else(|| {
            "未检测到 everos 可执行文件。请先在源码目录执行 `uv sync` 或在设置中指定 everos 路径。"
                .to_string()
        })?;

        prefix_args.extend([
            "server".to_string(),
            "start".to_string(),
            "--root".to_string(),
            canonical_root.to_string_lossy().to_string(),
            "--host".to_string(),
            "127.0.0.1".to_string(),
            "--port".to_string(),
            target_port.to_string(),
        ]);

        let env_map = build_everos_env(cfg, &canonical_root, target_port);

        let mut cmd = Command::new(&bin);
        cmd.args(&prefix_args)
            .envs(&env_map)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        self.state = EngineStateKind::Starting;
        Self::push_log_line(
            &self.logs,
            format!("[shoushou] 启动命令: {bin} {}", prefix_args.join(" ")),
        );

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("无法拉起 EverOS 进程 ({bin}): {e}"))?;
        let spawned_pid = child.id().unwrap_or(0);

        // Stream stdout/stderr into the ring buffer
        if let Some(stdout) = child.stdout.take() {
            let logs = Arc::clone(&self.logs);
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    Self::push_log_line(&logs, line);
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let logs = Arc::clone(&self.logs);
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    Self::push_log_line(&logs, format!("[stderr] {line}"));
                }
            });
        }

        // Write runtime.json immediately with child PID
        write_runtime_lock(
            &canonical_root,
            &RuntimeLockFile {
                pid: spawned_pid,
                port: target_port,
                canonical_root: canonical_root.to_string_lossy().to_string(),
                started_at: Utc::now().to_rfc3339(),
            },
        )?;

        self.child = Some(child);
        self.pid = Some(spawned_pid);
        self.port = Some(target_port);

        // Poll /health for up to 15 seconds until ready
        for _ in 0..30 {
            if let Some(c) = self.child.as_mut() {
                if let Ok(Some(exit)) = c.try_wait() {
                    // Brief pause so async stderr/stdout readers drain final traceback lines
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    self.child = None;
                    self.pid = None;
                    self.state = EngineStateKind::Error;
                    remove_runtime_lock(&canonical_root);
                    let tail: Vec<String> = self
                        .get_logs()
                        .into_iter()
                        .rev()
                        .take(6)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    let detail = if tail.is_empty() {
                        String::new()
                    } else {
                        format!("\n\n最近日志：\n{}", tail.join("\n"))
                    };
                    let msg = format!("EverOS 启动后立即退出（{exit}）。{detail}");
                    self.last_error = Some(msg.clone());
                    return Err(msg);
                }
            }

            if let Ok(h) = client.health(target_port).await {
                // Update runtime.json with the exact server PID returned by /health
                let _ = write_runtime_lock(
                    &canonical_root,
                    &RuntimeLockFile {
                        pid: h.pid,
                        port: target_port,
                        canonical_root: canonical_root.to_string_lossy().to_string(),
                        started_at: Utc::now().to_rfc3339(),
                    },
                );
                self.pid = Some(h.pid);
                self.version = Some(h.version);
                self.capabilities = h.capabilities;
                self.disabled_features = h.disabled_features;
                self.state = EngineStateKind::RunningManaged;
                self.last_error = None;
                return Ok(self.status_snapshot(cfg));
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        let timeout_msg = "EverOS 进程已启动但 15 秒内未响应 /health，请检查模型配置或引擎日志。".to_string();
        self.last_error = Some(timeout_msg.clone());
        Err(timeout_msg)
    }

    /// Gracefully quiesce cascade and stop the managed EverOS process.
    pub async fn stop(&mut self, client: &EverosClient) {
        if let Some(port) = self.port {
            Self::push_log_line(
                &self.logs,
                format!("[shoushou] 正在优雅排空索引队列 (POST /api/v2/cascade/quiesce on :{port})..."),
            );
            let _ = client.quiesce(port).await;
        }

        if let Some(mut child) = self.child.take() {
            #[cfg(unix)]
            if let Some(pid) = child.id() {
                let _ = std::process::Command::new("kill")
                    .args(["-TERM", &pid.to_string()])
                    .status();
            }

            // Wait up to 4 seconds for clean exit, then force kill
            let exited = tokio::time::timeout(Duration::from_secs(4), child.wait()).await;
            if exited.is_err() {
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
            if let Some(root) = &self.resolved_root {
                remove_runtime_lock(root);
            }
        }

        self.pid = None;
        self.port = None;
        self.port_reassigned = false;
        self.state = EngineStateKind::Stopped;
        Self::push_log_line(&self.logs, "[shoushou] EverOS 引擎已安全停止。".to_string());
    }
}

// ── Runtime Lock & 3-Way Safe Attach Verification ────────────────────────────

pub fn runtime_lock_path(root: &Path) -> PathBuf {
    root.join(".shoushou").join("runtime.json")
}

pub fn write_runtime_lock(root: &Path, lock: &RuntimeLockFile) -> Result<(), String> {
    let path = runtime_lock_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("无法创建 .shoushou 目录: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(lock).map_err(|e| format!("序列化 runtime.json 失败: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("写入 runtime.json 临时文件失败: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("原子替换 runtime.json 失败: {e}"))
}

pub fn read_runtime_lock(root: &Path) -> Option<RuntimeLockFile> {
    let raw = fs::read_to_string(runtime_lock_path(root)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn remove_runtime_lock(root: &Path) {
    let _ = fs::remove_file(runtime_lock_path(root));
}

/// Pure validation helper used by both production code and unit tests.
pub fn matches_attach_criteria(
    lock: &RuntimeLockFile,
    expected_canonical_root: &Path,
    expected_port: u16,
    health_pid: u32,
    process_cmdline: &[String],
) -> bool {
    let expected_root_str = expected_canonical_root.to_string_lossy();
    if lock.port != expected_port {
        return false;
    }
    if lock.pid != health_pid {
        return false;
    }
    if lock.canonical_root != expected_root_str {
        return false;
    }
    // Check that the OS process command line references the same canonical root
    let joined = process_cmdline.join(" ");
    joined.contains(expected_root_str.as_ref())
}

async fn verify_safe_attach(
    canonical_root: &Path,
    port: u16,
    client: &EverosClient,
) -> Option<EverosHealthResponse> {
    let lock = read_runtime_lock(canonical_root)?;
    let health = client.health(port).await.ok()?;

    let mut sys = System::new();
    let pid = Pid::from_u32(health.pid);
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    let proc_info = sys.process(pid)?;
    let cmdline: Vec<String> = proc_info
        .cmd()
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();

    if matches_attach_criteria(&lock, canonical_root, port, health.pid, &cmdline) {
        Some(health)
    } else {
        None
    }
}

pub fn is_port_free(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

pub fn find_free_port(start: u16, end: u16) -> Option<u16> {
    (start..=end).find(|&p| is_port_free(p))
}

/// Detect the local `everos` CLI binary in order of preference.
pub fn detect_everos_binary(explicit: Option<&str>) -> Option<(String, Vec<String>)> {
    if let Some(custom) = explicit.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if Path::new(custom).exists() {
            return Some((custom.to_string(), vec![]));
        }
    }

    let candidates = [
        "/Volumes/SSD/EverOS/.venv/bin/everos",
        "../../.venv/bin/everos",
        "../../../.venv/bin/everos",
    ];
    for c in candidates {
        let p = Path::new(c);
        if p.is_file() {
            let resolved = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
            return Some((resolved.to_string_lossy().to_string(), vec![]));
        }
    }

    // Search PATH for `everos`
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("everos");
            if candidate.is_file() {
                return Some((candidate.to_string_lossy().to_string(), vec![]));
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn safe_attach_requires_all_three_signals_to_match() {
        let root = PathBuf::from("/Volumes/SSD/EverOS-data");
        let lock = RuntimeLockFile {
            pid: 4242,
            port: 8000,
            canonical_root: "/Volumes/SSD/EverOS-data".to_string(),
            started_at: "2026-12-04T00:00:00Z".to_string(),
        };
        let valid_cmd = vec![
            "everos".to_string(),
            "server".to_string(),
            "start".to_string(),
            "--root".to_string(),
            "/Volumes/SSD/EverOS-data".to_string(),
        ];

        assert!(matches_attach_criteria(&lock, &root, 8000, 4242, &valid_cmd));
        // Wrong PID
        assert!(!matches_attach_criteria(&lock, &root, 8000, 9999, &valid_cmd));
        // Different root in process command line
        let other_cmd = vec![
            "everos".to_string(),
            "server".to_string(),
            "start".to_string(),
            "--root".to_string(),
            "/tmp/other-root".to_string(),
        ];
        assert!(!matches_attach_criteria(&lock, &root, 8000, 4242, &other_cmd));
        // Wrong port
        assert!(!matches_attach_criteria(&lock, &root, 8001, 4242, &valid_cmd));
    }

    #[test]
    fn runtime_lock_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let lock = RuntimeLockFile {
            pid: 1234,
            port: 8000,
            canonical_root: tmp.path().to_string_lossy().to_string(),
            started_at: "2026-12-04T00:00:00Z".to_string(),
        };
        write_runtime_lock(tmp.path(), &lock).unwrap();
        let read = read_runtime_lock(tmp.path()).unwrap();
        assert_eq!(read.pid, 1234);
        assert_eq!(read.port, 8000);
        remove_runtime_lock(tmp.path());
        assert!(read_runtime_lock(tmp.path()).is_none());
    }
}
