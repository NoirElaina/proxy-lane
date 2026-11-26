//! 本地会话用量统计、同步、模型定价与汇率 Tauri 命令层

use crate::app_paths::{atomic_write, get_app_config_dir};
use crate::error::AppError;
use crate::usage::database::{lock_conn, Database};
use crate::usage::exchange_rates::{fetch_usd_rates_blocking, FetchedExchangeRates};
use crate::usage::importers::{
    codex::sync_codex_usage, last_sync_completed_at, session_sync_mutex, sync_all_unlocked,
    SessionSyncResult,
};
use crate::usage::model_pricing::{
    delete_model_pricing as delete_pricing_entry, fetch_models_dev as fetch_models_dev_catalog,
    get_models_dev_sync_state, record_models_dev_sync_result as save_models_dev_result,
    save_models_dev_sync_config as persist_models_dev_config, sync_local_model_pricing,
    update_model_pricing as save_model_pricing, update_model_pricing_batch as save_pricing_batch,
    ModelPricingInfo, ModelsDevSyncConfig, ModelsDevSyncState,
};
use crate::usage::stats::{
    DailyStats, LogFilters, ModelStats, PaginatedLogs, ProviderStats, RequestLogDetail,
    UsageSummary, UsageSummaryByApp,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

pub struct AppState {
    pub db: Arc<Database>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsagePreferences {
    #[serde(default = "default_auto_sync")]
    pub session_auto_sync_enabled: bool,
    #[serde(default = "default_refresh_interval_ms")]
    pub refresh_interval_ms: u64,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default = "default_rate_source")]
    pub rate_source: String,
    #[serde(default)]
    pub rate_fetched_at: Option<i64>,
    #[serde(default)]
    pub exchange_rates: BTreeMap<String, f64>,
    #[serde(default)]
    pub auto_exchange_rates: BTreeMap<String, f64>,
}

fn default_auto_sync() -> bool {
    true
}

fn default_refresh_interval_ms() -> u64 {
    60_000
}

fn default_currency() -> String {
    "USD".to_string()
}

fn default_rate_source() -> String {
    "manual".to_string()
}

impl Default for UsagePreferences {
    fn default() -> Self {
        Self {
            session_auto_sync_enabled: default_auto_sync(),
            refresh_interval_ms: default_refresh_interval_ms(),
            currency: default_currency(),
            rate_source: default_rate_source(),
            rate_fetched_at: None,
            exchange_rates: BTreeMap::new(),
            auto_exchange_rates: BTreeMap::new(),
        }
    }
}

impl UsagePreferences {
    fn path() -> PathBuf {
        get_app_config_dir().join("usage-prefs.json")
    }

    pub fn load() -> Self {
        let path = Self::path();
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), AppError> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| AppError::Config(format!("序列化用量偏好失败: {e}")))?;
        atomic_write(&Self::path(), json.as_bytes())
    }
}

async fn run_db_query<T: Send + 'static>(
    state: &State<'_, AppState>,
    work: impl FnOnce(&Database) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let db = state.db.clone();
    db.run_blocking(work).await
}

#[tauri::command]
pub async fn get_usage_preferences() -> UsagePreferences {
    UsagePreferences::load()
}

#[tauri::command]
pub async fn save_usage_preferences(prefs: UsagePreferences) -> Result<(), AppError> {
    prefs.save()
}

