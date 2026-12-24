import { mockIPC } from "@tauri-apps/api/mocks";
import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";

import { minimalChanges } from "../src/lib/editor";
import { formatCode, parseConfig } from "../src/lib/format";

const indent = { tabs: false, size: 2 };

function format(language: string | null, text: string, options = {}) {
  return formatCode({ language, text, path: null, indent, ...options });
}

describe("formatCode", () => {
  it.each([
    ["JavaScript", "const a={b:1}", "const a = { b: 1 };\n"],
    ["TypeScript", "let a:number=1", "let a: number = 1;\n"],
    ["TSX", "const a=<b  c='d'/>", 'const a = <b c="d" />;\n'],
    ["JSON", '{"a":1}', '{ "a": 1 }\n'],
    ["CSS", "a{color:red}", "a {\n  color: red;\n}\n"],
    ["SCSS", "a{b{color:red}}", "a {\n  b {\n    color: red;\n  }\n}\n"],
    ["HTML", "<p >a</p><style>a{b:c}</style>", "<p>a</p>\n<style>\n  a {\n    b: c;\n  }\n</style>\n"],
    ["Markdown", "* a\n* b\n\n```js\nlet a=1\n```", "- a\n- b\n\n```js\nlet a = 1;\n```\n"],
    ["YAML", "a:   1", "a: 1\n"],
    ["Vue", "<template><a  /></template>", "<template><a /></template>\n"],
    ["Svelte", "<script>let a=1</script><p >{ a}</p>", "<script>\n  let a = 1;\n</script>\n\n<p>{a}</p>\n"],
  ])("formats %s", async (language, input, output) => {
    expect(await format(language, input)).toBe(output);
  });

  it("follows the file's indentation and the project's configuration", async () => {
    expect(await format("CSS", "a{b:c}", { indent: { tabs: true, size: 4 } })).toBe("a {\n\tb: c;\n}\n");
    mockIPC(() => ({ path: "/p/.prettierrc", text: '{"semi":false,"tabWidth":3}' }));
    expect(await format("JavaScript", "if(a){b}", { path: "/p/a.js" })).toBe("if (a) {\n   b\n}\n");
  });

  it("explains what went wrong in one line", async () => {
    await expect(format("TypeScript", "let = = 1")).rejects.toThrow(/^[^\n]+$/);
    await expect(format(null, "a")).rejects.toThrow("Choose a language");
    mockIPC(() => null);
    await expect(format("Perl", "a")).rejects.toThrow("There’s no formatter for Perl.");
    expect(() => parseConfig({ path: "/p/.prettierrc", text: "semi: false" })).toThrow("only JSON");
  });
});

describe("minimalChanges", () => {
  it("gives the new text and keeps the cursor in place", () => {
    const state = EditorState.create({ doc: "const a={b:1}\nfoo( bar )\n", selection: { anchor: 19 } });
    const text = "const a = { b: 1 };\nfoo(bar);\n";
    const next = state.update({ changes: minimalChanges(state.doc, text) }).state;
    expect(next.doc.toString()).toBe(text);
    // Still in front of "bar".
    expect(next.doc.sliceString(next.selection.main.head, next.selection.main.head + 3)).toBe("bar");
  });
});
