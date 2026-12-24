<script lang="ts">
  import { onMount, tick } from "svelte";
  import { redo, selectAll, toggleComment, undo } from "@codemirror/commands";
  import { findNext, findPrevious, gotoLine, openSearchPanel } from "@codemirror/search";
  import { Text } from "@codemirror/state";
  import { EditorView } from "@codemirror/view";
  import { getCurrentWebview } from "@tauri-apps/api/webview";

  import EmptyState from "./components/EmptyState.svelte";
  import StatusBar from "./components/StatusBar.svelte";
  import { editorState, indentExtension, minimalChanges, parts, wrapExtension } from "./lib/editor";
  import { formatCode } from "./lib/format";
  import { DEFAULT_SETTINGS, ipc, on, type Doc, type MenuAction, type Settings, type WindowChrome } from "./lib/ipc";
  import { detectLanguage, languageNamed } from "./lib/languages";
  import { basename, defaultIndent, detectEol, detectIndent, type Eol, type Indent } from "./lib/text";

  const ZOOM_STEPS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];

  /** The file being edited; its text lives in the editor. */
  interface OpenFile {
    /** Null until a new file is first saved. */
    path: string | null;
    name: string;
    dir: string | null;
    lossy: boolean;
  }

  let file = $state<OpenFile | null>(null);
  let settings = $state<Settings>({ ...DEFAULT_SETTINGS });
  let recent = $state<string[]>([]);
  let loadError = $state<string | null>(null);
  let missing = $state(false);
  /** Another program changed the file while there were unsaved changes here. */
  let conflict = $state(false);
  let toast = $state<string | null>(null);
  let chrome = $state<WindowChrome | null>(null);
  let dropping = $state(false);
  let formatting = $state(false);

  let language = $state<string | null>(null);
  let indent = $state<Indent>({ tabs: false, size: 2 });
  let eol = $state<Eol>("\n");
  let dirty = $state(false);
  let cursor = $state({ line: 1, column: 1, selected: 0 });

  let host: HTMLElement;
  let view: EditorView | undefined;
  /** What's on disk, as far as we know. */
  let saved = { doc: Text.empty, eol: "\n" as Eol };
  let saving: Promise<boolean> | null = null;
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let chromeTimer: ReturnType<typeof setTimeout> | undefined;

  // ── Opening ──────────────────────────────────────────────────────────────

  async function load(path: string) {
    try {
      const doc = await ipc.openDocument(path);
      loadError = null;
      await edit(doc, doc.content);
    } catch (error) {
      loadError = String(error);
    }
  }

  async function startUntitled() {
    if (file) return;
    await ipc.startUntitled();
    await edit({ path: null, name: "Untitled", dir: null, lossy: false }, "");
  }

  async function edit({ path, name, dir, lossy }: OpenFile, text: string) {
    file = { path, name, dir, lossy };
    missing = conflict = false;
    eol = detectEol(text);
    const description = detectLanguage(name, text.slice(0, 200).split("\n")[0]);
    indent = detectIndent(text) ?? defaultIndent(description?.name ?? null);
    // The editor measures itself, so it has to be visible first.
    await tick();
    view?.destroy();
    view = new EditorView({
      parent: host,
      state: editorState({ text, indent, wrap: settings.wrap, readOnly: lossy, onupdate: onEditorUpdate }),
    });
    saved = { doc: view.state.doc, eol };
    updateDirty();
    onEditorUpdate();
    await setLanguage(description?.name ?? null);
    view.focus();
  }

  async function setLanguage(name: string | null) {
    language = name;
    const target = view;
    const support = name ? await languageNamed(name)?.load().catch(() => null) : null;
    // Another file or language may have been picked while this one loaded.
    if (view !== target || language !== name) return;
    target?.dispatch({ effects: parts.language.reconfigure(support ?? []) });
  }

  function setIndent(next: Indent) {
    indent = next;
    view?.dispatch({ effects: parts.indent.reconfigure(indentExtension(next)) });
  }

  function onEditorUpdate() {
    if (!view) return;
    const { main } = view.state.selection;
    const line = view.state.doc.lineAt(main.head);
    cursor = { line: line.number, column: main.head - line.from + 1, selected: main.to - main.from };
    updateDirty();
  }

  function updateDirty() {
    const next = !!view && (eol !== saved.eol || !view.state.doc.eq(saved.doc));
    if (next === dirty) return;
    dirty = next;
    void ipc.setDirty(next);
  }

  // ── Saving ───────────────────────────────────────────────────────────────

  /** Resolves to whether the file was saved. One save runs at a time. */
  async function save(options: { as?: boolean; force?: boolean } = {}): Promise<boolean> {
    while (saving) await saving;
    saving = write(options);
    try {
      return await saving;
    } finally {
      saving = null;
    }
  }

  async function write({ as = false, force = false }): Promise<boolean> {
    if (!view || !file) return false;
    if (file.lossy) {
      showToast("This file is read-only because it isn’t valid UTF-8.");
      return false;
    }
    if (conflict && !force && !as) {
      showToast("Choose which version to keep first.");
      return false;
    }
    // A syntax error shouldn't get in the way of saving; format() reports it.
    if (settings.formatOnSave) await format({ quiet: true });

    const doc = view.state.doc;
    const lineEnding = eol;
    const content = doc.sliceString(0, doc.length, lineEnding);
    try {
      if (as || !file.path) {
        const result = await ipc.saveDocumentAs(content, file.name);
        if (!result) return false;
        const renamed = result.name !== file.name;
        file = { path: result.path, name: result.name, dir: result.dir, lossy: false };
        if (renamed) {
          const detected = detectLanguage(result.name, doc.line(1).text);
          if (detected && detected.name !== language) void setLanguage(detected.name);
        }
      } else if ((await ipc.saveDocument(content, force)) === "conflict") {
        conflict = true;
        return false;
      }
    } catch (error) {
      showToast(String(error));
      return false;
    }
    saved = { doc, eol: lineEnding };
    missing = conflict = false;
    updateDirty();
    return true;
  }

  async function saveAndClose() {
    const ok = await save();
    // Typing may have gone on while the file was written.
    await ipc.finishClose(ok && !dirty);
  }

  // ── Changes made by other programs ───────────────────────────────────────

  async function onChangedOnDisk() {
    missing = false;
    if (!file?.path) return;
    if (dirty) conflict = true;
    else await reload();
  }

  /** Takes the version on disk. Undo brings back what was here before. */
  async function reload() {
    if (!view) return;
    const before = view.state.doc;
    let doc: Doc;
    try {
      doc = await ipc.reloadDocument();
    } catch (error) {
      showToast(String(error));
      return;
    }
    if (!view.state.doc.eq(before)) {
      // Typed while the file was read: let the user decide.
      conflict = true;
      return;
    }
    if (file) file.lossy = doc.lossy;
    eol = detectEol(doc.content);
    replaceText(doc.content.replace(/\r\n?/g, "\n"));
    saved = { doc: view.state.doc, eol };
    missing = conflict = false;
    updateDirty();
  }

  function replaceText(text: string) {
    if (!view) return;
    const changes = minimalChanges(view.state.doc, text);
    if (changes.length) view.dispatch({ changes, userEvent: "input.format" });
  }

  // ── Formatting ───────────────────────────────────────────────────────────

  async function format({ quiet = false } = {}) {
    if (!view || !file || file.lossy || formatting) return;
    formatting = true;
    const doc = view.state.doc;
    try {
      const text = await formatCode({
        text: doc.toString(),
        language,
        path: file.path,
        indent: $state.snapshot(indent),
      });
      if (!view.state.doc.eq(doc)) {
        if (!quiet) showToast("Not formatted: the text changed meanwhile.");
        return;
      }
      if (text === doc.toString()) {
        if (!quiet) showToast("Already formatted");
        return;
      }
      replaceText(text);
    } catch (error) {
      // With Format on Save, files that can't be formatted are just saved.
      const message = error instanceof Error ? error.message : String(error);
      if (!quiet || !/^(There’s no formatter|Choose a language|To format)/.test(message)) showToast(message);
    } finally {
      formatting = false;
    }
  }

  // ── Menu, zoom, settings ─────────────────────────────────────────────────

  function stepZoom(direction: 1 | -1) {
    const zoom =
      direction === 1
        ? ZOOM_STEPS.find((step) => step > settings.zoom + 0.001)
        : ZOOM_STEPS.findLast((step) => step < settings.zoom - 0.001);
    if (zoom) setZoom(zoom);
  }

  function setZoom(zoom: number) {
    applySettings({ ...settings, zoom });
    void ipc.setSettings($state.snapshot(settings));
  }

  function applySettings(next: Settings) {
    const wrapChanged = next.wrap !== settings.wrap;
    settings = next;
    if (wrapChanged) view?.dispatch({ effects: parts.wrap.reconfigure(wrapExtension(next.wrap)) });
    void tick().then(() => view?.requestMeasure());
  }

  function onMenuAction(action: MenuAction) {
    if (action === "new-here") return void startUntitled();
    if (action === "zoom-reset") return setZoom(1);
    if (action === "zoom-in") return stepZoom(1);
    if (action === "zoom-out") return stepZoom(-1);
    if (!view) return;

    // Undo, Redo and Select All also have to work in the find panel's fields.
    const field = document.activeElement;
    if (field instanceof HTMLInputElement) {
      if (action === "undo" || action === "redo") return void document.execCommand(action);
      if (action === "select-all") return field.select();
    }
    switch (action) {
      case "save":
        return void save();
      case "save-as":
        return void save({ as: true });
      case "save-and-close":
        return void saveAndClose();
      case "format":
        return void format();
      case "undo":
        return void undo(view);
      case "redo":
        return void redo(view);
      case "select-all":
        return void selectAll(view);
      case "find":
        return void openSearchPanel(view);
      case "find-next":
        return void findNext(view);
      case "find-prev":
        return void findPrevious(view);
      case "go-to-line":
        return void gotoLine(view);
      case "toggle-comment":
        return void toggleComment(view);
    }
  }

  async function updateRecent(change: Promise<void>) {
    await change.catch((error) => showToast(String(error)));
    recent = await ipc.getRecent().catch(() => recent);
  }

  function showToast(message: string) {
    toast = message;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 3500);
  }

  function onContextMenu(event: MouseEvent) {
    // WebKit's menu (Cut, Copy, Look Up…) only belongs where text is edited.
    if (!(event.target as Element).closest(".cm-content, input")) event.preventDefault();
  }

  // ── Startup ──────────────────────────────────────────────────────────────

  async function measureChrome() {
    chrome = (await ipc.windowChrome().catch(() => null)) ?? chrome;
  }

  async function start() {
    settings = await ipc.getSettings().catch(() => settings);
    await measureChrome();
    const pending = await ipc.takePendingOpen().catch(() => null);
    if (pending) await load(pending);
    else if (new URLSearchParams(location.search).has("new")) await startUntitled();
    if (!file) recent = await ipc.getRecent().catch(() => []);
    await ipc.showWindow();
  }

  onMount(() => {
    const unlisteners = [
      on("doc:open", async () => {
        const path = await ipc.takePendingOpen();
        if (path) await load(path);
      }),
      on("doc:changed", () => void onChangedOnDisk()),
      on("doc:missing", () => (missing = true)),
      on("doc:present", () => (missing = false)),
      on("menu:action", onMenuAction),
      on("settings:changed", applySettings),
      on("recent:changed", async () => {
        if (!file) recent = await ipc.getRecent();
      }),
      getCurrentWebview().onDragDropEvent(({ payload }) => {
        if (payload.type === "enter") dropping = payload.paths.length > 0;
        else if (payload.type === "leave") dropping = false;
        else if (payload.type === "drop") {
          dropping = false;
          if (payload.paths.length) void ipc.openPaths(payload.paths);
        }
      }),
    ];
    void start();
    return () => {
      view?.destroy();
      for (const unlisten of unlisteners) void unlisten.then((fn) => fn());
    };
  });
