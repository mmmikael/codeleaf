//! User settings and the recent-files list, persisted with the store plugin.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "settings.json";
const MAX_RECENT: usize = 15;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub zoom: f64,
    pub wrap: bool,
    pub format_on_save: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            wrap: false,
            format_on_save: false,
        }
    }
}

impl Settings {
    fn sanitized(mut self) -> Self {
        if !self.zoom.is_finite() {
            self.zoom = 1.0;
        }
        self.zoom = self.zoom.clamp(0.5, 3.0);
        self
    }
}

#[derive(Default)]
pub struct AppState {
    settings: Mutex<Settings>,
    recent: Mutex<Vec<PathBuf>>,
}

pub fn load(app: &AppHandle) {
    let Ok(store) = app.store(STORE_FILE) else {
        return;
    };
    let state = app.state::<AppState>();
    if let Some(value) = store.get("settings")
        && let Ok(settings) = serde_json::from_value::<Settings>(value)
    {
        *state.settings.lock().unwrap() = settings.sanitized();
    }
    if let Some(value) = store.get("recent")
        && let Ok(recent) = serde_json::from_value::<Vec<PathBuf>>(value)
    {
        *state.recent.lock().unwrap() = recent;
    }
}

pub fn current(app: &AppHandle) -> Settings {
    app.state::<AppState>().settings.lock().unwrap().clone()
}

pub fn update(app: &AppHandle, settings: Settings) {
    let settings = settings.sanitized();
    *app.state::<AppState>().settings.lock().unwrap() = settings.clone();
    if let Ok(store) = app.store(STORE_FILE) {
        store.set(
            "settings",
            serde_json::to_value(&settings).unwrap_or_default(),
        );
    }
    crate::menu::sync_checks(app, &settings);
    let _ = app.emit("settings:changed", &settings);
}

pub fn recent(app: &AppHandle) -> Vec<PathBuf> {
    app.state::<AppState>().recent.lock().unwrap().clone()
}

pub fn add_recent(app: &AppHandle, path: &Path) {
    {
        let state = app.state::<AppState>();
        let mut recent = state.recent.lock().unwrap();
        recent.retain(|p| p != path);
        recent.insert(0, path.to_path_buf());
        recent.truncate(MAX_RECENT);
    }
    save_recent(app);
    crate::platform::note_recent_document(app, path);
}

pub fn remove_recent(app: &AppHandle, path: &Path) {
    app.state::<AppState>()
        .recent
        .lock()
        .unwrap()
        .retain(|p| p != path);
    save_recent(app);
}

pub fn clear_recent(app: &AppHandle) {
    app.state::<AppState>().recent.lock().unwrap().clear();
    save_recent(app);
    crate::platform::clear_recent_documents(app);
}

fn save_recent(app: &AppHandle) {
    if let Ok(store) = app.store(STORE_FILE) {
        store.set(
            "recent",
            serde_json::to_value(recent(app)).unwrap_or_default(),
        );
    }
    crate::menu::rebuild_recent(app);
    let _ = app.emit("recent:changed", ());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_fall_back_and_zoom_is_clamped() {
        let s: Settings = serde_json::from_str(r#"{"zoom":42}"#).unwrap();
        let s = s.sanitized();
        assert_eq!(s.zoom, 3.0);
        assert!(!s.format_on_save);
    }
}
