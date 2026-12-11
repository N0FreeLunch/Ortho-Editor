//! Tauri-shaped in-memory session store and newline-delimited JSON stdio bridge.
//!
//! Decouples host session orchestration (`load_fixture`, `load_save_bytes`,
//! `get_session`, `dispatch_intent`, `export_save_bytes`) from OS window toolkits
//! so both `src-tauri` commands and headless Elm <-> Rust scenario tests share
//! one deterministic contract.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{ActionRejection, EditorSession, ItemCardView, SessionEnvelope, UiIntent};

/// Save file entry returned when scanning a local save directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFileEntry {
    pub file_name: String,
    pub full_path: String,
    pub modified_ms: u64,
}

/// Directory entry returned when browsing local folders and `.d2s` saves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirBrowseEntry {
    pub name: String,
    pub full_path: String,
    pub is_dir: bool,
    pub modified_ms: u64,
}

/// Result of browsing a local directory in HTTP or Tauri host mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowseDirectoryResult {
    pub dir: String,
    pub parent_dir: Option<String>,
    pub default_dir: Option<String>,
    pub entries: Vec<DirBrowseEntry>,
}

/// IPC command request handled by [`HostSessionStore`].
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum HostRequest {
    GetSession,
    LoadFixturePath { path: String },
    LoadSavePath { path: String },
    LoadSaveHex { label: String, hex: String },
    DispatchIntent { intent: UiIntent },
    SeedTempItem { card: ItemCardView },
    ExportSaveHex,
}

/// IPC command response returned by [`HostSessionStore`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostResponse {
    pub ok: bool,
    pub envelope: SessionEnvelope,
    pub export_hex: Option<String>,
    pub export_byte_len: Option<usize>,
    pub error: Option<ActionRejection>,
}

/// Stateful host store owning one active [`EditorSession`].
#[derive(Debug, Default)]
pub struct HostSessionStore {
    session: Option<EditorSession>,
}

impl HostSessionStore {
    pub fn new() -> Self {
        Self { session: None }
    }

    pub fn get_session(&self) -> SessionEnvelope {
        match &self.session {
            Some(sess) => SessionEnvelope {
                ok: true,
                session: Some(sess.project()),
                rejection: None,
            },
            None => no_session_envelope(),
        }
    }

    pub fn load_save_bytes(&mut self, bytes: &[u8], label: impl Into<String>) -> SessionEnvelope {
        match EditorSession::from_bytes(bytes, label) {
            Ok(sess) => {
                let view = sess.project();
                self.session = Some(sess);
                SessionEnvelope {
                    ok: true,
                    session: Some(view),
                    rejection: None,
                }
            }
            Err(err) => rejection_envelope(
                self.session.as_ref().map(EditorSession::project),
                super::RejectionCode::RejectionUnknown,
                "load_failed",
                err,
            ),
        }
    }

    pub fn load_save_hex(&mut self, hex_str: &str, label: impl Into<String>) -> SessionEnvelope {
        match hex::decode(hex_str.trim()) {
            Ok(bytes) => self.load_save_bytes(&bytes, label),
            Err(err) => rejection_envelope(
                self.session.as_ref().map(EditorSession::project),
                super::RejectionCode::RejectionUnknown,
                "invalid_hex",
                format!("Invalid hex save payload: {err}"),
            ),
        }
    }

    pub fn load_fixture_path(&mut self, raw_path: &str) -> SessionEnvelope {
        let resolved = resolve_fixture_path(raw_path);
        self.load_path_inner(&resolved, raw_path)
    }

