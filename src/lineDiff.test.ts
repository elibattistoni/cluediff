import { type Change, Chunk, presentableDiff } from "@codemirror/merge";
import { Text } from "@codemirror/state";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { lineFirstDiff, myers } from "./lineDiff";
import { cpuMs } from "./testing/cpuMs";

// The diff's own time limits are a backstop on the clock: on a busy computer
// they would give a rougher result. With the clock stopped, only the step
// limits decide, the same on every run.
beforeEach(() => void vi.spyOn(Date, "now").mockReturnValue(0));
afterEach(() => void vi.restoreAllMocks());

const LINE_FIRST = { override: lineFirstDiff };
/** The config `DiffView.tsx` had before: CodeMirror's character diff alone. */
const CHARACTERS_ONLY = { scanLimit: 500, timeout: 2000 };

const doc = (text: string) => Text.of(text.split("\n"));
const chunks = (a: string, b: string, conf: object = LINE_FIRST) => Chunk.build(doc(a), doc(b), conf);
/** Each chunk as its lines on both sides, numbered from 1: [fromA, toA, fromB, toB]. */
function chunkLines(a: string, b: string): number[][] {
  const [docA, docB] = [doc(a), doc(b)];
  return chunks(a, b).map((c) => [
    docA.lineAt(c.fromA).number,
    docA.lineAt(c.endA).number,
    docB.lineAt(c.fromB).number,
    docB.lineAt(c.endB).number,
  ]);
}

/**
 * The lines outside the chunks on each side (they should be the same), and
 * whether a chunk is empty on both sides.
 */
function unchangedLines(a: string, b: string): [string[], string[], boolean] {
  const [docA, docB] = [doc(a), doc(b)];
  const found = chunks(a, b);
  const outside = (text: Text, inside: (pos: number) => boolean) => {
    const lines: string[] = [];
    for (let n = 1; n <= text.lines; n++) {
      const line = text.line(n);
      if (!inside(line.from)) lines.push(line.text);
    }
    return lines;
  };
  return [
    outside(docA, (pos) => found.some((c) => c.fromA <= pos && pos < c.toA)),
    outside(docB, (pos) => found.some((c) => c.fromB <= pos && pos < c.toB)),
    found.some((c) => c.fromA === c.toA && c.fromB === c.toB),
  ];
}

/** A seeded run of lowercase letters, the same on every run. */
function letters(length: number, seed: number): string {
  let state = seed;
  let out = "";
  for (let i = 0; i < length; i++) {
    state = (state * 1103515245 + 12345) & 0x7fffffff;
    out += String.fromCharCode(97 + (state % 26));
  }
  return out;
}

/**
 * Checks that `changes` describe `b` from `a`: the text between them is the
 * same on both sides, and they are in order without overlapping.
 */
function expectValid(a: string, b: string, changes: readonly Change[]) {
  let posA = 0;
  let posB = 0;
  for (const c of changes) {
    expect(c.fromA).toBeGreaterThanOrEqual(posA);
    expect(c.fromB).toBeGreaterThanOrEqual(posB);
    expect(c.toA).toBeGreaterThanOrEqual(c.fromA);
    expect(c.toB).toBeGreaterThanOrEqual(c.fromB);
    expect(a.slice(posA, c.fromA)).toBe(b.slice(posB, c.fromB));
    posA = c.toA;
    posB = c.toB;
  }
  expect(a.slice(posA)).toBe(b.slice(posB));
}

/** A README-like text: `count` lines of prose, each different. */
const prose = (count: number, seed = 1) =>
  Array.from({ length: count }, (_, i) => `Line ${i}: ${letters(50, seed * 100_000 + i)}`);

