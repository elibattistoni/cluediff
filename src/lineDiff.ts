import { Change, diff, type DiffConfig } from "@codemirror/merge";

/**
 * A diff that compares lines first, like `git diff`, and characters only
 * inside each changed group of lines (for the changed words). Given to
 * CodeMirror as `diffConfig.override` (see `DIFF_CONFIG` in `DiffView.tsx`);
 * CodeMirror still cleans the result up for display (word boundaries, short
 * unchanged runs) as it does with its own diff.
 *
 * Why: CodeMirror's own diff works on characters and gives up past a limit of
 * changed characters (`scanLimit`), falling back to a rough diff. A README
 * with 14 separate changes then showed as one block from the first change to
 * the last. Raising the limit cost about 300 ms a file and would still break
 * on larger ones. Lines first is fast because a file has far fewer lines than
 * characters, and it is what people expect from a diff.
 *
 * How: each distinct line becomes one UTF-16 code unit, so CodeMirror's own
 * algorithm (and its limits) runs on two short strings, one character a line
 * (the "lines to characters" trick of diff-match-patch). A line keeps its
 * `\n`, so a last line without one differs from the same line with one, and
 * the character diff inside the group shows the added line break.
 */

/**
 * Limits of the line diff: past this many changed lines in a scanned range, or
 * once the time is up (shared by all the ranges of one file), CodeMirror's
 * rougher matching takes over, still on whole lines.
 */
const LINE_SCAN_LIMIT = 2000;
const LINE_TIMEOUT_MS = 500;

/** Ranges with more lines than this (both sides) are split first: see `lineGroups`. */
const SPLIT_ABOVE_LINES = 2000;

/**
 * Limits of the character diff inside each changed group of lines.
 * `scanLimit: 500` is CodeMirror's own default: past it, two very different
 * large single-line files (still under the 5 MiB preview limit) took seconds
 * and froze the window. The timeout is shared by all the groups of one file.
 */
const CHAR_SCAN_LIMIT = 500;
const CHAR_TIMEOUT_MS = 2000;

/**
 * Code units a line can be encoded as: every one but the surrogate range
 * (U+D800–DFFF), which CodeMirror's diff never splits and would treat as pairs.
 */
const SURROGATES_FROM = 0xd800;
const SURROGATES_COUNT = 0x800;
const MAX_DISTINCT_LINES = 0x10000 - SURROGATES_COUNT;

/** The code unit of the line with this number. */
function unitOf(id: number): string {
  return String.fromCharCode(id < SURROGATES_FROM ? id : id + SURROGATES_COUNT);
}

/** One file split into lines, each with its `\n` (the last one may have none). */
interface Lines {
  /** One code unit a line. */
  encoded: string;
  /** Where each line starts in the text, then the text's length. */
  starts: number[];
}

/**
 * Splits `text` into lines and encodes them with the numbers in `ids` (shared
 * by both files), adding new lines to it. Null once there are more distinct
 * lines than code units to encode them.
 */
function encodeLines(text: string, ids: Map<string, number>): Lines | null {
  const units: string[] = [];
  const starts: number[] = [];
  let from = 0;
  while (from < text.length) {
    const newline = text.indexOf("\n", from);
    const to = newline < 0 ? text.length : newline + 1;
    const line = text.slice(from, to);
    let id = ids.get(line);
    if (id === undefined) {
      id = ids.size;
      if (id >= MAX_DISTINCT_LINES) return null;
      ids.set(line, id);
    }
    units.push(unitOf(id));
    starts.push(from);
    from = to;
  }
  starts.push(text.length);
  return { encoded: units.join(""), starts };
}

/**
 * Line pairs `[line in a, line in b]` that anchor a large range: lines found
 * exactly once in `a[fromA, toA)` and once in `b[fromB, toB)`, the longest
 * run of them in the same order on both sides.
 */
function uniqueAnchors(
  a: string,
  fromA: number,
  toA: number,
  b: string,
  fromB: number,
  toB: number,
): [number, number][] {
  // Where each line is in A, or -1 once it was seen twice; the same in B, only
  // for lines found once in A.
  const inA = new Map<number, number>();
  for (let i = fromA; i < toA; i++) {
    const line = a.charCodeAt(i);
    inA.set(line, inA.has(line) ? -1 : i);
  }
  const inB = new Map<number, number>();
  for (let j = fromB; j < toB; j++) {
    const line = b.charCodeAt(j);
    if ((inA.get(line) ?? -1) >= 0) inB.set(line, inB.has(line) ? -1 : j);
  }
  const pairs: [number, number][] = [];
  for (let i = fromA; i < toA; i++) {
    const line = a.charCodeAt(i);
    const j = inB.get(line);
    if (inA.get(line) === i && j !== undefined && j >= 0) pairs.push([i, j]);
  }
  return longestInOrder(pairs);
}

