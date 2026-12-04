mod bot_chat;
mod bots;
mod config_mgr;
mod connectors;
mod everos_client;
mod everos_proc;
mod governance;
mod knowledge_hub;
mod memory_hub;
mod storage_guard;
mod tray;

use bot_chat::{
    clear_bot_chat_messages, list_bot_chat_messages, send_bot_chat_message, BotChatMessage,
    BotChatReply,
};
use bots::{delete_bot, list_bots, upsert_bot, BotProfile, UpsertBotRequest};
use connectors::{
    detect_agents_mcp, import_local_sessions, import_obsidian_files, install_agent_mcp,
    scan_local_sessions, scan_obsidian_folder, AgentMcpStatus, ScannedObsidianFile,
    ScannedSession, SessionImportReport,
};
use knowledge_hub::{
    delete_knowledge_document, get_knowledge_document_detail, import_files_to_bot_knowledge,
    list_knowledge_documents, load_taxonomy, save_taxonomy, search_bot_knowledge,
    update_knowledge_topic, KnowledgeDocumentDetail, KnowledgeDocumentSummary,
    KnowledgeImportOutcome, TaxonomyCategory,
};

use config_mgr::{
    apply_and_write_configs, delete_llm_api_key, discover_ollama_models, has_llm_api_key,
    load_desktop_config, run_model_doctor, DesktopConfig, LoadedConfigPayload, ModelDoctorReport,
    ModelRoutingConfig, ModelTemplateId, OllamaModelInfo,
};
use everos_client::{EverosClient, OverviewCounts, UnifiedSearchResponse};
use everos_proc::{EngineStatus, EverosProcessManager};
use governance::db::{
    delete_ingress_rule, get_review_mode, list_ingress_rules, list_locks, list_suggestions,
    remove_lock, set_review_mode, upsert_ingress_rule, upsert_lock, IngressRule, MemoryLock,
    MemorySuggestion, ReviewMode,
};
use governance::git_ops::{
    commit_snapshot, get_commit_diff, list_commits, rollback_to_commit, GitCommitDiff,
    GitCommitSummary,
};
use governance::privacy::{apply_ingress_rules, IngressFilterOutcome};
use governance::window::{
    is_controlled_ome_enabled, resolve_suggestion, run_controlled_ome_window,
    set_controlled_ome_mode, ControlledRunReport, ResolveSuggestionRequest,
};
use memory_hub::{
    add_do_not_record_topic, export_memory_hub, load_memory_hub_for_project,
    remove_do_not_record_topic, save_custom_memory_doc, update_memory_markdown, DoNotRecordItem,
    ExportResult, MemoryHubSnapshot,
};
use serde::{Deserialize, Serialize};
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

    async fn resolve_active_root(&self) -> (DesktopConfig, PathBuf) {
        let cfg = self.config.lock().await.clone();
        let root = self
            .proc
            .lock()
            .await
            .resolved_root
            .clone()
            .unwrap_or_else(|| expand_tilde(&cfg.everos_root));
        (cfg, root)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GovernanceOverview {
    pub review_mode: ReviewMode,
    pub controlled_ome_enabled: bool,
    pub pending_suggestion_count: usize,
    pub lock_count: usize,
    pub ingress_rule_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickAddMemoryResult {
    pub blocked: bool,
    pub blocked_by: Option<String>,
    pub applied_redactions: Vec<String>,
    pub session_id: Option<String>,
    pub commit_hash: Option<String>,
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
    let (cfg, root) = state.resolve_active_root().await;
    let port = state.proc.lock().await.port;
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

// ── M2 Memory Hub IPC Commands ───────────────────────────────────────────────

#[tauri::command]
async fn memory_load_hub(
    state: State<'_, AppState>,
    project_filter: Option<String>,
) -> Result<MemoryHubSnapshot, String> {
    let (cfg, root) = state.resolve_active_root().await;
    load_memory_hub_for_project(&root, &cfg.memory_scope, project_filter.as_deref())
}

#[tauri::command]
async fn memory_update_markdown(
    state: State<'_, AppState>,
    rel_path: String,
    entry_key: String,
    new_content: String,
    force_unlock: Option<bool>,
) -> Result<Option<String>, String> {
    let (_, root) = state.resolve_active_root().await;
    update_memory_markdown(
        &root,
        &rel_path,
        &entry_key,
        &new_content,
        force_unlock.unwrap_or(false),
    )
}

#[tauri::command]
async fn memory_save_custom_doc(
    state: State<'_, AppState>,
    kind: String,
    content: String,
) -> Result<Option<String>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    save_custom_memory_doc(&root, &cfg.memory_scope, &kind, &content)
}

#[tauri::command]
async fn memory_quick_add(
    state: State<'_, AppState>,
    content: String,
    source_prefix: Option<String>,
) -> Result<QuickAddMemoryResult, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let rules = list_ingress_rules(&root)?;
    let filter_res = apply_ingress_rules(&content, &rules);
    if filter_res.blocked {
        return Ok(QuickAddMemoryResult {
            blocked: true,
            blocked_by: filter_res.blocked_by,
            applied_redactions: vec![],
            session_id: None,
            commit_hash: None,
        });
    }

    let port = state
        .proc
        .lock()
        .await
        .port
        .ok_or_else(|| "EverOS 引擎未运行，请先在概览页启动引擎".to_string())?;
    let prefix = source_prefix
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("shoushou");
    let session_id = format!("{prefix}:{}", chrono::Utc::now().format("%Y%m%d-%H%M%S"));

    state
        .client
        .add_and_flush_memory(port, &cfg.memory_scope, &session_id, &filter_res.sanitized_text)
        .await?;
    let commit_hash = commit_snapshot(&root, &format!("feat(memory): quick add via {session_id}"))?;

    Ok(QuickAddMemoryResult {
        blocked: false,
        blocked_by: None,
        applied_redactions: filter_res.applied_redactions,
        session_id: Some(session_id),
        commit_hash,
    })
}

#[tauri::command]
async fn memory_export_all(
    state: State<'_, AppState>,
    format: String,
) -> Result<ExportResult, String> {
    let (cfg, root) = state.resolve_active_root().await;
    export_memory_hub(&root, &cfg.memory_scope, &format)
}

#[tauri::command]
async fn memory_add_do_not_record(
    state: State<'_, AppState>,
    topic: String,
) -> Result<Vec<DoNotRecordItem>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    add_do_not_record_topic(&root, &cfg.memory_scope, &topic)
}

