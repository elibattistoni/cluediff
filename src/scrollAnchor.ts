/**
 * Keeps the same lines in view when a Refresh rebuilds the diff of a file
 * that changed (T150). An unchanged file isn't rebuilt at all: `TextDiff`
 * rebuilds only when a text differs.
 *
 * The anchor is the first line shown at the top, on side B (A when only A
 * has the file), and how far into it the view was scrolled. After the
 * rebuild, that line is found again by content (Elisa's choice): the old and
 * new text of that side are compared, so lines added or removed above it
 * move it, and the same code stays at the top. A line that was changed or
 * deleted maps to where its change starts in the new text.
 */
import { Chunk, type DiffConfig, type MergeView } from "@codemirror/merge";
import { EditorSelection, Text } from "@codemirror/state";
import { EditorView } from "@codemirror/view";

/** CodeMirror's own line breaks: `\n`, `\r\n` and a lone `\r`. */
const LINE_BREAK = /\r\n?|\n/;

const toText = (text: string) => Text.of(text.split(LINE_BREAK));

/**
 * Where line `line` (from 1) of `before` is in `after`, matched by content.
 * Lines added or removed above it move it; a changed or deleted line goes to
 * the start of its change in `after`. Line numbers outside `before` are
 * clamped.
 */
export function mapLine(before: string, after: string, line: number, config?: DiffConfig): number {
  if (before === after) return line;
  const a = toText(before);
  const b = toText(after);
  const from = a.line(Math.min(Math.max(line, 1), a.lines)).from;
  // Before the first change, a position stays; after a change, it moves by
  // what that change added or removed (chunk positions are absolute).
  let to = from;
  for (const chunk of Chunk.build(a, b, config)) {
    if (from < chunk.fromA) break;
    to = from < chunk.toA ? chunk.fromB : from + (chunk.toB - chunk.toA);
    if (from < chunk.toA) break;
  }
  return b.lineAt(Math.min(Math.max(to, 0), b.length)).number;
}

export type Side = "a" | "b";

/** The side whose lines anchor the view: B, or A when only A has text (a deleted file). */
export function anchorSide(oldText: string, newText: string): Side {
  return newText === "" && oldText !== "" ? "a" : "b";
}

/** What a rebuild needs to show the same place again. */
export interface ViewAnchor {
  /** The file and the side the anchor belongs to: restored only for the same ones. */
  paths: string;
  side: Side;
  /** That side's text, to find the line in the new one. */
  text: string;
  /** The first line at the top of the view (from 1), and the px scrolled into it. */
  top: { line: number; offset: number } | null;
  /** The side with the keyboard focus, and the line and column of its cursor. */
  focus: { side: Side; text: string; line: number; column: number } | null;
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

/** Reads where `merge` is scrolled to and which side has the focus, before it's destroyed. */
export function readAnchor(
  merge: MergeView,
  paths: string,
  texts: { a: string; b: string },
): ViewAnchor {
  const side = anchorSide(texts.a, texts.b);
  const view = merge[side];
  const scroller = scrolled(merge.dom);
  let top: ViewAnchor["top"] = null;
  if (scroller) {
    const visibleTop = scroller.getBoundingClientRect().top;
    const block = view.lineBlockAtHeight(visibleTop - view.documentTop);
    const line = view.state.doc.lineAt(block.from);
    // The cursor's top, as `scrollIntoView` measures it on the way back;
    // the block's top when the line isn't drawn (folded away).
    const lineTop = view.coordsAtPos(line.from, 1)?.top ?? view.documentTop + block.top;
    top = { line: line.number, offset: Math.max(0, visibleTop - lineTop) };
  }
  let focus: ViewAnchor["focus"] = null;
  for (const focused of ["a", "b"] as const) {
    const editor = merge[focused];
    if (!editor.hasFocus) continue;
    const head = editor.state.selection.main.head;
    const line = editor.state.doc.lineAt(head);
    focus = { side: focused, text: texts[focused], line: line.number, column: head - line.from };
  }
  return { paths, side, text: texts[side], top, focus };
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
  const { focus } = anchor;
  const active = document.activeElement;
  if (focus && (active === null || active === document.body)) {
    const editor = merge[focus.side];
    const doc = editor.state.doc;
    const line = doc.line(Math.min(mapLine(focus.text, texts[focus.side], focus.line, config), doc.lines));
    const head = line.from + Math.min(focus.column, line.length);
    editor.dispatch({ selection: EditorSelection.cursor(head) });
    editor.focus();
  }
  const { top } = anchor;
  if (!top) return () => {};
  const view = merge[anchor.side];
  const doc = view.state.doc;
  const line = doc.line(Math.min(mapLine(anchor.text, texts[anchor.side], top.line, config), doc.lines));
  const frame = requestAnimationFrame(() => {
    view.dispatch({
      effects: EditorView.scrollIntoView(line.from, { y: "start", x: "nearest", yMargin: -top.offset }),
    });
  });
  return () => cancelAnimationFrame(frame);
}