/**
 * The longest subsequence of `pairs` (in A's order) whose lines in B go up
 * too: patience sorting, O(n log n).
 */
function longestInOrder(pairs: [number, number][]): [number, number][] {
  // tails[n]: the pair ending the best run of length n + 1 found so far.
  const tails: number[] = [];
  const before = new Int32Array(pairs.length);
  for (let k = 0; k < pairs.length; k++) {
    const j = pairs[k][1];
    let lo = 0;
    let hi = tails.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (pairs[tails[mid]][1] < j) lo = mid + 1;
      else hi = mid;
    }
    before[k] = lo ? tails[lo - 1] : -1;
    tails[lo] = k;
  }
  const run: [number, number][] = [];
  for (let k = tails.length ? tails[tails.length - 1] : -1; k >= 0; k = before[k]) run.push(pairs[k]);
  return run.reverse();
}

/**
 * The changed groups of lines between two encoded files. A range of up to
 * `SPLIT_ABOVE_LINES` lines goes to CodeMirror's diff (Myers, as `git diff`).
 * A larger one is first split at the lines found exactly once on each side and
 * in the same order (the "patience" step of `git diff --patience`): Myers
 * takes time in proportion to a range's length times its changes, and a
 * 50,000-line file with 500 scattered edits took over half a second.
 */
function lineGroups(a: string, b: string): Change[] {
  const deadline = Date.now() + LINE_TIMEOUT_MS;
  const groups: Change[] = [];
  const ranges: [number, number, number, number][] = [[0, a.length, 0, b.length]];
  for (let range = ranges.pop(); range; range = ranges.pop()) {
    let [fromA, toA, fromB, toB] = range;
    while (fromA < toA && fromB < toB && a.charCodeAt(fromA) === b.charCodeAt(fromB)) {
      fromA++;
      fromB++;
    }
    while (fromA < toA && fromB < toB && a.charCodeAt(toA - 1) === b.charCodeAt(toB - 1)) {
      toA--;
      toB--;
    }
    if (fromA === toA && fromB === toB) continue;
    const large = toA - fromA + (toB - fromB) > SPLIT_ABOVE_LINES;
    const anchors = large ? uniqueAnchors(a, fromA, toA, b, fromB, toB) : [];
    if (!anchors.length) {
      const left = deadline - Date.now();
      if (left <= 0) {
        groups.push(new Change(fromA, toA, fromB, toB));
        continue;
      }
      const config: DiffConfig = { scanLimit: LINE_SCAN_LIMIT, timeout: left };
      for (const group of diff(a.slice(fromA, toA), b.slice(fromB, toB), config)) {
        groups.push(
          new Change(group.fromA + fromA, group.toA + fromA, group.fromB + fromB, group.toB + fromB),
        );
      }
      continue;
    }
    // Each anchor is the same line on both sides: diff the ranges between them.
    let startA = fromA;
    let startB = fromB;
    for (const [lineA, lineB] of anchors) {
      ranges.push([startA, lineA, startB, lineB]);
      startA = lineA + 1;
      startB = lineB + 1;
    }
    ranges.push([startA, toA, startB, toB]);
  }
  return groups.sort((x, y) => x.fromA - y.fromA || x.fromB - y.fromB);
}

/** The changes between `a` and `b`: lines first, then characters inside. */
export function lineFirstDiff(a: string, b: string): readonly Change[] {
  const deadline = Date.now() + CHAR_TIMEOUT_MS;
  const ids = new Map<string, number>();
  const linesA = encodeLines(a, ids);
  const linesB = linesA && encodeLines(b, ids);
  if (!linesA || !linesB) {
    // Too many distinct lines to encode: CodeMirror's character diff alone.
    return diff(a, b, { scanLimit: CHAR_SCAN_LIMIT, timeout: CHAR_TIMEOUT_MS });
  }
  const changes: Change[] = [];
  for (const group of lineGroups(linesA.encoded, linesB.encoded)) {
    const fromA = linesA.starts[group.fromA];
    const toA = linesA.starts[group.toA];
    const fromB = linesB.starts[group.fromB];
    const toB = linesB.starts[group.toB];
    const left = deadline - Date.now();
    // Lines only on one side, or no time left: the whole group, no words.
    if (fromA === toA || fromB === toB || left <= 0) {
      changes.push(new Change(fromA, toA, fromB, toB));
      continue;
    }
    const inner = diff(a.slice(fromA, toA), b.slice(fromB, toB), {
      scanLimit: CHAR_SCAN_LIMIT,
      timeout: left,
    });
    for (const change of inner) {
      changes.push(
        new Change(change.fromA + fromA, change.toA + fromA, change.fromB + fromB, change.toB + fromB),
      );
    }
  }
  return changes;
}