    pub fn load_save_path(&mut self, raw_path: &str) -> SessionEnvelope {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return rejection_envelope(
                self.session.as_ref().map(EditorSession::project),
                super::RejectionCode::RejectionUnknown,
                "empty_path",
                "Save file path cannot be empty.",
            );
        }
        self.load_path_inner(Path::new(trimmed), trimmed)
    }

    fn load_path_inner(&mut self, resolved: &Path, fallback_label: &str) -> SessionEnvelope {
        match fs::read(resolved) {
            Ok(bytes) => {
                let label = resolved
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(fallback_label)
                    .to_string();
                self.load_save_bytes(&bytes, label)
            }
            Err(err) => rejection_envelope(
                self.session.as_ref().map(EditorSession::project),
                super::RejectionCode::RejectionUnknown,
                "io_error",
                format!("Failed to read `{}`: {err}", resolved.display()),
            ),
        }
    }

    pub fn dispatch_intent(&mut self, intent: UiIntent) -> SessionEnvelope {
        match &mut self.session {
            Some(sess) => sess.apply_intent(intent),
            None => no_session_envelope(),
        }
    }

    pub fn seed_temp_item(&mut self, card: ItemCardView) -> SessionEnvelope {
        match &mut self.session {
            Some(sess) => {
                sess.push_temp_item(card);
                SessionEnvelope {
                    ok: true,
                    session: Some(sess.project()),
                    rejection: None,
                }
            }
            None => no_session_envelope(),
        }
    }

    pub fn export_save_bytes(&self) -> Result<Vec<u8>, ActionRejection> {
        let Some(sess) = &self.session else {
            return Err(ActionRejection::new(
                super::RejectionCode::RejectionUnknown,
                "no_session_loaded",
                "Cannot export save before a session is loaded",
            ));
        };
        sess.to_save_bytes().map_err(|err| {
            ActionRejection::new(
                super::RejectionCode::RejectionUnknown,
                "export_failed",
                err,
            )
        })
    }

    pub fn export_save_hex(&self) -> Result<(String, usize), ActionRejection> {
        let bytes = self.export_save_bytes()?;
        let len = bytes.len();
        Ok((hex::encode(&bytes), len))
    }

    pub fn save_to_path(&self, raw_path: &str) -> Result<usize, ActionRejection> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return Err(ActionRejection::new(
                super::RejectionCode::RejectionUnknown,
                "empty_path",
                "Target save path cannot be empty.",
            ));
        }
        let bytes = self.export_save_bytes()?;
        fs::write(Path::new(trimmed), &bytes).map_err(|err| {
            ActionRejection::new(
                super::RejectionCode::RejectionUnknown,
                "io_error",
                format!("Failed to write `{trimmed}`: {err}"),
            )
        })?;
        Ok(bytes.len())
    }

    pub fn handle_request(&mut self, req: HostRequest) -> HostResponse {
        match req {
            HostRequest::GetSession => {
                let env = self.get_session();
                response_from_envelope(env)
            }
            HostRequest::LoadFixturePath { path } => {
                let env = self.load_fixture_path(&path);
                response_from_envelope(env)
            }
            HostRequest::LoadSavePath { path } => {
                let env = self.load_save_path(&path);
                response_from_envelope(env)
            }
            HostRequest::LoadSaveHex { label, hex } => {
                let env = self.load_save_hex(&hex, label);
                response_from_envelope(env)
            }
            HostRequest::DispatchIntent { intent } => {
                let env = self.dispatch_intent(intent);
                response_from_envelope(env)
            }
            HostRequest::SeedTempItem { card } => {
                let env = self.seed_temp_item(card);
                response_from_envelope(env)
            }
            HostRequest::ExportSaveHex => {
                let env = self.get_session();
                match self.export_save_hex() {
                    Ok((hex_out, len)) => HostResponse {
                        ok: true,
                        envelope: env,
                        export_hex: Some(hex_out),
                        export_byte_len: Some(len),
                        error: None,
                    },
                    Err(rej) => HostResponse {
                        ok: false,
                        envelope: rejection_envelope(
                            env.session,
                            rej.code,
                            rej.raw_code.clone(),
                            rej.message.clone(),
                        ),
                        export_hex: None,
                        export_byte_len: None,
                        error: Some(rej),
                    },
                }
            }
        }
    }

    pub fn handle_json_line(&mut self, line: &str) -> HostResponse {
        match serde_json::from_str::<HostRequest>(line) {
            Ok(req) => self.handle_request(req),
            Err(err) => {
                let rej = ActionRejection::new(
                    super::RejectionCode::RejectionUnknown,
                    "invalid_host_request",
                    format!("Invalid HostRequest JSON: {err}"),
                );
                HostResponse {
                    ok: false,
                    envelope: rejection_envelope(
                        self.session.as_ref().map(EditorSession::project),
                        rej.code,
                        rej.raw_code.clone(),
                        rej.message.clone(),
                    ),
                    export_hex: None,
                    export_byte_len: None,
                    error: Some(rej),
                }
            }
        }
    }
}

