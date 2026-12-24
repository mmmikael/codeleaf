//! Document windows: which window edits which file, and reading and writing them.
//!
//! Every document gets its own window (label `doc-N`). macOS groups them into
//! native tabs according to the user's "Prefer tabs" setting because they share
//! a tabbing identifier.

use std::collections::HashMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

use crate::settings;

const DOC_PREFIX: &str = "doc-";
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const BOM: &str = "\u{feff}";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub path: PathBuf,
    pub name: String,
    pub dir: PathBuf,
    pub content: String,
    /// True when the file wasn't valid UTF-8 and some bytes were replaced.
    /// Saving would destroy them, so the page opens these read-only.
    pub lossy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SaveOutcome {
    Saved,
    /// Another program changed the file; nothing was written.
    Conflict,
}

#[derive(Default)]
pub struct Documents(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    windows: HashMap<String, DocWindow>,
    next_id: u32,
}

#[derive(Default)]
struct DocWindow {
    path: Option<PathBuf>,
    /// File to load once the web view has started.
    pending: Option<PathBuf>,
    /// Editing a new file that has no path yet.
    untitled: bool,
    dirty: bool,
    lossy: bool,
    /// The file started with a byte order mark, which is kept when saving.
    bom: bool,
    /// Hash of the file as last read or written here.
    disk: Option<u64>,
}

impl Documents {
    fn window<T>(&self, label: &str, f: impl FnOnce(&mut DocWindow) -> T) -> Option<T> {
        self.0.lock().unwrap().windows.get_mut(label).map(f)
    }

    pub fn path_for(&self, label: &str) -> Option<PathBuf> {
        self.window(label, |w| w.path.clone()).flatten()
    }

    pub fn label_for(&self, path: &Path) -> Option<String> {
        let inner = self.0.lock().unwrap();
        // Prefer the oldest window when several show the same file.
        inner
            .windows
            .iter()
            .filter(|(_, w)| w.path.as_deref() == Some(path))
            .map(|(l, _)| l.clone())
            .min_by_key(|l| window_number(l))
    }

    pub fn name(&self, label: &str) -> String {
        self.path_for(label)
            .map_or_else(|| "Untitled".into(), |p| file_name(&p))
    }

    /// Whether the window has an editor, rather than the welcome page.
    pub fn is_editing(&self, label: &str) -> bool {
        self.window(label, |w| w.path.is_some() || w.untitled)
            .unwrap_or(false)
    }

    pub fn is_dirty(&self, label: &str) -> bool {
        self.window(label, |w| w.dirty).unwrap_or(false)
    }

    pub fn set_dirty(&self, label: &str, dirty: bool) {
        self.window(label, |w| w.dirty = dirty);
    }

    pub fn dirty_windows(&self) -> Vec<String> {
        let inner = self.0.lock().unwrap();
        let mut labels: Vec<_> = inner
            .windows
            .iter()
            .filter(|(_, w)| w.dirty)
            .map(|(l, _)| l.clone())
            .collect();
        labels.sort_by_key(|l| window_number(l));
        labels
    }

    pub fn start_untitled(&self, label: &str) {
        self.window(label, |w| w.untitled = true);
    }

    pub fn remove(&self, label: &str) {
        self.0.lock().unwrap().windows.remove(label);
    }

    /// Makes the window empty again after its file couldn't be opened.
    pub fn release(&self, label: &str) {
        self.window(label, |w| *w = DocWindow::default());
    }

    /// Assigns `path` to an existing window that will load it via `take_pending`.
    fn claim(&self, label: &str, path: PathBuf) {
        self.window(label, |w| {
            w.path = Some(path.clone());
            w.pending = Some(path);
        });
    }

    pub fn take_pending(&self, label: &str) -> Option<PathBuf> {
        self.window(label, |w| w.pending.take()).flatten()
    }

    fn reserve_window(&self, path: Option<PathBuf>, untitled: bool) -> String {
        let mut inner = self.0.lock().unwrap();
        inner.next_id += 1;
        let label = format!("{DOC_PREFIX}{}", inner.next_id);
        inner.windows.insert(
            label.clone(),
            DocWindow {
                path: path.clone(),
                pending: path,
                untitled,
                ..Default::default()
            },
        );
        label
    }

