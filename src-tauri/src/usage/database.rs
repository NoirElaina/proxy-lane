//! 本地会话用量 SQLite 持久化层（独立保存于 `%APPDATA%/ProxyLane/usage.db`）

use crate::app_paths::{get_app_config_dir, get_codex_config_dir};
use crate::error::AppError;
use crate::sync_utils::lock_file_operation;
use chrono::{Local, LocalResult};
use rusqlite::{backup::Backup, Connection};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

#[allow(dead_code)]
pub(crate) const PRICING_SOURCE_RESPONSE: &str = "response";
#[allow(dead_code)]
pub(crate) const PRICING_SOURCE_REQUEST: &str = "request";

const SCHEMA_VERSION: i32 = 1;
const BACKUP_TEMP_PREFIX: &str = ".usage_backup_";
const MAX_BACKUPS_TO_KEEP: usize = 10;

static BACKUP_FILE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

macro_rules! lock_conn {
    ($mutex:expr) => {
        $crate::usage::database::lock_recovering(&$mutex)?
    };
}

pub(crate) use lock_conn;

pub(crate) fn lock_recovering<T: RecoverPoisoned>(
    mutex: &Mutex<T>,
) -> Result<MutexGuard<'_, T>, AppError> {
    mutex.lock().or_else(|poisoned| {
        let mut guard = poisoned.into_inner();
        guard.recover_poisoned()?;
        mutex.clear_poison();
        log::warn!("数据库锁因持锁任务 panic 而中毒，已清理后继续使用");
        Ok(guard)
    })
}

pub(crate) trait RecoverPoisoned {
    fn recover_poisoned(&mut self) -> Result<(), AppError>;
}

impl RecoverPoisoned for Connection {
    fn recover_poisoned(&mut self) -> Result<(), AppError> {
        if !self.is_autocommit() {
            if let Err(e) = self.execute_batch("ROLLBACK") {
                log::error!("数据库锁中毒后回滚未完成的事务失败: {e}");
            }
        }
        if self.is_autocommit() {
            Ok(())
        } else {
            Err(AppError::Database(
                "Mutex lock failed: connection is still in a transaction after poisoning".into(),
            ))
        }
    }
}

impl RecoverPoisoned for Option<crate::usage::stats::LogCountCache> {
    fn recover_poisoned(&mut self) -> Result<(), AppError> {
        *self = None;
        Ok(())
    }
}

#[derive(Clone)]
pub struct Database {
    pub(crate) conn: Arc<Mutex<Connection>>,
    pub(crate) log_count_cache: Arc<Mutex<Option<crate::usage::stats::LogCountCache>>>,
}

impl Database {
    fn db_path() -> PathBuf {
        get_app_config_dir().join("usage.db")
    }

    fn configure_connection(conn: &Connection) -> Result<(), AppError> {
        conn.execute_batch(
            "PRAGMA busy_timeout = 5000;
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -16000;",
        )
        .map_err(|e| AppError::Database(format!("Configure SQLite connection: {e}")))
    }

