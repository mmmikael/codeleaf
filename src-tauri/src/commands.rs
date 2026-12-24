//! Commands the web UI can call.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::documents::{self, Document, Documents, SaveOutcome};
use crate::settings::{self, Settings};
use crate::{closing, menu, platform, watcher};

/// The file this window was created for, if any. Asked once by each new window.
#[tauri::command]
pub fn take_pending_open(window: WebviewWindow, docs: State<Documents>) -> Option<PathBuf> {
    docs.take_pending(window.label())
}

/// Called by the page once its first render is done, to avoid a blank flash.
#[tauri::command]
pub fn show_window(window: WebviewWindow) {
    let _ = window.show();
}

/// Where macOS put the title bar and window buttons (see platform.rs).
/// Sync on purpose: Tauri runs sync commands on the main thread, which AppKit needs.
#[tauri::command]
pub fn window_chrome(window: WebviewWindow) -> Option<platform::WindowChrome> {
    platform::window_chrome(&window)
}

/// The window now edits a new file, so opening another must not replace it.
#[tauri::command]
pub fn start_untitled(app: AppHandle, window: WebviewWindow, docs: State<Documents>) {
    docs.start_untitled(window.label());
    menu::refresh(&app);
}

/// Loads a file into the calling window and starts watching it.
#[tauri::command]
pub fn open_document(
    app: AppHandle,
    window: WebviewWindow,
    docs: State<Documents>,
    path: PathBuf,
) -> Result<Document, String> {
    let result = dunce::canonicalize(&path)
        .map_err(|e| {
            settings::remove_recent(&app, &path);
            format!("Couldn’t open “{}”: {e}", path.display())
        })
        .and_then(|path| docs.load(window.label(), &path));
    if result.is_err() {
        // Leave the window empty, so it can be used for another file.
        docs.release(window.label());
    }
    let doc = result?;
    attach(&app, &window, &doc.path);
    Ok(doc)
}

/// Re-reads the calling window's file.
#[tauri::command]
pub fn reload_document(window: WebviewWindow, docs: State<Documents>) -> Result<Document, String> {
    let path = docs
        .path_for(window.label())
        .ok_or_else(|| "This file hasn’t been saved yet.".to_string())?;
    docs.load(window.label(), &path)
}

/// Writes the window's file. Unless `force` is set, refuses when another
/// program changed the file since it was last read or written here.
#[tauri::command]
pub fn save_document(
    window: WebviewWindow,
    docs: State<Documents>,
    content: String,
    force: bool,
) -> Result<SaveOutcome, String> {
    docs.save(window.label(), &content, force)
}

/// Asks where to save, then writes the file and makes it the window's document.
/// Returns nothing if cancelled.
#[tauri::command]
pub async fn save_document_as(
    app: AppHandle,
    window: WebviewWindow,
    docs: State<'_, Documents>,
    content: String,
    suggested_name: String,
) -> Result<Option<Document>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_file_name(suggested_name);
    if let Some(dir) = docs
        .path_for(window.label())
        .as_deref()
        .and_then(Path::parent)
    {
        dialog = dialog.set_directory(dir);
    }
    let Some(path) = dialog.blocking_save_file().and_then(|f| f.into_path().ok()) else {
        return Ok(None);
    };
    let doc = docs.save_as(window.label(), &path, &content)?;
    attach(&app, &window, &doc.path);
    Ok(Some(doc))
}

/// Everything that follows from a window showing the file at `path`.
fn attach(app: &AppHandle, window: &WebviewWindow, path: &Path) {
    if let Err(err) = watcher::watch(app, window.label(), path) {
        eprintln!("[codeleaf] couldn’t watch {}: {err}", path.display());
    }
    let _ = window.set_title(&documents::file_name(path));
    settings::add_recent(app, path);
    menu::refresh(app);
}

/// Mirrors the page's unsaved state, for closing and the dot in the close button.
#[tauri::command]
pub fn set_dirty(window: WebviewWindow, docs: State<Documents>, dirty: bool) {
    docs.set_dirty(window.label(), dirty);
    platform::set_document_edited(&window, dirty);
}

/// The page's answer after it was asked to save before closing.
#[tauri::command]
pub fn finish_close(app: AppHandle, window: WebviewWindow, close: bool) {
    closing::finish(&app, window.label(), close);
}

/// Opens files in their own windows. The calling window is reused if it's empty.
#[tauri::command]
pub fn open_paths(app: AppHandle, window: WebviewWindow, paths: Vec<PathBuf>) {
    documents::open_paths(&app, paths, Some(window.label()));
}

#[tauri::command]
pub fn show_open_dialog(app: AppHandle, window: WebviewWindow) {
    documents::show_open_dialog(&app, Some(window.label().to_string()));
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Settings {
    settings::current(&app)
}

#[tauri::command]
pub fn set_settings(app: AppHandle, settings: Settings) {
    settings::update(&app, settings);
}

#[tauri::command]
pub fn get_recent(app: AppHandle) -> Vec<PathBuf> {
    settings::recent(&app)
}

#[tauri::command]
pub fn remove_recent(app: AppHandle, path: PathBuf) {
    settings::remove_recent(&app, &path);
}

#[tauri::command]
pub fn clear_recent(app: AppHandle) {
    settings::clear_recent(&app);
}
