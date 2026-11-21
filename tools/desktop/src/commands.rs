use crate::diagram::{
    webview_png,
    worker::{Cancel, Supervisor},
};
use crate::files::{self, Grants, Purpose};
use crate::session;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tauri::State;
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

#[tauri::command]
pub async fn engine_message(
    id: String,
    message: Value,
    supervisor: State<'_, Arc<Supervisor>>,
) -> Result<Value, String> {
    let worker = Arc::clone(&supervisor);
    tauri::async_runtime::spawn_blocking(move || worker.exchange(id, message))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn stop_worker(id: String, supervisor: State<'_, Arc<Supervisor>>) -> Result<(), String> {
    let worker = Arc::clone(&supervisor);
    tauri::async_runtime::spawn_blocking(move || worker.stop(&id))
        .await
        .map_err(|e| e.to_string())
}

const DIAGRAM_FILTER: (&str, &[&str]) = ("Mermaid", &["mmd", "mermaid"]);

/// What a save dialog chooses a destination for.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    Diagram,
    Svg,
    Png,
}
impl Destination {
    fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Destination::Diagram => DIAGRAM_FILTER,
            Destination::Svg => ("SVG", &["svg"]),
            Destination::Png => ("PNG", &["png"]),
        }
    }
    fn purpose(self) -> Purpose {
        match self {
            Destination::Diagram => Purpose::Diagram,
            Destination::Svg | Destination::Png => Purpose::Export,
        }
    }
}

fn dialog(
    window: &tauri::WebviewWindow,
    (name, extensions): (&str, &[&str]),
) -> FileDialogBuilder<tauri::Wry> {
    window
        .dialog()
        .file()
        .set_parent(window)
        .add_filter(name, extensions)
}

/// Runs a blocking file dialog off the async runtime; `None` when cancelled.
async fn chosen(
    builder: FileDialogBuilder<tauri::Wry>,
    show: fn(FileDialogBuilder<tauri::Wry>) -> Option<tauri_plugin_dialog::FilePath>,
) -> Result<Option<PathBuf>, String> {
    let chosen = tauri::async_runtime::spawn_blocking(move || show(builder))
        .await
        .map_err(|e| e.to_string())?;
    chosen
        .map(|path| path.into_path().map_err(|e| e.to_string()))
        .transpose()
}

/// Shows the open dialog; the chosen diagram may be read and written.
#[tauri::command]
pub async fn choose_diagram(
    window: tauri::WebviewWindow,
    grants: State<'_, Grants>,
) -> Result<Option<PathBuf>, String> {
    let path = chosen(dialog(&window, DIAGRAM_FILTER), |d| d.blocking_pick_file()).await?;
    if let Some(path) = &path {
        grants.grant(path.clone(), Purpose::Diagram);
    }
    Ok(path)
}

/// Shows the save dialog, starting at `suggested` (a file name, or a path
/// whose folder it opens); the chosen path is granted for `destination`.
#[tauri::command]
pub async fn choose_destination(
    suggested: PathBuf,
    destination: Destination,
    window: tauri::WebviewWindow,
    grants: State<'_, Grants>,
) -> Result<Option<PathBuf>, String> {
    let mut builder = dialog(&window, destination.filter());
    if let Some(folder) = suggested.parent().filter(|p| !p.as_os_str().is_empty()) {
        builder = builder.set_directory(folder);
    }
    if let Some(name) = suggested.file_name() {
        builder = builder.set_file_name(name.to_string_lossy());
    }
    let path = chosen(builder, |d| d.blocking_save_file()).await?;
    if let Some(path) = &path {
        grants.grant(path.clone(), destination.purpose());
    }
    Ok(path)
}

/// The cancel token of each export, by the frontend's export id (random, so
/// unique across page reloads). The frontend cancels only an export it has
/// sent; that cancel may still overtake the export, so it leaves a token.
#[derive(Default)]
pub struct Exports(Mutex<HashMap<String, Cancel>>);
impl Exports {
    fn token(&self, id: &str) -> Cancel {
        self.lock().entry(id.to_owned()).or_default().clone()
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Cancel>> {
        // The map holds no invariant a panic elsewhere could break.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Writes export `id` (an SVG, or its PNG capture) to a destination the save
/// dialog chose for it.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri passes each argument by name.
pub async fn export(
    id: String,
    svg: String,
    png: bool,
    fill: String,
    path: PathBuf,
    app: tauri::AppHandle,
    exports: State<'_, Exports>,
    grants: State<'_, Grants>,
) -> Result<(), String> {
    grants.take(&path, Purpose::Export)?;
    let cancel = exports.token(&id);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let bytes = if png {
            webview_png::render(
                &app,
                svg,
                fill,
                cancel.clone(),
                Instant::now() + Duration::from_secs(60),
            )?
        } else {
            svg.into_bytes()
        };
        if cancel.is_cancelled() {
            return Err("Export cancelled".into());
        }
        files::write_atomically(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))
    })
    .await
    .map_err(|e| e.to_string());
    exports.lock().remove(&id);
    result?
}
#[tauri::command]
pub fn cancel_export(id: String, exports: State<'_, Exports>) {
    exports.token(&id).cancel();
}

/// Reads a diagram file; line endings are normalized to `\n`.
#[tauri::command]
pub fn read_file(path: PathBuf, grants: State<'_, Grants>) -> Result<String, String> {
    grants.check(&path, Purpose::Diagram)?;
    std::fs::read_to_string(&path)
        .map(|text| session::normalize_newlines(&text))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[tauri::command]
pub fn write_file(
    path: PathBuf,
    contents: String,
    grants: State<'_, Grants>,
) -> Result<(), String> {
    grants.check(&path, Purpose::Diagram)?;
    files::write_atomically(&path, contents.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(Debug, Serialize)]
pub struct LoadedSession {
    pub session: session::Session,
    /// Set when the previous session could not be read.
    pub notice: Option<String>,
}

/// Restores the session; its diagram (one a dialog chose in an earlier
/// session: `save_session` keeps no other) may be read and written again.
#[tauri::command]
pub fn load_session(app: tauri::AppHandle, grants: State<'_, Grants>) -> LoadedSession {
    let (session, notice) = session::session_path(&app)
        .map(|path| session::load(&path))
        .unwrap_or_default();
    if let Some(path) = &session.path {
        grants.grant(path.clone(), Purpose::Diagram);
    }
    LoadedSession { session, notice }
}

#[tauri::command]
pub fn save_session(
    session: session::Session,
    app: tauri::AppHandle,
    grants: State<'_, Grants>,
) -> Result<(), String> {
    if let Some(path) = &session.path {
        grants.check(path, Purpose::Diagram)?;
    }
    match session::session_path(&app) {
        Some(path) => session::save(&path, &session),
        None => Err("No configuration directory is available".into()),
    }
}