/// Runs a newline-delimited JSON stdio loop for headless integration and Tauri IPC parity.
pub fn run_stdio_loop() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut store = HostSessionStore::new();

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        if line.trim().is_empty() {
            continue;
        }
        let resp = store.handle_json_line(&line);
        let serialized = serde_json::to_string(&resp)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        writeln!(out, "{serialized}")?;
        out.flush()?;
    }
    Ok(())
}

fn resolve_fixture_path(raw: &str) -> PathBuf {
    let candidate = Path::new(raw);
    if candidate.is_absolute() || candidate.exists() {
        return candidate.to_path_buf();
    }
    let manifest_rel = Path::new(env!("CARGO_MANIFEST_DIR")).join(candidate);
    if manifest_rel.exists() {
        return manifest_rel;
    }
    candidate.to_path_buf()
}

fn no_session_envelope() -> SessionEnvelope {
    SessionEnvelope {
        ok: false,
        session: None,
        rejection: Some(ActionRejection::new(
            super::RejectionCode::RejectionUnknown,
            "no_session_loaded",
            "No save session is currently loaded",
        )),
    }
}

fn rejection_envelope(
    session: Option<super::SessionView>,
    code: super::RejectionCode,
    raw_code: impl Into<String>,
    message: impl Into<String>,
) -> SessionEnvelope {
    SessionEnvelope {
        ok: false,
        session,
        rejection: Some(ActionRejection::new(
            code,
            raw_code,
            message,
        )),
    }
}

fn response_from_envelope(envelope: SessionEnvelope) -> HostResponse {
    HostResponse {
        ok: envelope.ok,
        error: envelope.rejection.clone(),
        envelope,
        export_hex: None,
        export_byte_len: None,
    }
}

/// Returns the default OS save directory for Diablo II Resurrected if it exists.
pub fn default_d2r_save_dir() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let saved_games = Path::new(&profile).join("Saved Games");
            let d2r_dir = saved_games.join("Diablo II Resurrected");
            if d2r_dir.is_dir() {
                return Some(d2r_dir.to_string_lossy().into_owned());
            }
            if saved_games.is_dir() {
                return Some(saved_games.to_string_lossy().into_owned());
            }
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let candidate = Path::new(&home).join("Saved Games").join("Diablo II Resurrected");
            if candidate.is_dir() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
        None
    }
}

/// Scans `dir` for `.d2s` save files, sorted by most-recently modified first.
pub fn scan_save_dir(dir: &str) -> Result<Vec<SaveFileEntry>, String> {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return Err("Directory path cannot be empty.".to_string());
    }
    let path = Path::new(trimmed);
    if !path.is_dir() {
        return Err(format!("Directory does not exist: `{}`", path.display()));
    }
    let read_dir = fs::read_dir(path)
        .map_err(|err| format!("Failed to read directory `{}`: {err}", path.display()))?;
    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let entry_path = entry.path();
        if !entry_path.is_file() {
            continue;
        }
        let is_d2s = entry_path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("d2s"));
        if !is_d2s {
            continue;
        }
        let Some(file_name) = entry_path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        let modified_ms = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|dur| dur.as_millis() as u64)
            .unwrap_or(0);
        entries.push(SaveFileEntry {
            file_name,
            full_path: entry_path.to_string_lossy().into_owned(),
            modified_ms,
        });
    }
    entries.sort_by(|a, b| {
        b.modified_ms
            .cmp(&a.modified_ms)
            .then_with(|| a.file_name.cmp(&b.file_name))
    });
    Ok(entries)
}

