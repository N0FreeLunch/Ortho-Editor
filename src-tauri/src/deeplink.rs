//! Windows custom URI scheme (`ortho://`) registration state machine,
//! URI classification, clipboard lookup, and pre-flight transfer planning.

use std::fs;
use std::path::{Path, PathBuf};

use d2r_core::domain::item::Item;
use d2r_core::domain::transfer::{
    ORTHO_IMPORT_URI_PREFIX, TransferGameVersion, TransferImportPlan, default_transfer_codec,
    plan_incoming_transfer_json, reconstruct_core_items,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const ORTHO_SCHEME: &str = "ortho";
pub const ORTHO_PROTOCOL_LABEL: &str = "URL:Ortho Editor Protocol";
pub const ORTHO_CLIPBOARD_PATH_PREFIX: &str = "ortho://clipboard/import?key=";
pub const ORTHO_DIRECT_CLIPBOARD_PREFIX: &str = "ortho://import?key=";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeepLinkPrefs {
    pub auto_register: bool,
}

impl Default for DeepLinkPrefs {
    fn default() -> Self {
        Self {
            auto_register: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistrationStatus {
    Unregistered,
    StalePath,
    Matched,
    Conflict,
    DisabledByUser,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupRegistrationOutcome {
    AutoRegistered,
    AutoUpdated,
    NoOp,
    NeedsUserConfirm,
    SkippedByPreference,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeepLinkStatusView {
    pub scheme: String,
    pub status: RegistrationStatus,
    pub startup_outcome: StartupRegistrationOutcome,
    pub auto_register: bool,
    pub current_exe: String,
    pub registered_command: Option<String>,
    pub error: Option<String>,
}

pub struct QueuedDeepLinkItem {
    pub item: Item,
    pub code: String,
    pub source_uri: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrthoUriAction {
    Ping {
        raw: String,
    },
    Import {
        raw: String,
        normalized_uri: String,
        uses_clipboard: bool,
    },
    Invalid {
        raw: String,
        reason: String,
    },
}

pub fn prefs_file_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.trim().is_empty()
        {
            return PathBuf::from(local)
                .join("OrthoEditor")
                .join("deeplink_prefs.json");
        }
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join(".config")
            .join("ortho-editor")
            .join("deeplink_prefs.json");
    }
    std::env::temp_dir().join("ortho_editor_deeplink_prefs.json")
}

pub fn load_prefs() -> DeepLinkPrefs {
    let path = prefs_file_path();
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<DeepLinkPrefs>(&s).ok())
        .unwrap_or_default()
}

pub fn save_prefs(prefs: &DeepLinkPrefs) -> Result<(), String> {
    let path = prefs_file_path();
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create prefs dir `{}`: {err}", parent.display()))?;
    }
    let body = serde_json::to_string_pretty(prefs)
        .map_err(|err| format!("Failed to serialize deeplink prefs: {err}"))?;
    fs::write(&path, format!("{body}\n"))
        .map_err(|err| format!("Failed to write prefs `{}`: {err}", path.display()))
}

pub fn format_protocol_command(exe_path: &Path) -> String {
    format!("\"{}\" \"%1\"", exe_path.display())
}

pub fn extract_exe_from_command(cmd: &str) -> Option<String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        let exe = rest[..end].trim();
        if exe.is_empty() {
            None
        } else {
            Some(exe.to_string())
        }
    } else {
        let exe = trimmed.split_whitespace().next()?;
        if exe.is_empty() {
            None
        } else {
            Some(exe.to_string())
        }
    }
}

pub fn paths_equal_ci(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.trim()
            .trim_matches('"')
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

pub fn evaluate_registration_state(
    current_exe: &str,
    existing_command: Option<&str>,
    existing_exe_exists: bool,
    auto_register: bool,
) -> RegistrationStatus {
    if let Some(cmd) = existing_command
        && let Some(existing_exe) = extract_exe_from_command(cmd)
    {
        if paths_equal_ci(&existing_exe, current_exe) {
            return RegistrationStatus::Matched;
        }
        if !auto_register {
            return RegistrationStatus::DisabledByUser;
        }
        if existing_exe_exists {
            return RegistrationStatus::Conflict;
        }
        return RegistrationStatus::StalePath;
    }

    if !auto_register {
        RegistrationStatus::DisabledByUser
    } else {
        RegistrationStatus::Unregistered
    }
}

pub fn classify_ortho_uri(raw: &str) -> OrthoUriAction {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("ortho://") {
        return OrthoUriAction::Invalid {
            raw: trimmed.to_string(),
            reason: "URI must start with ortho://".to_string(),
        };
    }

    let after_scheme = &trimmed["ortho://".len()..];
    let after_scheme_lower = after_scheme.to_ascii_lowercase();

    if after_scheme_lower == "ping"
        || after_scheme_lower == "ping/"
        || after_scheme_lower.starts_with("ping?")
        || after_scheme_lower.starts_with("ping/?")
    {
        return OrthoUriAction::Ping {
            raw: trimmed.to_string(),
        };
    }

    if let Some(key) = after_scheme_lower
        .strip_prefix("clipboard/import?key=")
        .map(|_| &after_scheme["clipboard/import?key=".len()..])
    {
        if key.is_empty() || key.contains(char::is_whitespace) || key.contains('&') {
            return OrthoUriAction::Invalid {
                raw: trimmed.to_string(),
                reason: "Invalid clipboard session key parameter".to_string(),
            };
        }
        return OrthoUriAction::Import {
            raw: trimmed.to_string(),
            normalized_uri: format!("{ORTHO_DIRECT_CLIPBOARD_PREFIX}{key}"),
            uses_clipboard: true,
        };
    }

    if let Some(key) = after_scheme_lower
        .strip_prefix("import?key=")
        .map(|_| &after_scheme["import?key=".len()..])
    {
        if key.is_empty() || key.contains(char::is_whitespace) || key.contains('&') {
            return OrthoUriAction::Invalid {
                raw: trimmed.to_string(),
                reason: "Invalid clipboard session key parameter".to_string(),
            };
        }
        return OrthoUriAction::Import {
            raw: trimmed.to_string(),
            normalized_uri: format!("{ORTHO_DIRECT_CLIPBOARD_PREFIX}{key}"),
            uses_clipboard: true,
        };
    }

    if let Some(payload) = after_scheme_lower
        .strip_prefix("import?p=")
        .map(|_| &after_scheme["import?p=".len()..])
    {
        if payload.is_empty() || payload.contains(char::is_whitespace) || payload.contains('&') {
            return OrthoUriAction::Invalid {
                raw: trimmed.to_string(),
                reason: "Invalid direct transfer payload parameter".to_string(),
            };
        }
        return OrthoUriAction::Import {
            raw: trimmed.to_string(),
            normalized_uri: format!("{ORTHO_IMPORT_URI_PREFIX}{payload}"),
            uses_clipboard: false,
        };
    }

    OrthoUriAction::Invalid {
        raw: trimmed.to_string(),
        reason: "Unsupported ortho:// route".to_string(),
    }
}

pub fn extract_ortho_uri_from_args<I>(args: I) -> Option<String>
where
    I: IntoIterator<Item = String>,
{
    args.into_iter().find_map(|arg| {
        let trimmed = arg.trim().trim_matches('"');
        if trimmed.len() >= "ortho://".len()
            && trimmed[.."ortho://".len()].eq_ignore_ascii_case("ortho://")
        {
            Some(trimmed.to_string())
        } else {
            None
        }
    })
}

#[cfg(target_os = "windows")]
fn read_registered_command(scheme: &str) -> Result<Option<String>, String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let cmd_path = format!(r"Software\Classes\{scheme}\shell\open\command");
    match hkcu.open_subkey(&cmd_path) {
        Ok(subkey) => match subkey.get_value::<String, _>("") {
            Ok(val) => Ok(Some(val)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(format!("Failed to read HKCU\\{cmd_path}: {err}")),
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("Failed to open HKCU\\{cmd_path}: {err}")),
    }
}

#[cfg(not(target_os = "windows"))]
fn read_registered_command(_scheme: &str) -> Result<Option<String>, String> {
    Ok(None)
}

#[cfg(target_os = "windows")]
fn write_protocol_registration(scheme: &str, exe_path: &Path) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let root_path = format!(r"Software\Classes\{scheme}");
    let (root_key, _) = hkcu
        .create_subkey(&root_path)
        .map_err(|err| format!("Failed to create HKCU\\{root_path}: {err}"))?;
    root_key
        .set_value("", &ORTHO_PROTOCOL_LABEL)
        .map_err(|err| format!("Failed to set protocol label: {err}"))?;
    root_key
        .set_value("URL Protocol", &"")
        .map_err(|err| format!("Failed to set URL Protocol marker: {err}"))?;

    let cmd_path = format!(r"Software\Classes\{scheme}\shell\open\command");
    let (cmd_key, _) = hkcu
        .create_subkey(&cmd_path)
        .map_err(|err| format!("Failed to create HKCU\\{cmd_path}: {err}"))?;
    let command = format_protocol_command(exe_path);
    cmd_key
        .set_value("", &command)
        .map_err(|err| format!("Failed to write protocol command: {err}"))?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn write_protocol_registration(_scheme: &str, _exe_path: &Path) -> Result<(), String> {
    Err("Custom URI registration is currently only implemented for Windows.".to_string())
}

#[cfg(target_os = "windows")]
fn delete_protocol_registration(scheme: &str) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let root_path = format!(r"Software\Classes\{scheme}");
    match hkcu.delete_subkey_all(&root_path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Failed to delete HKCU\\{root_path}: {err}")),
    }
}

#[cfg(not(target_os = "windows"))]
fn delete_protocol_registration(_scheme: &str) -> Result<(), String> {
    Ok(())
}

fn current_exe_string() -> (PathBuf, String) {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ortho-desktop.exe"));
    let s = exe.to_string_lossy().into_owned();
    (exe, s)
}

pub fn inspect_status_with_outcome(
    startup_outcome: StartupRegistrationOutcome,
    prefs: &DeepLinkPrefs,
    error: Option<String>,
) -> DeepLinkStatusView {
    let (_exe_path, current_exe) = current_exe_string();
    let existing = match read_registered_command(ORTHO_SCHEME) {
        Ok(val) => val,
        Err(err) => {
            return DeepLinkStatusView {
                scheme: ORTHO_SCHEME.to_string(),
                status: RegistrationStatus::Failed,
                startup_outcome: StartupRegistrationOutcome::Error,
                auto_register: prefs.auto_register,
                current_exe,
                registered_command: None,
                error: Some(err),
            };
        }
    };
    let existing_exists = existing
        .as_deref()
        .and_then(extract_exe_from_command)
        .is_some_and(|p| Path::new(&p).exists());
    let status = evaluate_registration_state(
        &current_exe,
        existing.as_deref(),
        existing_exists,
        prefs.auto_register,
    );
    DeepLinkStatusView {
        scheme: ORTHO_SCHEME.to_string(),
        status,
        startup_outcome,
        auto_register: prefs.auto_register,
        current_exe,
        registered_command: existing,
        error,
    }
}

pub fn run_startup_auto_registration(skip_auto_register: bool) -> DeepLinkStatusView {
    let prefs = load_prefs();
    if skip_auto_register {
        return inspect_status_with_outcome(StartupRegistrationOutcome::NoOp, &prefs, None);
    }

    let (exe_path, current_exe) = current_exe_string();
    let existing = match read_registered_command(ORTHO_SCHEME) {
        Ok(val) => val,
        Err(err) => {
            return DeepLinkStatusView {
                scheme: ORTHO_SCHEME.to_string(),
                status: RegistrationStatus::Failed,
                startup_outcome: StartupRegistrationOutcome::Error,
                auto_register: prefs.auto_register,
                current_exe,
                registered_command: None,
                error: Some(err),
            };
        }
    };
    let existing_exists = existing
        .as_deref()
        .and_then(extract_exe_from_command)
        .is_some_and(|p| Path::new(&p).exists());
    let initial = evaluate_registration_state(
        &current_exe,
        existing.as_deref(),
        existing_exists,
        prefs.auto_register,
    );

    match initial {
        RegistrationStatus::Matched => DeepLinkStatusView {
            scheme: ORTHO_SCHEME.to_string(),
            status: RegistrationStatus::Matched,
            startup_outcome: StartupRegistrationOutcome::NoOp,
            auto_register: prefs.auto_register,
            current_exe,
            registered_command: existing,
            error: None,
        },
        RegistrationStatus::Unregistered => match write_protocol_registration(ORTHO_SCHEME, &exe_path) {
            Ok(()) => DeepLinkStatusView {
                scheme: ORTHO_SCHEME.to_string(),
                status: RegistrationStatus::Matched,
                startup_outcome: StartupRegistrationOutcome::AutoRegistered,
                auto_register: prefs.auto_register,
                current_exe,
                registered_command: Some(format_protocol_command(&exe_path)),
                error: None,
            },
            Err(err) => DeepLinkStatusView {
                scheme: ORTHO_SCHEME.to_string(),
                status: RegistrationStatus::Failed,
                startup_outcome: StartupRegistrationOutcome::Error,
                auto_register: prefs.auto_register,
                current_exe,
                registered_command: existing,
                error: Some(err),
            },
        },
        RegistrationStatus::StalePath => match write_protocol_registration(ORTHO_SCHEME, &exe_path) {
            Ok(()) => DeepLinkStatusView {
                scheme: ORTHO_SCHEME.to_string(),
                status: RegistrationStatus::Matched,
                startup_outcome: StartupRegistrationOutcome::AutoUpdated,
                auto_register: prefs.auto_register,
                current_exe,
                registered_command: Some(format_protocol_command(&exe_path)),
                error: None,
            },
            Err(err) => DeepLinkStatusView {
                scheme: ORTHO_SCHEME.to_string(),
                status: RegistrationStatus::Failed,
                startup_outcome: StartupRegistrationOutcome::Error,
                auto_register: prefs.auto_register,
                current_exe,
                registered_command: existing,
                error: Some(err),
            },
        },
        RegistrationStatus::Conflict => DeepLinkStatusView {
            scheme: ORTHO_SCHEME.to_string(),
            status: RegistrationStatus::Conflict,
            startup_outcome: StartupRegistrationOutcome::NeedsUserConfirm,
            auto_register: prefs.auto_register,
            current_exe,
            registered_command: existing,
            error: None,
        },
        RegistrationStatus::DisabledByUser => DeepLinkStatusView {
            scheme: ORTHO_SCHEME.to_string(),
            status: RegistrationStatus::DisabledByUser,
            startup_outcome: StartupRegistrationOutcome::SkippedByPreference,
            auto_register: prefs.auto_register,
            current_exe,
            registered_command: existing,
            error: None,
        },
        RegistrationStatus::Failed => DeepLinkStatusView {
            scheme: ORTHO_SCHEME.to_string(),
            status: RegistrationStatus::Failed,
            startup_outcome: StartupRegistrationOutcome::Error,
            auto_register: prefs.auto_register,
            current_exe,
            registered_command: existing,
            error: Some("Unknown registration failure".to_string()),
        },
    }
}

pub fn register_current_app() -> DeepLinkStatusView {
    let prefs = DeepLinkPrefs {
        auto_register: true,
    };
    let pref_err = save_prefs(&prefs).err();
    let (exe_path, current_exe) = current_exe_string();
    match write_protocol_registration(ORTHO_SCHEME, &exe_path) {
        Ok(()) => DeepLinkStatusView {
            scheme: ORTHO_SCHEME.to_string(),
            status: RegistrationStatus::Matched,
            startup_outcome: StartupRegistrationOutcome::AutoRegistered,
            auto_register: true,
            current_exe,
            registered_command: Some(format_protocol_command(&exe_path)),
            error: pref_err,
        },
        Err(err) => DeepLinkStatusView {
            scheme: ORTHO_SCHEME.to_string(),
            status: RegistrationStatus::Failed,
            startup_outcome: StartupRegistrationOutcome::Error,
            auto_register: true,
            current_exe,
            registered_command: read_registered_command(ORTHO_SCHEME).ok().flatten(),
            error: Some(err),
        },
    }
}

pub fn unregister_current_app() -> DeepLinkStatusView {
    let prefs = DeepLinkPrefs {
        auto_register: false,
    };
    let pref_err = save_prefs(&prefs).err();
    let (_exe_path, current_exe) = current_exe_string();
    match delete_protocol_registration(ORTHO_SCHEME) {
        Ok(()) => DeepLinkStatusView {
            scheme: ORTHO_SCHEME.to_string(),
            status: RegistrationStatus::DisabledByUser,
            startup_outcome: StartupRegistrationOutcome::SkippedByPreference,
            auto_register: false,
            current_exe,
            registered_command: None,
            error: pref_err,
        },
        Err(err) => DeepLinkStatusView {
            scheme: ORTHO_SCHEME.to_string(),
            status: RegistrationStatus::Failed,
            startup_outcome: StartupRegistrationOutcome::Error,
            auto_register: false,
            current_exe,
            registered_command: read_registered_command(ORTHO_SCHEME).ok().flatten(),
            error: Some(err),
        },
    }
}

#[cfg(target_os = "windows")]
pub fn read_clipboard_text() -> Result<String, String> {
    use std::process::Command;

    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-Clipboard -Raw",
        ])
        .output()
        .map_err(|err| format!("Failed to invoke clipboard reader: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Clipboard read failed: {}", stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn read_clipboard_text() -> Result<String, String> {
    Err("System clipboard read is only implemented for Windows.".to_string())
}

pub fn plan_deeplink_uri(
    raw_uri: &str,
    clipboard_json: Option<&str>,
    target_version: TransferGameVersion,
) -> Value {
    match classify_ortho_uri(raw_uri) {
        OrthoUriAction::Ping { raw } => json!({
            "ok": true,
            "kind": "ping",
            "uri": raw,
            "message": "ortho:// deep-link connection verified.",
        }),
        OrthoUriAction::Invalid { raw, reason } => json!({
            "ok": false,
            "kind": "error",
            "uri": raw,
            "error": reason,
        }),
        OrthoUriAction::Import {
            raw,
            normalized_uri,
            uses_clipboard,
        } => {
            let owned_clipboard;
            let effective_clipboard = if uses_clipboard && clipboard_json.is_none() {
                match read_clipboard_text() {
                    Ok(text) => {
                        owned_clipboard = text;
                        Some(owned_clipboard.as_str())
                    }
                    Err(err) => {
                        return json!({
                            "ok": false,
                            "kind": "error",
                            "uri": raw,
                            "error": err,
                        });
                    }
                }
            } else {
                clipboard_json
            };

            let codec = default_transfer_codec();
            match plan_incoming_transfer_json(
                &codec,
                &normalized_uri,
                effective_clipboard,
                target_version,
            ) {
                Ok(plan) => json!({
                    "ok": true,
                    "kind": "import_plan",
                    "uri": raw,
                    "normalized_uri": normalized_uri,
                    "uses_clipboard": uses_clipboard,
                    "plan": plan,
                }),
                Err(err) => json!({
                    "ok": false,
                    "kind": "error",
                    "uri": raw,
                    "normalized_uri": normalized_uri,
                    "uses_clipboard": uses_clipboard,
                    "error": err.to_string(),
                }),
            }
        }
    }
}

pub fn decode_deeplink_items(
    raw_uri: &str,
    clipboard_json: Option<&str>,
    target_version: TransferGameVersion,
) -> Result<(TransferImportPlan, Vec<Item>), String> {
    match classify_ortho_uri(raw_uri) {
        OrthoUriAction::Ping { .. } => {
            Err("ortho://ping does not contain importable items.".to_string())
        }
        OrthoUriAction::Invalid { reason, .. } => Err(reason),
        OrthoUriAction::Import {
            normalized_uri,
            uses_clipboard,
            ..
        } => {
            let owned_clipboard;
            let effective_clipboard = if uses_clipboard && clipboard_json.is_none() {
                owned_clipboard = read_clipboard_text()?;
                Some(owned_clipboard.as_str())
            } else {
                clipboard_json
            };

            let codec = default_transfer_codec();
            let plan = plan_incoming_transfer_json(
                &codec,
                &normalized_uri,
                effective_clipboard,
                target_version,
            )
            .map_err(|err| err.to_string())?;
            let items = reconstruct_core_items(&plan.preview, None);
            Ok((plan, items))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_exe_handles_quoted_and_unquoted_commands() {
        assert_eq!(
            extract_exe_from_command(r#""C:\Program Files\Ortho Editor\ortho-desktop.exe" "%1""#),
            Some(r"C:\Program Files\Ortho Editor\ortho-desktop.exe".to_string())
        );
        assert_eq!(
            extract_exe_from_command(r"C:\Tools\ortho-desktop.exe %1"),
            Some(r"C:\Tools\ortho-desktop.exe".to_string())
        );
        assert_eq!(extract_exe_from_command("   "), None);
    }

    #[test]
    fn evaluate_registration_state_covers_all_states() {
        let cur = r"C:\App\ortho-desktop.exe";
        let same_cmd = r#""c:/app/ortho-desktop.exe" "%1""#;
        let other_cmd = r#""C:\Old\ortho-desktop.exe" "%1""#;

        assert_eq!(
            evaluate_registration_state(cur, None, false, true),
            RegistrationStatus::Unregistered
        );
        assert_eq!(
            evaluate_registration_state(cur, None, false, false),
            RegistrationStatus::DisabledByUser
        );
        assert_eq!(
            evaluate_registration_state(cur, Some(same_cmd), true, true),
            RegistrationStatus::Matched
        );
        assert_eq!(
            evaluate_registration_state(cur, Some(same_cmd), true, false),
            RegistrationStatus::Matched
        );
        assert_eq!(
            evaluate_registration_state(cur, Some(other_cmd), false, true),
            RegistrationStatus::StalePath
        );
        assert_eq!(
            evaluate_registration_state(cur, Some(other_cmd), true, true),
            RegistrationStatus::Conflict
        );
        assert_eq!(
            evaluate_registration_state(cur, Some(other_cmd), true, false),
            RegistrationStatus::DisabledByUser
        );
    }

    #[test]
    fn classify_ortho_uri_routes_ping_direct_and_clipboard() {
        assert!(matches!(
            classify_ortho_uri("ortho://ping"),
            OrthoUriAction::Ping { .. }
        ));
        assert!(matches!(
            classify_ortho_uri("ORTHO://ping/"),
            OrthoUriAction::Ping { .. }
        ));

        match classify_ortho_uri("ortho://import?p=AbCd1234") {
            OrthoUriAction::Import {
                normalized_uri,
                uses_clipboard,
                ..
            } => {
                assert_eq!(normalized_uri, "ortho://import?p=AbCd1234");
                assert!(!uses_clipboard);
            }
            other => panic!("unexpected action: {other:?}"),
        }

        match classify_ortho_uri("ortho://clipboard/import?key=k-99") {
            OrthoUriAction::Import {
                normalized_uri,
                uses_clipboard,
                ..
            } => {
                assert_eq!(normalized_uri, "ortho://import?key=k-99");
                assert!(uses_clipboard);
            }
            other => panic!("unexpected action: {other:?}"),
        }

        match classify_ortho_uri("ortho://import?key=k-100") {
            OrthoUriAction::Import {
                normalized_uri,
                uses_clipboard,
                ..
            } => {
                assert_eq!(normalized_uri, "ortho://import?key=k-100");
                assert!(uses_clipboard);
            }
            other => panic!("unexpected action: {other:?}"),
        }

        assert!(matches!(
            classify_ortho_uri("http://example.com"),
            OrthoUriAction::Invalid { .. }
        ));
        assert!(matches!(
            classify_ortho_uri("ortho://import?p="),
            OrthoUriAction::Invalid { .. }
        ));
    }

    #[test]
    fn extract_ortho_uri_from_args_finds_first_scheme_arg() {
        let args = vec![
            "--smoke-test".to_string(),
            "\"ORTHO://ping\"".to_string(),
            "ortho://import?p=abc".to_string(),
        ];
        assert_eq!(
            extract_ortho_uri_from_args(args),
            Some("ORTHO://ping".to_string())
        );
        assert_eq!(
            extract_ortho_uri_from_args(vec!["--flag".to_string()]),
            None
        );
    }

    #[test]
    fn plan_deeplink_uri_handles_ping_and_invalid() {
        let ping = plan_deeplink_uri("ortho://ping", None, TransferGameVersion::Unspecified);
        assert_eq!(ping.get("ok"), Some(&json!(true)));
        assert_eq!(ping.get("kind"), Some(&json!("ping")));

        let invalid = plan_deeplink_uri("ortho://unknown", None, TransferGameVersion::Unspecified);
        assert_eq!(invalid.get("ok"), Some(&json!(false)));
        assert_eq!(invalid.get("kind"), Some(&json!("error")));
    }
}
