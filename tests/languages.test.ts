import { describe, expect, it } from "vitest";

import { detectLanguage } from "../src/lib/languages";

describe("detectLanguage", () => {
  it.each([
    ["a.ts", "TypeScript"],
    ["a.tsx", "TSX"],
    ["App.svelte", "Svelte"],
    ["main.rs", "Rust"],
    ["Cargo.lock", "TOML"],
    [".prettierrc", "JSON"],
    ["tsconfig.jsonc", "JSON"],
    [".zshrc", "Shell"],
    [".env.local", "Shell"],
    ["Dockerfile", "Dockerfile"],
    ["style.less", "LESS"],
    ["schema.proto", "ProtoBuf"],
  ])("%s is %s", (name, language) => {
    expect(detectLanguage(name)?.name).toBe(language);
  });
  it("reads the shebang of files without an extension", () => {
    expect(detectLanguage("run", "#!/usr/bin/env python3")?.name).toBe("Python");
    expect(detectLanguage("run", "#!/bin/bash")?.name).toBe("Shell");
    expect(detectLanguage("notes", "hello")).toBeNull();
  });
});