#[tauri::command]
async fn memory_remove_do_not_record(
    state: State<'_, AppState>,
    topic: String,
) -> Result<Vec<DoNotRecordItem>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    remove_do_not_record_topic(&root, &cfg.memory_scope, &topic)
}

// ── M2 Governance, Locks, Suggestions, Privacy & Git Diff IPC Commands ───────

#[tauri::command]
async fn governance_get_overview(state: State<'_, AppState>) -> Result<GovernanceOverview, String> {
    let (_, root) = state.resolve_active_root().await;
    let review_mode = get_review_mode(&root)?;
    let controlled_ome_enabled = is_controlled_ome_enabled(&root);
    let pending_suggestion_count = list_suggestions(&root, Some("pending"))?.len();
    let lock_count = list_locks(&root)?.len();
    let ingress_rule_count = list_ingress_rules(&root)?.len();
    Ok(GovernanceOverview {
        review_mode,
        controlled_ome_enabled,
        pending_suggestion_count,
        lock_count,
        ingress_rule_count,
    })
}

#[tauri::command]
async fn governance_set_review_mode(
    state: State<'_, AppState>,
    mode: ReviewMode,
) -> Result<ReviewMode, String> {
    let (_, root) = state.resolve_active_root().await;
    set_review_mode(&root, &mode)?;
    Ok(mode)
}

#[tauri::command]
async fn governance_set_controlled_ome(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    let (_, root) = state.resolve_active_root().await;
    set_controlled_ome_mode(&root, enabled)
}

#[tauri::command]
async fn governance_lock_entry(
    state: State<'_, AppState>,
    target_type: String,
    target_path: String,
    entry_key: String,
    locked_content: String,
    reason: Option<String>,
) -> Result<MemoryLock, String> {
    let (_, root) = state.resolve_active_root().await;
    upsert_lock(
        &root,
        &target_type,
        &target_path,
        &entry_key,
        &locked_content,
        reason.as_deref(),
    )
}

#[tauri::command]
async fn governance_unlock_entry(
    state: State<'_, AppState>,
    target_path: String,
    entry_key: String,
) -> Result<bool, String> {
    let (_, root) = state.resolve_active_root().await;
    remove_lock(&root, &target_path, &entry_key)
}

