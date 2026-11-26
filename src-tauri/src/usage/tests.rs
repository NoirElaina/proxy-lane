use crate::error::AppError;
use crate::usage::calculator::{CostCalculator, ModelPricing, TokenUsage};
use crate::usage::database::{lock_conn, Database};
use crate::usage::exchange_rates::{parse_floatrates, parse_open_er_api};
use crate::usage::importers::{
    codex::sync_codex_usage_with_cursors, gemini::sync_gemini_usage, load_sync_cursors,
    sync_claude_session_logs,
};
use crate::usage::model_pricing::{
    sync_local_model_pricing, update_model_pricing, ModelPricingInfo,
};
use rust_decimal::Decimal;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static ENV_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

struct TestHome {
    dir: PathBuf,
    prev: Option<std::ffi::OsString>,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl TestHome {
    fn new(name: &str) -> Self {
        let guard = ENV_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "proxy_lane_test_{name}_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("create temp home");
        let prev = std::env::var_os("PROXY_LANE_TEST_HOME");
        unsafe {
            std::env::set_var("PROXY_LANE_TEST_HOME", &dir);
        }
        Self {
            dir,
            prev,
            _guard: guard,
        }
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        unsafe {
            match &self.prev {
                Some(v) => std::env::set_var("PROXY_LANE_TEST_HOME", v),
                None => std::env::remove_var("PROXY_LANE_TEST_HOME"),
            }
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn memory_db_seeds_pricing_and_computes_claude_cost() -> Result<(), AppError> {
    let db = Database::memory()?;
    let conn = lock_conn!(db.conn);
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM model_pricing", [], |r| r.get(0))
        .expect("count model_pricing");
    assert!(count > 100, "expected built-in seeded models, got {count}");

    let pricing: ModelPricing =
        crate::usage::stats::find_model_pricing(&conn, "claude-sonnet-4-5")
            .expect("find claude-sonnet-4-5 pricing");
    let usage = TokenUsage {
        input_tokens: 1_000,
        output_tokens: 500,
        cache_read_tokens: 2_000,
        cache_creation_tokens: 1_000,
        cache_creation_1h_tokens: 0,
        model: Some("claude-sonnet-4-5".into()),
        message_id: None,
    };
    let cost = CostCalculator::calculate_for_app("claude", &usage, &pricing, Decimal::ONE);
    assert!(cost.total_cost > Decimal::ZERO);
    Ok(())
}

#[test]
fn claude_importer_reads_incremental_jsonl_and_summarizes() -> Result<(), AppError> {
    let home = TestHome::new("claude");
    let project_dir = home.dir.join(".claude").join("projects").join("demo-proj");
    fs::create_dir_all(&project_dir).expect("create claude proj dir");
    let log_path = project_dir.join("sess-1.jsonl");
    let line1 = r#"{"type":"assistant","uuid":"u1","timestamp":"2026-11-26T10:00:00Z","sessionId":"sess-1","message":{"id":"msg_1","model":"claude-sonnet-4-5","usage":{"input_tokens":120,"output_tokens":40,"cache_read_input_tokens":800,"cache_creation_input_tokens":50}}}"#;
    fs::write(&log_path, format!("{line1}\n")).expect("write claude log");

    let db = Database::memory()?;
    let cursors1 = load_sync_cursors(&db)?;
    let res1 = sync_claude_session_logs(&db, &cursors1)?;
    assert_eq!(res1.imported, 1);

    let summary1 = db.get_usage_summary(None, None, Some("claude"), None, None)?;
    assert_eq!(summary1.total_requests, 1);
    assert_eq!(summary1.total_input_tokens, 120);
    assert_eq!(summary1.total_output_tokens, 40);
    assert_eq!(summary1.total_cache_read_tokens, 800);
    assert_eq!(summary1.total_cache_creation_tokens, 50);

    // Unchanged file skips without re-importing
    let cursors2 = load_sync_cursors(&db)?;
    let res2 = sync_claude_session_logs(&db, &cursors2)?;
    assert_eq!(res2.imported, 0);

    // Appending new record imports only the new line
    let line2 = r#"{"type":"assistant","uuid":"u2","timestamp":"2026-11-26T10:01:00Z","sessionId":"sess-1","message":{"id":"msg_2","model":"claude-sonnet-4-5","usage":{"input_tokens":30,"output_tokens":10,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#;
    fs::write(&log_path, format!("{line1}\n{line2}\n")).expect("append claude log");
    let cursors3 = load_sync_cursors(&db)?;
    let res3 = sync_claude_session_logs(&db, &cursors3)?;
    assert_eq!(res3.imported, 1);

    let summary2 = db.get_usage_summary(None, None, Some("claude"), None, None)?;
    assert_eq!(summary2.total_requests, 2);
    assert_eq!(summary2.total_input_tokens, 150);
    Ok(())
}

#[test]
fn codex_and_gemini_importers_parse_and_isolate_apps() -> Result<(), AppError> {
    let home = TestHome::new("codex_gemini");

    let codex_dir = home
        .dir
        .join(".codex")
        .join("sessions")
        .join("2026")
        .join("11")
        .join("26");
    fs::create_dir_all(&codex_dir).expect("create codex dir");
    let codex_uuid = "019b1234-5678-7000-8000-000000000001";
    let codex_jsonl = concat!(
        r#"{"timestamp":"2026-11-26T10:00:00Z","type":"session_meta","payload":{"id":"019b1234-5678-7000-8000-000000000001","cwd":"D:/work"}}"#,
        "\n",
        r#"{"timestamp":"2026-11-26T10:00:01Z","type":"turn_context","payload":{"model":"gpt-5.4"}}"#,
        "\n",
        r#"{"timestamp":"2026-11-26T10:00:05Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1000,"cached_input_tokens":600,"output_tokens":100},"total_token_usage":{"input_tokens":1000,"cached_input_tokens":600,"output_tokens":100}}}}"#,
        "\n",
    );
    fs::write(
        codex_dir.join(format!("rollout-2026-11-26T10-00-00-{codex_uuid}.jsonl")),
        codex_jsonl,
    )
    .expect("write codex jsonl");

    let gemini_dir = home
        .dir
        .join(".gemini")
        .join("tmp")
        .join("proj")
        .join("chats");
    fs::create_dir_all(&gemini_dir).expect("create gemini dir");
    let gemini_doc = r#"{
        "sessionId": "gem-sess-1",
        "messages": [
            {"id":"g1","type":"gemini","model":"gemini-2.5-pro","timestamp":"2026-11-26T11:00:00Z","tokens":{"input":500,"output":120,"cached":300,"thoughts":30}}
        ]
    }"#;
    fs::write(gemini_dir.join("session-gem.json"), gemini_doc).expect("write gemini doc");

    let db = Database::memory()?;
    let cursors = load_sync_cursors(&db)?;
    let c_res = sync_codex_usage_with_cursors(&db, &cursors)?;
    assert_eq!(c_res.imported, 1);
    let g_res = sync_gemini_usage(&db, &cursors)?;
    assert_eq!(g_res.imported, 1);

    let by_app = db.get_usage_summary_by_app(None, None, None, None)?;
    let codex = by_app
        .iter()
        .find(|r| r.app_type == "codex")
        .expect("codex row");
    assert_eq!(codex.summary.total_input_tokens, 400);
    assert_eq!(codex.summary.total_cache_read_tokens, 600);
    assert_eq!(codex.summary.total_output_tokens, 100);

    let gem = by_app
        .iter()
        .find(|r| r.app_type == "gemini")
        .expect("gemini row");
    assert_eq!(gem.summary.total_input_tokens, 200);
    assert_eq!(gem.summary.total_output_tokens, 150);
    assert_eq!(gem.summary.total_cache_read_tokens, 300);
    Ok(())
}

#[test]
fn pricing_override_and_rollup_prune_work_end_to_end() -> Result<(), AppError> {
    let _home = TestHome::new("rollup");
    let db = Database::memory()?;
    let now = chrono::Utc::now().timestamp();
    let old_ts = now - 40 * 86_400;

    {
        let conn = lock_conn!(db.conn);
        conn.execute(
            "INSERT INTO proxy_request_logs (
                request_id, provider_id, app_type, model, request_model,
                input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                total_cost_usd, latency_ms, status_code, created_at, data_source, input_token_semantics
            ) VALUES ('r-old', '_session', 'claude', 'custom-test-model', 'custom-test-model', 1000000, 0, 0, 0, '0', 100, 200, ?1, 'claude_session', 2)",
            [old_ts],
        )?;
    }

    update_model_pricing(
        &db,
        ModelPricingInfo {
            model_id: "custom-test-model".into(),
            display_name: "Custom Test".into(),
            input_cost_per_million: "3.00".into(),
            output_cost_per_million: "15.00".into(),
            cache_read_cost_per_million: "0".into(),
            cache_creation_cost_per_million: "0".into(),
        },
    )?;

    sync_local_model_pricing(&db)?;
    let total_before = db.get_usage_summary(None, None, None, None, None)?;
    assert_eq!(total_before.total_requests, 1);
    assert_eq!(total_before.total_cost.parse::<f64>().unwrap_or(0.0), 3.0);

    let deleted = db.rollup_and_prune(30)?;
    assert_eq!(deleted, 1);

    let total_after = db.get_usage_summary(None, None, None, None, None)?;
    assert_eq!(total_after.total_requests, 1);
    assert_eq!(total_after.total_cost.parse::<f64>().unwrap_or(0.0), 3.0);
    Ok(())
}

#[test]
fn exchange_rate_parsers_extract_valid_currencies() {
    let open_er = r#"{"result":"success","rates":{"CNY":7.21,"EUR":0.91,"BAD":-1,"JPY":152.3}}"#;
    let r1 = parse_open_er_api(open_er).expect("parse open_er");
    assert_eq!(r1.get("CNY"), Some(&7.21));
    assert_eq!(r1.get("EUR"), Some(&0.91));
    assert_eq!(r1.get("JPY"), Some(&152.3));

    let floatrates = r#"{"cny":{"rate":7.2},"krw":{"rate":"1430.5"}}"#;
    let r2 = parse_floatrates(floatrates).expect("parse floatrates");
    assert_eq!(r2.get("CNY"), Some(&7.2));
    assert_eq!(r2.get("KRW"), Some(&1430.5));
}
