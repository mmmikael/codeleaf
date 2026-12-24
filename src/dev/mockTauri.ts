// Lets the UI run in a plain browser (http://127.0.0.1:1430/?file=messy.ts) for
// quick UI work. Only loaded in dev outside Tauri.
//
// `?file=…` opens one of the files below, `?new` starts an untitled one.
// From the console, `codeleaf.menu("format")` triggers a menu action,
// `codeleaf.disk("…")` changes the file as another program would, and
// `codeleaf.files` holds what has been saved.

import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";

import { DEFAULT_SETTINGS, type Doc, type MenuAction, type Settings } from "../lib/ipc";

const DIR = "/mock";
const files: Record<string, string> = {
  [`${DIR}/messy.ts`]: `// Adds things up
import {readFile} from 'node:fs/promises'
interface Item{name:string,price:number}
export async function total( path:string ):Promise<number>{
    const items:Item[]=JSON.parse(await readFile(path,'utf8'))
    if(items.length===0){return 0}
    return items.map(i=>i.price).reduce((a,b)=>a+b,0)   // sum
}
const greeting = \`Total: \${await total("items.json")}\`
console.log( greeting,/^a+$/.test("aaa"),null,true )
`,
  [`${DIR}/crlf.json`]: `{\r\n    "a": [1,2,3],\r\n    "b": {"c": null}\r\n}\r\n`,
  [`${DIR}/broken.css`]: `a { color: red\nb { `,
  [`${DIR}/App.svelte`]: `<script lang="ts">\n  let count=$state(0)\n</script>\n<button onclick={()=>count++}>Clicked {count}</button>\n<style>\nbutton{color:red}\n</style>\n`,
  [`${DIR}/main.py`]: `def add(a,b):\n    """Adds."""\n    return a+b\n`,
};

export function installMocks() {
  const params = new URLSearchParams(location.search);
  let pending = params.get("file") ? `${DIR}/${params.get("file")}` : null;
  let current: string | null = null;
  /** What the app last read or wrote. */
  let known = "";
  let settings: Settings = { ...DEFAULT_SETTINGS };
  let recent = Object.keys(files);

  const read = (path: string): Doc => {
    if (!(path in files)) throw `Couldn’t open “${path}”: No such file or directory`;
    current = path;
    known = files[path];
    return { path, name: path.slice(DIR.length + 1), dir: DIR, content: known, lossy: false };
  };

  mockWindows("doc-1");
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, any>;
      switch (cmd) {
        case "take_pending_open": {
          const path = pending;
          pending = null;
          return path;
        }
        case "open_document":
          return read(a.path);
        case "reload_document":
          return read(current!);
        case "save_document":
          if (!a.force && files[current!] !== known) return "conflict";
          files[current!] = known = a.content;
          return "saved";
        case "save_document_as":
          files[`${DIR}/saved.ts`] = a.content;
          return read(`${DIR}/saved.ts`);
        case "open_paths":
          pending = a.paths[0];
          void emit("doc:open", null);
          return null;
        case "get_settings":
          return settings;
        case "set_settings":
          settings = a.settings;
          void emit("settings:changed", settings);
          return null;
        case "get_recent":
          return recent;
        case "remove_recent":
          recent = recent.filter((path) => path !== a.path);
          return null;
        case "clear_recent":
          recent = [];
          return null;
        case "format_native":
          throw `To format ${a.language}, install a formatter.`;
        case "prettier_config":
          return null;
        case "window_chrome":
          return { titlebarHeight: 52, controlsEnd: 79, controlsCenterY: 26 };
        default:
          console.info("[mock ipc]", cmd, args);
          return null;
      }
    },
    { shouldMockEvents: true },
  );

  Object.assign(window, {
    codeleaf: {
      files,
      menu: (action: MenuAction) => emit("menu:action", action),
      set: (change: Partial<Settings>) => emit("settings:changed", (settings = { ...settings, ...change })),
      disk: (content: string) => {
        files[current!] = content;
        return emit("doc:changed", null);
      },
    },
  });
}