#[tauri::command]
async fn governance_list_suggestions(
    state: State<'_, AppState>,
    status: Option<String>,
) -> Result<Vec<MemorySuggestion>, String> {
    let (_, root) = state.resolve_active_root().await;
    list_suggestions(&root, status.as_deref())
}

#[tauri::command]
async fn governance_resolve_suggestion(
    state: State<'_, AppState>,
    req: ResolveSuggestionRequest,
) -> Result<Option<String>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    resolve_suggestion(&root, &cfg.memory_scope, &req)
}

#[tauri::command]
async fn governance_run_controlled_ome(
    state: State<'_, AppState>,
    strategy: Option<String>,
) -> Result<ControlledRunReport, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let port = state
        .proc
        .lock()
        .await
        .port
        .ok_or_else(|| "EverOS 引擎未运行，请先启动引擎".to_string())?;
    let strat = strategy
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("extract_user_profile");
    run_controlled_ome_window(&root, port, &cfg.memory_scope, &state.client, strat).await
}

#[tauri::command]
async fn governance_list_ingress_rules(
    state: State<'_, AppState>,
) -> Result<Vec<IngressRule>, String> {
    let (_, root) = state.resolve_active_root().await;
    list_ingress_rules(&root)
}

#[tauri::command]
async fn governance_upsert_ingress_rule(
    state: State<'_, AppState>,
    rule_id: Option<String>,
    name: String,
    pattern: String,
    is_regex: bool,
    action: String,
    enabled: bool,
) -> Result<IngressRule, String> {
    let (_, root) = state.resolve_active_root().await;
    upsert_ingress_rule(
        &root,
        rule_id.as_deref(),
        &name,
        &pattern,
        is_regex,
        &action,
        enabled,
    )
}

#[tauri::command]
async fn governance_delete_ingress_rule(
    state: State<'_, AppState>,
    rule_id: String,
) -> Result<bool, String> {
    let (_, root) = state.resolve_active_root().await;
    delete_ingress_rule(&root, &rule_id)
}

#[tauri::command]
async fn governance_test_ingress_filter(
    state: State<'_, AppState>,
    sample_text: String,
) -> Result<IngressFilterOutcome, String> {
    let (_, root) = state.resolve_active_root().await;
    let rules = list_ingress_rules(&root)?;
    Ok(apply_ingress_rules(&sample_text, &rules))
}

#[tauri::command]
async fn governance_list_commits(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<GitCommitSummary>, String> {
    let (_, root) = state.resolve_active_root().await;
    list_commits(&root, limit.unwrap_or(30))
}

#[tauri::command]
async fn governance_get_commit_diff(
    state: State<'_, AppState>,
    commit_hash: String,
) -> Result<GitCommitDiff, String> {
    let (_, root) = state.resolve_active_root().await;
    get_commit_diff(&root, &commit_hash)
}

#[tauri::command]
async fn governance_rollback_commit(
    state: State<'_, AppState>,
    commit_hash: String,
    rel_file: Option<String>,
) -> Result<Option<String>, String> {
    let (_, root) = state.resolve_active_root().await;
    rollback_to_commit(&root, &commit_hash, rel_file.as_deref())
}

// ── M3/M4: Multi-Bot Persona Spaces ──────────────────────────────────────────

#[tauri::command]
async fn bot_list(state: State<'_, AppState>) -> Result<Vec<BotProfile>, String> {
    let (_, root) = state.resolve_active_root().await;
    list_bots(&root)
}

#[tauri::command]
async fn bot_upsert(
    state: State<'_, AppState>,
    req: UpsertBotRequest,
) -> Result<BotProfile, String> {
    let (_, root) = state.resolve_active_root().await;
    upsert_bot(&root, &req)
}

#[tauri::command]
async fn bot_delete(state: State<'_, AppState>, bot_id: String) -> Result<bool, String> {
    let (_, root) = state.resolve_active_root().await;
    delete_bot(&root, &bot_id)
}

// ── M3: Bot-Isolated Knowledge Base (Dual-Mode) ──────────────────────────────

#[tauri::command]
async fn knowledge_get_taxonomy(
    state: State<'_, AppState>,
    bot_project_id: String,
) -> Result<Vec<TaxonomyCategory>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    load_taxonomy(&root, &cfg.memory_scope.app_id, &bot_project_id)
}

