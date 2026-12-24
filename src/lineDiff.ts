import { Change, diff, presentableDiff } from "@codemirror/merge";

/**
 * A diff that compares lines first, like `git diff`, and characters only
 * inside each changed group of lines (for the changed words). Given to
 * CodeMirror as `diffConfig.override` (see `lineFirstConfig` in `DiffView.tsx`);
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
 * How: the lines both files share at the start and the end are left out; each
 * other line becomes a number (the same line, the same number). On those:
 * Myers' algorithm (as `git diff`), within a work budget; past it, a split at
 * the lines found once on each side (the "patience" step of
 * `git diff --patience`), then Myers again on the pieces; past the whole
 * file's budget, the rest is one block. Every step counts its work, so no
 * input can hold the window for long. A line keeps its `\n`, so a last line
 * without one differs from the same line with one, and the character diff
 * inside the group shows the added line break.
 */

/**
 * Steps one Myers run may take (lines compared, plus one a diagonal): about
 * 5 ms. A run that needs more stops, and the range is split instead.
 */
const MYERS_STEPS = 500_000;
/** Steps of the whole file (Myers runs and anchor searches): this, plus `WORK_PER_LINE` a line. */
const FILE_STEPS = 2_000_000;
const WORK_PER_LINE = 16;
/** Time the line diff may take, whatever the steps: a backstop. */
const LINE_TIMEOUT_MS = 500;
/** A range is split only with at least one anchor for this many of its lines (both sides). */
const MIN_ANCHOR_SHARE = 64;

/**
 * Limits of the character diff inside each changed group of lines.
 * `scanLimit: 500` is CodeMirror's own default: past it, two very different
 * large single-line files (still under the 5 MiB preview limit) took seconds
 * and froze the window. The timeout is shared by all the groups of one file.
 * CodeMirror's `halfMatch` can still take time in proportion to the square of
 * a group's length on similar, repetitive text before it checks its time
 * (12 ms at 10,000 characters, 41 ms at 20,000, 1.8 s for two groups of
 * 99,000): groups over `CHAR_MAX` on either side, and groups past the file's
 * `CHAR_WORK` (the sum of each group's longer side, squared), get no changed
 * words.
 */
const CHAR_SCAN_LIMIT = 500;
const CHAR_TIMEOUT_MS = 2000;
const CHAR_MAX = 20_000;
const CHAR_WORK = CHAR_MAX ** 2;

/**
 * Most lines the line diff numbers (both files, after the lines they share at
 * the start and the end): past it, the lines in between are one block. Keeps
 * the tables small: two 5 MiB files of blank lines are 10 million lines.
 */
const MAX_LINES = 1_000_000;

/** One file split into lines, each with its `\n` (the last one may have none). */
interface Lines {
  /** One number a line: the same for the same text, in both files. */
  ids: number[];
  /** Where each line starts in the text, then the text's length. */
  starts: number[];
}

/**
 * Splits `text` into lines and numbers them with `known` (shared by both
 * files), adding new lines to it. Null past `maxLines` lines.
 */
function numberLines(text: string, known: Map<string, number>, maxLines: number): Lines | null {
  const ids: number[] = [];
  const starts: number[] = [];
  let from = 0;
  while (from < text.length) {
    if (ids.length >= maxLines) return null;
    const newline = text.indexOf("\n", from);
    const to = newline < 0 ? text.length : newline + 1;
    const line = text.slice(from, to);
    let id = known.get(line);
    if (id === undefined) {
      id = known.size;
      known.set(line, id);
    }
    ids.push(id);
    starts.push(from);
    from = to;
  }
  starts.push(text.length);
  return { ids, starts };
}

/** Whether `i` is where a line of `text` starts. */
const lineStart = (text: string, i: number) => i === 0 || text.charCodeAt(i - 1) === 10;

/**
 * Lengths of the whole lines `a` and `b` share at the start and at the end
 * (`\n` included), not overlapping. Plain string work, before any line is
 * numbered: a large file with one change costs little.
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

/** What the line diff may still spend on one file. */
export interface Budget {
  steps: number;
  deadline: number;
}