    /// Reads a file and makes it the window's document.
    pub fn load(&self, label: &str, path: &Path) -> Result<Document, String> {
        let bytes = read_bytes(path)?;
        let disk = hash(&bytes);
        let (doc, bom) = decode(path, bytes);
        self.window(label, |w| {
            w.path = Some(path.to_path_buf());
            w.untitled = false;
            w.lossy = doc.lossy;
            w.bom = bom;
            w.disk = Some(disk);
        });
        Ok(doc)
    }

    /// True when the file no longer matches what was last read or written here.
    pub fn changed_on_disk(&self, label: &str) -> bool {
        // Holding the lock while reading keeps this from seeing one of our own
        // saves before `save` has noted its hash.
        self.window(label, |w| {
            w.path
                .as_deref()
                .and_then(|p| fs::read(p).ok())
                .is_some_and(|bytes| Some(hash(&bytes)) != w.disk)
        })
        .unwrap_or(false)
    }

    pub fn save(&self, label: &str, content: &str, force: bool) -> Result<SaveOutcome, String> {
        self.window(label, |w| {
            let path = w.path.clone().ok_or("This file hasn’t been saved yet.")?;
            if w.lossy {
                return Err("This file isn’t valid UTF-8, so saving would damage it.".into());
            }
            if !force {
                match fs::read(&path) {
                    Ok(bytes) if Some(hash(&bytes)) != w.disk => return Ok(SaveOutcome::Conflict),
                    Ok(_) => {}
                    // Deleted meanwhile: saving brings it back.
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(e) => return Err(save_error(&path, &e)),
                }
            }
            w.disk = Some(write(&path, content, w.bom)?);
            Ok(SaveOutcome::Saved)
        })
        .unwrap_or_else(|| Err("The window is gone.".into()))
    }

    pub fn save_as(&self, label: &str, path: &Path, content: &str) -> Result<Document, String> {
        self.window(label, |w| {
            if w.lossy {
                return Err("This file isn’t valid UTF-8, so saving would damage it.".into());
            }
            let disk = write(path, content, w.bom)?;
            let path = dunce::canonicalize(path).map_err(|e| save_error(path, &e))?;
            w.path = Some(path.clone());
            w.untitled = false;
            w.disk = Some(disk);
            Ok(document(&path, content.to_string(), false))
        })
        .unwrap_or_else(|| Err("The window is gone.".into()))
    }
}

fn hash(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn save_error(path: &Path, error: &std::io::Error) -> String {
    format!("Couldn’t save “{}”: {error}", file_name(path))
}

/// Writes in place rather than through a temporary file, which would lose the
/// file's permissions, tags, hard links and other metadata.
fn write(path: &Path, content: &str, bom: bool) -> Result<u64, String> {
    let mut bytes = Vec::with_capacity(content.len() + BOM.len());
    if bom {
        bytes.extend_from_slice(BOM.as_bytes());
    }
    bytes.extend_from_slice(content.as_bytes());
    fs::write(path, &bytes).map_err(|e| save_error(path, &e))?;
    Ok(hash(&bytes))
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let name = file_name(path);
    let meta = fs::metadata(path).map_err(|e| format!("Couldn’t open “{name}”: {e}"))?;
    if !meta.is_file() {
        return Err(format!("“{name}” is not a file."));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!(
            "“{name}” is too large to edit ({} MB).",
            meta.len() / 1024 / 1024
        ));
    }
    let bytes = fs::read(path).map_err(|e| format!("Couldn’t read “{name}”: {e}"))?;
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Err(format!("“{name}” isn’t a text file."));
    }
    Ok(bytes)
}

/// The document, and whether it started with a byte order mark.
fn decode(path: &Path, bytes: Vec<u8>) -> (Document, bool) {
    let (mut content, lossy) = match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(err) => (String::from_utf8_lossy(err.as_bytes()).into_owned(), true),
    };
    let bom = content.starts_with(BOM);
    if bom {
        content.drain(..BOM.len());
    }
    (document(path, content, lossy), bom)
}

fn document(path: &Path, content: String, lossy: bool) -> Document {
    Document {
        path: path.to_path_buf(),
        name: file_name(path),
        dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
        content,
        lossy,
    }
}

fn window_number(label: &str) -> u32 {
    label
        .strip_prefix(DOC_PREFIX)
        .and_then(|n| n.parse().ok())
        .unwrap_or(u32::MAX)
}

