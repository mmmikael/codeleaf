// Typed wrappers around the Rust commands and events (see src-tauri/src/commands.rs).

import { invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

import type { Indent } from "./text";

export interface Doc {
  path: string;
  name: string;
  dir: string;
  content: string;
  /** Not valid UTF-8: shown, but read-only. */
  lossy: boolean;
}

export interface Settings {
  zoom: number;
  wrap: boolean;
  formatOnSave: boolean;
}

export const DEFAULT_SETTINGS: Settings = { zoom: 1, wrap: false, formatOnSave: false };

/** Where macOS put the title bar and window buttons, in points (see platform.rs). */
export interface WindowChrome {
  titlebarHeight: number;
  /** Right edge of the zoom (green) button. */
  controlsEnd: number;
  /** Vertical centre of the window buttons. */
  controlsCenterY: number;
}

export type SaveOutcome = "saved" | "conflict";

export interface PrettierConfig {
  path: string;
  text: string;
}

export type MenuAction =
  | "new-here"
  | "save"
  | "save-as"
  | "save-and-close"
  | "undo"
  | "redo"
  | "select-all"
  | "find"
  | "find-next"
  | "find-prev"
  | "go-to-line"
  | "toggle-comment"
  | "format"
  | "zoom-reset"
  | "zoom-in"
  | "zoom-out";

export interface Events {
  /** A file was assigned to this window; fetch it with `takePendingOpen`. */
  "doc:open": null;
  /** Another program changed the file. */
  "doc:changed": null;
  "doc:missing": null;
  /** The file is there and matches what we last read or wrote. */
  "doc:present": null;
  "menu:action": MenuAction;
  "settings:changed": Settings;
  "recent:changed": null;
}

export const ipc = {
  showWindow: () => invoke<void>("show_window"),
  windowChrome: () => invoke<WindowChrome | null>("window_chrome"),
  takePendingOpen: () => invoke<string | null>("take_pending_open"),
  startUntitled: () => invoke<void>("start_untitled"),
  openDocument: (path: string) => invoke<Doc>("open_document", { path }),
  reloadDocument: () => invoke<Doc>("reload_document"),
  saveDocument: (content: string, force: boolean) =>
    invoke<SaveOutcome>("save_document", { content, force }),
  /** Asks where to save. Resolves to null if cancelled. */
  saveDocumentAs: (content: string, suggestedName: string) =>
    invoke<Doc | null>("save_document_as", { content, suggestedName }),
  setDirty: (dirty: boolean) => invoke<void>("set_dirty", { dirty }),
  finishClose: (close: boolean) => invoke<void>("finish_close", { close }),
  openPaths: (paths: string[]) => invoke<void>("open_paths", { paths }),
  showOpenDialog: () => invoke<void>("show_open_dialog"),
  getSettings: () => invoke<Settings>("get_settings"),
  setSettings: (settings: Settings) => invoke<void>("set_settings", { settings }),
  getRecent: () => invoke<string[]>("get_recent"),
  removeRecent: (path: string) => invoke<void>("remove_recent", { path }),
  clearRecent: () => invoke<void>("clear_recent"),
  /** Formats with rustfmt, gofmt, … Null if the language has no formatter. */
  formatNative: (language: string, path: string | null, content: string, indent: Indent) =>
    invoke<string | null>("format_native", { language, path, content, indent }),
  prettierConfig: (path: string) => invoke<PrettierConfig | null>("prettier_config", { path }),
};

/**
 * Listens for an event sent to this window (or broadcast to all windows).
 * The global `listen` would also receive events targeted at *other* windows.
 */
export function on<K extends keyof Events>(
  event: K,
  handler: (payload: Events[K]) => void,
): Promise<UnlistenFn> {
  return getCurrentWebviewWindow().listen<Events[K]>(event, (e) => handler(e.payload));
}
