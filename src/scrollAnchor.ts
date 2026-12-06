/**
 * Keeps the same lines in view when a Refresh rebuilds the diff of a file
 * that changed (T150). An unchanged file isn't rebuilt at all: `TextDiff`
 * rebuilds only when a text differs.
 *
 * The anchor is the first line shown at the top of each side, and how far
 * into it the view was scrolled. After the rebuild, that line is found again
 * by content (Elisa's choice): the old and new text of that side are compared
 * line by line, so lines added or removed above it move it, and the same code
 * stays at the top. A line that was changed or deleted maps to where its
 * change starts in the new text.
 */
import type { MergeView } from "@codemirror/merge";
import { EditorSelection, type Line } from "@codemirror/state";
import { BlockType, EditorView } from "@codemirror/view";

/** CodeMirror's own line breaks: `\n`, `\r\n` and a lone `\r`. */
const LINE_BREAK = /\r\n?|\n/;

const splitLines = (text: string) => text.split(LINE_BREAK);

/** Where a line went: its number in the new text, and whether it is still the same line. */
export interface Mapped {
  line: number;
  /** The line itself is unchanged (only lines around it may have moved). */
  same: boolean;
}

/** Lines around a line that also have to match, to tell repeated lines apart. */
const CONTEXT = 3;
/** How far from a line to look for a line that appears once on each side, to see how far it moved. */
const SHIFT_WINDOW = 500;

/**
 * Maps line numbers (from 1) of `before` to `after`, by content, without a
 * full diff: a few passes over the lines, however large or repetitive the
 * file (a diff can take seconds, or give up and call a whole range changed).
 *
 * Lines both texts share at the start and the end map exactly. In between,
 * a line goes to the same line of text in the new middle whose neighbours
 * match best, the nearest to its expected place on a tie. The expected
 * place follows the nearest line that appears exactly once in each middle
 * (how far that one moved), so a duplicated block isn't confused with its
 * copy; without one, the same relative place in the middle. A line that
 * changed goes after its nearest unchanged line above (or before the one
 * below), within the new middle; else to the same relative place in it.
 */
export function lineMapper(before: string, after: string): (line: number) => Mapped {
  if (before === after) return (line) => ({ line, same: true });
  const a = splitLines(before);
  const b = splitLines(after);
  const shortest = Math.min(a.length, b.length);
  let prefix = 0;
  while (prefix < shortest && a[prefix] === b[prefix]) prefix++;
  let suffix = 0;
  while (suffix < shortest - prefix && a[a.length - 1 - suffix] === b[b.length - 1 - suffix]) suffix++;
  // The middles that differ: a[prefix, endA) and b[prefix, endB).
  const endA = a.length - suffix;
  const endB = b.length - suffix;

  // Lines that appear once in each middle: where they are in the new one.
  const countA = new Map<string, number>();
  for (let i = prefix; i < endA; i++) countA.set(a[i], (countA.get(a[i]) ?? 0) + 1);
  const onceB = new Map<string, number>();
  const seenB = new Set<string>();
  for (let j = prefix; j < endB; j++) {
    if (seenB.has(b[j])) onceB.delete(b[j]);
    else {
      seenB.add(b[j]);
      onceB.set(b[j], j);
    }
  }
  /** How far the nearest line found once on each side moved, if there is one near `i`. */
  const localShift = (i: number): number | null => {
    for (let k = 0; k <= SHIFT_WINDOW; k++) {
      for (const j of k === 0 ? [i] : [i - k, i + k]) {
        if (j < prefix || j >= endA || countA.get(a[j]) !== 1) continue;
        const to = onceB.get(a[j]);
        if (to !== undefined) return to - j;
      }
    }
    return null;
  };
  const expected = (i: number) => {
    const shift = localShift(i);
    if (shift !== null) return i + shift;
    return endA === prefix ? prefix : prefix + Math.round(((i - prefix) * (endB - prefix)) / (endA - prefix));
  };
  const neighbours = (i: number, j: number) => {
    let score = 0;
    for (let k = 1; k <= CONTEXT; k++) {
      if (i - k >= 0 && j - k >= 0 && a[i - k] === b[j - k]) score++;
      if (i + k < a.length && j + k < b.length && a[i + k] === b[j + k]) score++;
    }
    return score;
  };
  /** Where line index `i` of `a` is in `b`, or -1 if its text isn't there. */
  const locate = (i: number): number => {
    if (i < prefix) return i;
    if (i >= endA) return i + (endB - endA);
    const near = expected(i);
    let best = -1;
    let bestScore = -1;
    let bestDistance = Infinity;
    for (let j = prefix; j < endB; j++) {
      if (b[j] !== a[i]) continue;
      const score = neighbours(i, j);
      const distance = Math.abs(j - near);
      if (score > bestScore || (score === bestScore && distance < bestDistance)) {
        [best, bestScore, bestDistance] = [j, score, distance];
      }
    }
    return best;
  };
  // A changed line stays within the new middle (or on the line after it).
  const within = (j: number) => Math.min(Math.max(j, prefix), endB, b.length - 1);

  return (line) => {
    const index = Math.min(Math.max(line, 1), a.length) - 1;
    const found = locate(index);
    if (found >= 0) return { line: found + 1, same: true };
    for (let k = 1; k <= CONTEXT; k++) {
      const above = index - k >= 0 ? locate(index - k) : -1;
      if (above >= 0) return { line: within(above + k) + 1, same: false };
      const below = index + k < a.length ? locate(index + k) : -1;
      if (below >= 0) return { line: within(below - k) + 1, same: false };
    }
    return { line: within(expected(index)) + 1, same: false };
  };
}