/// Lists subdirectories and `.d2s` files inside `dir` (falling back to the default D2R save dir or user home).
pub fn browse_directory(dir: Option<&str>) -> Result<BrowseDirectoryResult, String> {
    let default_dir = default_d2r_save_dir();
    let requested = dir.map(str::trim).filter(|s| !s.is_empty());
    let target = if let Some(raw) = requested {
        PathBuf::from(raw)
    } else if let Some(ref def) = default_dir {
        PathBuf::from(def)
    } else if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile)
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home)
    } else {
        std::env::current_dir().map_err(|err| format!("Failed to resolve directory: {err}"))?
    };

    if !target.is_dir() {
        return Err(format!("Directory does not exist: `{}`", target.display()));
    }

    let canonical = fs::canonicalize(&target).unwrap_or_else(|_| target.clone());
    #[cfg(target_os = "windows")]
    let display_dir = canonical
        .to_string_lossy()
        .strip_prefix(r"\\?\")
        .map(str::to_string)
        .unwrap_or_else(|| canonical.to_string_lossy().into_owned());
    #[cfg(not(target_os = "windows"))]
    let display_dir = canonical.to_string_lossy().into_owned();

    let parent_dir = Path::new(&display_dir)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| !p.is_empty() && p != &display_dir);

    let read_dir = fs::read_dir(Path::new(&display_dir))
        .map_err(|err| format!("Failed to read directory `{display_dir}`: {err}"))?;

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in read_dir.flatten() {
        let entry_path = entry.path();
        let Some(name) = entry_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if entry_path.is_dir() {
            dirs.push(DirBrowseEntry {
                name,
                full_path: entry_path.to_string_lossy().into_owned(),
                is_dir: true,
                modified_ms: 0,
            });
        } else if entry_path.is_file()
            && entry_path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("d2s"))
        {
            let modified_ms = entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|dur| dur.as_millis() as u64)
                .unwrap_or(0);
            files.push(DirBrowseEntry {
                name,
                full_path: entry_path.to_string_lossy().into_owned(),
                is_dir: false,
                modified_ms,
            });
        }
    }

    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files.sort_by(|a, b| {
        b.modified_ms
            .cmp(&a.modified_ms)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    dirs.extend(files);
    Ok(BrowseDirectoryResult {
        dir: display_dir,
        parent_dir,
        default_dir,
        entries: dirs,
    })
}

/// Opens a native OS `.d2s` file picker dialog (Windows HTTP preview parity with Tauri).
pub fn pick_save_file_dialog(initial_dir: Option<&str>) -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        let init_dir = initial_dir
            .map(str::trim)
            .filter(|s| !s.is_empty() && Path::new(s).is_dir())
            .map(|s| s.replace('\'', "''"))
            .unwrap_or_default();
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Add-Type -AssemblyName System.Windows.Forms; \
             $owner = New-Object System.Windows.Forms.Form; \
             $owner.TopMost = $true; $owner.ShowInTaskbar = $false; \
             $owner.StartPosition = 'Manual'; $owner.Location = New-Object System.Drawing.Point(-32000, -32000); \
             $owner.Size = New-Object System.Drawing.Size(1, 1); $owner.Show(); $owner.Activate(); \
             $dlg = New-Object System.Windows.Forms.OpenFileDialog; \
             $dlg.Filter = 'D2R Save Files (*.d2s)|*.d2s|All Files (*.*)|*.*'; \
             $dlg.Title = 'Open Diablo II Resurrected Save (.d2s)'; \
             if ('{init_dir}' -ne '') {{ $dlg.InitialDirectory = '{init_dir}'; }}; \
             if ($dlg.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $dlg.FileName }}; \
             $owner.Close(); $owner.Dispose()"
        );
        run_windows_picker(&script)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = initial_dir;
        Err("Native file picker is only available on Windows in HTTP preview mode.".to_string())
    }
}

