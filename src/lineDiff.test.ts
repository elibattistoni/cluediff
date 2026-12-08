import { type Change, Chunk, presentableDiff } from "@codemirror/merge";
import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { lineFirstDiff } from "./lineDiff";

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

/** Ms taken by `run`. */
function timed(run: () => void): number {
  const start = performance.now();
  run();
  return performance.now() - start;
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
    expect(timed(() => (found = chunks(a, b)))).toBeLessThan(1000);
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
    expect(timed(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
  });

  it("never gives a chunk that is empty on both sides (blank lines)", () => {
    // Every pair of files of up to 4 lines, each "", "a" or "b".
    const files: string[] = [""];
    for (let length = 1; length <= 4; length++) {
      for (let n = 0; n < 3 ** length; n++) {
        const lines = Array.from({ length }, (_, k) => ["", "a", "b"][Math.floor(n / 3 ** k) % 3]);
        files.push(lines.join("\n"), `${lines.join("\n")}\n`);
      }
    }
    for (const a of files) {
      for (const b of files) {
        for (const c of chunks(a, b)) {
          if (c.fromA === c.toA && c.fromB === c.toB) expect([a, b]).toBe("a chunk with lines");
        }
      }
    }
  });

  it("shows a deleted blank line between blank lines", () => {
    expect(chunkLines("marker\n\n\n", "\n\nmarker\n\n")).toEqual([
      [1, 1, 1, 2],
      [2, 2, 4, 4],
    ]);
  });

  it("doesn't freeze on two very different large single-line files", () => {
    const [a, b] = [letters(1_000_000, 1), letters(1_000_000, 2)];
    let found: readonly Chunk[] = [];
    // About 15 ms on a laptop; without a limit this took seconds.
    expect(timed(() => (found = chunks(a, b)))).toBeLessThan(1000);
    expect(found).toHaveLength(1);
  });

  it("stays quick on repeated lines, where no line is unique", () => {
    const lines = Array.from({ length: 30_000 }, () => "x");
    const [a, b] = [lines.join("\n"), lines.map((l, i) => (i % 50 === 0 ? "y" : l)).join("\n")];
    let changes: readonly Change[] = [];
    expect(timed(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
  });

  it("encodes lines past the surrogate range without mixing them up", () => {
    // More than 0xD800 distinct lines between the first and the last change:
    // the last ones are encoded above it.
    const lines = Array.from({ length: 60_000 }, (_, i) => `row ${i}`);
    const edited = lines.map((line, i) => (i === 0 || i === 59_000 ? `${line} changed` : line));
    expect(chunkLines(lines.join("\n"), edited.join("\n"))).toEqual([
      [1, 1, 1, 1],
      [59_001, 59_001, 59_001, 59_001],
    ]);
  });

  it("falls back to the character diff past the number of lines it can encode", () => {
    const lines = Array.from({ length: 70_000 }, (_, i) => `row ${i}`);
    const edited = lines.map((line, i) => (i === 0 || i === 69_999 ? `${line} changed` : line));
    const [a, b] = [lines.join("\n"), edited.join("\n")];
    let changes: readonly Change[] = [];
    expect(timed(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expectValid(a, b, changes);
  });

  it("encodes only the lines between the shared start and end", () => {
    // 5 MiB of blank lines, different first lines: one small change.
    const blank = "\n".repeat(5 * 1024 * 1024);
    const [a, b] = [`a${blank}`, `b${blank}`];
    let changes: readonly Change[] = [];
    expect(timed(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expect(changes).toEqual([{ fromA: 0, toA: 1, fromB: 0, toB: 1 }]);
  });

  it("shows one block past a million lines between the shared ends", () => {
    const blank = "\n".repeat(5 * 1024 * 1024);
    const [a, b] = [`a${blank}a`, `b${blank}b`];
    let changes: readonly Change[] = [];
    expect(timed(() => (changes = lineFirstDiff(a, b)))).toBeLessThan(1000);
    expect(changes).toEqual([{ fromA: 0, toA: a.length, fromB: 0, toB: b.length }]);
  });
});