describe("lineFirstDiff", () => {
  it("shows each of 17 separate additions as its own chunk (T265)", () => {
    const lines = prose(1000);
    const block = (i: number) => Array.from({ length: 8 }, (_, k) => `New ${i}.${k}: ${letters(70, i * 10 + k)}`);
    const added = lines.flatMap((line, i) => (i % 60 === 30 ? [line, ...block(i)] : [line]));
    const [a, b] = [lines.join("\n"), added.join("\n")];
    expect(added.length - lines.length).toBe(17 * 8);
    // CodeMirror's character diff alone falls back to rough blocks here.
    expect(chunks(a, b, CHARACTERS_ONLY).length).toBeLessThan(17);
    expect(chunks(a, b)).toHaveLength(17);
  });

  it("keeps a changed last line as one chunk at the end", () => {
    const lines = prose(50);
    const a = lines.join("\n");
    expect(chunkLines(a, `${a}\nadded`)).toEqual([[50, 50, 50, 51]]);
    expect(chunkLines(`${a}\n`, `${a}\nadded`)).toEqual([[51, 51, 51, 51]]);
    expect(chunkLines(a, [...lines.slice(0, -1), "last line changed"].join("\n"))).toEqual([[50, 50, 50, 50]]);
  });

  it("handles a file that is new, gone or empty on both sides", () => {
    expect(chunkLines("", "a\nb")).toEqual([[1, 1, 1, 2]]);
    expect(chunkLines("a\nb", "")).toEqual([[1, 2, 1, 1]]);
    expect(lineFirstDiff("", "")).toEqual([]);
    expect(lineFirstDiff("same\ntext", "same\ntext")).toEqual([]);
  });

  it("marks the same characters as CodeMirror's own diff in a small change", () => {
    const cases: [string, string][] = [
      ["one two\n", "one three\n"],
      ["one two\n", "one new two\n"],
      ["a", "b"],
      ["x\nold\ny", "x\ny"],
      ["x\ny", "x\nnew1\nnew2\ny"],
      ["no newline", "no newline\n"],
      ["const a = 1;\nconst b = 2;\n", "const a = 10;\nconst b = 2;\n"],
    ];
    for (const [a, b] of cases) {
      expect(presentableDiff(a, b, LINE_FIRST)).toEqual(presentableDiff(a, b));
    }
  });

  it("gives changes that rebuild B from A", () => {
    for (let seed = 1; seed <= 20; seed++) {
      const lines = prose(300, seed);
      const edited = lines
        .map((line, i) => ((i * seed) % 23 === 0 ? `${line} edited` : line))
        .filter((_, i) => (i * seed) % 31 !== 5);
      edited.splice(seed * 7, 0, "inserted", "two lines");
      const [a, b] = [lines.join("\n"), edited.join("\n")];
      expectValid(a, b, lineFirstDiff(a, b));
    }
  });

  it("finds scattered edits in a large file, split at unique lines", () => {
    // 1,515 edits: more than Myers' line limit in one range, so without the
    // split CodeMirror falls back to rough blocks and the count differs.
    const lines = prose(50_000);
    const edited = lines.map((line, i) => (i % 33 === 16 ? `${line} changed` : line));
    const [a, b] = [lines.join("\n"), edited.join("\n")];
    let found: readonly Chunk[] = [];
    // About 30 ms on a laptop; the bound only catches a return of a diff
    // that takes half a second or more.
    expect(cpuMs(() => (found = chunks(a, b)))).toBeLessThan(1000);
    expect(found).toHaveLength(1515);
    expect(chunkLines(a, b).slice(0, 2)).toEqual([
      [17, 17, 17, 17],
      [50, 50, 50, 50],
    ]);
  });

  it("shows a unique line moved among repeated ones as two one-line changes", () => {
    const same = Array.from({ length: 1100 }, () => "return null;");
    const [a, b] = [["SEP", ...same, ""].join("\n"), [...same, "SEP", ""].join("\n")];
    expect(chunkLines(a, b)).toEqual([
      [1, 1, 1, 1],
      [1102, 1102, 1101, 1101],
    ]);
  });

  it("stays quick when each split finds only one anchor", () => {
    // x16000, x15999, x16000, x15998, x15999, …: one line is unique at a time.
    const chain: string[] = [];
    for (let i = 0; i < 16_000; i++) chain.push(`x${i + 1}`, `x${i}`);
    chain.reverse();
    const edited = chain.map((line, i) => (i % 3 === 1 ? `b${i}` : line));
    const [a, b] = [chain.join("\n"), edited.join("\n")];
    let changes: readonly Change[] = [];
    // About 2.6 s before the share and budget limits.
    expect(cpuMs(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
  });

  it("shows every changed line, also among blank lines", () => {
    // Every pair of files of up to 4 lines, each "", "a" or "b": no chunk is
    // empty on both sides, and the lines outside the chunks are the same.
    const files: string[] = [""];
    for (let length = 1; length <= 4; length++) {
      for (let n = 0; n < 3 ** length; n++) {
        const lines = Array.from({ length }, (_, k) => ["", "a", "b"][Math.floor(n / 3 ** k) % 3]);
        files.push(lines.join("\n"), `${lines.join("\n")}\n`);
      }
    }
    for (const a of files) {
      for (const b of files) {
        const [outsideA, outsideB, empty] = unchangedLines(a, b);
        if (empty || outsideA.join("\n") !== outsideB.join("\n")) expect([a, b]).toBe("every changed line shown");
      }
    }
  });

  it("shows both blank lines added next to blank lines", () => {
    const [a, b] = ["abc\n\nx\n", "\nabc\n\n\n\nx\n"];
    const [outsideA, outsideB] = unchangedLines(a, b);
    expect(outsideB).toEqual(outsideA);
    expect(outsideA).toHaveLength(doc(a).lines);
  });

  it("drops changes that are empty on both sides", () => {
    const [a, b] = ["x\n\n\n\nx\n\n\nxzxz\n\n", "x\nx\n\n\nxzxz\n\nx"];
    for (const c of lineFirstDiff(a, b)) expect(c.fromA < c.toA || c.fromB < c.toB).toBe(true);
    expect(chunks(a, b).every((c) => c.fromA < c.toA || c.fromB < c.toB)).toBe(true);
  });

  it("shows a block moved among repeated lines as the block's lines only", () => {
    // 40 unique lines (dense enough for the split) moved past 1,100 repeated ones.
    const same = Array.from({ length: 1100 }, () => "return null;");
    const block = Array.from({ length: 40 }, (_, i) => `SEP ${i}`);
    const [a, b] = [[...block, ...same, ""].join("\n"), [...same, ...block, ""].join("\n")];
    expect(chunkLines(a, b)).toEqual([
      [1, 40, 1, 1],
      [1141, 1141, 1101, 1140],
    ]);
  });

  it("keeps the longer line unchanged when a statement and a brace swap", () => {
    const [head, foot] = ["function f() {\n  if (x) {\n", "  return result;\n}\n"];
    const statement = "    const result = calculateInvoiceTotal(items, discounts);\n";
    // Only the brace moves: added as line 3 of B, deleted as line 4 of A (an
    // empty side is reported at the line it comes before). Myers alone kept the
    // brace and moved the statement.
    expect(chunkLines(head + statement + "  }\n" + foot, head + "  }\n" + statement + foot)).toEqual([
      [3, 3, 3, 3],
      [4, 4, 5, 5],
    ]);
    expect(chunkLines(head + "  }\n" + statement + foot, head + statement + "  }\n" + foot)).toEqual([
      [3, 3, 3, 3],
      [5, 5, 4, 4],
    ]);
  });

  it("stays quick on several similar, repetitive changed lines", () => {
    // CodeMirror's character diff takes time in proportion to the square of
    // the length on these (1.8 s for two of 99,000 characters).
    const big = "ab".repeat(9_900);
    const a = Array.from({ length: 30 }, (_, i) => `${big}X${i}\nkeep ${i}`).join("\n");
    const b = Array.from({ length: 30 }, (_, i) => `Q${big}${i}\nkeep ${i}`).join("\n");
    let changes: readonly Change[] = [];
    expect(cpuMs(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
  });

  it("doesn't list every gap between dense anchors", () => {
    // 100,000 unique lines with an edit every 53 lines: split, not one block.
    // (400,000 took 1 s on the macOS CI runner.)
    const lines = Array.from({ length: 100_000 }, (_, i) => `line ${i}`);
    const edited = lines.map((line, i) => (i % 53 === 7 ? `${line} edited` : line));
    const [a, b] = [lines.join("\n"), edited.join("\n")];
    let changes: readonly Change[] = [];
    expect(cpuMs(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
    expect(chunks(a, b)).toHaveLength(Math.ceil((100_000 - 7) / 53));
  });

  it("stays quick on a long repetitive range with few unique lines", () => {
    const rows = 120_000;
    const [a, b] = [`${"D".repeat(rows * 3)}\n${"x\n".repeat(rows)}fa\n`, `${"x\n".repeat(rows)}fb\n`];
    let changes: readonly Change[] = [];
    // About 3 s when CodeMirror's diff ran on the numbered lines.
    expect(cpuMs(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
  });

  it("doesn't freeze on two very different large single-line files", () => {
    const [a, b] = [letters(1_000_000, 1), letters(1_000_000, 2)];
    let found: readonly Chunk[] = [];
    // About 15 ms on a laptop; without a limit this took seconds.
    expect(cpuMs(() => (found = chunks(a, b)))).toBeLessThan(1000);
    expect(found).toHaveLength(1);
  });

  it("stays quick on repeated lines, where no line is unique", () => {
    const lines = Array.from({ length: 30_000 }, () => "x");
    const [a, b] = [lines.join("\n"), lines.map((l, i) => (i % 50 === 0 ? "y" : l)).join("\n")];
    let changes: readonly Change[] = [];
    expect(cpuMs(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
  });

  it("stops a Myers run at its step limit inside a long run of equal lines (T268)", () => {
    // 995 lines only in A, 490,000 equal ones, then different last lines. The
    // limit was checked only after each run of equal lines: 986,506 steps.
    const same = Array.from({ length: 490_000 }, () => 0);
    const a = [...Array.from({ length: 995 }, (_, i) => i + 1), ...same, 1000];
    const b = [...same, 2000];
    const limit = 500_000;
    const budget = { steps: 2_000_000, deadline: Infinity };
    expect(myers(a, 0, a.length, b, 0, b.length, limit, budget)).toBeNull();
    expect(2_000_000 - budget.steps).toBe(limit + 1);
  });

  it("tells apart more distinct lines than a 16-bit number holds", () => {
    // 70,000 distinct lines between the first and the last change, and lines
    // swapped past number 65,536.
    const lines = Array.from({ length: 70_000 }, (_, i) => `row ${i}`);
    const edited = [...lines];
    edited[0] = "first changed";
    [edited[69_000], edited[69_001]] = [lines[69_001], lines[69_000]];
    const [a, b] = [lines.join("\n"), edited.join("\n")];
    let changes: readonly Change[] = [];
    expect(cpuMs(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
    expect(chunkLines(a, b)).toEqual([
      [1, 1, 1, 1],
      [69_001, 69_001, 69_001, 69_001],
      // "row 69000" moved down one line: deleted, then added after "row 69001".
      [69_003, 69_003, 69_002, 69_002],
    ]);
  });

  it("encodes only the lines between the shared start and end", () => {
    // 5 MiB of blank lines, different first lines: one small change.
    const blank = "\n".repeat(5 * 1024 * 1024);
    const [a, b] = [`a${blank}`, `b${blank}`];
    let changes: readonly Change[] = [];
    expect(cpuMs(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expect(changes).toEqual([{ fromA: 0, toA: 1, fromB: 0, toB: 1 }]);
  });

  it("shows one block past a million lines between the shared ends", () => {
    const blank = "\n".repeat(5 * 1024 * 1024);
    const [a, b] = [`a${blank}a`, `b${blank}b`];
    let changes: readonly Change[] = [];
    expect(cpuMs(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expect(changes).toEqual([{ fromA: 0, toA: a.length, fromB: 0, toB: b.length }]);
  });
});
