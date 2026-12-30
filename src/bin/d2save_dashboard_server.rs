#![recursion_limit = "256"]

use d2r_core::data::item_specs::get_base_item_spec;
use d2r_core::domain::item::image::ItemImageKey;
#[path = "dashboard/image_service.rs"]
mod image_service;
use d2r_core::domain::character::skills::parse_skill_section;
use d2r_core::domain::item::ItemModule;
use d2r_core::domain::item::quality::ItemQuality;
use d2r_core::domain::item::stream::{ItemContainer, PlayerItemStream};
use d2r_core::domain::progression::Progression;
use d2r_core::domain::progression::waypoint::WaypointSet;
use d2r_core::engine::formatter::{FormattedSetBonus, equipped_set_member_ids, format_item_with_set_members};
use d2r_core::item::{HuffmanTree, Item, ItemProperty};
use d2r_core::save::{AttributeSection, Save, class_skill_base_id, map_core_sections};
use d2r_core::projection::{EditorSession, SessionEnvelope, UiIntent};
use d2r_core::verify::player_stream_observer::{
    PlayerStreamConsumer, ProducerFailure, attach_player_stream_observation,
};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX_SAVE_BYTES: usize = 16 * 1024 * 1024;
const MAX_INTENT_BYTES: usize = 1024 * 1024;

fn main() -> std::io::Result<()> {
    if std::env::args().any(|arg| arg == "--help" || arg == "-h") {
        println!("Usage: d2save_dashboard_server [--port=<PORT>] [--observe-player-items]");
        return Ok(());
    }
    let observe = std::env::args().any(|arg| arg == "--observe-player-items");
    let port = std::env::args()
        .skip(1)
        .find_map(|arg| arg.strip_prefix("--port=").and_then(|v| v.parse().ok()))
        .unwrap_or(8765);
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    eprintln!("dashboard server listening on http://127.0.0.1:{port}");
    for stream in listener.incoming() {
        if let Ok(stream) = stream {
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                let _ = handle(stream, observe);
            });
        }
    }
    Ok(())
}