/**
 * Myers' diff of lines `a[fromA, toA)` and `b[fromB, toB)`: the changed
 * groups, or null past `limit` steps or the deadline. The steps taken are
 * charged to `budget` either way: `limit` and one more at most. Exported for
 * its test.
 */
export function myers(
  a: number[],
  fromA: number,
  toA: number,
  b: number[],
  fromB: number,
  toB: number,
  limit: number,
  budget: Budget,
): Change[] | null {
  const n = toA - fromA;
  const m = toB - fromB;
  // Each round d costs at least d + 1 steps, so d stays under this.
  const maxD = Math.min(n + m, Math.ceil(Math.sqrt(2 * limit)) + 1);
  const off = maxD + 1;
  // v[off + k]: how far along A the furthest path on diagonal k (x - y) got.
  const v = new Int32Array(2 * maxD + 3);
  // The diagonals [-d, d] after each round, to walk the path back.
  const rounds: Int32Array[] = [];
  let steps = 0;
  let end = -1;
  for (let d = 0; d <= maxD && end < 0; d++) {
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && v[off + k - 1] < v[off + k + 1]) ? v[off + k + 1] : v[off + k - 1] + 1;
      let y = x - k;
      const startX = x;
      // Up to the end of a side, or as many equal lines as there are steps left.
      const stop = Math.min(n, m + k, x + limit - steps);
      while (x < stop && a[fromA + x] === b[fromB + y]) {
        x++;
        y++;
      }
      steps += x - startX + 1;
      v[off + k] = x;
      if (x >= n && y >= m) {
        end = d;
        break;
      }
      if (steps > limit) break;
    }
    rounds.push(v.slice(off - d, off + d + 1));
    if (steps > limit || (!(d & 63) && Date.now() > budget.deadline)) break;
  }
  budget.steps -= steps;
  if (end < 0) return null;
  // Walk back from the end: each round added one line on one side.
  const edits: [number, number, boolean][] = [];
  let x = n;
  let y = m;
  for (let d = end; d > 0; d--) {
    const before = rounds[d - 1];
    const k = x - y;
    const down = k === -d || (k !== d && before[k - 1 + d - 1] < before[k + 1 + d - 1]);
    const prevK = down ? k + 1 : k - 1;
    const prevX = before[prevK + d - 1];
    const prevY = prevX - prevK;
    // An added line of B at (prevX, prevY), or a deleted line of A.
    edits.push([prevX, prevY, down]);
    x = prevX;
    y = prevY;
  }
  const groups: Change[] = [];
  for (let i = edits.length - 1; i >= 0; i--) {
    const [ex, ey, added] = edits[i];
    const [lineA, lineB] = [fromA + ex, fromB + ey];
    const [nextA, nextB] = added ? [lineA, lineB + 1] : [lineA + 1, lineB];
    const last = groups[groups.length - 1];
    if (last && last.toA === lineA && last.toB === lineB) {
      groups[groups.length - 1] = new Change(last.fromA, nextA, last.fromB, nextB);
    } else {
      groups.push(new Change(lineA, nextA, lineB, nextB));
    }
  }
  return groups;
}

/**
 * Line pairs `[line in a, line in b]` that anchor a range: lines found exactly
 * once in `a[fromA, toA)` and once in `b[fromB, toB)`, the longest run of them
 * in the same order on both sides.
 */