/// Opens files coming from Finder, the Dock, the Open dialog, drag and drop or
/// the command line. A file that is already open just brings its window forward.
/// `prefer` names a window that may be reused if it has no document yet.
pub fn open_paths(app: &AppHandle, paths: Vec<PathBuf>, prefer: Option<&str>) {
    let docs = app.state::<Documents>();
    for path in paths {
        let Ok(path) = dunce::canonicalize(&path) else {
            settings::remove_recent(app, &path);
            continue;
        };
        if !path.is_file() {
            continue;
        }
        if let Some(label) = docs.label_for(&path)
            && let Some(window) = app.get_webview_window(&label)
        {
            focus(&window);
            continue;
        }
        if let Some(window) = empty_window(app, prefer) {
            // Claim the window now so the next path in this batch doesn't reuse it.
            // The page may still be starting up and not listening yet, so leave the
            // file as pending too; the page takes it on start or on `doc:open`.
            docs.claim(window.label(), path);
            let _ = app.emit_to(window.label(), "doc:open", ());
            focus(&window);
            continue;
        }
        if let Err(err) = create_window(app, Some(path), false) {
            eprintln!("[codeleaf] couldn’t create window: {err}");
        }
    }
}

/// File ▸ New: uses the welcome window if that's in front, else a new window.
pub fn new_file(app: &AppHandle) {
    let docs = app.state::<Documents>();
    if let Some(window) = focused_window(app)
        && !docs.is_editing(window.label())
    {
        let _ = app.emit_to(window.label(), "menu:action", "new-here");
        return;
    }
    if let Err(err) = create_window(app, None, true) {
        eprintln!("[codeleaf] couldn’t create window: {err}");
    }
}

/// A window that has no document yet (e.g. the welcome window).
fn empty_window(app: &AppHandle, prefer: Option<&str>) -> Option<WebviewWindow> {
    let docs = app.state::<Documents>();
    if let Some(window) = prefer.and_then(|l| app.get_webview_window(l))
        && !docs.is_editing(window.label())
    {
        return Some(window);
    }
    app.webview_windows()
        .into_values()
        .filter(|w| !docs.is_editing(w.label()))
        .min_by_key(|w| window_number(w.label()))
}

pub fn has_doc_windows(app: &AppHandle) -> bool {
    !app.webview_windows().is_empty()
}

pub fn focused_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.webview_windows()
        .into_values()
        .find(|w| w.is_focused().unwrap_or(false))
}

pub fn focus(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn create_window(
    app: &AppHandle,
    path: Option<PathBuf>,
    untitled: bool,
) -> tauri::Result<WebviewWindow> {
    let docs = app.state::<Documents>();
    let label = docs.reserve_window(path, untitled);
    let anchor = focused_window(app).and_then(|w| w.outer_position().ok());
    let page = if untitled {
        "index.html?new"
    } else {
        "index.html"
    };

    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(page.into()))
        .title(docs.name(&label))
        .inner_size(860.0, 760.0)
        .min_inner_size(420.0, 320.0)
        .on_navigation(is_app_url)
        // Shown by the page once it has rendered, to avoid a blank flash.
        .visible(false);
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .tabbing_identifier("com.mmmikael.codeleaf.document");
    let window = match builder.build() {
        Ok(window) => window,
        Err(err) => {
            docs.remove(&label);
            return Err(err);
        }
    };
    crate::platform::install_unified_toolbar(&window);

    // Cascade instead of stacking exactly on top of the current window.
    if let (Some(anchor), Ok(position)) = (anchor, window.outer_position())
        && anchor == position
    {
        let _ = window.set_position(tauri::PhysicalPosition::new(
            position.x + 56,
            position.y + 56,
        ));
    }

    // Safety net in case the page fails before it can show itself.
    let fallback = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        if !fallback.is_visible().unwrap_or(true) {
            let _ = fallback.show();
        }
    });
    Ok(window)
}

/// Keeps web views on the app's own pages.
fn is_app_url(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" | "about" => true,
        "http" | "https" => {
            url.host_str() == Some("tauri.localhost")
                || (cfg!(debug_assertions)
                    && matches!(url.host_str(), Some("localhost" | "127.0.0.1")))
        }
        _ => false,
    }
}