fn handle(mut stream: TcpStream, observe: bool) -> std::io::Result<()> {
    let request = read_request(&mut stream)?;
    let Some(split) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
        return reply(&mut stream, 400, "text/plain", b"Malformed request");
    };
    let (head, body) = request.split_at(split + 4);
    let head = String::from_utf8_lossy(head);
    let mut words = head.lines().next().unwrap_or_default().split_whitespace();
    let method = words.next().unwrap_or_default();
    let raw_path = words.next().unwrap_or_default();
    let path = raw_path.split('?').next().unwrap_or(raw_path);
    match (method, path) {
        ("GET", "/studio-prototype") => serve_file(
            &mut stream,
            frontend_root().join("studio-prototype.html"),
            "text/html; charset=utf-8",
        ),
        ("GET", "/elm") | ("GET", "/elm/") | ("GET", "/elm/index.html") => serve_file(
            &mut stream,
            elm_frontend_root().join("index.html"),
            "text/html; charset=utf-8",
        ),
        ("GET", "/elm/build/main.js") | ("GET", "/build/main.js") => serve_file(
            &mut stream,
            elm_frontend_root().join("build/main.js"),
            "application/javascript; charset=utf-8",
        ),
        ("GET", "/elm/styles.css") | ("GET", "/styles.css") => serve_file(
            &mut stream,
            elm_frontend_root().join("styles.css"),
            "text/css; charset=utf-8",
        ),
        ("GET", "/api/elm/session") => {
            let guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let envelope = SessionEnvelope {
                ok: true,
                session: Some(guard.session.project()),
                rejection: None,
            };
            json_reply(&mut stream, 200, &envelope)
        }
        ("GET", "/api/elm/fixtures") => {
            let guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let fixtures: Vec<String> = elm_fixture_entries()
                .into_iter()
                .filter(|(_, p)| p.exists())
                .map(|(k, _)| k.to_string())
                .collect();
            json_reply(
                &mut stream,
                200,
                &json!({ "active": guard.active_fixture, "fixtures": fixtures }),
            )
        }
        ("GET", "/api/elm/export") => {
            let guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let filename = guard
                .active_fixture
                .replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_' && c != '-', "_");
            match guard.session.to_save_bytes() {
                Ok(bytes) => reply_attachment(
                    &mut stream,
                    &format!("edited_{filename}"),
                    &bytes,
                ),
                Err(error) => json_reply(&mut stream, 422, &json!({"error": error})),
            }
        }
        ("POST", "/api/elm/intent") => {
            if body.len() > MAX_INTENT_BYTES {
                return json_reply(&mut stream, 413, &json!({"error": "intent payload too large"}));
            }
            let intent: UiIntent = match serde_json::from_slice(body) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return json_reply(
                        &mut stream,
                        400,
                        &json!({"error": format!("invalid UiIntent JSON: {error}")}),
                    );
                }
            };
            let mut guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let envelope = guard.session.apply_intent(intent);
            json_reply(&mut stream, 200, &envelope)
        }
        ("POST", "/api/elm/load") => {
            if body.len() > MAX_INTENT_BYTES {
                return json_reply(&mut stream, 413, &json!({"error": "load payload too large"}));
            }
            let payload: Value = match serde_json::from_slice(body) {
                Ok(val) => val,
                Err(error) => {
                    return json_reply(&mut stream, 400, &json!({"error": error.to_string()}));
                }
            };
            let Some(key) = payload.get("fixture").and_then(Value::as_str) else {
                return json_reply(&mut stream, 400, &json!({"error": "missing `fixture` field"}));
            };
            let Some(path) = resolve_elm_fixture(key) else {
                return json_reply(
                    &mut stream,
                    404,
                    &json!({"error": format!("unknown fixture `{key}`")}),
                );
            };
            let bytes = match fs::read(&path) {
                Ok(data) => data,
                Err(error) => {
                    return json_reply(&mut stream, 404, &json!({"error": error.to_string()}));
                }
            };
            match EditorSession::from_bytes(&bytes, key) {
                Ok(session) => {
                    let envelope = SessionEnvelope {
                        ok: true,
                        session: Some(session.project()),
                        rejection: None,
                    };
                    let mut guard = elm_host_store()
                        .lock()
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
                    guard.active_fixture = key.to_string();
                    guard.session = session;
                    json_reply(&mut stream, 200, &envelope)
                }
                Err(error) => json_reply(&mut stream, 422, &json!({"error": error})),
            }
        }
        ("POST", "/api/elm/upload") => {
            if body.len() > MAX_SAVE_BYTES {
                return json_reply(&mut stream, 413, &json!({"error": "save too large"}));
            }
            match EditorSession::from_bytes(body, "uploaded.d2s") {
                Ok(session) => {
                    let envelope = SessionEnvelope {
                        ok: true,
                        session: Some(session.project()),
                        rejection: None,
                    };
                    let mut guard = elm_host_store()
                        .lock()
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
                    guard.active_fixture = "uploaded.d2s".to_string();
                    guard.session = session;
                    json_reply(&mut stream, 200, &envelope)
                }
                Err(error) => json_reply(&mut stream, 422, &json!({"error": error})),
            }
        }
        ("GET", "/api/elm/default-dir") => {
            let dir = d2r_core::projection::host::default_d2r_save_dir();
            json_reply(&mut stream, 200, &json!({ "dir": dir }))
        }
        ("POST", "/api/elm/scan-dir") => {
            if body.len() > MAX_INTENT_BYTES {
                return json_reply(&mut stream, 413, &json!({"error": "scan-dir payload too large"}));
            }
            let payload: Value = match serde_json::from_slice(body) {
                Ok(val) => val,
                Err(error) => {
                    return json_reply(&mut stream, 400, &json!({"error": error.to_string()}));
                }
            };
            let Some(dir) = payload.get("dir").and_then(Value::as_str) else {
                return json_reply(&mut stream, 400, &json!({"error": "missing `dir` field"}));
            };
            match d2r_core::projection::host::scan_save_dir(dir) {
                Ok(files) => json_reply(
                    &mut stream,
                    200,
                    &json!({ "ok": true, "dir": dir, "files": files }),
                ),
                Err(error) => json_reply(
                    &mut stream,
                    404,
                    &json!({ "ok": false, "dir": dir, "files": [], "error": error }),
                ),
            }
        }
        ("POST", "/api/elm/load-path") => {
            if body.len() > MAX_INTENT_BYTES {
                return json_reply(&mut stream, 413, &json!({"error": "load-path payload too large"}));
            }
            let payload: Value = match serde_json::from_slice(body) {
                Ok(val) => val,
                Err(error) => {
                    return json_reply(&mut stream, 400, &json!({"error": error.to_string()}));
                }
            };
            let Some(raw_path) = payload.get("path").and_then(Value::as_str) else {
                return json_reply(&mut stream, 400, &json!({"error": "missing `path` field"}));
            };
            let path = Path::new(raw_path);
            let bytes = match fs::read(path) {
                Ok(data) => data,
                Err(error) => {
                    return json_reply(&mut stream, 404, &json!({"error": error.to_string()}));
                }
            };
            let label = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("save.d2s")
                .to_string();
            match EditorSession::from_bytes(&bytes, &label) {
                Ok(mut session) => {
                    session.set_save_source_path(Some(raw_path.to_string()));
                    let envelope = SessionEnvelope {
                        ok: true,
                        session: Some(session.project()),
                        rejection: None,
                    };
                    let mut guard = elm_host_store()
                        .lock()
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
                    guard.active_fixture = label;
                    guard.session = session;
                    json_reply(&mut stream, 200, &envelope)
                }
                Err(error) => json_reply(&mut stream, 422, &json!({"error": error})),
            }
        }
        ("POST", "/api/elm/shared-stash/probe") => {
            let guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let probe = d2r_core::projection::host::probe_standard_shared_stash(
                guard.session.save_source_path(),
                guard.session.is_hardcore(),
            );
            json_reply(&mut stream, 200, &json!({ "ok": true, "probe": probe }))
        }
        ("POST", "/api/elm/shared-stash/load-path") => {
            if body.len() > MAX_INTENT_BYTES {
                return json_reply(&mut stream, 413, &json!({"error": "load-path payload too large"}));
            }
            let payload: Value = match serde_json::from_slice(body) {
                Ok(val) => val,
                Err(error) => {
                    return json_reply(&mut stream, 400, &json!({"error": error.to_string()}));
                }
            };
            let Some(raw_path) = payload.get("path").and_then(Value::as_str) else {
                return json_reply(&mut stream, 400, &json!({"error": "missing `path` field"}));
            };
            let path = Path::new(raw_path);
            let bytes = match fs::read(path) {
                Ok(data) => data,
                Err(error) => {
                    return json_reply(&mut stream, 404, &json!({"error": error.to_string()}));
                }
            };
            let label = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("shared_stash.d2i")
                .to_string();
            let mut guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            match guard.session.load_shared_stash_bytes(&bytes, label, Some(raw_path.to_string())) {
                Ok(()) => {
                    let envelope = SessionEnvelope {
                        ok: true,
                        session: Some(guard.session.project()),
                        rejection: None,
                    };
                    json_reply(&mut stream, 200, &envelope)
                }
                Err(error) => json_reply(&mut stream, 422, &json!({"error": error})),
            }
        }
        ("POST", "/api/elm/shared-stash/pick-file") => {
            let initial_dir = serde_json::from_slice::<Value>(body)
                .ok()
                .and_then(|v| v.get("initial_dir").and_then(Value::as_str).map(str::to_string));
            match d2r_core::projection::host::pick_shared_stash_file_dialog(initial_dir.as_deref()) {
                Ok(path) => json_reply(&mut stream, 200, &json!({ "ok": true, "path": path })),
                Err(error) => json_reply(&mut stream, 500, &json!({ "ok": false, "error": error })),
            }
        }
        ("POST", "/api/elm/shared-stash/save-path") => {
            let payload: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let explicit_path = payload.get("path").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
            let mut guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let target_path = explicit_path
                .or_else(|| guard.session.shared_stash_source_path().map(str::to_string));
            let Some(dest) = target_path else {
                return json_reply(&mut stream, 400, &json!({"ok": false, "error": "no shared stash path to save"}));
            };
            match guard.session.to_shared_stash_bytes() {
                Ok(bytes) => match fs::write(Path::new(&dest), &bytes) {
                    Ok(()) => {
                        guard.session.mark_shared_stash_saved(Some(dest.clone()));
                        json_reply(&mut stream, 200, &json!({"ok": true, "path": dest, "byte_len": bytes.len()}))
                    }
                    Err(error) => json_reply(&mut stream, 500, &json!({"ok": false, "error": error.to_string()})),
                },
                Err(error) => json_reply(&mut stream, 422, &json!({"ok": false, "error": error})),
            }
        }
        ("POST", "/api/elm/pick-file") => {
            let initial_dir = serde_json::from_slice::<Value>(body)
                .ok()
                .and_then(|v| v.get("initial_dir").and_then(Value::as_str).map(str::to_string));
            match d2r_core::projection::host::pick_save_file_dialog(initial_dir.as_deref()) {
                Ok(path) => json_reply(&mut stream, 200, &json!({ "ok": true, "path": path })),
                Err(error) => json_reply(&mut stream, 500, &json!({ "ok": false, "error": error })),
            }
        }
        ("POST", "/api/elm/browse") => {
            let parsed_body = serde_json::from_slice::<Value>(body).ok();
            let dir = parsed_body
                .as_ref()
                .and_then(|v| v.get("dir").and_then(Value::as_str).map(str::to_string));
            let ext = parsed_body
                .as_ref()
                .and_then(|v| v.get("ext").and_then(Value::as_str).map(str::to_string));
            match d2r_core::projection::host::browse_directory_with_ext(dir.as_deref(), ext.as_deref()) {
                Ok(result) => json_reply(&mut stream, 200, &json!({ "ok": true, "result": result })),
                Err(error) => json_reply(&mut stream, 404, &json!({ "ok": false, "error": error })),
            }
        }
        ("POST", "/api/elm/pick-dir") => {
            let initial_dir = serde_json::from_slice::<Value>(body)
                .ok()
                .and_then(|v| v.get("initial_dir").and_then(Value::as_str).map(str::to_string));
            match d2r_core::projection::host::pick_save_dir_dialog(initial_dir.as_deref()) {
                Ok(dir) => json_reply(&mut stream, 200, &json!({ "ok": true, "dir": dir })),
                Err(error) => json_reply(&mut stream, 500, &json!({ "ok": false, "error": error })),
            }
        }
        ("POST", "/api/elm/save-path") => {
            let payload: Value = match serde_json::from_slice(body) {
                Ok(val) => val,
                Err(error) => {
                    return json_reply(&mut stream, 400, &json!({"ok": false, "error": error.to_string()}));
                }
            };
            let Some(raw_path) = payload.get("path").and_then(Value::as_str) else {
                return json_reply(&mut stream, 400, &json!({"ok": false, "error": "missing `path` field"}));
            };
            let trimmed = raw_path.trim();
            if trimmed.is_empty() {
                return json_reply(&mut stream, 400, &json!({"ok": false, "error": "empty path"}));
            }
            let guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            match guard.session.to_save_bytes() {
                Ok(bytes) => match fs::write(Path::new(trimmed), &bytes) {
                    Ok(()) => json_reply(
                        &mut stream,
                        200,
                        &json!({ "ok": true, "path": trimmed, "bytes": bytes.len() }),
                    ),
                    Err(error) => json_reply(
                        &mut stream,
                        500,
                        &json!({ "ok": false, "error": error.to_string() }),
                    ),
                },
                Err(error) => json_reply(&mut stream, 422, &json!({ "ok": false, "error": error })),
            }
        }
        ("POST", "/api/elm/save-as") => {
            let payload: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let initial_dir = payload
                .get("initial_dir")
                .and_then(Value::as_str)
                .map(str::to_string);
            let default_name = payload
                .get("default_name")
                .and_then(Value::as_str)
                .map(str::to_string);
            let chosen = match d2r_core::projection::host::pick_save_as_dialog(
                initial_dir.as_deref(),
                default_name.as_deref(),
            ) {
                Ok(Some(path)) => path,
                Ok(None) => return json_reply(&mut stream, 200, &json!({ "ok": true, "path": null })),
                Err(error) => {
                    return json_reply(&mut stream, 500, &json!({ "ok": false, "error": error }));
                }
            };
            let guard = elm_host_store()
                .lock()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            match guard.session.to_save_bytes() {
                Ok(bytes) => match fs::write(Path::new(&chosen), &bytes) {
                    Ok(()) => json_reply(
                        &mut stream,
                        200,
                        &json!({ "ok": true, "path": chosen, "bytes": bytes.len() }),
                    ),
                    Err(error) => json_reply(
                        &mut stream,
                        500,
                        &json!({ "ok": false, "error": error.to_string() }),
                    ),
                },
                Err(error) => json_reply(&mut stream, 422, &json!({ "ok": false, "error": error })),
            }
        }
        ("POST", "/api/item-images/resolve") => {
            if body.len() > MAX_SAVE_BYTES {
                return reply(
                    &mut stream,
                    413,
                    "application/json",
                    br#"{"error":"image request too large"}"#,
                );
            }
            match image_service::resolve(body) {
                Ok(images) => reply(
                    &mut stream,
                    200,
                    "application/json; charset=utf-8",
                    &serde_json::to_vec(&images).unwrap(),
                ),
                Err(error) => reply(
                    &mut stream,
                    400,
                    "application/json; charset=utf-8",
                    json!({"error":error}).to_string().as_bytes(),
                ),
            }
        }
        ("POST", "/api/parse-save") => {
            if body.len() > MAX_SAVE_BYTES {
                return reply(
                    &mut stream,
                    413,
                    "application/json",
                    br#"{"error":"save too large"}"#,
                );
            }
            match dashboard_payload_with_observation(body, observe) {
                Ok(payload) => reply(
                    &mut stream,
                    200,
                    "application/json; charset=utf-8",
                    serde_json::to_string(&payload).unwrap().as_bytes(),
                ),
                Err(error) => reply(
                    &mut stream,
                    422,
                    "application/json; charset=utf-8",
                    json!({"error": error, "failure": ProducerFailure::product("dashboard_payload", &error)})
                        .to_string().as_bytes(),
                ),
            }
        }
        ("GET", "/") | ("GET", "/index.html") => serve_file(
            &mut stream,
            frontend_root().join("index.html"),
            "text/html; charset=utf-8",
        ),
        ("GET", "/prototype") | ("GET", "/character-sheet-prototype.html") => serve_file(
            &mut stream,
            frontend_root().join("character-sheet-prototype.html"),
            "text/html; charset=utf-8",
        ),
        ("GET", "/editor") | ("GET", "/editor.html") => serve_file(
            &mut stream,
            frontend_root().join("editor.html"),
            "text/html; charset=utf-8",
        ),
        ("GET", "/item-model.mjs") => serve_file(
            &mut stream,
            frontend_root().join("item-model.mjs"),
            "text/javascript; charset=utf-8",
        ),
        ("GET", "/item-images.mjs") => serve_file(
            &mut stream,
            frontend_root().join("item-images.mjs"),
            "text/javascript; charset=utf-8",
        ),
        ("GET", path) if path.starts_with("/item-images/") && !path.contains("..") => serve_file(
            &mut stream,
            item_images_root().join(&path[13..]),
            "image/png",
        ),
        ("GET", path) if path.starts_with("/item-vectors/") && !path.contains("..") => serve_file(
            &mut stream,
            item_vectors_root().join(&path[14..]),
            "image/svg+xml; charset=utf-8",
        ),
        ("GET", path) if path.starts_with("/fixtures/") && !path.contains("..") => serve_file(
            &mut stream,
            fixture_root().join(&path[10..]),
            "application/octet-stream",
        ),
        _ => reply(&mut stream, 404, "text/plain", b"Not found"),
    }
}

