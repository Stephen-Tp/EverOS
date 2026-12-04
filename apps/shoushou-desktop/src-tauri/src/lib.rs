mod config_mgr;
mod everos_client;
mod everos_proc;
mod storage_guard;
mod tray;

use config_mgr::{
    apply_and_write_configs, delete_llm_api_key, discover_ollama_models, has_llm_api_key,
    load_desktop_config, run_model_doctor, DesktopConfig, LoadedConfigPayload, ModelDoctorReport,
    ModelRoutingConfig, ModelTemplateId, OllamaModelInfo,
};
use everos_client::{EverosClient, OverviewCounts, UnifiedSearchResponse};
use everos_proc::{EngineStatus, EverosProcessManager};
use std::path::PathBuf;
use storage_guard::{expand_tilde, validate_everos_root, StorageValidationResult};
use tauri::{Manager, RunEvent, State};
use tokio::sync::Mutex;

pub struct AppState {
    pub config: Mutex<DesktopConfig>,
    pub proc: Mutex<EverosProcessManager>,
    pub client: EverosClient,
}

impl AppState {
    fn new() -> Self {
        Self {
            config: Mutex::new(load_desktop_config()),
            proc: Mutex::new(EverosProcessManager::new()),
            client: EverosClient::new(),
        }
    }
}

// ── Storage & Config IPC Commands ────────────────────────────────────────────

#[tauri::command]
fn validate_storage_root(path: String) -> StorageValidationResult {
    validate_everos_root(&path)
}

#[tauri::command]
async fn load_config(state: State<'_, AppState>) -> Result<LoadedConfigPayload, String> {
    let cfg = state.config.lock().await.clone();
    Ok(LoadedConfigPayload {
        config: cfg,
        has_llm_api_key: has_llm_api_key(),
    })
}

#[tauri::command]
fn get_model_template(template_id: ModelTemplateId) -> ModelRoutingConfig {
    ModelRoutingConfig::from_template(template_id)
}

#[tauri::command]
async fn save_config(
    state: State<'_, AppState>,
    config: DesktopConfig,
    new_llm_api_key: Option<String>,
) -> Result<LoadedConfigPayload, String> {
    apply_and_write_configs(&config, new_llm_api_key.as_deref())?;
    *state.config.lock().await = config.clone();
    Ok(LoadedConfigPayload {
        config,
        has_llm_api_key: has_llm_api_key(),
    })
}

#[tauri::command]
async fn clear_llm_api_key() -> Result<bool, String> {
    delete_llm_api_key()?;
    Ok(has_llm_api_key())
}

#[tauri::command]
async fn list_ollama_models(ollama_host: Option<String>) -> Result<Vec<OllamaModelInfo>, String> {
    discover_ollama_models(ollama_host.as_deref()).await
}

#[tauri::command]
async fn test_model_connectivity(
    models: ModelRoutingConfig,
    override_llm_api_key: Option<String>,
) -> Result<ModelDoctorReport, String> {
    Ok(run_model_doctor(&models, override_llm_api_key.as_deref()).await)
}

// ── Engine Process IPC Commands ──────────────────────────────────────────────

#[tauri::command]
async fn engine_get_status(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let cfg = state.config.lock().await.clone();
    let mut proc = state.proc.lock().await;
    proc.refresh_health(&state.client).await;
    Ok(proc.status_snapshot(&cfg))
}

#[tauri::command]
async fn engine_start(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let cfg = state.config.lock().await.clone();
    let mut proc = state.proc.lock().await;
    proc.start(&cfg, &state.client).await
}

#[tauri::command]
async fn engine_stop(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let cfg = state.config.lock().await.clone();
    let mut proc = state.proc.lock().await;
    proc.stop(&state.client).await;
    Ok(proc.status_snapshot(&cfg))
}

#[tauri::command]
async fn engine_restart(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let cfg = state.config.lock().await.clone();
    let mut proc = state.proc.lock().await;
    proc.stop(&state.client).await;
    proc.start(&cfg, &state.client).await
}

#[tauri::command]
async fn engine_get_logs(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state.proc.lock().await.get_logs())
}

#[tauri::command]
async fn engine_trigger_reflection(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let port = state
        .proc
        .lock()
        .await
        .port
        .ok_or_else(|| "EverOS 引擎未运行，请先启动引擎".to_string())?;
    state.client.trigger_ome(port, None).await
}

// ── Dashboard & Unified Search IPC Commands ──────────────────────────────────

#[tauri::command]
async fn get_overview_counts(state: State<'_, AppState>) -> Result<OverviewCounts, String> {
    let cfg = state.config.lock().await.clone();
    let (port, root) = {
        let proc = state.proc.lock().await;
        (
            proc.port,
            proc.resolved_root
                .clone()
                .unwrap_or_else(|| expand_tilde(&cfg.everos_root)),
        )
    };
    Ok(state
        .client
        .overview_counts(port, &root, &cfg.memory_scope)
        .await)
}

#[tauri::command]
async fn unified_search(
    state: State<'_, AppState>,
    query: String,
    top_k: Option<usize>,
) -> Result<UnifiedSearchResponse, String> {
    let cfg = state.config.lock().await.clone();
    let (port, root, caps) = {
        let proc = state.proc.lock().await;
        let p = proc
            .port
            .ok_or_else(|| "EverOS 引擎未运行，无法执行联合检索".to_string())?;
        let r: PathBuf = proc
            .resolved_root
            .clone()
            .unwrap_or_else(|| expand_tilde(&cfg.everos_root));
        (p, r, proc.capabilities.clone())
    };
    Ok(state
        .client
        .unified_search(
            port,
            &root,
            &cfg.memory_scope,
            &query,
            top_k.unwrap_or(8),
            &caps,
        )
        .await)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .manage(AppState::new())
        .setup(|app| {
            let _ = tray::setup_tray(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            validate_storage_root,
            load_config,
            get_model_template,
            save_config,
            clear_llm_api_key,
            list_ollama_models,
            test_model_connectivity,
            engine_get_status,
            engine_start,
            engine_stop,
            engine_restart,
            engine_get_logs,
            engine_trigger_reflection,
            get_overview_counts,
            unified_search,
        ])
        .build(tauri::generate_context!())
        .expect("error while building 兽兽Ever desktop application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            tauri::async_runtime::block_on(async {
                state.proc.lock().await.stop(&state.client).await;
            });
        }
    });
}
