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
use crate::domain::item::Item;

/// Outcome of staging reconstructed external items into Temp Inventory (`9x4`).
pub struct StageTempBatchResult {
    pub envelope: SessionEnvelope,
    pub placed_count: usize,
    pub overflow_items: Vec<Item>,
}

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

    fn reject_current(&self, raw_code: &str, message: impl Into<String>) -> SessionEnvelope {
        rejection_envelope(
            self.session.as_ref().map(EditorSession::project),
            ActionRejection::new(super::RejectionCode::RejectionUnknown, raw_code, message),
        )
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
            Err(err) => self.reject_current("load_failed", err),
        }
    }

    pub fn load_save_hex(&mut self, hex_str: &str, label: impl Into<String>) -> SessionEnvelope {
        match hex::decode(hex_str.trim()) {
            Ok(bytes) => self.load_save_bytes(&bytes, label),
            Err(err) => self.reject_current("invalid_hex", format!("Invalid hex save payload: {err}")),
        }
    }

    pub fn load_fixture_path(&mut self, raw_path: &str) -> SessionEnvelope {
        let resolved = resolve_fixture_path(raw_path);
        self.load_path_inner(&resolved, raw_path)
    }

    pub fn load_save_path(&mut self, raw_path: &str) -> SessionEnvelope {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return self.reject_current("empty_path", "Save file path cannot be empty.");
        }
        let mut env = self.load_path_inner(Path::new(trimmed), trimmed);
        if env.ok {
            if let Some(sess) = self.session.as_mut() {
                sess.set_save_source_path(Some(trimmed.to_string()));
                env.session = Some(sess.project());
            }
        }
        env
    }

    pub fn load_shared_stash_path(&mut self, raw_path: &str) -> SessionEnvelope {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return self.reject_current("empty_path", "Shared stash file path cannot be empty.");
        }
        let resolved = Path::new(trimmed);
        let bytes = match fs::read(resolved) {
            Ok(b) => b,
            Err(err) => {
                return self.reject_current(
                    "io_error",
                    format!("Failed to read `{}`: {err}", resolved.display()),
                );
            }
        };
        let label = resolved
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(trimmed)
            .to_string();
        match self.session.as_mut() {
            Some(sess) => match sess.load_shared_stash_bytes(&bytes, label, Some(trimmed.to_string())) {
                Ok(()) => SessionEnvelope {
                    ok: true,
                    session: Some(sess.project()),
                    rejection: None,
                },
                Err(err) => self.reject_current("shared_stash_load_failed", err),
            },
            None => no_session_envelope(),
        }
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
            Err(err) => self.reject_current(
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

    pub fn stage_items_into_temp_inventory(&mut self, items: Vec<Item>) -> StageTempBatchResult {
        let Some(sess) = &mut self.session else {
            return StageTempBatchResult {
                envelope: no_session_envelope(),
                placed_count: 0,
                overflow_items: items,
            };
        };

        let mut placed_count = 0usize;
        let mut overflow_items = Vec::new();
        for item in items {
            match sess.stage_item_into_temp_inventory(item.clone()) {
                Ok(()) => placed_count += 1,
                Err(_) => overflow_items.push(item),
            }
        }

        StageTempBatchResult {
            envelope: SessionEnvelope {
                ok: true,
                session: Some(sess.project()),
                rejection: None,
            },
            placed_count,
            overflow_items,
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
        let envelope = match req {
            HostRequest::GetSession => self.get_session(),
            HostRequest::LoadFixturePath { path } => self.load_fixture_path(&path),
            HostRequest::LoadSavePath { path } => self.load_save_path(&path),
            HostRequest::LoadSaveHex { label, hex } => self.load_save_hex(&hex, label),
            HostRequest::DispatchIntent { intent } => self.dispatch_intent(intent),
            HostRequest::SeedTempItem { card } => self.seed_temp_item(card),
            HostRequest::ExportSaveHex => {
                let snapshot = self.get_session();
                match self.export_save_hex() {
                    Ok((hex, len)) => {
                        return HostResponse {
                            export_hex: Some(hex),
                            export_byte_len: Some(len),
                            ..response_from_envelope(snapshot)
                        };
                    }
                    Err(rejection) => rejection_envelope(snapshot.session, rejection),
                }
            }
        };
        response_from_envelope(envelope)
    }

    pub fn handle_json_line(&mut self, line: &str) -> HostResponse {
        match serde_json::from_str::<HostRequest>(line) {
            Ok(req) => self.handle_request(req),
            Err(err) => response_from_envelope(self.reject_current(
                "invalid_host_request",
                format!("Invalid HostRequest JSON: {err}"),
            )),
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
    rejection_envelope(
        None,
        ActionRejection::new(
            super::RejectionCode::RejectionUnknown,
            "no_session_loaded",
            "No save session is currently loaded",
        ),
    )
}

fn rejection_envelope(
    session: Option<super::SessionView>,
    rejection: ActionRejection,
) -> SessionEnvelope {
    SessionEnvelope {
        ok: false,
        session,
        rejection: Some(rejection),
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

fn is_file_with_ext(path: &Path, expected_ext: &str) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case(expected_ext))
}

fn is_save_file(path: &Path) -> bool {
    is_file_with_ext(path, "d2s")
}

/// Result of probing the active save folder for the standard Softcore/Hardcore `.d2i` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedStashProbeResult {
    pub save_dir: Option<String>,
    pub is_hardcore: bool,
    pub expected_filename: String,
    pub expected_path: Option<String>,
    pub exists: bool,
}

/// Probes the active save directory (or default D2R save dir) for the standard `.d2i` file.
pub fn probe_standard_shared_stash(
    save_path: Option<&str>,
    is_hardcore: bool,
) -> SharedStashProbeResult {
    let expected_filename = super::standard_shared_stash_filename(is_hardcore).to_string();
    let dir_path: Option<PathBuf> = save_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|p| Path::new(p).parent().map(Path::to_path_buf))
        .filter(|p| p.is_dir())
        .or_else(|| default_d2r_save_dir().map(PathBuf::from).filter(|p| p.is_dir()));

    match dir_path {
        Some(dir) => {
            let candidate = dir.join(&expected_filename);
            let exists = candidate.is_file();
            SharedStashProbeResult {
                save_dir: Some(dir.to_string_lossy().into_owned()),
                is_hardcore,
                expected_filename,
                expected_path: Some(candidate.to_string_lossy().into_owned()),
                exists,
            }
        }
        None => SharedStashProbeResult {
            save_dir: None,
            is_hardcore,
            expected_filename,
            expected_path: None,
            exists: false,
        },
    }
}

fn modified_ms(entry: &fs::DirEntry) -> u64 {
    entry
        .metadata()
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|dur| dur.as_millis() as u64)
        .unwrap_or(0)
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
        if !is_save_file(&entry_path) {
            continue;
        }
        let Some(file_name) = entry_path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        let modified_ms = modified_ms(&entry);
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
/// Lists subdirectories and `.d2s` save files inside a folder for local file browsing.
pub fn browse_directory(dir: Option<&str>) -> Result<BrowseDirectoryResult, String> {
    browse_directory_with_ext(dir, Some("d2s"))
}

/// Lists subdirectories and files matching `extension` (default `"d2s"`) inside a folder.
pub fn browse_directory_with_ext(
    dir: Option<&str>,
    extension: Option<&str>,
) -> Result<BrowseDirectoryResult, String> {
    let target_ext = extension
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("d2s");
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
        } else if is_file_with_ext(&entry_path, target_ext) {
            let modified_ms = modified_ms(&entry);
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

/// Opens a native OS `.d2i` shared stash file picker dialog.
pub fn pick_shared_stash_file_dialog(initial_dir: Option<&str>) -> Result<Option<String>, String> {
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
             $dlg.Filter = 'D2R Shared Stash (*.d2i)|*.d2i|All Files (*.*)|*.*'; \
             $dlg.Title = 'Open Diablo II Resurrected Shared Stash (.d2i)'; \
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
    use d2r_macros::settled_contract_test;

    #[settled_contract_test]
    fn host_response_preserves_rejection_details() {
        let rejection = ActionRejection::new(
            crate::projection::RejectionCode::RejectionUnknown,
            "invalid_value",
            "Invalid value",
        )
        .with_target("item:3")
        .with_recovery(crate::projection::SuggestedRecovery::SuggestAdjustValue);
        let response = response_from_envelope(rejection_envelope(None, rejection.clone()));
        assert!(!response.ok);
        assert_eq!(response.error, Some(rejection));
        assert_eq!(response.error, response.envelope.rejection);
        assert_eq!((response.export_hex, response.export_byte_len), (None, None));
    }

    #[settled_contract_test]
    fn host_response_seeds_temp_item_only_in_loaded_session() {
        let mut store = HostSessionStore::new();
        let bytes = include_bytes!("../../tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
        let view = store.load_save_bytes(bytes, "hero").session.unwrap();
        let card = view.items[0].clone();
        let request = HostRequest::SeedTempItem { card: card.clone() };
        let rejected = HostSessionStore::new().handle_request(request.clone());
        assert!(!rejected.ok);
        assert_eq!(rejected.error, rejected.envelope.rejection);
        assert_eq!(rejected.error.unwrap().raw_code, "no_session_loaded");

        let response = store.handle_request(request);
        assert!(response.ok && response.error.is_none());
        assert_eq!(response.envelope.session.unwrap().temp_items, vec![card]);
        assert_eq!((response.export_hex, response.export_byte_len), (None, None));
    }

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

    #[test]
    fn stage_items_into_temp_inventory_overflows_when_full() {
        let mut no_sess = HostSessionStore::new();
        let bytes = include_bytes!("../../tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
        let mut store = HostSessionStore::new();
        let _ = store.load_save_bytes(bytes, "hero");
        let sample_item = store
            .session
            .as_ref()
            .unwrap()
            .player_items_with_container[0]
            .0
            .clone();

        let no_sess_res = no_sess.stage_items_into_temp_inventory(vec![sample_item.clone()]);
        assert!(!no_sess_res.envelope.ok);
        assert_eq!(no_sess_res.placed_count, 0);
        assert_eq!(no_sess_res.overflow_items.len(), 1);

        // Temp Inventory is 9x4 = 36 cells; stage 40 1x1-sized items to verify overflow handling.
        let mut one_by_one = sample_item;
        one_by_one.code = "rin ".to_string();
        let batch: Vec<Item> = (0..40).map(|_| one_by_one.clone()).collect();
        let res = store.stage_items_into_temp_inventory(batch);
        assert!(res.envelope.ok);
        assert_eq!(res.placed_count + res.overflow_items.len(), 40);
        assert!(res.placed_count > 0);
        assert!(!res.overflow_items.is_empty());
        let view = res.envelope.session.unwrap();
        let temp_count = view
            .items
            .iter()
            .filter(|c| c.container == super::super::ContainerKind::TempInventory)
            .count();
        assert_eq!(temp_count, res.placed_count);
    }
}
