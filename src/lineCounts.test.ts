import { describe, expect, it } from "vitest";
import type { FileId } from "./backend/types";
import { countChangedLines, countsLabel, keptCounts } from "./lineCounts";

describe("countChangedLines", () => {
  it("counts a new file's lines as added, a deleted file's as removed", () => {
    expect(countChangedLines("", "x\ny\nz\n")).toEqual({ added: 3, removed: 0 });
    expect(countChangedLines("x\ny\n", "")).toEqual({ added: 0, removed: 2 });
  });

  it("counts an edited line as one removed and one added", () => {
    expect(countChangedLines("a\nb\nc\n", "a\nB\nc\n")).toEqual({ added: 1, removed: 1 });
  });

  it("counts a last line without a newline, and a changed ending", () => {
    // As git does: "b" and "b\n" are different lines.
    expect(countChangedLines("a\nb", "a\nb\n")).toEqual({ added: 1, removed: 1 });
    expect(countChangedLines("a\nb", "a\nc")).toEqual({ added: 1, removed: 1 });
  });

  it("finds lines moved apart by insertions", () => {
    expect(countChangedLines("1\n2\n3\n4\n", "0\n1\n2\n2.5\n3\n4\n5\n")).toEqual({
      added: 3,
      removed: 0,
    });
  });

  it("finds nothing in the same text", () => {
    expect(countChangedLines("a\nb\n", "a\nb\n")).toEqual({ added: 0, removed: 0 });
  });

  it("does not pair up two huge unrelated texts line by line", () => {
    const left = Array.from({ length: 3000 }, (_, i) => `left ${i}`).join("\n");
    const right = Array.from({ length: 3000 }, (_, i) => `right ${i}`).join("\n");
    expect(countChangedLines(left, right)).toEqual({ added: 3000, removed: 3000 });
  });
});

describe("countsLabel", () => {
  it("says it in words, with the right plural", () => {
    expect(countsLabel({ added: 1, removed: 0 })).toBe("1 line added, 0 removed");
    expect(countsLabel({ added: 12, removed: 3 })).toBe("12 lines added, 3 removed");
  });
});

describe("keptCounts", () => {
  const id = (path: string) => path as FileId;
  const last = {
    sides: "main..work",
    counts: new Map([
      [id("a.ts"), { added: 1, removed: 2 }],
      [id("logo.png"), null],
      [id("gone.ts"), { added: 3, removed: 0 }],
    ]),
  };

  it("keeps the last counts of the files counted again", () => {
    expect([...keptCounts(last, "main..work", [id("a.ts"), id("logo.png"), id("new.ts")])]).toEqual([
      ["a.ts", { added: 1, removed: 2 }],
      ["logo.png", null],
    ]);
  });

  it("keeps nothing for other sides, or before any count", () => {
    expect(keptCounts(last, "main..other", [id("a.ts")]).size).toBe(0);
    expect(keptCounts(null, "main..work", [id("a.ts")]).size).toBe(0);
  });
});
