// Facts about a file's text that should survive editing it.

export type Eol = "\n" | "\r\n";

/** The line ending most lines use. The editor itself always works with `\n`. */
export function detectEol(text: string): Eol {
  const crlf = text.split("\r\n").length - 1;
  const lf = text.split("\n").length - 1 - crlf;
  return crlf > lf ? "\r\n" : "\n";
}

export interface Indent {
  tabs: boolean;
  /** Columns per level. */
  size: number;
}

/** How the file is indented, or null if it doesn't show. */
export function detectIndent(text: string): Indent | null {
  let tabs = 0;
  let spaces = 0;
  const steps = new Map<number, number>();
  let previous = 0;
  for (const line of text.split("\n", 5000)) {
    if (!line.trim()) continue;
    const indent = /^[ \t]*/.exec(line)![0];
    if (indent.includes("\t")) {
      tabs++;
      continue;
    }
    // ` * …` lines of block comments are one off from the real indentation.
    if (/^ *\*/.test(line)) continue;
    if (indent) spaces++;
    const step = Math.abs(indent.length - previous);
    if (step === 2 || step === 4 || step === 8) steps.set(step, (steps.get(step) ?? 0) + 1);
    previous = indent.length;
  }
  if (tabs > spaces) return { tabs: true, size: 4 };
  const best = [...steps].sort((a, b) => b[1] - a[1] || a[0] - b[0])[0];
  return best ? { tabs: false, size: best[0] } : null;
}

const FOUR_SPACES = new Set(["Python", "Rust", "Java", "C", "C++", "C#", "Swift", "Kotlin", "PHP"]);

export function defaultIndent(language: string | null): Indent {
  if (language === "Go") return { tabs: true, size: 4 };
  return { tabs: false, size: language && FOUR_SPACES.has(language) ? 4 : 2 };
}

export function dirname(path: string): string {
  const index = path.lastIndexOf("/");
  return index <= 0 ? "/" : path.slice(0, index);
}

export function basename(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}
