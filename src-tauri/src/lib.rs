mod app_paths;
mod commands_usage;
mod config;
mod diagnostics;
mod error;
mod launcher;
mod sync_utils;
mod usage;
mod usage_events;
mod winproc;

use config::{AppKind, AppProfile, Settings, config_path, redetect_executable};
use serde::Serialize;
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

struct CloseToTray(AtomicBool);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsPayload {
    settings: Settings,
    config_path: String,
    warning: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProcessLogPayload {
    app: String,
    stream: String,
    line: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProcessExitPayload {
    app: String,
    success: bool,
    code: Option<i32>,
}

#[tauri::command]
fn load_settings() -> SettingsPayload {
    let (settings, warning) = Settings::load();
    SettingsPayload {
        settings,
        config_path: config_path().to_string_lossy().into_owned(),
        warning,
    }
}

#[tauri::command]
fn save_settings(
    settings: Settings,
    close_to_tray: State<'_, CloseToTray>,
) -> Result<String, String> {
    close_to_tray
        .0
        .store(settings.close_to_tray, Ordering::Relaxed);
    settings.save()?;
    Ok(config_path().to_string_lossy().into_owned())
}

#[tauri::command]
fn detect_clash_port() -> Option<u16> {
    config::detect_clash_port()
}

#[tauri::command]
fn get_clash_status() -> config::ClashStatus {
    config::read_clash_status()
}

#[tauri::command]
fn detect_executable(profile: AppProfile) -> Option<String> {
    redetect_executable(&profile)
}

#[tauri::command]
fn is_app_running(profile: AppProfile) -> Result<bool, String> {
    if !matches!(profile.kind, AppKind::Desktop) {
        return Ok(false);
    }
    launcher::profile_is_running(&profile)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchResponse {
    message: String,
    tone: String,
}

#[tauri::command]
fn get_system_proxy_status() -> launcher::SystemProxyStatus {
    launcher::read_system_proxy_status()
}

#[tauri::command]
fn launch_app(
    app: AppHandle,
    profile: AppProfile,
    proxy_url: String,
    stop_existing: bool,
) -> Result<LaunchResponse, String> {
    let outcome = launcher::launch(&profile, &proxy_url, stop_existing)?;
    let mut child = outcome.child;
    let name = profile.name.clone();

    if let Some(stdout) = child.stdout.take() {
        stream_output(app.clone(), name.clone(), "stdout", stdout);
    }
    if let Some(stderr) = child.stderr.take() {
        stream_output(app.clone(), name.clone(), "stderr", stderr);
    }

    thread::spawn(move || {
        let result = child.wait();
        let (success, code) = match result {
            Ok(status) => (status.success(), status.code()),
            Err(_) => (false, None),
        };
        let _ = app.emit(
            "process-exit",
            ProcessExitPayload {
                app: name,
                success,
                code,
            },
        );
    });

    Ok(LaunchResponse {
        message: outcome.message,
        tone: outcome.tone.to_owned(),
    })
}

fn stream_output<R: Read + Send + 'static>(
    app: AppHandle,
    name: String,
    stream: &'static str,
    reader: R,
) {
    thread::spawn(move || {
        for line in BufReader::new(reader).lines() {
            let Ok(line) = line else {
                break;
            };
            let _ = app.emit(
                "process-log",
                ProcessLogPayload {
                    app: name.clone(),
                    stream: stream.to_owned(),
                    line,
                },
            );
        }
    });
}

#[tauri::command]
async fn probe_app(
    profile: AppProfile,
    proxy_url: String,
    address: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        diagnostics::diagnose(&proxy_url, &address, &profile.probe_url)
    })
    .await
    .map_err(|error| format!("诊断任务异常：{error}"))?
}

#[tauri::command]
async fn inspect_network(
    profile: AppProfile,
    proxy_url: String,
    address: String,
) -> Result<diagnostics::NetworkInspectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        diagnostics::inspect(&proxy_url, &address, &profile.probe_url)
    })
    .await
    .map_err(|error| format!("网络检测任务异常：{error}"))?
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 ProxyLane", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("ProxyLane")
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            ) {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let (settings, _) = Settings::load();
            app.manage(CloseToTray(AtomicBool::new(settings.close_to_tray)));
            setup_tray(app)?;

            let db = std::sync::Arc::new(
                usage::database::Database::init()
                    .map_err(|e| std::io::Error::other(e.to_string()))?,
            );
            app.manage(commands_usage::AppState { db: db.clone() });
            usage_events::init(app.handle().clone());

            let startup_db = db.clone();
            tauri::async_runtime::spawn(async move {
                let _ = startup_db
                    .run_blocking(|d| {
                        let _ = d.rollup_and_prune(30);
                        let _ = crate::usage::model_pricing::sync_local_model_pricing(d);
                        let _ = d.backfill_missing_usage_costs();
                        Ok(())
                    })
                    .await;

                const SESSION_SYNC_INTERVAL_SECS: u64 = 600;
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(
                    SESSION_SYNC_INTERVAL_SECS,
                ));
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

                loop {
                    ticker.tick().await;
                    if !commands_usage::UsagePreferences::load().session_auto_sync_enabled {
                        continue;
                    }
                    let db_for_sync = startup_db.clone();
                    let _guard = usage::importers::session_sync_mutex().lock().await;
                    let synced = tauri::async_runtime::spawn_blocking(move || {
                        usage::importers::sync_all_unlocked(&db_for_sync)
                    })
                    .await;
                    if let Ok(result) = synced {
                        if result.imported > 0 {
                            startup_db.invalidate_log_count_cache();
                        }
                    }
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window
                    .app_handle()
                    .state::<CloseToTray>()
                    .0
                    .load(Ordering::Relaxed)
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            load_settings,
            save_settings,
            detect_clash_port,
            get_clash_status,
            detect_executable,
            is_app_running,
            get_system_proxy_status,
            launch_app,
            probe_app,
            inspect_network,
            commands_usage::get_usage_preferences,
            commands_usage::save_usage_preferences,
            commands_usage::get_usage_summary,
            commands_usage::get_session_usage_summary,
            commands_usage::get_usage_summary_by_app,
            commands_usage::get_usage_trends,
            commands_usage::get_usage_first_date,
            commands_usage::get_provider_stats,
            commands_usage::get_model_stats,
            commands_usage::get_request_logs,
            commands_usage::get_request_detail,
            commands_usage::get_model_pricing,
            commands_usage::update_model_pricing,
            commands_usage::update_model_pricing_batch,
            commands_usage::get_models_dev_sync_config,
            commands_usage::save_models_dev_sync_config,
            commands_usage::record_models_dev_sync_result,
            commands_usage::fetch_models_dev,
            commands_usage::delete_model_pricing,
            commands_usage::sync_session_usage,
            commands_usage::get_session_usage_last_sync,
            commands_usage::rebuild_codex_usage,
            commands_usage::fetch_exchange_rates
        ])
        .run(tauri::generate_context!())
        .expect("error while running proxy lane");
}