    pub(crate) async fn run_blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Database) -> Result<T, AppError> + Send + 'static,
    ) -> Result<T, AppError> {
        let db = self.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime
                .spawn_blocking(move || work(&db))
                .await
                .map_err(|e| AppError::Database(format!("Database worker failed: {e}")))?
        } else {
            tauri::async_runtime::spawn_blocking(move || work(&db))
                .await
                .map_err(|e| AppError::Database(format!("Database worker failed: {e}")))?
        }
    }

    #[allow(dead_code)]
    pub fn checkpoint_wal(&self) -> Result<(), AppError> {
        let conn = lock_conn!(self.conn);
        let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        if busy != 0 {
            return Err(AppError::Database("WAL checkpoint is busy".into()));
        }
        Ok(())
    }

    pub(crate) fn invalidate_log_count_cache(&self) {
        if let Ok(mut guard) = self.log_count_cache.lock() {
            *guard = None;
        }
    }

    pub fn init() -> Result<Self, AppError> {
        let db_path = Self::db_path();
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
        }

        let conn = Connection::open(&db_path).map_err(|e| AppError::Database(e.to_string()))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Err(e) = fs::set_permissions(&db_path, fs::Permissions::from_mode(0o600)) {
                log::warn!(
                    "Failed to restrict permissions on {}: {e}",
                    db_path.display()
                );
            }
        }

        conn.execute("PRAGMA foreign_keys = ON;", [])
            .map_err(|e| AppError::Database(e.to_string()))?;
        Self::configure_connection(&conn)?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            log_count_cache: Arc::new(Mutex::new(None)),
        };

        db.ensure_incremental_auto_vacuum()?;
        db.create_tables()?;
        db.ensure_model_pricing_seeded()?;

        Ok(db)
    }

    #[cfg(test)]
    pub fn memory() -> Result<Self, AppError> {
        let conn = Connection::open_in_memory().map_err(|e| AppError::Database(e.to_string()))?;
        conn.execute("PRAGMA foreign_keys = ON;", [])
            .map_err(|e| AppError::Database(e.to_string()))?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            log_count_cache: Arc::new(Mutex::new(None)),
        };

        db.create_tables()?;
        db.ensure_model_pricing_seeded()?;

        Ok(db)
    }

    pub(crate) fn get_auto_vacuum_mode(conn: &Connection) -> Result<i32, AppError> {
        conn.query_row("PRAGMA auto_vacuum;", [], |row| row.get(0))
            .map_err(|e| AppError::Database(format!("读取 auto_vacuum 失败: {e}")))
    }

    #[allow(dead_code)]
    pub(crate) fn incremental_vacuum_on_conn(conn: &Connection) -> Result<(), AppError> {
        let mut stmt = conn
            .prepare("PRAGMA incremental_vacuum;")
            .map_err(|e| AppError::Database(format!("执行 incremental_vacuum 失败: {e}")))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| AppError::Database(format!("执行 incremental_vacuum 失败: {e}")))?;
        while rows
            .next()
            .map_err(|e| AppError::Database(format!("执行 incremental_vacuum 失败: {e}")))?
            .is_some()
        {}
        Ok(())
    }

    fn has_user_tables(conn: &Connection) -> Result<bool, AppError> {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )
            .map_err(|e| AppError::Database(format!("读取表数量失败: {e}")))?;
        Ok(count > 0)
    }

    pub(crate) fn ensure_incremental_auto_vacuum_on_conn(
        conn: &Connection,
    ) -> Result<bool, AppError> {
        let mode = Self::get_auto_vacuum_mode(conn)?;
        if mode == 2 {
            return Ok(false);
        }

        let has_tables = Self::has_user_tables(conn)?;
        conn.execute("PRAGMA auto_vacuum = INCREMENTAL;", [])
            .map_err(|e| AppError::Database(format!("设置 auto_vacuum 失败: {e}")))?;

        if !has_tables {
            return Ok(false);
        }

        conn.execute("VACUUM;", [])
            .map_err(|e| AppError::Database(format!("执行 VACUUM 失败: {e}")))?;
        conn.execute("PRAGMA foreign_keys = ON;", [])
            .map_err(|e| AppError::Database(format!("恢复 foreign_keys 失败: {e}")))?;
        Ok(true)
    }

    pub(crate) fn ensure_incremental_auto_vacuum(&self) -> Result<bool, AppError> {
        let mode = {
            let conn = lock_conn!(self.conn);
            Self::get_auto_vacuum_mode(&conn)?
        };
        if mode == 2 {
            return Ok(false);
        }

        let has_tables = {
            let conn = lock_conn!(self.conn);
            Self::has_user_tables(&conn)?
        };
        if has_tables {
            self.backup_database_file()?;
        }

        let rebuilt = {
            let conn = lock_conn!(self.conn);
            Self::ensure_incremental_auto_vacuum_on_conn(&conn)?
        };

        Ok(rebuilt)
    }

    pub(crate) fn backup_database_file(&self) -> Result<Option<PathBuf>, AppError> {
        let lock = BACKUP_FILE_LOCK.get_or_init(|| Mutex::new(()));
        let _file_guard = lock_file_operation(lock);
        let db_path = Self::db_path();
        if !db_path.exists() {
            return Ok(None);
        }

        let backup_dir = db_path
            .parent()
            .ok_or_else(|| AppError::Config("无效的数据库路径".to_string()))?
            .join("backups");
        fs::create_dir_all(&backup_dir).map_err(|e| AppError::io(&backup_dir, e))?;

        let base_id = format!("usage_backup_{}", Local::now().format("%Y%m%d_%H%M%S"));
        let mut suffix = 0usize;
        let backup_path = loop {
            let name = if suffix == 0 {
                format!("{base_id}.db")
            } else {
                format!("{base_id}_{suffix}.db")
            };
            let candidate = backup_dir.join(name);
            if !candidate.exists() {
                break candidate;
            }
            suffix += 1;
        };

        let temp_name = format!(
            "{BACKUP_TEMP_PREFIX}{}_{}.tmp",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        let temp_path = backup_dir.join(temp_name);

        {
            let source_conn = lock_conn!(self.conn);
            let mut dest_conn =
                Connection::open(&temp_path).map_err(|e| AppError::Database(e.to_string()))?;
            let backup = Backup::new(&source_conn, &mut dest_conn)
                .map_err(|e| AppError::Database(e.to_string()))?;
            backup
                .run_to_completion(100, std::time::Duration::from_millis(5), None)
                .map_err(|e| AppError::Database(format!("创建数据库安全备份失败: {e}")))?;
            drop(backup);
            let check: String = dest_conn
                .query_row("PRAGMA quick_check(1);", [], |row| row.get(0))
                .map_err(|e| AppError::Database(format!("校验备份完整性失败: {e}")))?;
            if !check.eq_ignore_ascii_case("ok") {
                return Err(AppError::Database(format!("备份文件校验失败: {check}")));
            }
        }

        if let Err(e) = fs::rename(&temp_path, &backup_path) {
            let _ = fs::remove_file(&temp_path);
            return Err(AppError::io(&backup_path, e));
        }

        prune_old_backups(&backup_dir, &backup_path);
        Ok(Some(backup_path))
    }

    pub(crate) fn in_savepoint<T>(
        conn: &Connection,
        name: &str,
        f: impl FnOnce() -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        conn.execute_batch(&format!("SAVEPOINT {name};"))
            .map_err(|e| AppError::Database(format!("开启 savepoint {name} 失败: {e}")))?;
        match f() {
            Ok(value) => {
                conn.execute_batch(&format!("RELEASE {name};"))
                    .map_err(|e| AppError::Database(format!("提交 savepoint {name} 失败: {e}")))?;
                Ok(value)
            }
            Err(err) => {
                let _ = conn.execute_batch(&format!("ROLLBACK TO {name}; RELEASE {name};"));
                Err(err)
            }
        }
    }

    pub(crate) fn create_tables(&self) -> Result<(), AppError> {
        let conn = lock_conn!(self.conn);
        Self::in_savepoint(&conn, "create_tables", || {
            Self::create_tables_on_conn(&conn)
        })
    }

    fn create_tables_on_conn(conn: &Connection) -> Result<(), AppError> {
        // 占位表：保持与统计查询 SQL 兼容（会话日志走内置占位名映射）
        conn.execute(
            "CREATE TABLE IF NOT EXISTS providers (
                id TEXT NOT NULL,
                app_type TEXT NOT NULL,
                name TEXT NOT NULL,
                PRIMARY KEY (id, app_type)
            )",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS proxy_request_logs (
                request_id TEXT PRIMARY KEY,
                provider_id TEXT NOT NULL,
                app_type TEXT NOT NULL,
                model TEXT NOT NULL,
                request_model TEXT,
                pricing_model TEXT,
                input_tokens INTEGER NOT NULL DEFAULT 0,
                output_tokens INTEGER NOT NULL DEFAULT 0,
                cache_read_tokens INTEGER NOT NULL DEFAULT 0,
                cache_creation_tokens INTEGER NOT NULL DEFAULT 0,
                input_token_semantics INTEGER NOT NULL DEFAULT 0,
                input_cost_usd TEXT NOT NULL DEFAULT '0',
                output_cost_usd TEXT NOT NULL DEFAULT '0',
                cache_read_cost_usd TEXT NOT NULL DEFAULT '0',
                cache_creation_cost_usd TEXT NOT NULL DEFAULT '0',
                total_cost_usd TEXT NOT NULL DEFAULT '0',
                latency_ms INTEGER NOT NULL,
                first_token_ms INTEGER,
                duration_ms INTEGER,
                status_code INTEGER NOT NULL,
                error_message TEXT,
                session_id TEXT,
                provider_type TEXT,
                is_streaming INTEGER NOT NULL DEFAULT 0,
                cost_multiplier TEXT NOT NULL DEFAULT '1.0',
                created_at INTEGER NOT NULL,
                data_source TEXT NOT NULL DEFAULT 'proxy'
            )",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_provider ON proxy_request_logs(provider_id, app_type)",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_created_at ON proxy_request_logs(created_at)",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_model ON proxy_request_logs(model)",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_session ON proxy_request_logs(session_id)",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_status ON proxy_request_logs(status_code)",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;
        Self::create_request_logs_usage_indexes_if_supported(conn)?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS model_pricing (
                model_id TEXT PRIMARY KEY,
                display_name TEXT NOT NULL,
                input_cost_per_million TEXT NOT NULL,
                output_cost_per_million TEXT NOT NULL,
                cache_read_cost_per_million TEXT NOT NULL DEFAULT '0',
                cache_creation_cost_per_million TEXT NOT NULL DEFAULT '0'
            )",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS usage_daily_rollups (
                date TEXT NOT NULL,
                app_type TEXT NOT NULL,
                provider_id TEXT NOT NULL,
                model TEXT NOT NULL,
                request_model TEXT NOT NULL DEFAULT '',
                pricing_model TEXT NOT NULL DEFAULT '',
                request_count INTEGER NOT NULL DEFAULT 0,
                success_count INTEGER NOT NULL DEFAULT 0,
                input_tokens INTEGER NOT NULL DEFAULT 0,
                output_tokens INTEGER NOT NULL DEFAULT 0,
                cache_read_tokens INTEGER NOT NULL DEFAULT 0,
                cache_creation_tokens INTEGER NOT NULL DEFAULT 0,
                input_token_semantics INTEGER NOT NULL DEFAULT 0,
                total_cost_usd TEXT NOT NULL DEFAULT '0',
                avg_latency_ms INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (date, app_type, provider_id, model, request_model, pricing_model)
            )",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS session_log_sync (
                file_path TEXT PRIMARY KEY,
                last_modified INTEGER NOT NULL,
                last_line_offset INTEGER NOT NULL DEFAULT 0,
                last_synced_at INTEGER NOT NULL,
                last_byte_offset INTEGER,
                last_tail_fingerprint INTEGER,
                parser_state TEXT
            )",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;
        Self::add_column_if_missing(conn, "session_log_sync", "parser_state", "TEXT")?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS session_usage_dedup (
                data_source TEXT NOT NULL,
                request_id TEXT NOT NULL,
                semantic_id TEXT NOT NULL,
                has_entry_id INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (data_source, request_id)
            )",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_session_usage_dedup_semantic
             ON session_usage_dedup(data_source, semantic_id, has_entry_id)",
            [],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;

        conn.execute(&format!("PRAGMA user_version = {SCHEMA_VERSION};"), [])
            .map_err(|e| AppError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn ensure_model_pricing_seeded(&self) -> Result<(), AppError> {
        let conn = lock_conn!(self.conn);
        Self::ensure_model_pricing_seeded_on_conn(&conn)
    }

    pub(crate) fn ensure_model_pricing_seeded_on_conn(conn: &Connection) -> Result<(), AppError> {
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_model_pricing_nocase ON model_pricing(model_id COLLATE NOCASE)",
            [],
        )
        .map_err(|e| AppError::Database(format!("创建模型定价索引失败: {e}")))?;

        Self::in_savepoint(conn, "seed_model_pricing", || {
            crate::usage::pricing_seeds::seed_model_pricing(conn)?;
            crate::usage::pricing_seeds::repair_current_model_pricing(conn)
        })
    }

    fn create_request_logs_usage_indexes_if_supported(conn: &Connection) -> Result<(), AppError> {
        if !Self::table_exists(conn, "proxy_request_logs")? {
            return Ok(());
        }

        let has_app_type = Self::has_column(conn, "proxy_request_logs", "app_type")?;
        let has_created_at = Self::has_column(conn, "proxy_request_logs", "created_at")?;
        if has_app_type && has_created_at {
            conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_request_logs_app_created_at
                 ON proxy_request_logs(app_type, created_at DESC)",
                [],
            )
            .map_err(|e| AppError::Database(format!("创建使用量应用时间索引失败: {e}")))?;
        }

        let required_columns = [
            "app_type",
            "data_source",
            "input_tokens",
            "output_tokens",
            "cache_read_tokens",
            "created_at",
            "cache_creation_tokens",
        ];
        for column in required_columns {
            if !Self::has_column(conn, "proxy_request_logs", column)? {
                return Ok(());
            }
        }

        conn.execute("DROP INDEX IF EXISTS idx_request_logs_dedup_lookup", [])
            .map_err(|e| AppError::Database(format!("删除旧使用量去重索引失败: {e}")))?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_dedup_lookup_expr
             ON proxy_request_logs(app_type, COALESCE(data_source, 'proxy'), input_tokens,
                                   output_tokens, cache_read_tokens, created_at,
                                   cache_creation_tokens)",
            [],
        )
        .map_err(|e| AppError::Database(format!("创建使用量去重表达式索引失败: {e}")))?;
        Ok(())
    }

    fn validate_identifier(s: &str, kind: &str) -> Result<(), AppError> {
        if s.is_empty() {
            return Err(AppError::Database(format!("{kind} 不能为空")));
        }
        if !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(AppError::Database(format!(
                "非法{kind}: {s}，仅允许字母、数字和下划线"
            )));
        }
        Ok(())
    }

    pub(crate) fn table_exists(conn: &Connection, table: &str) -> Result<bool, AppError> {
        Self::validate_identifier(table, "表名")?;

        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .map_err(|e| AppError::Database(format!("读取表名失败: {e}")))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| AppError::Database(format!("查询表名失败: {e}")))?;
        while let Some(row) = rows.next().map_err(|e| AppError::Database(e.to_string()))? {
            let name: String = row
                .get(0)
                .map_err(|e| AppError::Database(format!("解析表名失败: {e}")))?;
            if name.eq_ignore_ascii_case(table) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn has_column(
        conn: &Connection,
        table: &str,
        column: &str,
    ) -> Result<bool, AppError> {
        Self::validate_identifier(table, "表名")?;
        Self::validate_identifier(column, "列名")?;

        let sql = format!("PRAGMA table_info(\"{table}\");");
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| AppError::Database(format!("读取表结构失败: {e}")))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| AppError::Database(format!("查询表结构失败: {e}")))?;
        while let Some(row) = rows.next().map_err(|e| AppError::Database(e.to_string()))? {
            let name: String = row
                .get(1)
                .map_err(|e| AppError::Database(format!("读取列名失败: {e}")))?;
            if name.eq_ignore_ascii_case(column) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn add_column_if_missing(
        conn: &Connection,
        table: &str,
        column: &str,
        definition: &str,
    ) -> Result<bool, AppError> {
        Self::validate_identifier(table, "表名")?;
        Self::validate_identifier(column, "列名")?;

        if !Self::table_exists(conn, table)? {
            return Err(AppError::Database(format!(
                "表 {table} 不存在，无法添加列 {column}"
            )));
        }
        if Self::has_column(conn, table, column)? {
            return Ok(false);
        }

        let sql = format!("ALTER TABLE \"{table}\" ADD COLUMN \"{column}\" {definition};");
        conn.execute(&sql, [])
            .map_err(|e| AppError::Database(format!("为表 {table} 添加列 {column} 失败: {e}")))?;
        Ok(true)
    }

    pub fn rollup_and_prune(&self, retain_days: i64) -> Result<u64, AppError> {
        let cutoff = compute_local_midnight_cutoff(retain_days);
        let deleted = {
            let conn = lock_conn!(self.conn);
            Self::in_savepoint(&conn, "usage_rollup_prune", || {
                do_rollup_and_prune(&conn, cutoff)
            })?
        };
        if deleted > 0 {
            self.invalidate_log_count_cache();
            crate::usage_events::notify_log_recorded();
        }
        Ok(deleted)
    }

    pub(crate) fn get_provider_ids(&self, app_type: &str) -> Result<std::collections::HashSet<String>, AppError> {
        let conn = lock_conn!(self.conn);
        let mut stmt = conn
            .prepare("SELECT id FROM providers WHERE app_type = ?1")
            .map_err(|e| AppError::Database(format!("查询供应商列表失败: {e}")))?;
        let rows = stmt
            .query_map([app_type], |row| row.get::<_, String>(0))
            .map_err(|e| AppError::Database(format!("查询供应商列表失败: {e}")))?;
        let mut ids = std::collections::HashSet::new();
        for row in rows {
            ids.insert(row.map_err(|e| AppError::Database(format!("解析供应商 ID 失败: {e}")))?);
        }
        Ok(ids)
    }

    pub(crate) fn reset_codex_usage(&self) -> Result<(), AppError> {
        let codex_dir = get_codex_config_dir();
        let conn = lock_conn!(self.conn);
        Self::in_savepoint(&conn, "reset_codex_usage", || {
            crate::usage::importers::codex::reset_codex_usage_on_conn(&conn, &codex_dir)
        })?;
        drop(conn);
        crate::usage::importers::codex::clear_codex_replay_caches();
        self.invalidate_log_count_cache();
        Ok(())
    }
}

