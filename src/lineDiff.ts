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
 * the character diff inside the group shows the added line break. The lines
 * both files share at the start and the end are left out first.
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
/** A range is split only with at least one anchor for this many of its lines (both sides). */
const MIN_ANCHOR_SHARE = 64;
/** Lines the anchor searches may read in all, as a multiple of the file's lines. */
const SPLIT_WORK = 16;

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

/**
 * Most lines the line diff encodes (both files, after the lines they share at
 * the start and the end): past it, the lines in between are one block. Keeps
 * the tables small: two 5 MiB files of blank lines are 10 million lines.
 */
const MAX_LINES = 1_000_000;

/** One file split into lines, each with its `\n` (the last one may have none). */
interface Lines {
  /** One code unit a line. */
  encoded: string;
  /** Where each line starts in the text, then the text's length. */
  starts: number[];
}

/**
 * Splits `text` into lines and encodes them with the numbers in `ids` (shared
 * by both files), adding new lines to it. Instead, "lines" past `maxLines`
 * lines, and "distinct" once there are more distinct lines than code units.
 */
function encodeLines(text: string, ids: Map<string, number>, maxLines: number): Lines | "lines" | "distinct" {
  const codes: number[] = [];
  const starts: number[] = [];
  let from = 0;
  while (from < text.length) {
    if (codes.length >= maxLines) return "lines";
    const newline = text.indexOf("\n", from);
    const to = newline < 0 ? text.length : newline + 1;
    const line = text.slice(from, to);
    let id = ids.get(line);
    if (id === undefined) {
      id = ids.size;
      if (id >= MAX_DISTINCT_LINES) return "distinct";
      ids.set(line, id);
    }
    codes.push(id < SURROGATES_FROM ? id : id + SURROGATES_COUNT);
    starts.push(from);
    from = to;
  }
  starts.push(text.length);
  // In slices: a call takes a limited number of arguments.
  let encoded = "";
  for (let i = 0; i < codes.length; i += 8192) {
    encoded += String.fromCharCode(...codes.slice(i, i + 8192));
  }
  return { encoded, starts };
}

/** Whether `i` is where a line of `text` starts. */
const lineStart = (text: string, i: number) => i === 0 || text.charCodeAt(i - 1) === 10;

/**
 * Lengths of the whole lines `a` and `b` share at the start and at the end
 * (`\n` included), not overlapping. Plain string work, before any line is
 * encoded: a large file with one change costs little.
 */