/** Where line `line` (from 1) of `before` is in `after`; see `lineMapper`. */
export function mapLine(before: string, after: string, line: number): number {
  return lineMapper(before, after)(line).line;
}

export type Side = "a" | "b";

/** One side's first line at the top of the view, and the px scrolled into it. */
interface SideTop {
  line: number;
  offset: number;
  /** The line's drawn height, to scale `offset` if it wraps differently later. */
  height: number;
}

/**
 * The height CodeMirror has for a line's text, drawn or not: without a
 * spacer or other block drawn above it in the same line block. 0 when the
 * text's own part can't be told apart.
 */
function lineTextHeight(view: EditorView, pos: number): number {
  const block = view.lineBlockAt(pos);
  if (!Array.isArray(block.type)) return block.type === BlockType.Text ? block.height : 0;
  return block.type.find((part) => part.type === BlockType.Text)?.height ?? 0;
}

/** The drawn height of a line's text (all its wrapped rows), if it is drawn. */
function textHeight(view: EditorView, line: Line): number | null {
  const top = view.coordsAtPos(line.from, 1)?.top;
  const bottom = view.coordsAtPos(line.to, -1)?.bottom;
  return top === undefined || bottom === undefined ? null : bottom - top;
}

/** What a rebuild needs to show the same place again. */
export interface ViewAnchor {
  /** The file the anchor belongs to: restored only for the same one. */
  paths: string;
  /** Each side's text, to find its lines in the new one. */
  texts: { a: string; b: string };
  /**
   * Each side's top line, if a line of text is at the top there (not a
   * spacer lining it up with a longer change on the other side).
   */
  top: { a: SideTop | null; b: SideTop | null } | null;
  /** The side with the keyboard focus, and the line and column of its cursor. */
  focus: { side: Side; line: number; column: number } | null;
}

/**
 * The element that scrolls the merge view down, if any: the merge view itself
 * or one around it (in the app, `.merge`). Not the page: it never scrolls.
 */
function scrolled(element: HTMLElement): HTMLElement | null {
  for (let e: HTMLElement | null = element; e && e !== document.body; e = e.parentElement) {
    if (e.scrollTop > 0) return e;
  }
  return null;
}

/** The line of text at `visibleTop` on one side, or `null` for a spacer or folded lines. */
function sideTop(view: EditorView, visibleTop: number, textOnly: boolean): SideTop | null {
  const height = visibleTop - view.documentTop;
  const element = view.elementAtHeight(height);
  if (textOnly && element.type !== BlockType.Text) return null;
  const line = view.state.doc.lineAt(textOnly ? element.from : view.lineBlockAtHeight(height).from);
  // The cursor's top, as `scrollIntoView` measures it on the way back; the
  // block's top when the line isn't drawn (folded away).
  const lineTop = view.coordsAtPos(line.from, 1)?.top ?? view.documentTop + view.lineBlockAt(line.from).top;
  const offset = Math.max(0, visibleTop - lineTop);
  return { line: line.number, offset, height: textHeight(view, line) ?? 0 };
}

