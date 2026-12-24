// Which language a file is in. Each one is loaded only when it's first used.

import { LanguageDescription } from "@codemirror/language";
import { languages as known } from "@codemirror/language-data";

const svelte = LanguageDescription.of({
  name: "Svelte",
  extensions: ["svelte"],
  load: async () => (await import("@replit/codemirror-lang-svelte")).svelte(),
});

export const languages: readonly LanguageDescription[] = [...known, svelte].sort((a, b) =>
  a.name.localeCompare(b.name),
);

// Files whose name alone doesn't tell CodeMirror enough.
const EXTRA: [RegExp, string][] = [
  [/^(\.prettierrc|\.babelrc|\.eslintrc|\.swcrc)$|\.(jsonc|json5|webmanifest)$/i, "JSON"],
  [/^(Cargo|poetry|uv)\.lock$|^Pipfile$/, "TOML"],
  [/^\.(zshrc|zshenv|zprofile|bashrc|bash_profile|profile|envrc)$|^\.env(\..+)?$|\.zsh$/, "Shell"],
  [/^(Podfile|Gemfile|Rakefile|Brewfile|Fastfile)$|\.podspec$/, "Ruby"],
  [/\.mdx$/i, "Markdown"],
  [/\.(plist|svg|storyboard|xib)$/i, "XML"],
  [/^\.(gitconfig|editorconfig|npmrc)$|\.(conf|cfg)$/i, "Properties files"],
];

const SHEBANGS: [RegExp, string][] = [
  [/\b(ba|z|da|k)?sh\b/, "Shell"],
  [/\bpython[\d.]*\b/, "Python"],
  [/\b(node|bun)\b/, "JavaScript"],
  [/\b(deno|tsx|ts-node)\b/, "TypeScript"],
  [/\bruby\b/, "Ruby"],
  [/\bperl\b/, "Perl"],
];

export function languageNamed(name: string): LanguageDescription | null {
  return languages.find((l) => l.name === name) ?? null;
}

export function detectLanguage(filename: string, firstLine = ""): LanguageDescription | null {
  const extra = EXTRA.find(([pattern]) => pattern.test(filename));
  if (extra) return languageNamed(extra[1]);
  const byName = LanguageDescription.matchFilename(languages, filename);
  if (byName) return byName;
  if (!firstLine.startsWith("#!")) return null;
  const shebang = SHEBANGS.find(([pattern]) => pattern.test(firstLine));
  return shebang ? languageNamed(shebang[1]) : null;
}
