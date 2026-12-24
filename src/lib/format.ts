// Format Document: Prettier for web languages, and for the others the
// language's own formatter through Rust (see src-tauri/src/format.rs).

import type { Options, Plugin } from "prettier";

import { ipc, type PrettierConfig } from "./ipc";
import { basename, type Indent } from "./text";

type PluginLoader = () => Promise<{ default: unknown }>;

const babel: PluginLoader = () => import("prettier/plugins/babel");
const estree: PluginLoader = () => import("prettier/plugins/estree");
const typescript: PluginLoader = () => import("prettier/plugins/typescript");
const postcss: PluginLoader = () => import("prettier/plugins/postcss");
const html: PluginLoader = () => import("prettier/plugins/html");
const markdown: PluginLoader = () => import("prettier/plugins/markdown");
const yaml: PluginLoader = () => import("prettier/plugins/yaml");
const svelte: PluginLoader = async () => ({ default: await import("prettier-plugin-svelte/browser") });

const web = [html, babel, estree, typescript, postcss];

const PRETTIER: Record<string, { parser: string; plugins: PluginLoader[] }> = {
  JavaScript: { parser: "babel", plugins: [babel, estree] },
  JSX: { parser: "babel", plugins: [babel, estree] },
  TypeScript: { parser: "typescript", plugins: [typescript, estree] },
  TSX: { parser: "typescript", plugins: [typescript, estree] },
  JSON: { parser: "json", plugins: [babel, estree] },
  CSS: { parser: "css", plugins: [postcss] },
  SCSS: { parser: "scss", plugins: [postcss] },
  LESS: { parser: "less", plugins: [postcss] },
  HTML: { parser: "html", plugins: web },
  Vue: { parser: "vue", plugins: web },
  Svelte: { parser: "svelte", plugins: [svelte, ...web] },
  Markdown: { parser: "markdown", plugins: [markdown, yaml, ...web] },
  YAML: { parser: "yaml", plugins: [yaml] },
};

export interface FormatRequest {
  text: string;
  language: string | null;
  path: string | null;
  /** Used by Prettier and shfmt unless the project's configuration says otherwise. */
  indent: Indent;
}

/** Thrown with a message that can be shown as is. */
export class FormatError extends Error {}

export async function formatCode(request: FormatRequest): Promise<string> {
  const { text, language, path, indent } = request;
  if (!language) throw new FormatError("Choose a language first (bottom right).");
  const prettier = PRETTIER[language];
  if (prettier) return formatWithPrettier(request, prettier);
  let result: string | null;
  try {
    result = await ipc.formatNative(language, path, text, indent);
  } catch (error) {
    throw new FormatError(String(error));
  }
  if (result === null) throw new FormatError(`There’s no formatter for ${language}.`);
  return result;
}

async function formatWithPrettier(
  { text, path, indent }: FormatRequest,
  { parser, plugins }: { parser: string; plugins: PluginLoader[] },
): Promise<string> {
  const config = path ? await ipc.prettierConfig(path) : null;
  const options = config ? parseConfig(config) : {};
  const [{ format }, ...loaded] = await Promise.all([
    import("prettier/standalone"),
    ...plugins.map((load) => load()),
  ]);
  try {
    return await format(text, {
      tabWidth: indent.size,
      useTabs: indent.tabs,
      ...options,
      // The editor works with \n; the file's own line endings are kept on save.
      endOfLine: "lf",
      filepath: path ?? undefined,
      parser,
      plugins: loaded.map((plugin) => (plugin as { default: Plugin }).default),
    });
  } catch (error) {
    // Prettier adds a drawing of the code after the first line.
    throw new FormatError(String((error as Error).message ?? error).split("\n")[0]);
  }
}

/** Reads a JSON Prettier configuration. Plugins and overrides aren't supported. */
export function parseConfig({ path, text }: PrettierConfig): Options {
  let config: unknown;
  try {
    config = JSON.parse(text);
  } catch {
    // Formatting with the wrong style would be worse than not formatting.
    throw new FormatError(`Can’t read ${basename(path)}: only JSON configuration is supported.`);
  }
  if (!config || typeof config !== "object" || Array.isArray(config)) return {};
  const { plugins: _plugins, overrides: _overrides, parser: _parser, ...options } = config as Options & {
    overrides?: unknown;
  };
  return options;
}