/// Opens a native OS `.d2s` Save As dialog (Windows HTTP preview parity with Tauri).
pub fn pick_save_as_dialog(
    initial_dir: Option<&str>,
    default_name: Option<&str>,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        let init_dir = initial_dir
            .map(str::trim)
            .filter(|s| !s.is_empty() && Path::new(s).is_dir())
            .map(|s| s.replace('\'', "''"))
            .unwrap_or_default();
        let def_name = default_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.replace('\'', "''"))
            .unwrap_or_else(|| "save.d2s".to_string());
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Add-Type -AssemblyName System.Windows.Forms; \
             $owner = New-Object System.Windows.Forms.Form; \
             $owner.TopMost = $true; $owner.ShowInTaskbar = $false; \
             $owner.StartPosition = 'Manual'; $owner.Location = New-Object System.Drawing.Point(-32000, -32000); \
             $owner.Size = New-Object System.Drawing.Size(1, 1); $owner.Show(); $owner.Activate(); \
             $dlg = New-Object System.Windows.Forms.SaveFileDialog; \
             $dlg.Filter = 'D2R Save Files (*.d2s)|*.d2s|All Files (*.*)|*.*'; \
             $dlg.DefaultExt = 'd2s'; \
             $dlg.AddExtension = $true; \
             $dlg.OverwritePrompt = $true; \
             $dlg.FileName = '{def_name}'; \
             $dlg.Title = 'Save Diablo II Resurrected Save As (.d2s)'; \
             if ('{init_dir}' -ne '') {{ $dlg.InitialDirectory = '{init_dir}'; }}; \
             if ($dlg.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $dlg.FileName }}; \
             $owner.Close(); $owner.Dispose()"
        );
        run_windows_picker(&script)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (initial_dir, default_name);
        Err("Native save dialog is only available on Windows in HTTP preview mode.".to_string())
    }
}

/// Opens a native OS folder picker dialog (Windows HTTP preview parity with Tauri).
pub fn pick_save_dir_dialog(initial_dir: Option<&str>) -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        let init_dir = initial_dir
            .map(str::trim)
            .filter(|s| !s.is_empty() && Path::new(s).is_dir())
            .map(|s| s.replace('\'', "''"))
            .unwrap_or_default();
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Add-Type -AssemblyName System.Windows.Forms; \
             $owner = New-Object System.Windows.Forms.Form; \
             $owner.TopMost = $true; $owner.ShowInTaskbar = $false; \
             $owner.StartPosition = 'Manual'; $owner.Location = New-Object System.Drawing.Point(-32000, -32000); \
             $owner.Size = New-Object System.Drawing.Size(1, 1); $owner.Show(); $owner.Activate(); \
             $dlg = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $dlg.Description = 'Select Diablo II Resurrected Save Folder'; \
             if ('{init_dir}' -ne '') {{ $dlg.SelectedPath = '{init_dir}'; }}; \
             if ($dlg.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $dlg.SelectedPath }}; \
             $owner.Close(); $owner.Dispose()"
        );
        run_windows_picker(&script)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = initial_dir;
        Err("Native folder picker is only available on Windows in HTTP preview mode.".to_string())
    }
}

#[cfg(target_os = "windows")]
fn run_windows_picker(script: &str) -> Result<Option<String>, String> {
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", script])
        .output()
        .map_err(|err| format!("Failed to launch Windows file dialog: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Windows file dialog failed: {}", stderr.trim()));
    }
    let selected = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if selected.is_empty() {
        Ok(None)
    } else {
        Ok(Some(selected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_save_dir_filters_d2s_and_loads_by_path() {
        let temp_dir = std::env::temp_dir().join(format!(
            "ortho_host_scan_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).expect("create temp dir");

        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
        let target_d2s = temp_dir.join("hero.d2s");
        fs::copy(&fixture, &target_d2s).expect("copy fixture");
        fs::write(temp_dir.join("notes.txt"), b"ignore me").expect("write txt");

        let entries = scan_save_dir(&temp_dir.to_string_lossy()).expect("scan_save_dir");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].file_name, "hero.d2s");

        let mut store = HostSessionStore::new();
        let env = store.load_save_path(&entries[0].full_path);
        assert!(env.ok, "load_save_path failed: {:?}", env.rejection);
        assert_eq!(
            env.session.as_ref().map(|s| s.fixture_label.as_str()),
            Some("hero.d2s")
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