function sharedEnds(a: string, b: string): [number, number] {
  const max = Math.min(a.length, b.length);
  let same = 0;
  while (same < max && a.charCodeAt(same) === b.charCodeAt(same)) same++;
  // Back to the start of the line the first difference is in.
  const head = same === 0 ? 0 : a.lastIndexOf("\n", same - 1) + 1;
  let back = 0;
  while (back < max - head && a.charCodeAt(a.length - 1 - back) === b.charCodeAt(b.length - 1 - back)) back++;
  // On to the next line start, unless both shared parts already start a line.
  const fromA = a.length - back;
  if (lineStart(a, fromA) && lineStart(b, b.length - back)) return [head, back];
  const newline = a.indexOf("\n", fromA);
  return [head, newline < 0 ? 0 : a.length - newline - 1];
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
 *
 * Only when those lines are dense enough (`MIN_ANCHOR_SHARE`): one unique line
 * moved among many repeated ones would otherwise be the only anchor, and every
 * line around it would show as deleted and added again (Myers shows the move).
 * The searches for anchors share a budget of lines read (`SPLIT_WORK`, times
 * the file's lines) and the deadline, so a file that yields one anchor at a
 * time can't make them read the same lines over and over.
 */
function lineGroups(a: string, b: string): Change[] {
  const deadline = Date.now() + LINE_TIMEOUT_MS;
  let work = SPLIT_WORK * (a.length + b.length);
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
    const lines = toA - fromA + (toB - fromB);
    let anchors: [number, number][] = [];
    if (lines > SPLIT_ABOVE_LINES && work >= lines && Date.now() < deadline) {
      work -= lines;
      anchors = uniqueAnchors(a, fromA, toA, b, fromB, toB);
      if (anchors.length * MIN_ANCHOR_SHARE < lines) anchors = [];
    }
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

/** Whether `i` is where a line of `text` ends (its `\n`, or the text's end). */
const lineEnd = (text: string, i: number) => i === text.length || text.charCodeAt(i) === 10;
/** Start of the line `i` is in. */
const startOfLine = (text: string, i: number) => (i === 0 ? 0 : text.lastIndexOf("\n", i - 1) + 1);
/** Start of the line after the one `i` is in (past the end for the last line). */
function afterLine(text: string, i: number): number {
  const newline = text.indexOf("\n", i);
  return (newline < 0 ? text.length : newline) + 1;
}

/**
 * Whether CodeMirror shows `change` with at least one line, as its chunks do
 * (`fromLine` and `toLine` in `@codemirror/merge`): a change that starts at a
 * line end on both sides starts on the next line, so a blank line added or
 * deleted next to blank lines can end up with no line on either side.
 * CodeMirror's own diff does this too, for a few blank-line changes.
 */
function showsLines(a: string, b: string, change: Change): boolean {
  const { fromA, toA, fromB, toB } = change;
  const next = lineEnd(a, fromA) && lineEnd(b, fromB) && fromA < a.length && fromB < b.length;
  const startA = next ? fromA + 1 : startOfLine(a, fromA);
  const startB = next ? fromB + 1 : startOfLine(b, fromB);
  const whole = lineStart(a, toA) && lineStart(b, toB);
  const endA = whole ? toA : afterLine(a, toA);
  const endB = whole ? toB : afterLine(b, toB);
  return endA > startA || endB > startB;
}

/**
 * Lines added or deleted on one side only, from the start of their first line
 * to the start of the line after. If CodeMirror would show no line for that
 * (see `showsLines`), moved one character back onto the line break before
 * them when they end with one: the same text, where CodeMirror's own diff
 * tends to put it.
 */
function wholeLines(a: string, b: string, fromA: number, toA: number, fromB: number, toB: number): Change {
  const change = new Change(fromA, toA, fromB, toB);
  // Past the file's start, a line start follows a `\n` on both sides, and the
  // line before a group of changed lines is the same on both sides.
  const lastChanged = fromA === toA ? b.charCodeAt(toB - 1) : a.charCodeAt(toA - 1);
  if (showsLines(a, b, change) || fromA === 0 || fromB === 0 || lastChanged !== 10) return change;
  const moved = new Change(fromA - 1, toA - 1, fromB - 1, toB - 1);
  return showsLines(a, b, moved) ? moved : change;
}

/** The changes between `a` and `b`: lines first, then characters inside. */
export function lineFirstDiff(a: string, b: string): readonly Change[] {
  if (a === b) return [];
  const deadline = Date.now() + CHAR_TIMEOUT_MS;
  // Lines both share at the start and the end stay out of the tables.
  const [head, tail] = sharedEnds(a, b);
  const midA = a.slice(head, a.length - tail);
  const midB = b.slice(head, b.length - tail);
  const ids = new Map<string, number>();
  const linesA = encodeLines(midA, ids, MAX_LINES);
  const linesB = typeof linesA === "string" ? linesA : encodeLines(midB, ids, MAX_LINES - linesA.starts.length + 1);
  const at = (change: Change, offA: number, offB: number) =>
    new Change(change.fromA + offA, change.toA + offA, change.fromB + offB, change.toB + offB);
  if (linesA === "lines" || linesB === "lines") {
    // Over a million lines between the shared ends: one block. CodeMirror's
    // character diff can take seconds on that much repetitive text.
    return [new Change(head, a.length - tail, head, b.length - tail)];
  }
  if (typeof linesA === "string" || typeof linesB === "string") {
    // Too many distinct lines to encode: CodeMirror's character diff alone.
    const config = { scanLimit: CHAR_SCAN_LIMIT, timeout: CHAR_TIMEOUT_MS };
    return diff(midA, midB, config).map((change) => at(change, head, head));
  }
  const changes: Change[] = [];
  for (const group of lineGroups(linesA.encoded, linesB.encoded)) {
    const fromA = head + linesA.starts[group.fromA];
    const toA = head + linesA.starts[group.toA];
    const fromB = head + linesB.starts[group.fromB];
    const toB = head + linesB.starts[group.toB];
    if (fromA === toA || fromB === toB) {
      changes.push(wholeLines(a, b, fromA, toA, fromB, toB));
      continue;
    }
    // No time left: the whole group, no words.
    const left = deadline - Date.now();
    if (left <= 0) {
      changes.push(new Change(fromA, toA, fromB, toB));
      continue;
    }
    const config = { scanLimit: CHAR_SCAN_LIMIT, timeout: left };
    for (const change of diff(a.slice(fromA, toA), b.slice(fromB, toB), config)) {
      changes.push(at(change, fromA, fromB));
    }
  }
  return changes;
}