/**
 * Each side's line at the top of `merge`, as the user sees it. Read while
 * they scroll, not when the view is destroyed: by then React has already
 * applied the new layout (e.g. A wider once B lost the file), and the lines
 * have wrapped again.
 */
export function readTop(merge: MergeView): ViewAnchor["top"] {
  const scroller = scrolled(merge.dom);
  if (!scroller) return null;
  const visibleTop = scroller.getBoundingClientRect().top;
  const top = { a: sideTop(merge.a, visibleTop, true), b: sideTop(merge.b, visibleTop, true) };
  // Folded lines on both sides: the line where the fold starts.
  if (!top.a && !top.b) top.b = sideTop(merge.b, visibleTop, false);
  return top;
}

/** The side with the keyboard focus, and its cursor's line and column; read before the view is destroyed. */
export function readFocus(merge: MergeView): ViewAnchor["focus"] {
  for (const side of ["a", "b"] as const) {
    const editor = merge[side];
    if (!editor.hasFocus) continue;
    const head = editor.state.selection.main.head;
    const line = editor.state.doc.lineAt(head);
    return { side, line: line.number, column: head - line.from };
  }
  return null;
}

/**
 * The side whose top line is shown again: B, unless B had a spacer at the
 * top, or has no text any more while A does (the file was deleted).
 */
export function restoreSide(
  top: { a: unknown; b: unknown },
  texts: { a: string; b: string },
): Side | null {
  const a = top.a !== null;
  const b = top.b !== null;
  if (b && (texts.b !== "" || !a || texts.a === "")) return "b";
  return a ? "a" : null;
}

/**
 * Shows `anchor`'s place in the rebuilt `merge`. The focus comes back at
 * once, and only if it was dropped to the page (nothing else took it). The
 * scroll waits for the merge view's first measure, which lines the two sides
 * up with spacers; returns a function that cancels it.
 */
export function restoreAnchor(
  merge: MergeView,
  anchor: ViewAnchor,
  texts: { a: string; b: string },
): () => void {
  // One comparison per side, shared by the focus and the scroll.
  const mappers: Partial<Record<Side, (line: number) => Mapped>> = {};
  const mapped = (side: Side, line: number) => {
    mappers[side] ??= lineMapper(anchor.texts[side], texts[side]);
    const doc = merge[side].state.doc;
    const result = mappers[side](line);
    return { line: doc.line(Math.min(result.line, doc.lines)), same: result.same };
  };

  const { focus } = anchor;
  const active = document.activeElement;
  if (focus && (active === null || active === document.body)) {
    const { line } = mapped(focus.side, focus.line);
    const editor = merge[focus.side];
    editor.dispatch({ selection: EditorSelection.cursor(line.from + Math.min(focus.column, line.length)) });
    editor.focus();
  }

  const side = anchor.top && restoreSide(anchor.top, texts);
  const top = side && anchor.top?.[side];
  if (!side || !top) return () => {};
  const { line, same } = mapped(side, top.line);
  // Into a line that changed, the old offset means nothing (a wrapped line
  // may be shorter now): its top.
  const offset = same ? top.offset : 0;
  const view = merge[side];
  const scrollTo = (into: number) =>
    view.dispatch({
      effects: EditorView.scrollIntoView(line.from, { y: "start", x: "nearest", yMargin: -into }),
    });
  let frame = requestAnimationFrame(() => {
    // First at most as far into the line as CodeMirror thinks it is tall, so
    // the line stays drawn; exact for a line that doesn't wrap.
    const first = Math.min(offset, Math.max(0, lineTextHeight(view, line.from) - 1));
    scrollTo(first);
    if (offset === 0) return;
    // Once it is drawn, the offset it should have: scaled to its new height
    // if it wraps into fewer or more rows now (e.g. A got wider when B lost
    // the file). Not drawn after all: it stays where the first step put it.
    frame = requestAnimationFrame(() => {
      const height = textHeight(view, line);
      if (height === null) return;
      const scaled = top.height > 0 ? Math.round((offset * height) / top.height) : offset;
      const wanted = Math.min(scaled, Math.max(0, height - 1));
      if (Math.abs(wanted - first) >= 1) scrollTo(wanted);
    });
  });
  return () => cancelAnimationFrame(frame);
}
