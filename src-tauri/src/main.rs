#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod deeplink;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use d2r_core::domain::transfer::TransferGameVersion;
use d2r_core::projection::host::{
    HostSessionStore, default_d2r_save_dir, pick_save_as_dialog, pick_save_dir_dialog,
    pick_save_file_dialog, scan_save_dir as host_scan_save_dir,
};
use d2r_core::projection::{ActionRejection, RejectionCode, SessionEnvelope, UiIntent};
use deeplink::{
    DeepLinkStatusView, QueuedDeepLinkItem, decode_deeplink_items, extract_ortho_uri_from_args,
    plan_deeplink_uri, register_current_app, run_startup_auto_registration, unregister_current_app,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{Emitter, Manager, State};

const DEFAULT_SMOKE_TIMEOUT_MS: u64 = 15_000;
const FORENSICS_REGISTRY_REL: &str = "constants/alpha_v105_forensics.json";

fn has_forensics_registry(dir: &Path) -> bool {
    dir.join(FORENSICS_REGISTRY_REL).is_file()
}

fn find_d2r_data_dir_from_exe(exe_path: &Path, compile_manifest_dir: Option<&str>) -> Option<PathBuf> {
    for ancestor in exe_path.ancestors() {
        let candidate = ancestor.join("d2r-data");
        if has_forensics_registry(&candidate) {
            return Some(candidate);
        }
    }
    if let Some(manifest_dir) = compile_manifest_dir {
        for rel in ["../../d2r-data", "../d2r-data"] {
            let candidate = Path::new(manifest_dir).join(rel);
            if has_forensics_registry(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn ensure_d2r_data_path_env() {
    if let Some(existing) = std::env::var_os("D2R_DATA_PATH")
        && has_forensics_registry(Path::new(&existing))
    {
        return;
    }
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ortho-desktop.exe"));
    if let Some(data_dir) = find_d2r_data_dir_from_exe(&exe_path, Some(env!("CARGO_MANIFEST_DIR"))) {
        // SAFETY: Called single-threaded at the very start of main() before Tauri/tokio spawns threads.
        unsafe {
            std::env::set_var("D2R_DATA_PATH", &data_dir);
        }
    }
}

struct AppState(Arc<Mutex<HostSessionStore>>);

struct DeepLinkRuntime {
    status: DeepLinkStatusView,
    pending_uris: Vec<String>,
    queued_items: Vec<QueuedDeepLinkItem>,
}

struct DeepLinkState(Arc<Mutex<DeepLinkRuntime>>);

#[derive(Debug, Clone, PartialEq, Eq)]
struct SmokeConfig {
    enabled: bool,
    timeout_ms: u64,
    output_path: Option<PathBuf>,
    no_auto_register: bool,
    wait_deeplink: bool,
}

struct SmokeState {
    config: SmokeConfig,
    started_at: Instant,
    reported: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct SmokeReport {
    ok: bool,
    host_mode: String,
    elm_mounted: bool,
    ipc_roundtrip_ok: bool,
    default_dir: Option<String>,
    console_errors: Vec<String>,
    #[serde(default)]
    deeplink_received: Option<String>,
    #[serde(default)]
    deeplink_status: Option<Value>,
    #[serde(default)]
    deeplink_plan_ok: Option<bool>,
    #[serde(default)]
    deeplink_plan_item_count: Option<usize>,
    #[serde(default)]
    session_loaded: Option<bool>,
    #[serde(default)]
    status_banner: Option<String>,
    #[serde(default)]
    active_file: Option<String>,
    #[serde(default)]
    loading_modal_hidden: Option<bool>,
}

fn parse_smoke_args<I>(args: I, env_enabled: bool) -> SmokeConfig
where
    I: IntoIterator<Item = String>,
{
    let mut enabled = env_enabled;
    let mut timeout_ms = DEFAULT_SMOKE_TIMEOUT_MS;
    let mut output_path = None;
    let mut explicit_no_auto_register = false;
    let mut allow_auto_register = false;
    let mut wait_deeplink = false;
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        if arg == "--smoke-test" {
            enabled = true;
        } else if arg == "--no-auto-register" {
            explicit_no_auto_register = true;
        } else if arg == "--allow-auto-register" {
            allow_auto_register = true;
        } else if arg == "--wait-deeplink" {
            wait_deeplink = true;
        } else if arg == "--smoke-timeout-ms" {
            if let Some(val) = iter.next()
                && let Ok(parsed) = val.parse::<u64>()
                && parsed > 0
            {
                timeout_ms = parsed;
            }
        } else if let Some(val) = arg.strip_prefix("--smoke-timeout-ms=") {
            if let Ok(parsed) = val.parse::<u64>()
                && parsed > 0
            {
                timeout_ms = parsed;
            }
        } else if arg == "--smoke-output" {
            if let Some(val) = iter.next()
                && !val.trim().is_empty()
            {
                output_path = Some(PathBuf::from(val));
            }
        } else if let Some(val) = arg.strip_prefix("--smoke-output=")
            && !val.trim().is_empty()
        {
            output_path = Some(PathBuf::from(val));
        }
    }

    let no_auto_register = explicit_no_auto_register || (enabled && !allow_auto_register);

    SmokeConfig {
        enabled,
        timeout_ms,
        output_path,
        no_auto_register,
        wait_deeplink,
    }
}

fn evaluate_smoke_report(report: &SmokeReport, elapsed_ms: u128) -> (bool, Value) {
    let passed = report.ok
        && report.elm_mounted
        && report.ipc_roundtrip_ok
        && report.console_errors.is_empty();

    let payload = json!({
        "ok": passed,
        "host_mode": report.host_mode,
        "elm_mounted": report.elm_mounted,
        "ipc_roundtrip_ok": report.ipc_roundtrip_ok,
        "default_dir": report.default_dir,
        "console_errors": report.console_errors,
        "deeplink_received": report.deeplink_received,
        "deeplink_status": report.deeplink_status,
        "deeplink_plan_ok": report.deeplink_plan_ok,
        "deeplink_plan_item_count": report.deeplink_plan_item_count,
        "session_loaded": report.session_loaded,
        "status_banner": report.status_banner,
        "active_file": report.active_file,
        "loading_modal_hidden": report.loading_modal_hidden,
        "elapsed_ms": elapsed_ms,
    });

    (passed, payload)
}

fn emit_smoke_payload(output_path: Option<&PathBuf>, payload: &Value) {
    let line = payload.to_string();
    println!("{line}");
    if let Some(path) = output_path {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, format!("{line}\n"));
    }
}

fn lock_error_envelope(err: impl std::fmt::Display) -> SessionEnvelope {
    SessionEnvelope {
        ok: false,
        session: None,
        rejection: Some(ActionRejection::new(
            RejectionCode::RejectionUnknown,
            "state_lock_poisoned",
            format!("Failed to lock host session store: {err}"),
        )),
    }
}

fn build_scan_dir_response(dir: &str) -> Value {
    match host_scan_save_dir(dir) {
        Ok(files) => json!({ "ok": true, "dir": dir, "files": files }),
        Err(error) => json!({ "ok": false, "dir": dir, "files": [], "error": error }),
    }
}

fn build_save_to_path_response(store: &HostSessionStore, path: &str) -> Value {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return json!({ "ok": false, "error": "Target save path cannot be empty." });
    }
    match store.save_to_path(trimmed) {
        Ok(bytes) => json!({ "ok": true, "path": trimmed, "bytes": bytes }),
        Err(err) => json!({ "ok": false, "error": err.message }),
    }
}

fn build_default_save_dir_response() -> Value {
    json!({ "dir": default_d2r_save_dir() })
}

fn smoke_log(enabled: bool, msg: &str) {
    if enabled {
        eprintln!("[smoke] {msg}");
    }
}

#[tauri::command]
fn get_smoke_config(smoke: State<'_, SmokeState>) -> Value {
    smoke_log(smoke.config.enabled, "cmd get_smoke_config");
    json!({
        "enabled": smoke.config.enabled,
        "wait_deeplink": smoke.config.wait_deeplink,
    })
}

#[tauri::command]
fn report_smoke_result(
    app: tauri::AppHandle,
    smoke: State<'_, SmokeState>,
    report: SmokeReport,
) -> Value {
    if !smoke.config.enabled {
        return json!({ "accepted": false, "passed": false });
    }

    let elapsed_ms = smoke.started_at.elapsed().as_millis();
    let (passed, payload) = evaluate_smoke_report(&report, elapsed_ms);

    if !smoke.reported.swap(true, Ordering::SeqCst) {
        smoke_log(true, &format!("cmd report_smoke_result passed={passed}"));
        emit_smoke_payload(smoke.config.output_path.as_ref(), &payload);
        let exit_code = if passed { 0 } else { 1 };
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            app.exit(exit_code);
            std::thread::sleep(Duration::from_millis(500));
            std::process::exit(exit_code);
        });
    }

    json!({ "accepted": true, "passed": passed })
}

#[tauri::command]
fn get_deeplink_status(state: State<'_, DeepLinkState>) -> Result<DeepLinkStatusView, String> {
    state
        .0
        .lock()
        .map(|rt| rt.status.clone())
        .map_err(|err| format!("Failed to lock deeplink state: {err}"))
}

#[tauri::command]
fn register_deeplink(state: State<'_, DeepLinkState>) -> Result<DeepLinkStatusView, String> {
    let status = register_current_app();
    if let Ok(mut rt) = state.0.lock() {
        rt.status = status.clone();
    }
    Ok(status)
}

#[tauri::command]
fn unregister_deeplink(state: State<'_, DeepLinkState>) -> Result<DeepLinkStatusView, String> {
    let status = unregister_current_app();
    if let Ok(mut rt) = state.0.lock() {
        rt.status = status.clone();
    }
    Ok(status)
}

#[tauri::command]
fn consume_pending_deeplinks(state: State<'_, DeepLinkState>) -> Result<Vec<String>, String> {
    state
        .0
        .lock()
        .map(|mut rt| std::mem::take(&mut rt.pending_uris))
        .map_err(|err| format!("Failed to lock deeplink state: {err}"))
}

#[tauri::command]
async fn plan_deeplink_import(uri: String, clipboard_json: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        plan_deeplink_uri(&uri, clipboard_json.as_deref(), TransferGameVersion::Unspecified)
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

fn queued_summary(items: &[QueuedDeepLinkItem]) -> (usize, Vec<String>) {
    let codes = items.iter().map(|q| q.code.clone()).collect();
    (items.len(), codes)
}

#[tauri::command]
fn get_queued_deeplink_items(state: State<'_, DeepLinkState>) -> Result<Value, String> {
    let rt = state
        .0
        .lock()
        .map_err(|err| format!("Failed to lock deeplink state: {err}"))?;
    let (count, codes) = queued_summary(&rt.queued_items);
    Ok(json!({ "count": count, "codes": codes }))
}

#[tauri::command]
async fn apply_deeplink_import(
    state: State<'_, AppState>,
    deeplink_state: State<'_, DeepLinkState>,
    uri: String,
    clipboard_json: Option<String>,
) -> Result<Value, String> {
    let store_arc = Arc::clone(&state.0);
    let dl_arc = Arc::clone(&deeplink_state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let (_plan, items) = match decode_deeplink_items(
            &uri,
            clipboard_json.as_deref(),
            TransferGameVersion::Unspecified,
        ) {
            Ok(pair) => pair,
            Err(err) => return json!({ "ok": false, "error": err }),
        };

        let staged = match store_arc.lock() {
            Ok(mut store) => store.stage_items_into_temp_inventory(items),
            Err(err) => return json!({ "ok": false, "error": format!("Failed to lock store: {err}") }),
        };

        let queued_added = staged.overflow_items.len();
        let (queued_total, queued_codes) = match dl_arc.lock() {
            Ok(mut rt) => {
                for item in staged.overflow_items {
                    let code = item.code.trim().to_string();
                    rt.queued_items.push(QueuedDeepLinkItem {
                        item,
                        code,
                        source_uri: uri.clone(),
                    });
                }
                queued_summary(&rt.queued_items)
            }
            Err(err) => return json!({ "ok": false, "error": format!("Failed to lock deeplink state: {err}") }),
        };

        json!({
            "ok": true,
            "placed_count": staged.placed_count,
            "queued_added": queued_added,
            "queued_total": queued_total,
            "queued_codes": queued_codes,
            "envelope": staged.envelope,
        })
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

#[tauri::command]
async fn drain_queued_deeplink_items(
    state: State<'_, AppState>,
    deeplink_state: State<'_, DeepLinkState>,
) -> Result<Value, String> {
    let store_arc = Arc::clone(&state.0);
    let dl_arc = Arc::clone(&deeplink_state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let pending = match dl_arc.lock() {
            Ok(mut rt) => std::mem::take(&mut rt.queued_items),
            Err(err) => return json!({ "ok": false, "error": format!("Failed to lock deeplink state: {err}") }),
        };
        if pending.is_empty() {
            let envelope = match store_arc.lock() {
                Ok(store) => store.get_session(),
                Err(err) => lock_error_envelope(err),
            };
            return json!({
                "ok": true,
                "placed_count": 0,
                "remaining_count": 0,
                "queued_codes": [],
                "envelope": envelope,
            });
        }

        let mut source_map: Vec<(String, String)> = pending
            .iter()
            .map(|q| (q.code.clone(), q.source_uri.clone()))
            .collect();
        let raw_items = pending.into_iter().map(|q| q.item).collect();

        let staged = match store_arc.lock() {
            Ok(mut store) => store.stage_items_into_temp_inventory(raw_items),
            Err(err) => return json!({ "ok": false, "error": format!("Failed to lock store: {err}") }),
        };

        let (remaining_count, queued_codes) = match dl_arc.lock() {
            Ok(mut rt) => {
                for item in staged.overflow_items {
                    let code = item.code.trim().to_string();
                    let source_uri = source_map
                        .iter()
                        .position(|(c, _)| c == &code)
                        .map(|idx| source_map.remove(idx).1)
                        .unwrap_or_default();
                    rt.queued_items.push(QueuedDeepLinkItem {
                        item,
                        code,
                        source_uri,
                    });
                }
                queued_summary(&rt.queued_items)
            }
            Err(err) => return json!({ "ok": false, "error": format!("Failed to lock deeplink state: {err}") }),
        };

        json!({
            "ok": true,
            "placed_count": staged.placed_count,
            "remaining_count": remaining_count,
            "queued_codes": queued_codes,
            "envelope": staged.envelope,
        })
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

#[tauri::command]
fn load_initial_session(state: State<'_, AppState>, smoke: State<'_, SmokeState>) -> SessionEnvelope {
    smoke_log(smoke.config.enabled, "cmd load_initial_session");
    match state.0.lock() {
        Ok(store) => store.get_session(),
        Err(err) => lock_error_envelope(err),
    }
}

#[tauri::command]
async fn dispatch_intent(state: State<'_, AppState>, intent: UiIntent) -> Result<SessionEnvelope, String> {
    let store_arc = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || match store_arc.lock() {
        Ok(mut store) => store.dispatch_intent(intent),
        Err(err) => lock_error_envelope(err),
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

#[tauri::command]
async fn load_fixture(state: State<'_, AppState>, fixture: String) -> Result<SessionEnvelope, String> {
    let store_arc = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || match store_arc.lock() {
        Ok(mut store) => store.load_fixture_path(&fixture),
        Err(err) => lock_error_envelope(err),
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

#[tauri::command]
fn get_default_save_dir(smoke: State<'_, SmokeState>) -> Value {
    smoke_log(smoke.config.enabled, "cmd get_default_save_dir");
    build_default_save_dir_response()
}

#[tauri::command]
async fn scan_save_dir(smoke: State<'_, SmokeState>, dir: String) -> Result<Value, String> {
    let smoke_enabled = smoke.config.enabled;
    smoke_log(smoke_enabled, &format!("cmd scan_save_dir dir={dir}"));
    tauri::async_runtime::spawn_blocking(move || build_scan_dir_response(&dir))
        .await
        .map_err(|err| format!("spawn_blocking failed: {err}"))
}

#[tauri::command]
async fn load_save_path(
    state: State<'_, AppState>,
    smoke: State<'_, SmokeState>,
    path: String,
) -> Result<SessionEnvelope, String> {
    let smoke_enabled = smoke.config.enabled;
    smoke_log(smoke_enabled, &format!("cmd load_save_path start path={path}"));
    let store_arc = Arc::clone(&state.0);
    let env = tauri::async_runtime::spawn_blocking(move || match store_arc.lock() {
        Ok(mut store) => store.load_save_path(&path),
        Err(err) => lock_error_envelope(err),
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))?;
    smoke_log(smoke_enabled, &format!("cmd load_save_path done ok={}", env.ok));
    Ok(env)
}

#[tauri::command]
async fn pick_save_file(initial_dir: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || match pick_save_file_dialog(initial_dir.as_deref()) {
        Ok(path) => json!({ "ok": true, "path": path }),
        Err(error) => json!({ "ok": false, "error": error }),
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

#[tauri::command]
async fn pick_save_dir(initial_dir: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || match pick_save_dir_dialog(initial_dir.as_deref()) {
        Ok(dir) => json!({ "ok": true, "dir": dir }),
        Err(error) => json!({ "ok": false, "error": error }),
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

#[tauri::command]
async fn save_to_path(state: State<'_, AppState>, path: String) -> Result<Value, String> {
    let store_arc = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || match store_arc.lock() {
        Ok(store) => build_save_to_path_response(&store, &path),
        Err(err) => {
            json!({ "ok": false, "error": format!("Failed to lock host session store: {err}") })
        }
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

#[tauri::command]
async fn save_as_path(
    state: State<'_, AppState>,
    initial_dir: Option<String>,
    default_name: Option<String>,
) -> Result<Value, String> {
    let store_arc = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let chosen = match pick_save_as_dialog(initial_dir.as_deref(), default_name.as_deref()) {
            Ok(Some(path)) => path,
            Ok(None) => return json!({ "ok": true, "path": null }),
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        match store_arc.lock() {
            Ok(store) => build_save_to_path_response(&store, &chosen),
            Err(err) => {
                json!({ "ok": false, "error": format!("Failed to lock host session store: {err}") })
            }
        }
    })
    .await
    .map_err(|err| format!("spawn_blocking failed: {err}"))
}

fn main() {
    ensure_d2r_data_path_env();
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    let env_enabled = std::env::var("ORTHO_SMOKE_TEST")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let smoke_config = parse_smoke_args(cli_args.clone(), env_enabled);
    let smoke_reported = Arc::new(AtomicBool::new(false));
    let smoke_started_at = Instant::now();

    let initial_deeplink_status = run_startup_auto_registration(smoke_config.no_auto_register);
    let mut initial_pending = Vec::new();
    if let Some(uri) = extract_ortho_uri_from_args(cli_args) {
        smoke_log(smoke_config.enabled, &format!("cold-start deeplink={uri}"));
        initial_pending.push(uri);
    }

    let deeplink_state = Arc::new(Mutex::new(DeepLinkRuntime {
        status: initial_deeplink_status,
        pending_uris: initial_pending,
        queued_items: Vec::new(),
    }));

    let watchdog_config = smoke_config.clone();
    let watchdog_reported = Arc::clone(&smoke_reported);
    let single_instance_smoke = smoke_config.enabled;
    let use_single_instance = !smoke_config.enabled || smoke_config.wait_deeplink;

    let mut builder = tauri::Builder::default();
    if use_single_instance {
        builder = builder.plugin(tauri_plugin_single_instance::init(move |app, argv, _cwd| {
            if let Some(uri) = extract_ortho_uri_from_args(argv.into_iter().skip(1)) {
                smoke_log(single_instance_smoke, &format!("warm-start deeplink={uri}"));
                if let Some(state) = app.try_state::<DeepLinkState>()
                    && let Ok(mut rt) = state.0.lock()
                {
                    rt.pending_uris.push(uri.clone());
                }
                let _ = app.emit("ortho://deeplink", uri);
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    }

    builder
        .manage(AppState(Arc::new(Mutex::new(HostSessionStore::new()))))
        .manage(DeepLinkState(deeplink_state))
        .manage(SmokeState {
            config: smoke_config,
            started_at: smoke_started_at,
            reported: smoke_reported,
        })
        .setup(move |app| {
            if watchdog_config.enabled {
                smoke_log(
                    true,
                    &format!(
                        "setup complete timeout_ms={} wait_deeplink={}",
                        watchdog_config.timeout_ms, watchdog_config.wait_deeplink
                    ),
                );
                let app_handle = app.handle().clone();
                let timeout_ms = watchdog_config.timeout_ms;
                let output_path = watchdog_config.output_path.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(timeout_ms));
                    if !watchdog_reported.swap(true, Ordering::SeqCst) {
                        let payload = json!({
                            "ok": false,
                            "error": "smoke_test_timeout",
                            "elapsed_ms": smoke_started_at.elapsed().as_millis(),
                        });
                        emit_smoke_payload(output_path.as_ref(), &payload);
                        app_handle.exit(2);
                        std::thread::sleep(Duration::from_millis(500));
                        std::process::exit(2);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_smoke_config,
            report_smoke_result,
            get_deeplink_status,
            register_deeplink,
            unregister_deeplink,
            consume_pending_deeplinks,
            plan_deeplink_import,
            get_queued_deeplink_items,
            apply_deeplink_import,
            drain_queued_deeplink_items,
            load_initial_session,
            dispatch_intent,
            load_fixture,
            get_default_save_dir,
            scan_save_dir,
            load_save_path,
            pick_save_file,
            pick_save_dir,
            save_to_path,
            save_as_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ortho Editor");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn queued_summary_reports_count_and_codes() {
        let (empty_count, empty_codes) = queued_summary(&[]);
        assert_eq!(empty_count, 0);
        assert!(empty_codes.is_empty());
    }

    #[test]
    fn find_d2r_data_dir_from_exe_resolves_ancestor_d2r_data() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("ortho_data_root_{nanos}"));
        let reg_dir = root.join("d2r-data").join("constants");
        let fake_exe = root
            .join("d2r-core")
            .join("src-tauri")
            .join("target")
            .join("debug")
            .join("ortho-desktop.exe");
        fs::create_dir_all(&reg_dir).expect("create fake d2r-data/constants");
        fs::write(reg_dir.join("alpha_v105_forensics.json"), "{}").expect("write fake registry");

        let found = find_d2r_data_dir_from_exe(&fake_exe, None);
        let _ = fs::remove_dir_all(&root);

        assert_eq!(found, Some(root.join("d2r-data")));
    }

    #[test]
    fn parse_smoke_args_defaults_and_flags() {
        let default_cfg = parse_smoke_args(Vec::<String>::new(), false);
        assert!(!default_cfg.enabled);
        assert!(!default_cfg.no_auto_register);
        assert!(!default_cfg.wait_deeplink);
        assert_eq!(default_cfg.timeout_ms, DEFAULT_SMOKE_TIMEOUT_MS);
        assert!(default_cfg.output_path.is_none());

        let env_cfg = parse_smoke_args(Vec::<String>::new(), true);
        assert!(env_cfg.enabled);
        assert!(env_cfg.no_auto_register);

        let cli_cfg = parse_smoke_args(
            vec![
                "--smoke-test".to_string(),
                "--wait-deeplink".to_string(),
                "--smoke-timeout-ms".to_string(),
                "8000".to_string(),
                "--smoke-output".to_string(),
                "tmp/smoke.json".to_string(),
            ],
            false,
        );
        assert!(cli_cfg.enabled);
        assert!(cli_cfg.wait_deeplink);
        assert!(cli_cfg.no_auto_register);
        assert_eq!(cli_cfg.timeout_ms, 8000);
        assert_eq!(cli_cfg.output_path, Some(PathBuf::from("tmp/smoke.json")));

        let allow_cfg = parse_smoke_args(
            vec![
                "--smoke-test".to_string(),
                "--allow-auto-register".to_string(),
                "--smoke-timeout-ms=5000".to_string(),
                "--smoke-output=out.json".to_string(),
            ],
            false,
        );
        assert!(allow_cfg.enabled);
        assert!(!allow_cfg.no_auto_register);
        assert_eq!(allow_cfg.timeout_ms, 5000);
        assert_eq!(allow_cfg.output_path, Some(PathBuf::from("out.json")));
    }

    #[test]
    fn evaluate_smoke_report_pass_and_failure_cases() {
        let passing = SmokeReport {
            ok: true,
            host_mode: "Tauri Desktop IPC".to_string(),
            elm_mounted: true,
            ipc_roundtrip_ok: true,
            default_dir: Some("C:\\Users\\test\\Saved Games\\Diablo II Resurrected".to_string()),
            console_errors: vec![],
            deeplink_received: Some("ortho://ping".to_string()),
            deeplink_status: None,
            deeplink_plan_ok: Some(true),
            deeplink_plan_item_count: Some(1),
            session_loaded: Some(true),
            status_banner: None,
            active_file: Some("hero.d2s".to_string()),
            loading_modal_hidden: Some(true),
        };
        let (passed, payload) = evaluate_smoke_report(&passing, 1234);
        assert!(passed);
        assert_eq!(payload.get("ok"), Some(&json!(true)));
        assert_eq!(payload.get("elapsed_ms"), Some(&json!(1234)));
        assert_eq!(payload.get("deeplink_received"), Some(&json!("ortho://ping")));
        assert_eq!(payload.get("deeplink_plan_ok"), Some(&json!(true)));
        assert_eq!(payload.get("deeplink_plan_item_count"), Some(&json!(1)));

        let with_error = SmokeReport {
            console_errors: vec!["boom".to_string()],
            ..passing.clone()
        };
        let (passed_err, payload_err) = evaluate_smoke_report(&with_error, 55);
        assert!(!passed_err);
        assert_eq!(payload_err.get("ok"), Some(&json!(false)));

        let unmounted = SmokeReport {
            elm_mounted: false,
            ..passing
        };
        let (passed_unmounted, _) = evaluate_smoke_report(&unmounted, 55);
        assert!(!passed_unmounted);
    }

    #[test]
    fn default_save_dir_response_has_dir_key() {
        let resp = build_default_save_dir_response();
        assert!(resp.is_object());
        assert!(resp.as_object().unwrap().contains_key("dir"));
    }

    #[test]
    fn scan_save_dir_missing_path_returns_error_shape() {
        let resp = build_scan_dir_response("C:\\__ortho_nonexistent_test_dir__");
        assert_eq!(resp.get("ok"), Some(&json!(false)));
        assert_eq!(resp.get("files"), Some(&json!([])));
        assert!(resp.get("error").and_then(Value::as_str).is_some());
    }

    #[test]
    fn scan_save_dir_existing_dir_returns_ok_and_d2s_entries() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ortho_desktop_scan_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::write(dir.join("hero.d2s"), b"stub").expect("write stub save");
        fs::write(dir.join("ignore.txt"), b"note").expect("write non-save");

        let dir_str = dir.to_string_lossy().into_owned();
        let resp = build_scan_dir_response(&dir_str);

        let _ = fs::remove_dir_all(&dir);

        assert_eq!(resp.get("ok"), Some(&json!(true)));
        assert_eq!(resp.get("dir"), Some(&json!(dir_str)));
        let files = resp.get("files").and_then(Value::as_array).expect("files array");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].get("file_name"), Some(&json!("hero.d2s")));
    }

    #[test]
    fn empty_store_load_initial_and_save_to_path_return_structured_errors() {
        let state = AppState(Arc::new(Mutex::new(HostSessionStore::new())));
        let env = state.0.lock().unwrap().get_session();
        assert!(!env.ok);
        assert!(env.session.is_none());
        assert!(env.rejection.is_some());

        let save_empty = build_save_to_path_response(&state.0.lock().unwrap(), "   ");
        assert_eq!(save_empty.get("ok"), Some(&json!(false)));
        assert!(save_empty.get("error").and_then(Value::as_str).is_some());

        let save_no_session =
            build_save_to_path_response(&state.0.lock().unwrap(), "dummy_out.d2s");
        assert_eq!(save_no_session.get("ok"), Some(&json!(false)));
        assert!(save_no_session.get("error").and_then(Value::as_str).is_some());
    }
}