function uniqueAnchors(
  a: number[],
  fromA: number,
  toA: number,
  b: number[],
  fromB: number,
  toB: number,
): [number, number][] {
  // Where each line is in A, or -1 once it was seen twice; the same in B, only
  // for lines found once in A.
  const inA = new Map<number, number>();
  for (let i = fromA; i < toA; i++) inA.set(a[i], inA.has(a[i]) ? -1 : i);
  const inB = new Map<number, number>();
  for (let j = fromB; j < toB; j++) {
    if ((inA.get(b[j]) ?? -1) >= 0) inB.set(b[j], inB.has(b[j]) ? -1 : j);
  }
  const pairs: [number, number][] = [];
  for (let i = fromA; i < toA; i++) {
    const j = inB.get(a[i]);
    if (inA.get(a[i]) === i && j !== undefined && j >= 0) pairs.push([i, j]);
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
 * The changed groups of lines between two numbered files, in order; `rough`
 * holds the groups that are one block for want of budget (no changed words).
 *
 * Myers first, within `MYERS_STEPS`: the smallest diff, as `git diff`. When it
 * needs more (a long range with many scattered changes takes time in proportion
 * to its length times its changes), the range is split at its unique lines
 * and each piece tries Myers again. Only when those lines are dense enough
 * (`MIN_ANCHOR_SHARE`): a few unique lines moved among many repeated ones
 * would otherwise show every line around them as deleted and added again.
 */
function lineGroups(a: number[], b: number[], rough: Set<Change>): Change[] {
  const budget: Budget = {
    steps: FILE_STEPS + WORK_PER_LINE * (a.length + b.length),
    deadline: Date.now() + LINE_TIMEOUT_MS,
  };
  const groups: Change[] = [];
  const ranges: [number, number, number, number][] = [[0, a.length, 0, b.length]];
  for (let range = ranges.pop(); range; range = ranges.pop()) {
    let [fromA, toA, fromB, toB] = range;
    while (fromA < toA && fromB < toB && a[fromA] === b[fromB]) {
      fromA++;
      fromB++;
    }
    while (fromA < toA && fromB < toB && a[toA - 1] === b[toB - 1]) {
      toA--;
      toB--;
    }
    if (fromA === toA && fromB === toB) continue;
    if (fromA === toA || fromB === toB) {
      groups.push(new Change(fromA, toA, fromB, toB));
      continue;
    }
    const lines = toA - fromA + (toB - fromB);
    const inTime = () => budget.steps > 0 && Date.now() < budget.deadline;
    const found = inTime() ? myers(a, fromA, toA, b, fromB, toB, Math.min(MYERS_STEPS, budget.steps), budget) : null;
    if (found) {
      groups.push(...found);
      continue;
    }
    let anchors: [number, number][] = [];
    if (inTime() && budget.steps >= lines) {
      budget.steps -= lines;
      anchors = uniqueAnchors(a, fromA, toA, b, fromB, toB);
      if (anchors.length * MIN_ANCHOR_SHARE < lines) anchors = [];
    }
    if (!anchors.length) {
      const block = new Change(fromA, toA, fromB, toB);
      rough.add(block);
      groups.push(block);
      continue;
    }
    // Each anchor is the same line on both sides: diff the ranges between them
    // (most are empty when the anchors are dense: left out).
    let startA = fromA;
    let startB = fromB;
    for (const [lineA, lineB] of [...anchors, [toA, toB]]) {
      if (startA < lineA || startB < lineB) ranges.push([startA, lineA, startB, lineB]);
      startA = lineA + 1;
      startB = lineB + 1;
    }
  }
  return groups.sort((x, y) => x.fromA - y.fromA || x.fromB - y.fromB);
}

/** Start of the line `i` is in. */
const startOfLine = (text: string, i: number) => (i === 0 ? 0 : text.lastIndexOf("\n", i - 1) + 1);
/** Whether `i` is where a line of `text` ends (its `\n`, or the text's end). */
const lineEnd = (text: string, i: number) => i === text.length || text.charCodeAt(i) === 10;
/** Start of the line after the one `i` is in (past the end for the last line). */
function afterLine(text: string, i: number): number {
  const newline = text.indexOf("\n", i);
  return (newline < 0 ? text.length : newline) + 1;
}
/** How many lines of `text` start in `[from, to)`. */
function linesIn(text: string, from: number, to: number): number {
  let count = 0;
  for (let i = from; i < Math.min(to, text.length + 1); i++) if (lineStart(text, i)) count++;
  return count;
}

/**
 * How many lines CodeMirror shows for `change` on each side, as its chunks do
 * (`fromLine` and `toLine` in `@codemirror/merge`): a change that starts at a
 * line end on both sides starts on the next line, so a blank line added or
 * deleted next to blank lines can lose a line on screen. CodeMirror's own diff
 * does this too, for a few blank-line changes.
 */
function shownLines(a: string, b: string, change: Change): [number, number] {
  const { fromA, toA, fromB, toB } = change;
  const next = lineEnd(a, fromA) && lineEnd(b, fromB) && fromA < a.length && fromB < b.length;
  const startA = next ? fromA + 1 : startOfLine(a, fromA);
  const startB = next ? fromB + 1 : startOfLine(b, fromB);
  const whole = lineStart(a, toA) && lineStart(b, toB);
  const endA = whole ? toA : afterLine(a, toA);
  const endB = whole ? toB : afterLine(b, toB);
  return [linesIn(a, startA, endA), linesIn(b, startB, endB)];
}

/** How far back `wholeLines` may move a change through repeated text. */
const MAX_MOVE = 64;

/**
 * Lines added or deleted on one side only, from the start of their first line
 * to the start of the line after. If CodeMirror wouldn't show all of them (see
 * `shownLines`), moved back one character at a time while the text stays the
 * same (through blank lines, onto the line break before them), but not into
 * the previous change (`afterA`, `afterB`).
 */
function wholeLines(
  a: string,
  b: string,
  group: Change,
  afterA: number,
  afterB: number,
): Change {
  const added = group.fromA === group.toA;
  const want = added ? linesIn(b, group.fromB, group.toB) : linesIn(a, group.fromA, group.toA);
  const fits = (change: Change) => {
    const [shownA, shownB] = shownLines(a, b, change);
    return added ? shownA === 0 && shownB === want : shownA === want && shownB === 0;
  };
  let change = group;
  for (let move = 0; move <= MAX_MOVE; move++) {
    if (fits(change)) return change;
    const { fromA, toA, fromB, toB } = change;
    // The character before the change must be the change's last one, and
    // outside the previous change.
    if (fromA <= afterA || fromB <= afterB) break;
    const last = added ? b.charCodeAt(toB - 1) : a.charCodeAt(toA - 1);
    if (a.charCodeAt(fromA - 1) !== last) break;
    change = new Change(fromA - 1, toA - 1, fromB - 1, toB - 1);
  }
  return group;
}

/** Whether `x[fromX, fromX + n)` and `y[fromY, fromY + n)` are the same lines. */
function sameLines(x: number[], fromX: number, y: number[], fromY: number, n: number): boolean {
  for (let i = 0; i < n; i++) if (x[fromX + i] !== y[fromY + i]) return false;
  return true;
}

/**
 * When lines D moved past as many other lines E (A: D E, B: E D, or the other
 * way), two readings cost the same: D deleted and added again around E, or E
 * around D. Myers may keep the shorter one as unchanged (a `}` rather than
 * the statement it moved past); this keeps whichever has more characters.
 */
function keepLonger(groups: Change[], a: Lines, b: Lines): Change[] {
  const chars = (lines: Lines, from: number, to: number) => lines.starts[to] - lines.starts[from];
  const kept: Change[] = [];
  for (let i = 0; i < groups.length; i++) {
    const g = groups[i];
    const h = groups[i + 1];
    if (h && g.fromB === g.toB && h.fromA === h.toA) {
      // A: D E, B: E D. D deleted (g), E kept, D added (h).
      const n = g.toA - g.fromA;
      if (h.toB - h.fromB === n && h.fromA - g.toA === n && sameLines(a.ids, g.fromA, b.ids, h.fromB, n)) {
        if (chars(a, g.fromA, g.toA) > chars(a, g.toA, h.fromA)) {
          kept.push(new Change(g.fromA, g.fromA, g.fromB, h.fromB), new Change(g.toA, h.fromA, h.toB, h.toB));
          i++;
          continue;
        }
      }
    }
    if (h && g.fromA === g.toA && h.fromB === h.toB) {
      // A: E D, B: D E. D added (g), E kept, D deleted (h).
      const n = g.toB - g.fromB;
      if (h.toA - h.fromA === n && h.fromA - g.fromA === n && sameLines(b.ids, g.fromB, a.ids, h.fromA, n)) {
        if (chars(b, g.fromB, g.toB) > chars(a, g.fromA, h.fromA)) {
          kept.push(new Change(g.fromA, h.fromA, g.fromB, g.fromB), new Change(h.toA, h.toA, g.toB, h.fromB));
          i++;
          continue;
        }
      }
    }
    kept.push(g);
  }
  return kept;
}

/**
 * What `lineFirstDiff` knows about its groups and CodeMirror's changes don't
 * say: CodeMirror joins changes less than 3 characters apart (e.g. across a
 * blank line), also a whole block and a one-word edit. Both lists in order.
 */
export interface GroupMarks {
  /**
   * Groups whose characters weren't compared (rough, too large, or lines on
   * one side only): no changed words in them.
   */
  whole: Change[];
  /**
   * The changed words of the groups whose characters were compared, cleaned up
   * as CodeMirror does. Empty when `whole` is: its own changes will do.
   */
  words: Change[];
}

/**
 * The changes between `a` and `b`: lines first, then characters inside.
 * `marks`, if given, is filled in for `changedWordRanges`.
 */
export function lineFirstDiff(a: string, b: string, marks?: GroupMarks): readonly Change[] {
  const whole: Change[] = [];
  const compared: { at: Change; changes: Change[] }[] = [];
  const changes = groupChanges(a, b, whole, compared);
  if (marks) {
    marks.whole = whole;
    marks.words = [];
    for (const { at, changes } of whole.length ? compared : []) {
      const [textA, textB] = [a.slice(at.fromA, at.toA), b.slice(at.fromB, at.toB)];
      for (const c of presentableDiff(textA, textB, { override: () => changes })) {
        marks.words.push(new Change(c.fromA + at.fromA, c.toA + at.fromA, c.fromB + at.fromB, c.toB + at.fromB));
      }
    }
  }
  return changes;
}

/**
 * The changes of `lineFirstDiff`. Adds to `whole` the groups whose characters
 * weren't compared, and to `compared` the others, each with its changes counted
 * from the group's start.
 */
function groupChanges(
  a: string,
  b: string,
  whole: Change[],
  compared: { at: Change; changes: Change[] }[],
): Change[] {
  if (a === b) return [];
  const deadline = Date.now() + CHAR_TIMEOUT_MS;
  // Lines both share at the start and the end stay out of the tables.
  const [head, tail] = sharedEnds(a, b);
  const known = new Map<string, number>();
  const linesA = numberLines(a.slice(head, a.length - tail), known, MAX_LINES);
  const linesB = linesA && numberLines(b.slice(head, b.length - tail), known, MAX_LINES - linesA.ids.length);
  if (!linesA || !linesB) {
    // Over a million lines between the shared ends: one block.
    const block = new Change(head, a.length - tail, head, b.length - tail);
    whole.push(block);
    return [block];
  }
  const rough = new Set<Change>();
  const changes: Change[] = [];
  let afterA = -1;
  let afterB = -1;
  let charWork = CHAR_WORK;
  for (const group of keepLonger(lineGroups(linesA.ids, linesB.ids, rough), linesA, linesB)) {
    const fromA = head + linesA.starts[group.fromA];
    const toA = head + linesA.starts[group.toA];
    const fromB = head + linesB.starts[group.fromB];
    const toB = head + linesB.starts[group.toB];
    const at = new Change(fromA, toA, fromB, toB);
    const cost = Math.max(toA - fromA, toB - fromB) ** 2;
    if (fromA === toA || fromB === toB) {
      const lines = wholeLines(a, b, at, afterA, afterB);
      whole.push(lines);
      changes.push(lines);
    } else if (rough.has(group) || cost > charWork || Date.now() >= deadline) {
      // A rough block, too large, or no budget or time left: the whole
      // group, no words (`changedWordRanges` marks none for it).
      whole.push(at);
      changes.push(at);
    } else {
      charWork -= cost;
      const config = { scanLimit: CHAR_SCAN_LIMIT, timeout: deadline - Date.now() };
      const inside = diff(a.slice(fromA, toA), b.slice(fromB, toB), config).filter(
        (c) => c.fromA < c.toA || c.fromB < c.toB,
      );
      compared.push({ at, changes: inside });
      for (const c of inside) {
        changes.push(new Change(c.fromA + fromA, c.toA + fromA, c.fromB + fromB, c.toB + fromB));
      }
    }
    afterA = toA;
    afterB = toB;
  }
  return changes;
}
