//! Tells windows when their file is changed by another program.
//!
//! We watch the document's *folder* rather than the file itself: many editors
//! save by writing a temporary file and renaming it over the original, which
//! would silently end a watch on the old file.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use tauri::{AppHandle, Emitter, Manager};

use crate::documents::Documents;

const DEBOUNCE: Duration = Duration::from_millis(120);

#[derive(Default)]
pub struct Watchers(Mutex<HashMap<String, Debouncer<RecommendedWatcher, RecommendedCache>>>);

/// Starts watching `path` for the window `label`, replacing any previous watch.
pub fn watch(app: &AppHandle, label: &str, path: &Path) -> notify::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| notify::Error::generic("document has no parent folder"))?;
    let target = path.to_path_buf();
    let handler_app = app.clone();
    let handler_label = label.to_string();

    let mut debouncer = new_debouncer(DEBOUNCE, None, move |result: DebounceEventResult| {
        let Ok(events) = result else { return };
        // Only this folder is watched, so the name is enough. Comparing full
        // paths would trip over `/var` vs `/private/var` style aliases.
        let touches_target = events.iter().any(|event| {
            event
                .paths
                .iter()
                .any(|p| p.file_name() == target.file_name())
        });
        if !touches_target {
            return;
        }
        if !target.is_file() {
            let _ = handler_app.emit_to(&handler_label, "doc:missing", ());
        } else if handler_app
            .state::<Documents>()
            .changed_on_disk(&handler_label)
        {
            let _ = handler_app.emit_to(&handler_label, "doc:changed", ());
        } else {
            // Our own save, or a deleted file that came back unchanged.
            let _ = handler_app.emit_to(&handler_label, "doc:present", ());
        }
    })?;
    debouncer.watch(dir, RecursiveMode::NonRecursive)?;

    // Drop a replaced watcher outside the lock: dropping waits for its thread.
    let previous = app
        .state::<Watchers>()
        .0
        .lock()
        .unwrap()
        .insert(label.to_string(), debouncer);
    drop(previous);
    Ok(())
}

pub fn unwatch(app: &AppHandle, label: &str) {
    let previous = app.state::<Watchers>().0.lock().unwrap().remove(label);
    drop(previous);
}