#[tauri::command]
pub async fn get_usage_summary(
    state: State<'_, AppState>,
    start_date: Option<i64>,
    end_date: Option<i64>,
    app_type: Option<String>,
    provider_name: Option<String>,
    model: Option<String>,
) -> Result<UsageSummary, AppError> {
    run_db_query(&state, move |db| {
        db.get_usage_summary(
            start_date,
            end_date,
            app_type.as_deref(),
            provider_name.as_deref(),
            model.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn get_session_usage_summary(
    state: State<'_, AppState>,
    app_type: String,
    session_id: String,
) -> Result<UsageSummary, AppError> {
    run_db_query(&state, move |db| {
        db.get_session_usage_summary(&app_type, &session_id)
    })
    .await
}

#[tauri::command]
pub async fn get_usage_summary_by_app(
    state: State<'_, AppState>,
    start_date: Option<i64>,
    end_date: Option<i64>,
    provider_name: Option<String>,
    model: Option<String>,
) -> Result<Vec<UsageSummaryByApp>, AppError> {
    run_db_query(&state, move |db| {
        db.get_usage_summary_by_app(
            start_date,
            end_date,
            provider_name.as_deref(),
            model.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn get_usage_trends(
    state: State<'_, AppState>,
    start_date: Option<i64>,
    end_date: Option<i64>,
    app_type: Option<String>,
    provider_name: Option<String>,
    model: Option<String>,
) -> Result<Vec<DailyStats>, AppError> {
    run_db_query(&state, move |db| {
        db.get_daily_trends(
            start_date,
            end_date,
            app_type.as_deref(),
            provider_name.as_deref(),
            model.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn get_usage_first_date(
    state: State<'_, AppState>,
    app_type: Option<String>,
    provider_name: Option<String>,
    model: Option<String>,
) -> Result<Option<String>, AppError> {
    run_db_query(&state, move |db| {
        db.get_first_usage_date(
            app_type.as_deref(),
            provider_name.as_deref(),
            model.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn get_provider_stats(
    state: State<'_, AppState>,
    start_date: Option<i64>,
    end_date: Option<i64>,
    app_type: Option<String>,
    provider_name: Option<String>,
    model: Option<String>,
) -> Result<Vec<ProviderStats>, AppError> {
    run_db_query(&state, move |db| {
        db.get_provider_stats(
            start_date,
            end_date,
            app_type.as_deref(),
            provider_name.as_deref(),
            model.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn get_model_stats(
    state: State<'_, AppState>,
    start_date: Option<i64>,
    end_date: Option<i64>,
    app_type: Option<String>,
    provider_name: Option<String>,
    model: Option<String>,
) -> Result<Vec<ModelStats>, AppError> {
    run_db_query(&state, move |db| {
        db.get_model_stats(
            start_date,
            end_date,
            app_type.as_deref(),
            provider_name.as_deref(),
            model.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn get_request_logs(
    state: State<'_, AppState>,
    filters: LogFilters,
    page: u32,
    page_size: u32,
) -> Result<PaginatedLogs, AppError> {
    run_db_query(&state, move |db| {
        db.get_request_logs(&filters, page, page_size)
    })
    .await
}

#[tauri::command]
pub async fn get_request_detail(
    state: State<'_, AppState>,
    request_id: String,
) -> Result<Option<RequestLogDetail>, AppError> {
    run_db_query(&state, move |db| db.get_request_detail(&request_id)).await
}

#[tauri::command]
pub async fn get_model_pricing(
    state: State<'_, AppState>,
) -> Result<Vec<ModelPricingInfo>, AppError> {
    run_db_query(&state, get_model_pricing_blocking).await
}

fn get_model_pricing_blocking(db: &Database) -> Result<Vec<ModelPricingInfo>, AppError> {
    db.ensure_model_pricing_seeded()?;
    sync_local_model_pricing(db)?;

    let conn = lock_conn!(db.conn);
    let mut stmt = conn
        .prepare(
            "SELECT model_id, display_name, input_cost_per_million, output_cost_per_million,
                    cache_read_cost_per_million, cache_creation_cost_per_million
             FROM model_pricing
             ORDER BY model_id ASC",
        )
        .map_err(|e| AppError::Database(format!("查询模型定价失败: {e}")))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ModelPricingInfo {
                model_id: row.get(0)?,
                display_name: row.get(1)?,
                input_cost_per_million: row.get(2)?,
                output_cost_per_million: row.get(3)?,
                cache_read_cost_per_million: row.get(4)?,
                cache_creation_cost_per_million: row.get(5)?,
            })
        })
        .map_err(|e| AppError::Database(format!("读取模型定价失败: {e}")))?;

    let mut entries = Vec::new();
    for row in rows {
        entries.push(row.map_err(|e| AppError::Database(format!("解析模型定价失败: {e}")))?);
    }
    Ok(entries)
}

#[tauri::command]
pub async fn update_model_pricing(
    state: State<'_, AppState>,
    model_id: String,
    display_name: String,
    input_cost: String,
    output_cost: String,
    cache_read_cost: String,
    cache_creation_cost: String,
) -> Result<(), AppError> {
    run_db_query(&state, move |db| {
        let entry = ModelPricingInfo {
            model_id,
            display_name,
            input_cost_per_million: input_cost,
            output_cost_per_million: output_cost,
            cache_read_cost_per_million: cache_read_cost,
            cache_creation_cost_per_million: cache_creation_cost,
        };
        save_model_pricing(db, entry)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn update_model_pricing_batch(
    state: State<'_, AppState>,
    entries: Vec<ModelPricingInfo>,
) -> Result<usize, AppError> {
    run_db_query(&state, move |db| save_pricing_batch(db, entries)).await
}

#[tauri::command]
pub async fn get_models_dev_sync_config(
    state: State<'_, AppState>,
) -> Result<ModelsDevSyncState, AppError> {
    run_db_query(&state, get_models_dev_sync_state).await
}

#[tauri::command]
pub async fn save_models_dev_sync_config(
    state: State<'_, AppState>,
    config: ModelsDevSyncConfig,
) -> Result<(), AppError> {
    run_db_query(&state, move |db| persist_models_dev_config(db, config)).await
}

#[tauri::command]
pub async fn record_models_dev_sync_result(
    state: State<'_, AppState>,
    synced_at: Option<i64>,
    error: Option<String>,
) -> Result<(), AppError> {
    run_db_query(&state, move |db| save_models_dev_result(db, synced_at, error)).await
}

#[tauri::command]
pub async fn fetch_models_dev() -> Result<String, String> {
    fetch_models_dev_catalog().await
}

#[tauri::command]
pub async fn delete_model_pricing(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), AppError> {
    run_db_query(&state, move |db| delete_pricing_entry(db, &model_id)).await
}

#[tauri::command]
pub async fn sync_session_usage(
    state: State<'_, AppState>,
) -> Result<SessionSyncResult, AppError> {
    let db = state.db.clone();
    let _guard = session_sync_mutex().lock().await;
    let res = tauri::async_runtime::spawn_blocking(move || sync_all_unlocked(&db))
        .await
        .map_err(|error| AppError::Message(format!("会话用量同步任务失败: {error}")))?;
    if res.imported > 0 {
        state.db.invalidate_log_count_cache();
    }
    Ok(res)
}

#[tauri::command]
pub fn get_session_usage_last_sync() -> Option<i64> {
    last_sync_completed_at()
}

fn finish_codex_rebuild(
    db: &Database,
    result: Result<SessionSyncResult, AppError>,
) -> Result<SessionSyncResult, AppError> {
    db.invalidate_log_count_cache();
    crate::usage_events::notify_log_recorded();
    result
}

#[tauri::command]
pub async fn rebuild_codex_usage(
    state: State<'_, AppState>,
) -> Result<SessionSyncResult, AppError> {
    let db = state.db.clone();
    let _guard = session_sync_mutex().lock().await;
    tauri::async_runtime::spawn_blocking(move || {
        db.backup_database_file()?;
        db.reset_codex_usage()?;
        let result = sync_codex_usage(&db);
        finish_codex_rebuild(&db, result)
    })
    .await
    .map_err(|error| AppError::Message(format!("Codex 用量重建任务失败: {error}")))?
}

#[tauri::command]
pub async fn fetch_exchange_rates() -> Result<FetchedExchangeRates, AppError> {
    tokio::task::spawn_blocking(fetch_usd_rates_blocking)
        .await
        .map_err(|error| AppError::Message(format!("汇率拉取任务失败: {error}")))?
}