#[tauri::command]
async fn knowledge_save_taxonomy(
    state: State<'_, AppState>,
    bot_project_id: String,
    categories: Vec<TaxonomyCategory>,
) -> Result<Vec<TaxonomyCategory>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    save_taxonomy(&root, &cfg.memory_scope.app_id, &bot_project_id, &categories)
}

#[tauri::command]
async fn knowledge_list_documents(
    state: State<'_, AppState>,
    bot_project_id: String,
    category_id: Option<String>,
) -> Result<Vec<KnowledgeDocumentSummary>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    list_knowledge_documents(
        &root,
        &cfg.memory_scope.app_id,
        &bot_project_id,
        category_id.as_deref(),
    )
}

#[tauri::command]
async fn knowledge_get_document_detail(
    state: State<'_, AppState>,
    rel_dir: String,
) -> Result<KnowledgeDocumentDetail, String> {
    let (_, root) = state.resolve_active_root().await;
    get_knowledge_document_detail(&root, &rel_dir)
}

#[tauri::command]
async fn knowledge_import_files(
    state: State<'_, AppState>,
    bot_project_id: String,
    category_id: String,
    file_paths: Vec<String>,
) -> Result<KnowledgeImportOutcome, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let (port, caps) = {
        let proc = state.proc.lock().await;
        (proc.port, proc.capabilities.clone())
    };
    import_files_to_bot_knowledge(
        &root,
        &cfg.memory_scope.app_id,
        &bot_project_id,
        &category_id,
        &file_paths,
        port,
        &caps,
    )
    .await
}

#[tauri::command]
async fn knowledge_update_topic(
    state: State<'_, AppState>,
    rel_path: String,
    new_content: String,
) -> Result<Option<String>, String> {
    let (_, root) = state.resolve_active_root().await;
    update_knowledge_topic(&root, &rel_path, &new_content)
}

#[tauri::command]
async fn knowledge_delete_document(
    state: State<'_, AppState>,
    rel_dir: String,
) -> Result<Option<String>, String> {
    let (_, root) = state.resolve_active_root().await;
    delete_knowledge_document(&root, &rel_dir)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotKnowledgeSearchResult {
    pub hits: Vec<everos_client::UnifiedKnowledgeHit>,
    pub degraded: bool,
}

#[tauri::command]
async fn knowledge_search_in_bot(
    state: State<'_, AppState>,
    bot_project_id: String,
    query: String,
    top_k: Option<usize>,
) -> Result<BotKnowledgeSearchResult, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let (port, caps) = {
        let proc = state.proc.lock().await;
        (proc.port, proc.capabilities.clone())
    };
    let (hits, degraded) = search_bot_knowledge(
        &root,
        &cfg.memory_scope.app_id,
        &bot_project_id,
        &query,
        top_k.unwrap_or(10),
        port,
        &caps,
    )
    .await;
    Ok(BotKnowledgeSearchResult { hits, degraded })
}

// ── M4: Connectors (Codex / Antigravity Sessions, Obsidian, MCP) ─────────────

#[tauri::command]
async fn connector_scan_sessions(
    state: State<'_, AppState>,
    source_agent: String,
    custom_dir: Option<String>,
    target_project_id: Option<String>,
) -> Result<Vec<ScannedSession>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let proj = target_project_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.memory_scope.project_id);
    let scope_key = format!("{}/{proj}/memory", cfg.memory_scope.app_id);
    scan_local_sessions(&root, &source_agent, custom_dir.as_deref(), &scope_key)
}

#[tauri::command]
async fn connector_import_sessions(
    state: State<'_, AppState>,
    source_agent: String,
    session_paths: Vec<String>,
    target_project_id: Option<String>,
    also_archive_to_knowledge: Option<bool>,
) -> Result<SessionImportReport, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let port = state
        .proc
        .lock()
        .await
        .port
        .ok_or_else(|| "EverOS 引擎未运行，请先在概览页启动引擎".to_string())?;
    let mut scope = cfg.memory_scope.clone();
    if let Some(proj) = target_project_id.filter(|s| !s.trim().is_empty()) {
        scope.project_id = proj;
    }
    import_local_sessions(
        &root,
        port,
        &scope,
        &state.client,
        &source_agent,
        &session_paths,
        also_archive_to_knowledge.unwrap_or(true),
    )
    .await
}

