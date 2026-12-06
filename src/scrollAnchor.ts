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
import { Chunk, type DiffConfig, diff, type MergeView } from "@codemirror/merge";
import { EditorSelection, Text } from "@codemirror/state";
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

/** UTF-16 code units that stand alone, i.e. not surrogate halves. */
const SYMBOLS = 0x10000 - 0x800;
const symbol = (n: number) => String.fromCharCode(n < 0xd800 ? n : n + 0x800);

/**
 * The two texts with each distinct line as one character, so a character
 * diff of them is a line diff: small (one step per line), and never thrown
 * off by long lines. `null` when there are too many distinct lines for that.
 */
function asSymbols(a: string[], b: string[]): [string, string] | null {
  const ids = new Map<string, string>();
  const encode = (lines: string[]) => {
    let out = "";
    for (const line of lines) {
      let id = ids.get(line);
      if (id === undefined) {
        if (ids.size >= SYMBOLS) return null;
        id = symbol(ids.size);
        ids.set(line, id);
      }
      out += id;
    }
    return out;
  };
  const sa = encode(a);
  const sb = sa === null ? null : encode(b);
  return sa === null || sb === null ? null : [sa, sb];
}

/** Changes between two texts, as ranges of line indexes (from 0). */
type LineChange = { fromA: number; toA: number; fromB: number; toB: number };

/** The line changes, or `null` when the texts must be compared the slow way. */
function lineChanges(a: string[], b: string[], config?: DiffConfig): LineChange[] | null {
  const symbols = asSymbols(a, b);
  return symbols ? [...diff(symbols[0], symbols[1], config)] : null;
}

/**
 * The same through CodeMirror's chunks, for texts with too many distinct
 * lines. Rougher: past its scan limit, a chunk can cover unchanged lines.
 */
function chunkChanges(a: string[], b: string[], config?: DiffConfig): LineChange[] {
  const ta = Text.of(a);
  const tb = Text.of(b);
  const line = (text: Text, pos: number) => (pos >= text.length + 1 ? text.lines : text.lineAt(pos).number - 1);
  return Chunk.build(ta, tb, config).map((c) => ({
    fromA: line(ta, c.fromA),
    toA: line(ta, c.toA),
    fromB: line(tb, c.fromB),
    toB: line(tb, c.toB),
  }));
}

/**
 * Maps line numbers (from 1) of `before` to `after`, by content. Builds the
 * comparison once, for any number of lines.
 */
export function lineMapper(before: string, after: string, config?: DiffConfig): (line: number) => Mapped {
  if (before === after) return (line) => ({ line, same: true });
  const a = splitLines(before);
  const b = splitLines(after);
  const changes = lineChanges(a, b, config) ?? chunkChanges(a, b, config);
  return (line) => {
    const index = Math.min(Math.max(line, 1), a.length) - 1;
    // Before the first change, a line stays; after a change, it moves by what
    // that change added or removed.
    let to = index;
    let same = true;
    for (const change of changes) {
      if (index < change.fromA) break;
      if (index < change.toA) {
        to = change.fromB;
        same = false;
        break;
      }
      to = index + (change.toB - change.toA);
    }
    return { line: Math.min(Math.max(to, 0), b.length - 1) + 1, same };
  };
}

/** Where line `line` (from 1) of `before` is in `after`; see `lineMapper`. */
export function mapLine(before: string, after: string, line: number, config?: DiffConfig): number {
  return lineMapper(before, after, config)(line).line;
}

export type Side = "a" | "b";

/** One side's first line at the top of the view, and the px scrolled into it. */
interface SideTop {
  line: number;
  offset: number;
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
  return { line: line.number, offset: Math.max(0, visibleTop - lineTop) };
}

/** Reads where `merge` is scrolled to and which side has the focus, before it's destroyed. */
export function readAnchor(
  merge: MergeView,
  paths: string,
  texts: { a: string; b: string },
): ViewAnchor {
  const scroller = scrolled(merge.dom);
  let top: ViewAnchor["top"] = null;
  if (scroller) {
    const visibleTop = scroller.getBoundingClientRect().top;
    top = { a: sideTop(merge.a, visibleTop, true), b: sideTop(merge.b, visibleTop, true) };
    // Folded lines on both sides: the line where the fold starts.
    if (!top.a && !top.b) top.b = sideTop(merge.b, visibleTop, false);
  }
  let focus: ViewAnchor["focus"] = null;
  for (const side of ["a", "b"] as const) {
    const editor = merge[side];
    if (!editor.hasFocus) continue;
    const head = editor.state.selection.main.head;
    const line = editor.state.doc.lineAt(head);
    focus = { side, line: line.number, column: head - line.from };
  }
  return { paths, texts, top, focus };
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
  config?: DiffConfig,
): () => void {
  // One comparison per side, shared by the focus and the scroll.
  const mappers: Partial<Record<Side, (line: number) => Mapped>> = {};
  const mapped = (side: Side, line: number) => {
    mappers[side] ??= lineMapper(anchor.texts[side], texts[side], config);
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
  const frame = requestAnimationFrame(() => {
    merge[side].dispatch({
      effects: EditorView.scrollIntoView(line.from, { y: "start", x: "nearest", yMargin: -offset }),
    });
  });
  return () => cancelAnimationFrame(frame);
}
