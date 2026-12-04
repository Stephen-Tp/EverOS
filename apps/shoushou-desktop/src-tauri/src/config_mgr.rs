//! Desktop configuration, Keychain credential management, `everos.toml`
//! rendering, Ollama model discovery, and Model Doctor diagnostics.
//!
//! Security & compatibility contract (see docs/shoushou-ever/06):
//! - EverOS's TOML loader does NOT expand `${VAR}` placeholders.
//! - API keys are NEVER written to `everos.toml` (left as `api_key = ""`).
//! - Instead, secrets are stored in macOS Keychain via `keyring` and injected
//!   into the EverOS child process via `EVEROS_LLM__API_KEY` (and optional
//!   embedding/rerank env vars).

use crate::storage_guard::ensure_data_root_initialized;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const KEYRING_SERVICE: &str = "ai.shoushou.ever";
const LLM_KEY_ACCOUNT: &str = "everos_llm_api_key";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelTemplateId {
    /// DeepSeek API (LLM) + Local Ollama Embedding + Local Rerank (Full Knowledge, local search)
    DeepseekLocalFull,
    /// DeepSeek API (LLM) + Local Ollama Embedding (No Rerank, Knowledge degraded)
    DeepseekLocalLite,
    /// Pure Local Ollama / MLX (Zero external egress)
    PureLocal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryScopeConfig {
    pub app_id: String,
    pub project_id: String,
    pub user_id: String,
}

impl Default for MemoryScopeConfig {
    fn default() -> Self {
        Self {
            app_id: "personal".to_string(),
            project_id: "global".to_string(),
            user_id: "stephen".to_string(),
        }
    }
}

impl MemoryScopeConfig {
    /// Map `(app_id, project_id)` to EverOS's on-disk directory segments.
    pub fn disk_segments(&self) -> (String, String) {
        let app_dir = if self.app_id == "default" {
            "default_app".to_string()
        } else {
            self.app_id.clone()
        };
        let proj_dir = if self.project_id == "default" {
            "default_project".to_string()
        } else {
            self.project_id.clone()
        };
        (app_dir, proj_dir)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRoutingConfig {
    pub template_id: ModelTemplateId,
    pub timezone: String,
    // LLM
    pub llm_model: String,
    pub llm_base_url: String,
    pub llm_response_format_mode: String,
    pub llm_timeout_seconds: f64,
    pub llm_uses_local_endpoint: bool,
    // Embedding
    pub embedding_enabled: bool,
    pub embedding_model: String,
    pub embedding_base_url: String,
    pub embedding_dim: usize,
    // Rerank
    pub rerank_enabled: bool,
    pub rerank_provider: String,
    pub rerank_model: String,
    pub rerank_base_url: String,
}

impl ModelRoutingConfig {
    pub fn from_template(template_id: ModelTemplateId) -> Self {
        match template_id {
            ModelTemplateId::DeepseekLocalFull => Self {
                template_id,
                timezone: "Asia/Shanghai".to_string(),
                llm_model: "deepseek-chat".to_string(),
                llm_base_url: "https://api.deepseek.com/v1".to_string(),
                llm_response_format_mode: "json_object".to_string(),
                llm_timeout_seconds: 60.0,
                llm_uses_local_endpoint: false,
                embedding_enabled: true,
                embedding_model: "qwen3-embedding:0.6b".to_string(),
                embedding_base_url: "http://127.0.0.1:11434/v1".to_string(),
                embedding_dim: 1024,
                rerank_enabled: true,
                rerank_provider: "vllm".to_string(),
                rerank_model: "bge-reranker-v2-m3".to_string(),
                rerank_base_url: "http://127.0.0.1:11435/v1".to_string(),
            },
            ModelTemplateId::DeepseekLocalLite => Self {
                template_id,
                timezone: "Asia/Shanghai".to_string(),
                llm_model: "deepseek-chat".to_string(),
                llm_base_url: "https://api.deepseek.com/v1".to_string(),
                llm_response_format_mode: "json_object".to_string(),
                llm_timeout_seconds: 60.0,
                llm_uses_local_endpoint: false,
                embedding_enabled: true,
                embedding_model: "qwen3-embedding:0.6b".to_string(),
                embedding_base_url: "http://127.0.0.1:11434/v1".to_string(),
                embedding_dim: 1024,
                rerank_enabled: false,
                rerank_provider: "vllm".to_string(),
                rerank_model: "bge-reranker-v2-m3".to_string(),
                rerank_base_url: "http://127.0.0.1:11435/v1".to_string(),
            },
            ModelTemplateId::PureLocal => Self {
                template_id,
                timezone: "Asia/Shanghai".to_string(),
                llm_model: "qwen3:14b".to_string(),
                llm_base_url: "http://127.0.0.1:11434/v1".to_string(),
                llm_response_format_mode: "json_object".to_string(),
                llm_timeout_seconds: 180.0,
                llm_uses_local_endpoint: true,
                embedding_enabled: true,
                embedding_model: "qwen3-embedding:0.6b".to_string(),
                embedding_base_url: "http://127.0.0.1:11434/v1".to_string(),
                embedding_dim: 1024,
                rerank_enabled: true,
                rerank_provider: "vllm".to_string(),
                rerank_model: "bge-reranker-v2-m3".to_string(),
                rerank_base_url: "http://127.0.0.1:11435/v1".to_string(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopConfig {
    pub onboarding_completed: bool,
    pub everos_root: String,
    pub everos_bin: Option<String>,
    pub preferred_port: u16,
    pub memory_scope: MemoryScopeConfig,
    pub models: ModelRoutingConfig,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        let default_root = dirs::home_dir()
            .map(|h| h.join(".everos").to_string_lossy().to_string())
            .unwrap_or_else(|| "~/.everos".to_string());
        Self {
            onboarding_completed: false,
            everos_root: default_root,
            everos_bin: None,
            preferred_port: 8000,
            memory_scope: MemoryScopeConfig::default(),
            models: ModelRoutingConfig::from_template(ModelTemplateId::DeepseekLocalFull),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedConfigPayload {
    pub config: DesktopConfig,
    pub has_llm_api_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaModelInfo {
    pub name: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeStatus {
    pub name: String,
    pub enabled: bool,
    pub ok: bool,
    pub latency_ms: u64,
    pub message: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDoctorReport {
    pub llm: ProbeStatus,
    pub embedding: ProbeStatus,
    pub rerank: ProbeStatus,
    pub knowledge_ready: bool,
}

/// Location of the desktop app's own metadata file (outside `EVEROS_ROOT`).
pub fn desktop_config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("shoushou-ever").join("desktop-config.json")
}

pub fn load_desktop_config() -> DesktopConfig {
    let path = desktop_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<DesktopConfig>(&raw) {
            return parsed;
        }
    }
    DesktopConfig::default()
}

pub fn save_desktop_config(cfg: &DesktopConfig) -> Result<(), String> {
    let path = desktop_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("无法创建配置目录: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("配置序列化失败: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("写入桌面配置失败: {e}"))
}

// ── Keychain / Secret Management ─────────────────────────────────────────────

pub fn save_llm_api_key(key: &str) -> Result<(), String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return delete_llm_api_key();
    }
    let entry = keyring::Entry::new(KEYRING_SERVICE, LLM_KEY_ACCOUNT)
        .map_err(|e| format!("初始化系统钥匙串失败: {e}"))?;
    entry
        .set_password(trimmed)
        .map_err(|e| format!("保存 API Key 到钥匙串失败: {e}"))
}

pub fn delete_llm_api_key() -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, LLM_KEY_ACCOUNT)
        .map_err(|e| format!("初始化系统钥匙串失败: {e}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("清除钥匙串 API Key 失败: {e}")),
    }
}

pub fn get_llm_api_key() -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, LLM_KEY_ACCOUNT).ok()?;
    match entry.get_password() {
        Ok(pw) if !pw.trim().is_empty() => Some(pw),
        _ => std::env::var("EVEROS_LLM__API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty()),
    }
}

pub fn has_llm_api_key() -> bool {
    get_llm_api_key().is_some()
}

/// Build the environment variable map injected into the spawned EverOS process.
pub fn build_everos_env(cfg: &DesktopConfig, resolved_root: &Path, port: u16) -> HashMap<String, String> {
    let mut env = HashMap::new();
    env.insert(
        "EVEROS_ROOT".to_string(),
        resolved_root.to_string_lossy().to_string(),
    );
    env.insert("EVEROS_API__HOST".to_string(), "127.0.0.1".to_string());
    env.insert("EVEROS_API__PORT".to_string(), port.to_string());

    // Persist tiktoken o200k_base encoding cache inside EVEROS_ROOT/.shoushou/
    // so macOS /tmp cleanup on reboot does not trigger repeated network downloads.
    let tiktoken_dir = resolved_root.join(".shoushou").join("tiktoken_cache");
    let _ = fs::create_dir_all(&tiktoken_dir);
    env.insert(
        "TIKTOKEN_CACHE_DIR".to_string(),
        tiktoken_dir.to_string_lossy().to_string(),
    );

    if cfg.models.llm_uses_local_endpoint {
        env.insert("EVEROS_LLM__API_KEY".to_string(), "local".to_string());
    } else if let Some(secret) = get_llm_api_key() {
        env.insert("EVEROS_LLM__API_KEY".to_string(), secret);
    }

    env
}

/// Render a clean, valid `<EVEROS_ROOT>/everos.toml` without plaintext API keys
/// or unexpanded `${VAR}` placeholders.
pub fn render_everos_toml(cfg: &DesktopConfig, port: u16) -> String {
    let m = &cfg.models;
    let llm_api_key_value = if m.llm_uses_local_endpoint {
        "local"
    } else {
        ""
    };

    let mut out = format!(
        "\
# Generated by 兽兽Ever Desktop — do not store plaintext cloud API keys here.
# Cloud LLM API keys are injected at runtime from macOS Keychain via EVEROS_LLM__API_KEY.

[memory]
timezone = {tz:?}

[api]
host = \"127.0.0.1\"
port = {port}

[tokenizer]
name = \"jieba\"

[llm]
model = {llm_model:?}
api_key = {llm_api_key:?}
base_url = {llm_base_url:?}
response_format_mode = {resp_mode:?}
timeout_seconds = {timeout}
",
        tz = m.timezone,
        port = port,
        llm_model = m.llm_model,
        llm_api_key = llm_api_key_value,
        llm_base_url = m.llm_base_url,
        resp_mode = m.llm_response_format_mode,
        timeout = m.llm_timeout_seconds,
    );

    if m.embedding_enabled {
        out.push_str(&format!(
            "\n[embedding]\nmodel = {:?}\napi_key = \"local\"\nbase_url = {:?}\ndim = {}\n",
            m.embedding_model, m.embedding_base_url, m.embedding_dim
        ));
    }

    if m.rerank_enabled {
        out.push_str(&format!(
            "\n[rerank]\nprovider = {:?}\nmodel = {:?}\napi_key = \"local\"\nbase_url = {:?}\n",
            m.rerank_provider, m.rerank_model, m.rerank_base_url
        ));
    }

    out
}

const DEFAULT_OME_TOML: &str = r#"# EverOS OME (Offline Memory Engine) — strategy configuration.
# Seeded automatically by 兽兽Ever Desktop. Safe to edit; hot-reloaded within ~2s.
#
# [strategies.extract_user_profile]
# enabled = true
#
# [strategies.reflect_episodes]
# enabled = false
# cron = "0 2 * * 1"
"#;

/// Seed `<EVEROS_ROOT>/ome.toml` if absent (never overwrites user edits).
pub fn ensure_ome_toml_exists(root: &Path) -> Result<(), String> {
    let ome_path = root.join("ome.toml");
    if !ome_path.exists() {
        fs::write(&ome_path, DEFAULT_OME_TOML)
            .map_err(|e| format!("写入默认 ome.toml 失败: {e}"))?;
    }
    Ok(())
}

/// Persist both desktop settings and `<EVEROS_ROOT>/everos.toml` (+ default `ome.toml`).
pub fn apply_and_write_configs(
    cfg: &DesktopConfig,
    new_llm_api_key: Option<&str>,
) -> Result<PathBuf, String> {
    let root = ensure_data_root_initialized(&cfg.everos_root)?;
    if let Some(key) = new_llm_api_key {
        if !key.trim().is_empty() {
            save_llm_api_key(key)?;
        }
    }

    let toml_text = render_everos_toml(cfg, cfg.preferred_port);
    // Validate syntax before writing to disk
    toml::from_str::<toml::Value>(&toml_text)
        .map_err(|e| format!("生成的 everos.toml 语法校验失败: {e}"))?;

    fs::write(root.join("everos.toml"), toml_text)
        .map_err(|e| format!("写入 everos.toml 失败: {e}"))?;
    ensure_ome_toml_exists(&root)?;

    save_desktop_config(cfg)?;
    Ok(root)
}

// ── Ollama Discovery & Model Doctor ──────────────────────────────────────────

pub async fn discover_ollama_models(ollama_host: Option<&str>) -> Result<Vec<OllamaModelInfo>, String> {
    let host = ollama_host
        .unwrap_or("http://127.0.0.1:11434")
        .trim_end_matches('/');
    let url = format!("{host}/api/tags");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("无法连接本地 Ollama ({url}): {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Ollama 返回状态码 {}", resp.status()));
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 Ollama 模型列表失败: {e}"))?;

    let models = body
        .get("models")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    let size_bytes = item.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
                    let modified_at = item
                        .get("modified_at")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_string();
                    Some(OllamaModelInfo {
                        name,
                        size_bytes,
                        modified_at,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(models)
}

pub async fn run_model_doctor(
    models: &ModelRoutingConfig,
    override_llm_api_key: Option<&str>,
) -> ModelDoctorReport {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let llm_key = if models.llm_uses_local_endpoint {
        Some("local".to_string())
    } else {
        override_llm_api_key
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(get_llm_api_key)
    };

    let (llm, embedding, rerank) = tokio::join!(
        probe_llm(&client, models, llm_key.as_deref()),
        probe_embedding(&client, models),
        probe_rerank(&client, models),
    );

    let knowledge_ready = embedding.ok && rerank.ok;
    ModelDoctorReport {
        llm,
        embedding,
        rerank,
        knowledge_ready,
    }
}

async fn probe_llm(
    client: &reqwest::Client,
    models: &ModelRoutingConfig,
    api_key: Option<&str>,
) -> ProbeStatus {
    let started = std::time::Instant::now();
    if !models.llm_uses_local_endpoint && api_key.is_none() {
        return ProbeStatus {
            name: "LLM".to_string(),
            enabled: true,
            ok: false,
            latency_ms: 0,
            message: "尚未配置 DeepSeek / 云端 LLM API Key".to_string(),
            detail: Some("请在下方输入 API Key（将安全保存至系统钥匙串）".to_string()),
        };
    }

    let url = format!("{}/chat/completions", models.llm_base_url.trim_end_matches('/'));
    let mut payload = serde_json::json!({
        "model": models.llm_model,
        "messages": [
            {"role": "system", "content": "Reply with valid JSON only: {\"ok\": true}"},
            {"role": "user", "content": "ping"}
        ],
        "max_tokens": 32,
        "temperature": 0
    });
    if models.llm_response_format_mode == "json_object" {
        payload["response_format"] = serde_json::json!({"type": "json_object"});
    }

    let mut req = client.post(&url).json(&payload);
    if let Some(k) = api_key {
        req = req.bearer_auth(k);
    }

    match req.send().await {
        Ok(resp) => {
            let status = resp.status();
            let ms = started.elapsed().as_millis() as u64;
            if status.is_success() {
                ProbeStatus {
                    name: "LLM".to_string(),
                    enabled: true,
                    ok: true,
                    latency_ms: ms,
                    message: format!("连通正常（{}）", models.llm_model),
                    detail: Some(format!("JSON 输出模式：{}", models.llm_response_format_mode)),
                }
            } else {
                let text = resp.text().await.unwrap_or_default();
                let short = text.chars().take(180).collect::<String>();
                ProbeStatus {
                    name: "LLM".to_string(),
                    enabled: true,
                    ok: false,
                    latency_ms: ms,
                    message: format!("接口返回 HTTP {}", status.as_u16()),
                    detail: Some(short),
                }
            }
        }
        Err(e) => ProbeStatus {
            name: "LLM".to_string(),
            enabled: true,
            ok: false,
            latency_ms: started.elapsed().as_millis() as u64,
            message: "无法连接 LLM 端点".to_string(),
            detail: Some(e.to_string()),
        },
    }
}

async fn probe_embedding(client: &reqwest::Client, models: &ModelRoutingConfig) -> ProbeStatus {
    if !models.embedding_enabled {
        return ProbeStatus {
            name: "Embedding".to_string(),
            enabled: false,
            ok: false,
            latency_ms: 0,
            message: "未启用 Embedding（仅关键词检索）".to_string(),
            detail: None,
        };
    }

    let started = std::time::Instant::now();
    let url = format!("{}/embeddings", models.embedding_base_url.trim_end_matches('/'));
    let payload = serde_json::json!({
        "model": models.embedding_model,
        "input": ["EverOS embedding probe"]
    });

    match client.post(&url).bearer_auth("local").json(&payload).send().await {
        Ok(resp) => {
            let status = resp.status();
            let ms = started.elapsed().as_millis() as u64;
            if !status.is_success() {
                let text = resp.text().await.unwrap_or_default();
                return ProbeStatus {
                    name: "Embedding".to_string(),
                    enabled: true,
                    ok: false,
                    latency_ms: ms,
                    message: format!("接口返回 HTTP {}", status.as_u16()),
                    detail: Some(text.chars().take(180).collect()),
                };
            }
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let got_dim = body
                .pointer("/data/0/embedding")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            if got_dim >= models.embedding_dim && got_dim > 0 {
                ProbeStatus {
                    name: "Embedding".to_string(),
                    enabled: true,
                    ok: true,
                    latency_ms: ms,
                    message: format!("本地向量化正常（维度 {} ≥ {}）", got_dim, models.embedding_dim),
                    detail: Some(models.embedding_model.clone()),
                }
            } else {
                ProbeStatus {
                    name: "Embedding".to_string(),
                    enabled: true,
                    ok: false,
                    latency_ms: ms,
                    message: format!(
                        "向量维度不足：模型返回 {}，要求 dim ≥ {}",
                        got_dim, models.embedding_dim
                    ),
                    detail: Some("请调整 [embedding].dim 或更换匹配维度的本地模型".to_string()),
                }
            }
        }
        Err(e) => ProbeStatus {
            name: "Embedding".to_string(),
            enabled: true,
            ok: false,
            latency_ms: started.elapsed().as_millis() as u64,
            message: "无法连接本地 Embedding 服务".to_string(),
            detail: Some(format!("请确认 Ollama 已启动并拉取模型：{}", e)),
        },
    }
}

async fn probe_rerank(client: &reqwest::Client, models: &ModelRoutingConfig) -> ProbeStatus {
    if !models.rerank_enabled {
        return ProbeStatus {
            name: "Rerank".to_string(),
            enabled: false,
            ok: false,
            latency_ms: 0,
            message: "未启用 Rerank（知识库上传/语义检索将自动降级）".to_string(),
            detail: Some(
                "记忆库仍完整支持 keyword + vector + user-hybrid；知识库降级为本地关键词搜索。"
                    .to_string(),
            ),
        };
    }

    let started = std::time::Instant::now();
    let url = format!("{}/rerank", models.rerank_base_url.trim_end_matches('/'));
    let payload = serde_json::json!({
        "model": models.rerank_model,
        "query": "EverOS local memory",
        "documents": ["EverOS stores memory in Markdown.", "Unrelated weather report."]
    });

    match client.post(&url).bearer_auth("local").json(&payload).send().await {
        Ok(resp) => {
            let status = resp.status();
            let ms = started.elapsed().as_millis() as u64;
            if status.is_success() {
                ProbeStatus {
                    name: "Rerank".to_string(),
                    enabled: true,
                    ok: true,
                    latency_ms: ms,
                    message: format!("本地重排就绪（{}）", models.rerank_model),
                    detail: Some("知识库上传与混合检索完整可用，检索正文不出本机".to_string()),
                }
            } else {
                let text = resp.text().await.unwrap_or_default();
                ProbeStatus {
                    name: "Rerank".to_string(),
                    enabled: true,
                    ok: false,
                    latency_ms: ms,
                    message: format!("本地 Rerank 返回 HTTP {}", status.as_u16()),
                    detail: Some(text.chars().take(180).collect()),
                }
            }
        }
        Err(e) => ProbeStatus {
            name: "Rerank".to_string(),
            enabled: true,
            ok: false,
            latency_ms: started.elapsed().as_millis() as u64,
            message: "无法连接本地 Rerank 服务".to_string(),
            detail: Some(format!(
                "如暂不运行本地 Rerank，可切换为「模板 B（轻量降级）」：{}",
                e
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendered_everos_toml_has_no_var_placeholders_and_no_plaintext_cloud_keys() {
        for tpl in [
            ModelTemplateId::DeepseekLocalFull,
            ModelTemplateId::DeepseekLocalLite,
            ModelTemplateId::PureLocal,
        ] {
            let mut cfg = DesktopConfig::default();
            cfg.models = ModelRoutingConfig::from_template(tpl.clone());
            let rendered = render_everos_toml(&cfg, 8000);
            assert!(!rendered.contains("${"), "TOML must never contain ${{VAR}} placeholders");
            let parsed: toml::Value = toml::from_str(&rendered).expect("valid TOML");

            let llm_key = parsed["llm"]["api_key"].as_str().unwrap();
            if tpl == ModelTemplateId::PureLocal {
                assert_eq!(llm_key, "local");
            } else {
                assert_eq!(llm_key, "", "cloud LLM api_key must remain empty in everos.toml");
                assert_eq!(
                    parsed["llm"]["base_url"].as_str().unwrap(),
                    "https://api.deepseek.com/v1"
                );
            }

            if tpl == ModelTemplateId::DeepseekLocalLite {
                assert!(parsed.get("rerank").is_none());
            } else {
                assert_eq!(parsed["rerank"]["provider"].as_str().unwrap(), "vllm");
            }
        }
    }

    #[test]
    fn scope_maps_default_to_everos_disk_convention() {
        let def = MemoryScopeConfig {
            app_id: "default".into(),
            project_id: "default".into(),
            user_id: "u".into(),
        };
        assert_eq!(
            def.disk_segments(),
            ("default_app".to_string(), "default_project".to_string())
        );

        let personal = MemoryScopeConfig::default();
        assert_eq!(
            personal.disk_segments(),
            ("personal".to_string(), "global".to_string())
        );
    }

    #[test]
    fn seeds_ome_toml_without_overwriting_existing() {
        let tmp = tempfile::TempDir::new().unwrap();
        ensure_ome_toml_exists(tmp.path()).unwrap();
        let ome_path = tmp.path().join("ome.toml");
        assert!(ome_path.is_file());
        let parsed: toml::Value = toml::from_str(&fs::read_to_string(&ome_path).unwrap()).unwrap();
        assert!(parsed.is_table());

        // Custom content must not be clobbered on subsequent runs
        fs::write(&ome_path, "[strategies.reflect_episodes]\nenabled = true\n").unwrap();
        ensure_ome_toml_exists(tmp.path()).unwrap();
        assert!(fs::read_to_string(&ome_path).unwrap().contains("enabled = true"));
    }
}