#[tauri::command]
async fn connector_scan_obsidian(
    state: State<'_, AppState>,
    folder_path: String,
    mode: String,
    target_project_id: String,
) -> Result<Vec<ScannedObsidianFile>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let target_kind = if mode == "memory" { "memory" } else { "knowledge" };
    let scope_key = format!("{}/{target_project_id}/{target_kind}", cfg.memory_scope.app_id);
    scan_obsidian_folder(&root, &folder_path, target_kind, &scope_key)
}

#[tauri::command]
async fn connector_import_obsidian(
    state: State<'_, AppState>,
    mode: String,
    target_project_id: String,
    category_id: String,
    file_paths: Vec<String>,
) -> Result<KnowledgeImportOutcome, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let (port, caps) = {
        let proc = state.proc.lock().await;
        (proc.port, proc.capabilities.clone())
    };
    import_obsidian_files(
        &root,
        &cfg.memory_scope.app_id,
        &target_project_id,
        &cfg.memory_scope.user_id,
        &mode,
        &category_id,
        &file_paths,
        port,
        &caps,
        &state.client,
    )
    .await
}

#[tauri::command]
async fn connector_detect_agents(state: State<'_, AppState>) -> Result<Vec<AgentMcpStatus>, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let port = state
        .proc
        .lock()
        .await
        .port
        .unwrap_or(cfg.preferred_port);
    Ok(detect_agents_mcp(&root, port, &cfg.memory_scope))
}

#[tauri::command]
async fn connector_install_mcp(
    state: State<'_, AppState>,
    agent_id: String,
) -> Result<String, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let port = state
        .proc
        .lock()
        .await
        .port
        .unwrap_or(cfg.preferred_port);
    install_agent_mcp(&root, &agent_id, port, &cfg.memory_scope)
}

// ── M5: EverMe-style Multi-Bot Chat ──────────────────────────────────────────

#[tauri::command]
async fn bot_chat_list(
    state: State<'_, AppState>,
    bot_id: String,
    limit: Option<usize>,
) -> Result<Vec<BotChatMessage>, String> {
    let (_, root) = state.resolve_active_root().await;
    list_bot_chat_messages(&root, &bot_id, limit.unwrap_or(60))
}

#[tauri::command]
async fn bot_chat_send(
    state: State<'_, AppState>,
    bot_id: String,
    message: String,
    auto_remember: Option<bool>,
) -> Result<BotChatReply, String> {
    let (cfg, root) = state.resolve_active_root().await;
    let (port, caps) = {
        let proc = state.proc.lock().await;
        (proc.port, proc.capabilities.clone())
    };
    send_bot_chat_message(
        &root,
        &cfg,
        &state.client,
        port,
        &caps,
        &bot_id,
        &message,
        auto_remember.unwrap_or(true),
    )
    .await
}

#[tauri::command]
async fn bot_chat_clear(state: State<'_, AppState>, bot_id: String) -> Result<usize, String> {
    let (_, root) = state.resolve_active_root().await;
    clear_bot_chat_messages(&root, &bot_id)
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
            memory_load_hub,
            memory_update_markdown,
            memory_save_custom_doc,
            memory_quick_add,
            memory_export_all,
            memory_add_do_not_record,
            memory_remove_do_not_record,
            governance_get_overview,
            governance_set_review_mode,
            governance_set_controlled_ome,
            governance_lock_entry,
            governance_unlock_entry,
            governance_list_suggestions,
            governance_resolve_suggestion,
            governance_run_controlled_ome,
            governance_list_ingress_rules,
            governance_upsert_ingress_rule,
            governance_delete_ingress_rule,
            governance_test_ingress_filter,
            governance_list_commits,
            governance_get_commit_diff,
            governance_rollback_commit,
            bot_list,
            bot_upsert,
            bot_delete,
            knowledge_get_taxonomy,
            knowledge_save_taxonomy,
            knowledge_list_documents,
            knowledge_get_document_detail,
            knowledge_import_files,
            knowledge_update_topic,
            knowledge_delete_document,
            knowledge_search_in_bot,
            connector_scan_sessions,
            connector_import_sessions,
            connector_scan_obsidian,
            connector_import_obsidian,
            connector_detect_agents,
            connector_install_mcp,
            bot_chat_list,
            bot_chat_send,
            bot_chat_clear,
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