fn serve_file(stream: &mut TcpStream, path: PathBuf, content_type: &str) -> std::io::Result<()> {
    match fs::read(path) {
        Ok(bytes) => reply(stream, 200, content_type, &bytes),
        Err(_) => reply(stream, 404, "text/plain", b"Not found"),
    }
}

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/savegames/original")
}

fn item_images_root() -> PathBuf {
    let data = std::env::var_os("D2R_DATA_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../d2r-data"));
    let root = if data.is_absolute() {
        data
    } else {
        std::env::var_os("D2R_SPEC_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../d2r-spec"))
            .join(data)
    };
    root.join("assets/item-images")
}

fn item_vectors_root() -> PathBuf {
    let data = std::env::var_os("D2R_DATA_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../d2r-data"));
    let root = if data.is_absolute() {
        data
    } else {
        std::env::var_os("D2R_SPEC_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../d2r-spec"))
            .join(data)
    };
    root.join("assets/item-vectors")
}

fn frontend_root() -> PathBuf {
    std::env::var_os("D2R_SPEC_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../d2r-spec"))
        .join("examples/dashboard")
}

fn elm_frontend_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("frontend")
}

struct ElmHostState {
    active_fixture: String,
    session: EditorSession,
}

fn elm_fixture_entries() -> Vec<(&'static str, PathBuf)> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/savegames");
    vec![
        (
            "TESTDRUID_Quest3_AnyaRescued.d2s",
            base.join("gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s"),
        ),
        (
            "TESTASSASSIN_Act3_ColdMercLvl21.d2s",
            base.join("gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s"),
        ),
        (
            "TESTASSASSIN_Act1_FreshStart.d2s",
            base.join("gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s"),
        ),
        (
            "amazon_10_scrolls.d2s",
            base.join("original/amazon_10_scrolls.d2s"),
        ),
        (
            "amazon_authority_runeword.d2s",
            base.join("original/amazon_authority_runeword.d2s"),
        ),
        (
            "amazon_lvl2_progression_complex.d2s",
            base.join("original/amazon_lvl2_progression_complex.d2s"),
        ),
    ]
}

fn resolve_elm_fixture(key: &str) -> Option<PathBuf> {
    if key.contains("..") || key.contains('/') || key.contains('\\') {
        return None;
    }
    elm_fixture_entries()
        .into_iter()
        .find(|(name, path)| *name == key && path.exists())
        .map(|(_, path)| path)
}

fn elm_host_store() -> &'static Mutex<ElmHostState> {
    static STORE: OnceLock<Mutex<ElmHostState>> = OnceLock::new();
    STORE.get_or_init(|| {
        for (label, path) in elm_fixture_entries() {
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(session) = EditorSession::from_bytes(&bytes, label) {
                    return Mutex::new(ElmHostState {
                        active_fixture: label.to_string(),
                        session,
                    });
                }
            }
        }
        panic!("No readable .d2s fixture found to seed Elm host session store");
    })
}