pub fn show_open_dialog(app: &AppHandle, prefer: Option<String>) {
    let handle = app.clone();
    app.dialog().file().pick_files(move |files| {
        let paths: Vec<PathBuf> = files
            .unwrap_or_default()
            .into_iter()
            .filter_map(|f| f.into_path().ok())
            .collect();
        if !paths.is_empty() {
            open_paths(&handle, paths, prefer.as_deref());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("codeleaf-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dunce::canonicalize(dir).unwrap())
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn registry_prefers_oldest_window_and_hands_out_pending_once() {
        let docs = Documents::default();
        let a = docs.reserve_window(Some("/tmp/a.ts".into()), false);
        let b = docs.reserve_window(Some("/tmp/a.ts".into()), false);
        assert_eq!(docs.label_for(Path::new("/tmp/a.ts")), Some(a.clone()));
        assert_eq!(docs.take_pending(&b), Some("/tmp/a.ts".into()));
        assert_eq!(docs.take_pending(&b), None);
        docs.remove(&a);
        assert_eq!(docs.label_for(Path::new("/tmp/a.ts")), Some(b));
    }

    #[test]
    fn untitled_windows_count_as_editing_but_failed_opens_do_not() {
        let docs = Documents::default();
        let untitled = docs.reserve_window(None, true);
        assert!(docs.is_editing(&untitled));
        assert_eq!(docs.name(&untitled), "Untitled");
        let failed = docs.reserve_window(Some("/tmp/x".into()), false);
        docs.release(&failed);
        assert!(!docs.is_editing(&failed));
    }

    #[test]
    fn saving_keeps_the_bom_and_line_endings() {
        let dir = TempDir::new("bom");
        let file = dir.0.join("a.txt");
        fs::write(&file, "\u{feff}one\r\n").unwrap();
        let docs = Documents::default();
        let label = docs.reserve_window(None, false);
        assert_eq!(docs.load(&label, &file).unwrap().content, "one\r\n");
        assert_eq!(docs.save(&label, "two\r\n", false), Ok(SaveOutcome::Saved));
        assert_eq!(fs::read_to_string(&file).unwrap(), "\u{feff}two\r\n");
        assert!(!docs.changed_on_disk(&label));
    }

    #[test]
    fn saving_never_overwrites_outside_changes_unasked() {
        let dir = TempDir::new("conflict");
        let file = dir.0.join("a.txt");
        fs::write(&file, "one").unwrap();
        let docs = Documents::default();
        let label = docs.reserve_window(None, false);
        docs.load(&label, &file).unwrap();
        fs::write(&file, "theirs").unwrap();
        assert!(docs.changed_on_disk(&label));
        assert_eq!(docs.save(&label, "mine", false), Ok(SaveOutcome::Conflict));
        assert_eq!(fs::read_to_string(&file).unwrap(), "theirs");
        assert_eq!(docs.save(&label, "mine", true), Ok(SaveOutcome::Saved));
        assert_eq!(fs::read_to_string(&file).unwrap(), "mine");

        fs::remove_file(&file).unwrap();
        assert_eq!(docs.save(&label, "back", false), Ok(SaveOutcome::Saved));
        assert_eq!(fs::read_to_string(&file).unwrap(), "back");
    }

    #[test]
    fn save_as_moves_the_window_to_the_new_file() {
        let dir = TempDir::new("save-as");
        let docs = Documents::default();
        let label = docs.reserve_window(None, true);
        let doc = docs
            .save_as(&label, &dir.0.join("new.rs"), "fn a() {}")
            .unwrap();
        assert_eq!(doc.name, "new.rs");
        assert_eq!(docs.path_for(&label), Some(dir.0.join("new.rs")));
        assert_eq!(docs.save(&label, "", false), Ok(SaveOutcome::Saved));
    }

    #[test]
    fn binary_and_invalid_files_are_protected() {
        let dir = TempDir::new("binary");
        let docs = Documents::default();
        let label = docs.reserve_window(None, false);
        let binary = dir.0.join("a.bin");
        fs::write(&binary, b"\x7fELF\0\0").unwrap();
        assert!(docs.load(&label, &binary).is_err());

        let latin1 = dir.0.join("latin1.txt");
        fs::write(&latin1, b"caf\xe9").unwrap();
        assert!(docs.load(&label, &latin1).unwrap().lossy);
        assert!(docs.save(&label, "cafe", true).is_err());
        assert_eq!(fs::read(&latin1).unwrap(), b"caf\xe9");
    }
}
