import { describe, expect, it } from "vitest";

import { defaultIndent, detectEol, detectIndent } from "../src/lib/text";

describe("detectEol", () => {
  it("goes with the majority", () => {
    expect(detectEol("a\nb\r\nc\r\n")).toBe("\r\n");
    expect(detectEol("a\nb\n")).toBe("\n");
    expect(detectEol("")).toBe("\n");
  });
});

describe("detectIndent", () => {
  it("finds spaces and tabs", () => {
    expect(detectIndent("a\n  b\n    c\n  d\n")).toEqual({ tabs: false, size: 2 });
    expect(detectIndent("a\n    b\n        c\n    d\n")).toEqual({ tabs: false, size: 4 });
    expect(detectIndent("a\n\tb\n\t\tc\n")).toEqual({ tabs: true, size: 4 });
  });
  it("isn't fooled by block comments", () => {
    expect(detectIndent("/**\n * a\n * b\n */\nf {\n    b\n}\n")).toEqual({ tabs: false, size: 4 });
  });
  it("says when it can't tell", () => {
    expect(detectIndent("a\nb\n")).toBeNull();
    expect(defaultIndent("Rust").size).toBe(4);
    expect(defaultIndent("Go").tabs).toBe(true);
    expect(defaultIndent(null)).toEqual({ tabs: false, size: 2 });
  });
});