fn json_reply(
    stream: &mut TcpStream,
    status: u16,
    payload: &impl serde::Serialize,
) -> std::io::Result<()> {
    let body = serde_json::to_vec(payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    reply(stream, status, "application/json; charset=utf-8", &body)
}

fn reply_attachment(stream: &mut TcpStream, filename: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{filename}\"\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut request = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = stream.read(&mut buffer)?;
        if read == 0 {
            return Ok(request);
        }
        request.extend_from_slice(&buffer[..read]);
        let Some(split) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
            continue;
        };
        let headers = String::from_utf8_lossy(&request[..split + 4]);
        let length = headers
            .lines()
            .find_map(|line| {
                line.strip_prefix("Content-Length:")
                    .or_else(|| line.strip_prefix("content-length:"))
                    .and_then(|value| value.trim().parse::<usize>().ok())
            })
            .unwrap_or(0);
        if request.len() >= split + 4 + length {
            return Ok(request);
        }
    }
}

fn reply(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let text = match status {
        200 => "OK",
        400 => "Bad Request",
        413 => "Payload Too Large",
        422 => "Unprocessable Content",
        500 => "Internal Server Error",
        _ => "Not Found",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {text}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

#[cfg(test)]
fn dashboard_payload(bytes: &[u8]) -> Result<Value, String> {
    dashboard_payload_with_observation(bytes, false)
}

fn dashboard_payload_with_observation(bytes: &[u8], observe: bool) -> Result<Value, String> {
    let save = Save::from_bytes(bytes).map_err(|error| error.to_string())?;
    let map = map_core_sections(bytes).map_err(|error| error.to_string())?;
    let alpha = save.header.version == 105;
    let huffman = HuffmanTree::new();
    let attrs = AttributeSection::parse(bytes, map.gf_pos, map.if_pos)
        .map_err(|error| error.to_string())?;
    let get_stat = |id: u32| attrs.actual_value(id, alpha).unwrap_or(0);
    let level = get_stat(12).try_into().unwrap_or(0_u8);
    let mut all_attributes = Vec::new();
    for entry in &attrs.entries {
        let name = d2r_core::data::stat_costs::STAT_COSTS
            .iter()
            .find(|stat| stat.id == entry.stat_id)
            .map(|stat| stat.name.as_ref())
            .unwrap_or("Unknown");
        all_attributes.push(json!({
            "stat_id": entry.stat_id,
            "name": name,
            "raw_value": entry.raw_value,
            "actual_value": attrs.actual_value(entry.stat_id, alpha).unwrap_or(entry.raw_value as i32),
        }));
    }
    let mut skills = Vec::new();
    if let Ok(parsed_skills) =
        parse_skill_section(bytes, map.if_pos, map.jm_positions.first().copied())
    {
        if let Some(base_id) = class_skill_base_id(save.header.char_class) {
            for skill in parsed_skills
                .iter_skills(base_id)
                .filter(|skill| skill.level > 0)
            {
                let name = d2r_core::data::skills::SKILLS
                    .iter()
                    .find(|entry| entry.id == skill.skill_id)
                    .map(|entry| entry.key)
                    .unwrap_or("Unknown Skill");
                skills.push(json!({"id": skill.skill_id, "name": name, "level": skill.level}));
            }
        }
    }
    let is_expansion = d2r_core::domain::header::axiom::is_expansion_save(bytes);
    let waypoint_bytes = bytes
        .get(d2r_core::domain::progression::axiom::V105_WAYPOINT_OFFSET..)
        .unwrap_or_default();
    let waypoint_anchor = d2r_core::domain::progression::axiom::PROG_START_FILE
        + d2r_core::domain::progression::axiom::V105WaypointAxiom::start_offset();
    let active_waypoints = |difficulty| {
        WaypointSet::from_bytes(waypoint_bytes, difficulty, waypoint_anchor, is_expansion)
            .waypoints()
            .iter()
            .filter(|waypoint| waypoint.is_active())
            .map(|waypoint| waypoint.ws_bit())
            .collect::<Vec<_>>()
    };
    let mut quests = [Vec::new(), Vec::new(), Vec::new()];
    if let Ok(progression) = Progression::from_bytes(bytes, alpha).value {
        for quest in progression
            .quests
            .quests()
            .iter()
            .filter(|quest| quest.is_completed())
        {
            if let Some(bucket) = quests.get_mut(quest.difficulty() as usize) {
                bucket.push(format!("a{}q{}", quest.act(), quest.index() + 1));
            }
        }
    }
    let mut equipment = Vec::new();
    let mut inventory = Vec::new();
    let mut belt = Vec::new();
    let mut stash = Vec::new();
    let mut cube = Vec::new();
    let mut unknown = Vec::new();
    let stream = PlayerItemStream::read(bytes, &huffman)?;
    let mercenary = mercenary_payload(bytes, &map, &huffman, &stream);
    {
        let set_members = equipped_set_member_ids(
            stream
                .items
                .iter()
                .filter(|item| {
                    let placement = stream.placement(item);
                    placement.container == ItemContainer::Equipment
                        && !(stream.dialect == d2r_core::domain::item::stream::ItemStreamDialect::D2rV3
                            && matches!(item.location, 11 | 12))
                }),
        );

        for (index, item) in stream.items.iter().enumerate() {
            let placement = stream.placement(item);
            let active_members = if placement.container == ItemContainer::Equipment {
                set_members.as_slice()
            } else {
                &[]
            };
            let mut data = item_json(index, item, level, active_members);
            data["placement"] = json!(placement);
            data["x"] = json!(placement.x);
            data["y"] = json!(placement.y);
            data["is_equipped"] = json!(placement.container == ItemContainer::Equipment);
            if let Some(slot) = placement.equipment_slot {
                data["slot_en"] = json!(slot);
            }
            match placement.container {
                ItemContainer::Equipment => equipment.push(data),
                ItemContainer::Belt => belt.push(data),
                ItemContainer::Inventory => inventory.push(data),
                ItemContainer::Cube => cube.push(data),
                ItemContainer::Stash => stash.push(data),
                ItemContainer::Unknown => unknown.push(data),
            }
        }
    }
    let mut payload = json!({
        "parser": {
            "item_dialect": stream.dialect,
            "player_item_count": stream.items.len(),
            "diagnostics": stream.diagnostics,
        },
        "character": {
            "name": save.header.char_name,
            "class": d2r_core::save::class_name(save.header.char_class),
            "level": level,
            "experience": get_stat(13),
            "stats": {
                "strength": get_stat(0), "energy": get_stat(1), "dexterity": get_stat(2), "vitality": get_stat(3),
                "stat_points_left": get_stat(4), "skill_points_left": get_stat(5),
                "life": get_stat(6) / 256, "max_life": get_stat(7) / 256,
                "mana": get_stat(8) / 256, "max_mana": get_stat(9) / 256,
                "stamina": get_stat(10) / 256, "max_stamina": get_stat(11) / 256,
            },
            "gold": {"inventory": get_stat(14), "stash": get_stat(15)},
        },
        "all_attributes": all_attributes,
        "skills": skills,
        "waypoints": {"normal": active_waypoints(0), "nightmare": active_waypoints(1), "hell": active_waypoints(2)},
        "quests": {"normal": quests[0], "nightmare": quests[1], "hell": quests[2]},
        "equipment": equipment, "inventory": inventory, "unknown": unknown, "belt": belt, "stash": stash, "cube": cube,
        "mercenary": mercenary,
    });
    if observe {
        attach_player_stream_observation(
            &mut payload,
            bytes,
            &stream,
            PlayerStreamConsumer::Dashboard,
        );
    }
    Ok(payload)
}

fn mercenary_payload(
    bytes: &[u8],
    map: &d2r_core::save::SaveSectionMap,
    huffman: &HuffmanTree,
    player_stream: &PlayerItemStream,
) -> Value {
    use d2r_core::engine::mercenary_items::{collect_mercenary_items, mercenary_item_slot};

    let header =
        &bytes[..d2r_core::domain::progression::axiom::V105_WAYPOINT_OFFSET.min(bytes.len())];
    let w4_bytes = bytes.get(d2r_core::domain::progression::axiom::V105_NPC_OFFSET..);
    let state = d2r_core::domain::forensic::v105::mercenary::MercenaryState::from_save(
        header,
        w4_bytes,
        player_stream.dialect,
    );
    let collected = collect_mercenary_items(bytes, map, huffman, player_stream);
    let mut evidence = collected.evidence;
    let dialect = evidence.dialect;
    let equipped_items: Vec<_> = collected
        .items
        .into_iter()
        .enumerate()
        .filter_map(|(index, item)| {
            if dialect == d2r_core::domain::item::stream::ItemStreamDialect::Legacy
                && item.code.trim().is_empty()
            {
                return None;
            }
            let (slot, slot_source, candidate_kind) = mercenary_item_slot(&item, dialect);
            // Preserve the existing mercenary formatting context; level decoding is separate.
            let mut data = item_json(index, &item, 1, &[]);
            data["slot_en"] = json!(slot);
            data["slot_source"] = json!(slot_source);
            data["candidate_kind"] = json!(candidate_kind);
            data["is_equipped"] = json!(candidate_kind == "equipped_slot_candidate");
            Some(data)
        })
        .collect();
    evidence.record_exported_count(equipped_items.len());
    json!({
        "class_name": state.class_name(),
        "hireling_id": state.hireling_id,
        "subtype_id": state.wire_subtype_id(),
        "name_id": state.name_id,
        "experience": state.experience,
        "equipped_items": equipped_items,
        "item_stream": evidence,
    })
}

fn item_json(index: usize, item: &Item, level: u8, equipped_members: &[u16]) -> Value {
    let ko = format_item_with_set_members(item, "ko", equipped_members, level);
    let en = format_item_with_set_members(item, "en", equipped_members, level);
    let socketed_items = item
        .socketed_items
        .iter()
        .enumerate()
        .map(|(child_index, child)| {
            let mut child_val = item_json(child_index, child, level, &[]);
            let projected_props =
                d2r_core::engine::socket_effects::resolve_socketed_child_properties(child, item);
            if !projected_props.is_empty() {
                child_val["formatted_lines_ko"] = json!(
                    d2r_core::engine::formatter::format_properties_list(&projected_props, level, "ko")
                );
                child_val["formatted_lines_en"] = json!(
                    d2r_core::engine::formatter::format_properties_list(&projected_props, level, "en")
                );
                child_val["projected_properties"] = json!(properties(&projected_props));
            }
            child_val
        })
        .collect::<Vec<_>>();
    let mut opaque_bits = item.body.v105_7mgw_payload.as_ref().map_or(0, Vec::len);
    let mut opaque_reasons = Vec::new();
    for module in &item.modules {
        match module {
            ItemModule::Opaque(bits) | ItemModule::Residue(bits) => opaque_bits += bits.len(),
            ItemModule::SemiOpaque { body_bits, reason } => {
                opaque_bits += body_bits.len();
                opaque_reasons.push(reason.as_str());
            }
            _ => {}
        }
    }
    let has_opaque_properties = item
        .properties
        .iter()
        .chain(item.set_attributes.iter().flatten())
        .chain(item.runeword_attributes.iter())
        .any(|property| property.is_opaque);
    let is_opaque = item.is_opaque()
        || item.is_semi_opaque()
        || item.body.v105_7mgw_payload.is_some()
        || has_opaque_properties;
    let mut data = json!({
        "index": index,
        "code": item.code.trim(),
        "name_en": en.name,
        "name_ko": ko.name,
        "type": d2r_core::inventory::get_item_category(&item.code),
        "quality": if item.header.is_runeword { "Runeword" } else { quality(item.header.quality) },
        "x": item.x,
        "y": item.y,
        "width": d2r_core::inventory::get_item_size(&item.code).0,
        "height": d2r_core::inventory::get_item_size(&item.code).1,
        "is_equipped": item.mode == 1,
        "location": item.location,
        "properties": properties(&item.properties),
        "formatted_lines_ko": ko.properties,
        "formatted_lines_en": en.properties,
        "formatted_lines_discrete_ko": ko.discrete_properties,
        "formatted_lines_discrete_en": en.discrete_properties,
        "formatted_base_ko": ko.base_attributes,
        "formatted_base_en": en.base_attributes,
        "set_bonuses_ko": format_set_bonuses(&ko.set_bonuses),
        "set_bonuses_en": format_set_bonuses(&en.set_bonuses),
        "piece_set_bonuses_ko": format_set_bonuses(&ko.piece_set_bonuses),
        "piece_set_bonuses_en": format_set_bonuses(&en.piece_set_bonuses),
        "set_name_ko": ko.set_name,
        "set_name_en": en.set_name,
        "set_pieces_ko": ko.set_pieces,
        "set_pieces_en": en.set_pieces,
        "warnings_ko": ko.warnings,
        "warnings_en": en.warnings,
        "detailed_warnings_ko": ko.detailed_warnings,
        "detailed_warnings_en": en.detailed_warnings,
        "set_attributes": item.set_attributes.iter().map(|set| properties(set)).collect::<Vec<_>>(),
        "runeword_attributes": properties(&item.runeword_attributes),
        "socketed_items": socketed_items,
        "base_damage": base_damage(&item.code),
        "attack_speed": attack_speed(item),
        "defense": item.defense,
        "max_durability": item.max_durability,
        "current_durability": item.current_durability,
        "quantity": item.quantity,
        "opaque_info": {
            "is_opaque": is_opaque,
            "is_semi_opaque": item.is_semi_opaque(),
            "bit_count": opaque_bits,
            "reasons": opaque_reasons,
        }
    });
    data.as_object_mut().expect("item projection object").extend(
        json!({
            "mode": item.mode,
            "page": item.page,
            "raw_x": item.x,
            "raw_y": item.y,
            "is_identified": item.is_identified,
            "unique_id": item.unique_id,
            "item_level": item.item_level(),
            "required_level": item.required_level(),
            "image_key": ItemImageKey::from(item),
            "has_multiple_graphics": item.has_multiple_graphics,
            "multi_graphics_bits": item.multi_graphics_bits,
            "raw_range": item.range,
            "parse_status": if item.is_residue() { "residue" } else if is_opaque { "partial" } else { "parsed" },
        }).as_object().expect("item provenance object").clone()
    );
    data
}

fn format_set_bonuses(bonuses: &[FormattedSetBonus]) -> Value {
    json!(
        bonuses
            .iter()
            .map(|bonus| {
                json!({
                    "active": bonus.active,
                    "required_count": bonus.required_count,
                    "lines": bonus.lines,
                })
            })
            .collect::<Vec<_>>()
    )
}

fn base_damage(code: &str) -> Value {
    let trimmed = code.trim();
    let Some(spec) = get_base_item_spec(trimmed) else {
        return Value::Null;
    };
    let template = d2r_core::data::item_codes::ITEM_TEMPLATES
        .iter()
        .find(|t| t.code == trimmed);

    let is_weapon = template.map_or(false, |t| t.is_weapon);
    let is_boot = template.map_or(false, |t| t.item_type == Some("boot"));

    let one_hand =
        (is_weapon && spec.max_dmg > 0).then(|| json!({"min": spec.min_dmg, "max": spec.max_dmg}));
    let two_hand = (is_weapon && spec.max_dmg2h > 0)
        .then(|| json!({"min": spec.min_dmg2h, "max": spec.max_dmg2h}));
    let kick =
        (is_boot && spec.max_dmg > 0).then(|| json!({"min": spec.min_dmg, "max": spec.max_dmg}));

    if one_hand.is_none() && two_hand.is_none() && kick.is_none() {
        Value::Null
    } else {
        json!({"one_hand": one_hand, "two_hand": two_hand, "kick": kick})
    }
}

fn attack_speed(item: &Item) -> Value {
    let Some(base_wsm) = d2r_core::data::weapons::get_weapon_base_speed(&item.code) else {
        return Value::Null;
    };
    let ias: i32 = item
        .properties
        .iter()
        .filter(|p| p.stat_id == 93)
        .map(|p| p.value)
        .sum();
    let effective = (base_wsm as i32) - ias;
    let (desc_en, desc_ko) = if effective <= -20 {
        ("Very Fast Attack Speed", "매우 빠른 공격속도")
    } else if effective <= -10 {
        ("Fast Attack Speed", "빠른 공격속도")
    } else if effective <= 0 {
        ("Normal Attack Speed", "보통 공격속도")
    } else if effective <= 15 {
        ("Slow Attack Speed", "느린 공격속도")
    } else {
        ("Very Slow Attack Speed", "매우 느린 공격속도")
    };
    json!({
        "base_wsm": base_wsm,
        "ias": ias,
        "effective_speed": effective,
        "description_en": desc_en,
        "description_ko": desc_ko,
    })
}

fn properties(items: &[ItemProperty]) -> Vec<Value> {
    items
        .iter()
        .map(|item| {
            // Serialize the parser's complete property contract, including provenance
            // and opaque state. Future fields no longer require a second allowlist.
            let mut value = serde_json::to_value(item).expect("ItemProperty serialization");
            if item.name.trim().is_empty() {
                value["name"] = json!(
                    d2r_core::data::stat_costs::STAT_COSTS
                        .iter()
                        .find(|stat| stat.id == item.stat_id)
                        .map(|stat| stat.name.to_string())
                        .unwrap_or_else(|| format!("stat_{}", item.stat_id))
                );
            }
            if let Some(semantics) = item.semantics() {
                value["semantics"] = serde_json::to_value(semantics).expect("semantics serialization");
            }
            value
        })
        .collect()
}

fn quality(quality: Option<d2r_core::domain::item::quality::ItemQuality>) -> &'static str {
    use d2r_core::domain::item::quality::ItemQuality;
    match quality {
        Some(ItemQuality::Low) => "Low",
        Some(ItemQuality::Normal) => "Normal",
        Some(ItemQuality::High) => "High",
        Some(ItemQuality::Magic) => "Magic",
        Some(ItemQuality::Set) => "Set",
        Some(ItemQuality::Rare) => "Rare",
        Some(ItemQuality::Unique) => "Unique",
        Some(ItemQuality::Crafted) => "Crafted",
        None => "None",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d2r_core::engine::formatter::format_item;
    use d2r_macros::settled_contract_test;

    #[settled_contract_test]
    fn set_member_activation_json_uses_source_identity_not_piece_count() {
        use d2r_core::projection::manufacture::{
            ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
        };
        let spec = ManufactureItemSpec {
            code: String::new(),
            kind: ManufactureKind::ManufactureSet { set_item_id: 0 },
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: vec![],
            automagic_row_id: None,
            graphics: None,
        };
        let ward = manufacture_v3_item(&spec, 0xA1370001).unwrap();
        for (members, expected) in [
            (&[0u16][..], [false, false]),
            (&[0, 1][..], [true, false]),
            (&[0, 2][..], [false, true]),
            (&[0, 1, 2][..], [true, true]),
        ] {
            let value = item_json(0, &ward, 85, members);
            for language in ["en", "ko"] {
                let bonuses = value[format!("piece_set_bonuses_{language}")]
                    .as_array()
                    .unwrap();
                assert_eq!(bonuses.len(), 2);
                for (bonus, active) in bonuses.iter().zip(expected) {
                    assert_eq!(bonus["active"], active);
                    assert_eq!(bonus["required_count"], 2);
                }
            }
        }
    }

    #[settled_contract_test]
    fn optional_observation_keeps_product_payload_and_empty_stream_success() {
        let bytes = include_bytes!(
            "../../tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s"
        );
        let baseline = dashboard_payload(bytes).unwrap();
        assert!(baseline.get("player_item_observation").is_none());
        let mut observed = dashboard_payload_with_observation(bytes, true).unwrap();
        let receipt = observed
            .as_object_mut()
            .unwrap()
            .remove("player_item_observation")
            .unwrap();
        assert_eq!(observed, baseline);
        assert_eq!(receipt["outcome"], "pass");
        assert_eq!(receipt["consumer"], "dashboard");

        let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
        let start = stream.items.first().unwrap().range.start as usize / 8;
        let end = stream.items.last().unwrap().range.end as usize / 8;
        let mut empty = bytes.to_vec();
        empty.drain(start..end);
        empty[start - 2..start].copy_from_slice(&0_u16.to_le_bytes());
        let payload = dashboard_payload_with_observation(&empty, true).unwrap();
        assert_eq!(
            payload["player_item_observation"]["outcome"],
            "not_applicable"
        );
        assert_eq!(payload["parser"]["player_item_count"], 0);
    }

    fn assert_projection(data: &Value, item: &Item, level: u8, set_count: usize) {
        assert_eq!(data["code"], item.code.trim());
        assert_eq!(
            data["image_key"],
            serde_json::to_value(ItemImageKey::from(item)).unwrap()
        );
        assert_eq!(data["has_multiple_graphics"], item.has_multiple_graphics);
        assert_eq!(data["multi_graphics_bits"], json!(item.multi_graphics_bits));
        for (field, source) in [
            ("properties", &item.properties),
            ("runeword_attributes", &item.runeword_attributes),
        ] {
            for (actual, property) in data[field].as_array().unwrap().iter().zip(source) {
                let expected = serde_json::to_value(property).unwrap();
                for (key, value) in expected.as_object().unwrap() {
                    if key != "name" || !property.name.trim().is_empty() {
                        assert_eq!(&actual[key], value, "property field {key}");
                    }
                }
            }
            assert_eq!(data[field].as_array().unwrap().len(), source.len());
        }
        assert_eq!(
            data["set_attributes"],
            json!(
                item.set_attributes
                    .iter()
                    .map(|p| properties(p))
                    .collect::<Vec<_>>()
            )
        );
        for language in ["ko", "en"] {
            let formatted = format_item(item, language, set_count, level);
            assert_eq!(data[format!("name_{language}")], formatted.name);
            if data.get("projected_properties").is_none() {
                assert_eq!(
                    data[format!("formatted_lines_{language}")],
                    json!(formatted.properties)
                );
            }
            assert_eq!(
                data[format!("formatted_base_{language}")],
                json!(formatted.base_attributes)
            );
            assert_eq!(
                data[format!("warnings_{language}")],
                json!(formatted.warnings)
            );
        }
        assert_eq!(
            data["socketed_items"].as_array().unwrap().len(),
            item.socketed_items.len()
        );
        for (child_data, child) in data["socketed_items"]
            .as_array()
            .unwrap()
            .iter()
            .zip(&item.socketed_items)
        {
            assert_projection(child_data, child, level, 0);
        }
    }

    #[settled_contract_test]
    fn dashboard_projection_preserves_target_stream_and_formatter_contract() {
        let bytes = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
        ))
        .unwrap();
        let stream = PlayerItemStream::read(&bytes, &HuffmanTree::new()).unwrap();
        let payload = dashboard_payload(&bytes).unwrap();
        assert_eq!(payload["parser"]["item_dialect"], "d2r-v3");
        assert_eq!(payload["parser"]["player_item_count"], 43);
        assert_eq!(payload["equipment"].as_array().unwrap().len(), 10);
        assert!(payload["unknown"].as_array().unwrap().is_empty());
        let all = ["equipment", "inventory", "belt", "stash", "cube", "unknown"]
            .into_iter()
            .flat_map(|key| payload[key].as_array().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(all.len(), stream.items.len());
        let level = payload["character"]["level"].as_u64().unwrap() as u8;
        for (index, item) in stream.items.iter().enumerate() {
            let data = all.iter().find(|data| data["index"] == index).unwrap();
            let set_count = if item.quality == Some(ItemQuality::Set) {
                1
            } else {
                0
            };
            assert_projection(data, item, level, set_count);
            assert_eq!(data["placement"], json!(stream.placement(item)));
        }
        for item in payload["belt"].as_array().unwrap() {
            assert!(
                d2r_core::verify::alpha_inventory_routing::is_belt_consumable(
                    item["code"].as_str().unwrap()
                )
            );
            assert!(item["x"].as_u64().unwrap() < 4 && item["y"].as_u64().unwrap() < 4);
        }
        assert!(dashboard_payload(&bytes[..7]).is_err());
    }

    #[settled_contract_test]
    fn dashboard_projection_exposes_partial_state_in_socket_children() {
        let mut child = Item {
            code: "rin".into(),
            ..Item::default()
        };
        child.modules.push(ItemModule::SemiOpaque {
            body_bits: vec![true, false],
            reason: "Unresolved tail".into(),
        });
        let parent = Item {
            code: "cap".into(),
            socketed_items: vec![child],
            ..Item::default()
        };
        let data = item_json(0, &parent, 1, &[]);
        let child = &data["socketed_items"][0];
        assert_eq!(child["parse_status"], "partial");
        assert_eq!(child["opaque_info"]["is_opaque"], true);
        assert_eq!(child["opaque_info"]["bit_count"], 2);
        assert_eq!(child["opaque_info"]["reasons"][0], "Unresolved tail");
        assert!(child["runeword_attributes"].is_array());
        assert!(child["warnings_ko"].is_array());
    }

    #[settled_contract_test]
    fn amazon_authority_runeword_belt_potions_and_runeword_are_cleanly_placed() {
        let auth_bytes =
            include_bytes!("../../tests/fixtures/savegames/original/amazon_authority_runeword.d2s");
        let data = dashboard_payload(auth_bytes).unwrap();
        assert_eq!(data["parser"]["item_dialect"], "d2r-v3");
        let belt = data["belt"].as_array().expect("belt array");
        assert_eq!(belt.len(), 4, "all 4 starter healing potions must route to belt");
        for (expected_x, item) in belt.iter().enumerate() {
            assert_eq!(item["code"], "hp1");
            assert_eq!(item["x"], expected_x);
            assert_eq!(item["y"], 0);
            assert_eq!(item["parse_status"], "parsed");
            assert_eq!(item["opaque_info"]["bit_count"], 0);
        }

        let inv = data["inventory"].as_array().expect("inventory array");
        assert_eq!(inv.len(), 2, "inventory should contain base Cuirass and Authority runeword Cuirass");
        let base_xrs = &inv[0];
        assert_eq!(base_xrs["code"], "xrs");
        assert_eq!(base_xrs["quality"], "Normal");
        assert_eq!(base_xrs["x"], 0);
        assert_eq!(base_xrs["y"], 0);
        assert_eq!(base_xrs["parse_status"], "parsed");
        assert_eq!(base_xrs["opaque_info"]["bit_count"], 0);

        let auth_xrs = &inv[1];
        assert_eq!(auth_xrs["code"], "xrs");
        assert_eq!(auth_xrs["quality"], "Runeword");
        assert_eq!(auth_xrs["x"], 2);
        assert_eq!(auth_xrs["y"], 0);
        assert_eq!(auth_xrs["parse_status"], "parsed");
        assert_eq!(auth_xrs["opaque_info"]["bit_count"], 0);
        assert_eq!(auth_xrs["socketed_items"].as_array().unwrap().len(), 3);
    }
}

#[cfg(test)]
mod mercenary_dashboard_tests {
    use super::*;
    use d2r_macros::settled_contract_test;

    #[settled_contract_test]
    fn actual_dashboard_payload_exposes_source_bound_mercenary_items() {
        let bytes = include_bytes!(
            "../../tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s"
        );
        let data = dashboard_payload(bytes).unwrap();
        let merc = &data["mercenary"];
        assert!(merc.is_object());
        assert_eq!(merc["item_stream"]["dialect"], "d2r-v3");
        assert_eq!(merc["item_stream"]["status"], "ok");
        assert_eq!(merc["item_stream"]["declared_count"], 2);
        assert_eq!(merc["item_stream"]["exported_count"], 2);
        let items = merc["equipped_items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert!(
            items
                .iter()
                .all(|item| item["candidate_kind"] == "equipped_slot_candidate")
        );
        let helm = items.iter().find(|item| item["code"] == "fhl").unwrap();
        assert_eq!(helm["slot_en"], "Helm");
        assert_eq!(helm["socketed_items"].as_array().unwrap().len(), 2);
        let primary_count: usize = ["equipment", "inventory", "belt", "stash", "cube", "unknown"]
            .iter()
            .map(|key| data[key].as_array().unwrap().len())
            .sum();
        assert_eq!(data["parser"]["player_item_count"], primary_count);
    }

    #[settled_contract_test]
    fn unhired_dashboard_payload_retains_absent_stream_and_empty_equipment() {
        let bytes = include_bytes!(
            "../../tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s"
        );
        let map = map_core_sections(bytes).unwrap();
        let huffman = HuffmanTree::new();
        let stream = PlayerItemStream {
            dialect: d2r_core::domain::item::stream::ItemStreamDialect::D2rV3,
            items: Vec::new(),
            diagnostics: Vec::new(),
        };
        let payload = mercenary_payload(bytes, &map, &huffman, &stream);
        assert_eq!(payload["item_stream"]["status"], "absent");
        assert_eq!(payload["item_stream"]["exported_count"], 0);
        assert!(payload["equipped_items"].as_array().unwrap().is_empty());
    }
}

#[cfg(test)]
mod elm_host_bridge_tests {
    use super::*;

    fn http_request(
        addr: std::net::SocketAddr,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        content_type: &str,
    ) -> (u16, String, Vec<u8>) {
        let mut conn = TcpStream::connect(addr).expect("connect ephemeral server");
        let payload = body.unwrap_or(&[]);
        let head = if body.is_some() {
            format!(
                "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            )
        } else {
            format!(
                "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
            )
        };
        conn.write_all(head.as_bytes()).expect("write request head");
        if !payload.is_empty() {
            conn.write_all(payload).expect("write request body");
        }
        let mut raw = Vec::new();
        conn.read_to_end(&mut raw).expect("read HTTP response");
        let split = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("HTTP response header boundary");
        let headers = String::from_utf8_lossy(&raw[..split]).to_string();
        let status = headers
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .expect("HTTP status code");
        (status, headers, raw[split + 4..].to_vec())
    }

    #[test]
    fn elm_preview_and_intent_store_roundtrip_over_http() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        let expected_requests = 15;
        let server = std::thread::spawn(move || {
            for _ in 0..expected_requests {
                let (stream, _) = listener.accept().expect("accept request");
                handle(stream, false).expect("handle request");
            }
        });

        let (status, _, html_body) = http_request(addr, "GET", "/elm", None, "text/plain");
        assert_eq!(status, 200);
        let html = String::from_utf8(html_body).expect("utf8 html");
        assert!(html.contains("Elm.Main.init"), "/elm must mount Elm.Main");
        assert!(html.contains("/api/elm/intent"), "/elm must wire HTTP intent bridge");

        let (status, _, html_slash) = http_request(addr, "GET", "/elm/", None, "text/plain");
        assert_eq!(status, 200);
        assert!(!html_slash.is_empty());

        let (status, headers, css_body) =
            http_request(addr, "GET", "/elm/styles.css", None, "text/plain");
        assert_eq!(status, 200);
        assert!(headers.contains("text/css"));
        assert!(String::from_utf8_lossy(&css_body).contains(".host-toolbar"));

        let (status, _, root_css) = http_request(addr, "GET", "/styles.css", None, "text/plain");
        assert_eq!(status, 200);
        assert_eq!(root_css.len(), css_body.len());

        let (status, headers, main_js) =
            http_request(addr, "GET", "/elm/build/main.js", None, "text/plain");
        assert_eq!(status, 200);
        assert!(headers.contains("application/javascript"));
        assert!(!main_js.is_empty(), "frontend/build/main.js must be compiled and non-empty");

        let (status, _, proto_html) =
            http_request(addr, "GET", "/studio-prototype", None, "text/plain");
        assert_eq!(status, 200);
        assert!(String::from_utf8_lossy(&proto_html).contains("<!DOCTYPE html>"));

        let (status, _, fixtures_json) =
            http_request(addr, "GET", "/api/elm/fixtures", None, "text/plain");
        assert_eq!(status, 200);
        let fixtures_val: Value = serde_json::from_slice(&fixtures_json).expect("fixtures json");
        assert!(
            fixtures_val["fixtures"]
                .as_array()
                .map(|arr| !arr.is_empty())
                .unwrap_or(false)
        );

        let (status, _, initial_env_bytes) =
            http_request(addr, "GET", "/api/elm/session", None, "text/plain");
        assert_eq!(status, 200);
        let initial_env: SessionEnvelope =
            serde_json::from_slice(&initial_env_bytes).expect("initial SessionEnvelope");
        assert!(initial_env.ok);
        assert!(initial_env.session.is_some());

        // Apply valid UiIntent -> verify updated SessionEnvelope
        let (status, _, ok_env_bytes) = http_request(
            addr,
            "POST",
            "/api/elm/intent",
            Some(br#"{"SetMercLevel":{"level":55}}"#),
            "application/json",
        );
        assert_eq!(status, 200);
        let ok_env: SessionEnvelope =
            serde_json::from_slice(&ok_env_bytes).expect("valid intent envelope");
        assert!(ok_env.ok);
        assert_eq!(ok_env.session.unwrap().merc.stats.level, 55);

        // Apply out-of-range UiIntent -> structured ActionRejection preserving state
        let (status, _, err_env_bytes) = http_request(
            addr,
            "POST",
            "/api/elm/intent",
            Some(br#"{"SetMercLevel":{"level":999}}"#),
            "application/json",
        );
        assert_eq!(status, 200);
        let err_env: SessionEnvelope =
            serde_json::from_slice(&err_env_bytes).expect("rejected intent envelope");
        assert!(!err_env.ok);
        assert_eq!(
            err_env.rejection.as_ref().map(|r| r.code.as_str()),
            Some("merc_level_out_of_range")
        );
        assert_eq!(err_env.session.unwrap().merc.stats.level, 55);

        // Mutate a quest -> verify dirty == true -> export .d2s -> verify checksum & item count -> re-upload
        let (status, _, quest_env_bytes) = http_request(
            addr,
            "POST",
            "/api/elm/intent",
            Some(br#"{"SetQuestsBatch":{"difficulty":"Normal","keys":["a1q2"],"completed":true}}"#),
            "application/json",
        );
        assert_eq!(status, 200);
        let quest_env: SessionEnvelope =
            serde_json::from_slice(&quest_env_bytes).expect("quest batch envelope");
        assert!(quest_env.ok);
        let q_session = quest_env.session.unwrap();
        assert!(q_session.dirty, "mutated session must report dirty=true");
        let pre_export_items = q_session.container_counts.equipment
            + q_session.container_counts.inventory
            + q_session.container_counts.belt
            + q_session.container_counts.stash
            + q_session.container_counts.cube;

        let (status, headers, exported_d2s) =
            http_request(addr, "GET", "/api/elm/export", None, "text/plain");
        assert_eq!(status, 200);
        assert!(headers.contains("Content-Disposition: attachment"));
        let reparsed_header = Save::from_bytes(&exported_d2s).expect("exported save parses cleanly");
        let recalc = d2r_core::engine::checksum::recalculate_checksum(&exported_d2s)
            .expect("recalculate checksum");
        assert_eq!(reparsed_header.header.checksum, recalc, "exported .d2s checksum must match");

        let (status, _, uploaded_bytes) = http_request(
            addr,
            "POST",
            "/api/elm/upload",
            Some(&exported_d2s),
            "application/octet-stream",
        );
        assert_eq!(status, 200);
        let uploaded_env: SessionEnvelope =
            serde_json::from_slice(&uploaded_bytes).expect("re-uploaded save envelope");
        assert!(uploaded_env.ok);
        let up_session = uploaded_env.session.unwrap();
        assert!(!up_session.dirty);
        assert!(
            up_session.progression.normal_quests_completed.contains(&"a1q2".to_string()),
            "exported save must persist mutated quest a1q2 across re-upload"
        );
        let post_export_items = up_session.container_counts.equipment
            + up_session.container_counts.inventory
            + up_session.container_counts.belt
            + up_session.container_counts.stash
            + up_session.container_counts.cube;
        assert_eq!(post_export_items, pre_export_items, "exported save must preserve all player items");

        // Switch fixture via /api/elm/load
        let (status, _, switched_bytes) = http_request(
            addr,
            "POST",
            "/api/elm/load",
            Some(br#"{"fixture":"amazon_10_scrolls.d2s"}"#),
            "application/json",
        );
        assert_eq!(status, 200);
        let switched_env: SessionEnvelope =
            serde_json::from_slice(&switched_bytes).expect("switched fixture envelope");
        assert!(switched_env.ok);
        assert_eq!(switched_env.session.unwrap().char_class, "Amazon");

        // Restore default fixture cleanly for any subsequent manual inspection
        let (status, _, _) = http_request(
            addr,
            "POST",
            "/api/elm/load",
            Some(br#"{"fixture":"TESTDRUID_Quest3_AnyaRescued.d2s"}"#),
            "application/json",
        );
        assert_eq!(status, 200);

        server.join().expect("server thread finish cleanly");
    }

    #[test]
    fn elm_host_save_dir_and_load_path_endpoints_work() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        let server = std::thread::spawn(move || {
            for _ in 0..4 {
                let (stream, _) = listener.accept().expect("accept request");
                handle(stream, false).expect("handle request");
            }
        });

        let (status, _, default_dir_bytes) =
            http_request(addr, "GET", "/api/elm/default-dir", None, "text/plain");
        assert_eq!(status, 200);
        let default_dir_val: Value =
            serde_json::from_slice(&default_dir_bytes).expect("default-dir json");
        assert!(default_dir_val.get("dir").is_some());

        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/original");
        let scan_payload = serde_json::to_vec(&json!({
            "dir": fixture_dir.to_string_lossy()
        }))
        .expect("scan payload");
        let (status, _, scan_bytes) = http_request(
            addr,
            "POST",
            "/api/elm/scan-dir",
            Some(&scan_payload),
            "application/json",
        );
        assert_eq!(status, 200);
        let scan_val: Value = serde_json::from_slice(&scan_bytes).expect("scan-dir json");
        assert_eq!(scan_val["ok"], Value::Bool(true));
        let scanned_path = scan_val["files"]
            .as_array()
            .and_then(|arr| arr.iter().find(|f| f["file_name"] == "amazon_10_scrolls.d2s"))
            .and_then(|f| f["full_path"].as_str())
            .expect("amazon_10_scrolls.d2s in scanned files")
            .to_string();

        let load_path_payload = serde_json::to_vec(&json!({ "path": scanned_path }))
            .expect("load-path payload");
        let (status, _, load_path_bytes) = http_request(
            addr,
            "POST",
            "/api/elm/load-path",
            Some(&load_path_payload),
            "application/json",
        );
        assert_eq!(status, 200);
        let load_path_env: SessionEnvelope =
            serde_json::from_slice(&load_path_bytes).expect("load-path envelope");
        assert!(load_path_env.ok);
        assert_eq!(load_path_env.session.unwrap().char_class, "Amazon");

        let (status, _, _) = http_request(
            addr,
            "POST",
            "/api/elm/load",
            Some(br#"{"fixture":"TESTDRUID_Quest3_AnyaRescued.d2s"}"#),
            "application/json",
        );
        assert_eq!(status, 200);

        server.join().expect("server thread finish cleanly");
    }
}