</script>

<svelte:window
  oncontextmenu={onContextMenu}
  onresize={() => {
    // The title bar changes in full screen.
    clearTimeout(chromeTimer);
    chromeTimer = setTimeout(measureChrome, 150);
  }}
/>

<main
  class="window"
  style:--zoom={settings.zoom}
  style:--toolbar-height={chrome ? `${Math.max(chrome.controlsCenterY * 2, 38)}px` : undefined}
  style:--controls-end={chrome ? `${chrome.controlsEnd}px` : undefined}
>
  <header class={["toolbar", { bordered: file }]} data-tauri-drag-region>
    {#if file}
      <div class="title" data-tauri-drag-region>
        <span class="name" data-tauri-drag-region>{file.name}</span>
        <span class="folder" data-tauri-drag-region>
          {[file.dir && basename(file.dir), dirty && "Edited"].filter(Boolean).join(" — ")}
        </span>
      </div>
      <button
        type="button"
        class="icon-button format-button"
        disabled={formatting || file.lossy}
        onclick={() => void format()}
        title="Format Document (⌥⇧F)"
        aria-label="Format document"
      >
        <svg width="18" height="14" viewBox="0 0 18 14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round">
          <path d="M1.5 1.5h15M5.5 5.2h11M5.5 8.8h7M1.5 12.5h15" />
        </svg>
      </button>
    {/if}
  </header>

  {#if conflict}
    <div class="banner" role="alert">
      <span>Another program changed this file, and you have unsaved changes.</span>
      <button type="button" class="push-button" onclick={() => void reload()}>Use Version on Disk</button>
      <button type="button" class="push-button" onclick={() => void save({ force: true })}>Overwrite with Mine</button>
    </div>
  {:else if missing}
    <div class="banner" role="status">This file was moved or deleted. Saving puts it back.</div>
  {/if}
  {#if file?.lossy}
    <div class="banner" role="status">This file isn’t valid UTF-8, so it’s read-only.</div>
  {/if}

  <div class="editor" bind:this={host} hidden={!file}></div>

  {#if file}
    <StatusBar
      {...cursor}
      {indent}
      {eol}
      {language}
      onindent={setIndent}
      oneol={(next) => {
        eol = next;
        updateDirty();
      }}
      onlanguage={(name) => void setLanguage(name)}
    />
  {:else}
    <EmptyState
      {recent}
      error={loadError}
      onnew={() => void startUntitled()}
      onopen={() => void ipc.showOpenDialog()}
      onopenrecent={(path) => void ipc.openPaths([path])}
      onremoverecent={(path) => void updateRecent(ipc.removeRecent(path))}
      onclearrecent={() => void updateRecent(ipc.clearRecent())}
    />
  {/if}

  {#if dropping}
    <div class="drop-overlay" aria-hidden="true"></div>
  {/if}
  {#if toast}
    <div class="toast" role="status">{toast}</div>
  {/if}
</main>

<style>
  .window {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
  }

  .toolbar {
    position: relative;
    height: var(--toolbar-height);
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    /* Clear the window buttons, evenly so the title stays centred. */
    padding: 0 calc(var(--controls-end, 76px) + 16px);
    border-bottom: 1px solid transparent;
  }

  .toolbar.bordered {
    border-bottom-color: var(--hairline);
  }

  .title {
    display: flex;
    flex-direction: column;
    align-items: center;
    min-width: 0;
    line-height: 1.25;
  }

  .name {
    font-weight: 600;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .folder {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .format-button {
    position: absolute;
    right: 12px;
  }

  .format-button:disabled {
    opacity: 0.4;
  }

  .banner {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 6px 16px;
    font-size: 12px;
    background: var(--banner-bg);
    color: var(--banner-text);
    border-bottom: 1px solid var(--hairline);
  }

  .banner span {
    flex: 1;
    min-width: 200px;
  }

  .banner .push-button {
    color: var(--text);
  }

  .editor {
    flex: 1;
    min-height: 0;
  }

  .editor[hidden] {
    display: none;
  }

  .drop-overlay {
    position: absolute;
    inset: 8px;
    border: 2px dashed var(--accent);
    border-radius: 12px;
    background: color-mix(in srgb, var(--accent) 8%, transparent);
    pointer-events: none;
  }

  .toast {
    position: absolute;
    left: 50%;
    bottom: 40px;
    transform: translateX(-50%);
    width: max-content;
    max-width: min(520px, calc(100% - 48px));
    padding: 8px 14px;
    border-radius: 10px;
    background: var(--control-bg);
    box-shadow: var(--shadow);
    font-size: 12px;
  }
</style>