fn compute_local_midnight_cutoff(retain_days: i64) -> i64 {
    let retain_days = retain_days.max(0);
    let target_date = Local::now().date_naive() - chrono::Duration::days(retain_days);
    let midnight = target_date
        .and_hms_opt(0, 0, 0)
        .expect("00:00:00 is valid NaiveTime");
    match midnight.and_local_timezone(Local) {
        LocalResult::Single(dt) => dt.timestamp(),
        LocalResult::Ambiguous(earliest, _) => earliest.timestamp(),
        LocalResult::None => target_date
            .and_hms_opt(1, 0, 0)
            .and_then(|t| t.and_local_timezone(Local).earliest())
            .map(|dt| dt.timestamp())
            .unwrap_or_else(|| midnight.and_utc().timestamp()),
    }
}

fn do_rollup_and_prune(conn: &Connection, cutoff: i64) -> Result<u64, AppError> {
    let has_old: i64 = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM proxy_request_logs WHERE created_at < ?1)",
            [cutoff],
            |row| row.get(0),
        )
        .map_err(|e| AppError::Database(format!("检查待归档日志失败: {e}")))?;
    if has_old == 0 {
        return Ok(0);
    }

    let effective_filter = crate::usage::stats::effective_usage_log_filter("proxy_request_logs");
    let fresh_input = crate::usage::sql_helpers::fresh_input_sql("");
    let fresh_semantics = crate::usage::sql_helpers::INPUT_TOKEN_SEMANTICS_FRESH;

    let sql = format!(
        "INSERT INTO usage_daily_rollups (
            date, app_type, provider_id, model, request_model, pricing_model,
            request_count, success_count, input_tokens, output_tokens,
            cache_read_tokens, cache_creation_tokens, input_token_semantics,
            total_cost_usd, avg_latency_ms
         )
         SELECT
            date(created_at, 'unixepoch', 'localtime') AS date,
            app_type,
            provider_id,
            model,
            COALESCE(request_model, '') AS request_model,
            COALESCE(pricing_model, '') AS pricing_model,
            COUNT(*) AS request_count,
            SUM(CASE WHEN status_code >= 200 AND status_code < 300 THEN 1 ELSE 0 END) AS success_count,
            COALESCE(SUM({fresh_input}), 0) AS input_tokens,
            COALESCE(SUM(output_tokens), 0) AS output_tokens,
            COALESCE(SUM(cache_read_tokens), 0) AS cache_read_tokens,
            COALESCE(SUM(cache_creation_tokens), 0) AS cache_creation_tokens,
            {fresh_semantics} AS input_token_semantics,
            printf('%.10f', COALESCE(SUM(CAST(total_cost_usd AS REAL)), 0.0)) AS total_cost_usd,
            CAST(ROUND(AVG(latency_ms)) AS INTEGER) AS avg_latency_ms
         FROM proxy_request_logs
         WHERE created_at < ?1 AND ({effective_filter})
         GROUP BY
            date(created_at, 'unixepoch', 'localtime'),
            app_type,
            provider_id,
            model,
            COALESCE(request_model, ''),
            COALESCE(pricing_model, '')
         ON CONFLICT(date, app_type, provider_id, model, request_model, pricing_model) DO UPDATE SET
            avg_latency_ms = CASE
                WHEN (usage_daily_rollups.request_count + excluded.request_count) > 0 THEN
                    CAST(ROUND(
                        (usage_daily_rollups.avg_latency_ms * usage_daily_rollups.request_count
                         + excluded.avg_latency_ms * excluded.request_count) * 1.0
                        / (usage_daily_rollups.request_count + excluded.request_count)
                    ) AS INTEGER)
                ELSE 0
            END,
            request_count = usage_daily_rollups.request_count + excluded.request_count,
            success_count = usage_daily_rollups.success_count + excluded.success_count,
            input_tokens = usage_daily_rollups.input_tokens + excluded.input_tokens,
            output_tokens = usage_daily_rollups.output_tokens + excluded.output_tokens,
            cache_read_tokens = usage_daily_rollups.cache_read_tokens + excluded.cache_read_tokens,
            cache_creation_tokens = usage_daily_rollups.cache_creation_tokens + excluded.cache_creation_tokens,
            input_token_semantics = {fresh_semantics},
            total_cost_usd = printf(
                '%.10f',
                CAST(usage_daily_rollups.total_cost_usd AS REAL) + CAST(excluded.total_cost_usd AS REAL)
            )"
    );

    conn.execute(&sql, [cutoff])
        .map_err(|e| AppError::Database(format!("聚合历史用量失败: {e}")))?;

    let deleted = conn
        .execute("DELETE FROM proxy_request_logs WHERE created_at < ?1", [cutoff])
        .map_err(|e| AppError::Database(format!("清理已聚合日志失败: {e}")))? as u64;
    Ok(deleted)
}

fn prune_old_backups(backup_dir: &Path, keep_path: &Path) {
    let Ok(entries) = fs::read_dir(backup_dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path == keep_path || !path.is_file() {
                return None;
            }
            let name = path.file_name()?.to_str()?;
            if !name.starts_with("usage_backup_") || !name.ends_with(".db") {
                return None;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((modified, path))
        })
        .collect();

    if files.len() < MAX_BACKUPS_TO_KEEP {
        return;
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(MAX_BACKUPS_TO_KEEP - 1) {
        let _ = fs::remove_file(path);
    }
}
