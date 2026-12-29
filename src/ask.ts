/**
 * "Ask why" (T330), the parts without React: which lines a selection covers,
 * what the card says about them, and the mark on the asked lines.
 *
 * The page sends only the side and the line numbers: the backend reads the
 * lines, the file's diff and the commit message (or the pull request's title
 * and description) itself (see `Backend.askWhy`).
 */
import {
  EditorSelection,
  type EditorState,
  RangeSetBuilder,
  StateEffect,
  StateField,
  type Text,
  type TransactionSpec,
} from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView } from "@codemirror/view";
import type { AgentKind, AskAnswer, AskLines } from "./backend";

/** The agents, in the order the card offers them (as the backend lists them). */
export const AGENTS: readonly AgentKind[] = ["claude", "codex"];

/** The agent's name, for the card's texts. */
export function agentName(agent: AgentKind): string {
  return agent === "codex" ? "Codex" : "Claude Code";
}

/**
 * "Claude Code (Sonnet)": the agent, named with the model ClueDiff asks it
 * for. Claude Code is always asked for Sonnet (`--model sonnet`, `OPTIONS` in
 * `src-tauri/src/ask/agent.rs`), Codex for GPT-6.2-Sol (`MODEL` in
 * `src-tauri/src/ask/codex.rs`): keep them in step.
 */
export function agentWithModel(agent: AgentKind): string {
  return `${agentName(agent)} (${agent === "claude" ? "Sonnet" : "GPT-6.2-Sol"})`;
}

/** The choice saves in flight: each waits for the one before (see `saveChoice`). */
let choices: Promise<unknown> = Promise.resolve();

/**
 * Saves a choice of agent after those still being saved, so quick switches
 * are kept in the order they were made (review of PR #88). A save that fails
 * doesn't stop the next one.
 */
export function saveChoice(save: () => Promise<void>): Promise<void> {
  const saved = choices.then(save);
  choices = saved.catch(() => {});
  return saved;
}

/** Reads the agents once every choice made so far is saved, so a card opened at once sees it. */
export function afterChoices<T>(read: () => Promise<T>): Promise<T> {
  return choices.then(read);
}

/** Ask why is a preview in R1.0 (T292): the card's header tag says so, and this when pointed at. */
export const PREVIEW_NOTE = "A preview: how it works may change in later versions.";

/** Instead of the question, when the diff's comparison was dropped. */
export const DROPPED_NOTE =
  "Ask why isn't available for this diff: it is older than the comparisons ClueDiff keeps. Reload, then ask.";

/** In the card when no agent is installed: what to do. */
export const NO_AGENT =
  "Ask why needs Claude Code or Codex. Install one of them and sign in, then open this card again.";
/** The question the card starts with. */
export const DEFAULT_QUESTION = "Why was this changed?";
/** Most lines one ask may be about, and most characters of its question: the backend's limits. */
export const MAX_ASK_LINES = 400;
export const MAX_QUESTION_CHARS = 2000;

/** A run of whole lines, counted from 1, both included. */
export interface LineRange {
  firstLine: number;
  lastLine: number;
}

/**
 * The lines the editor's selection covers, or `null` without one (a cursor
 * alone selects nothing). A selection that ends at the very start of a line
 * doesn't cover that line: selecting one line by dragging to the start of the
 * next, or with a triple click, means that one line.
 */
export function selectedLines(state: EditorState): LineRange | null {
  const { from, to, empty } = state.selection.main;
  if (empty) return null;
  const first = state.doc.lineAt(from);
  let last = state.doc.lineAt(to);
  if (to === last.from && last.number > first.number) last = state.doc.line(last.number - 1);
  return { firstLine: first.number, lastLine: last.number };
}

/**
 * Where the editor's selection ends, when it covers just `lines`: the
 * "Ask why" button goes under the row of text it ends on (CD-383). With
 * Wrap lines on, that row can be far above the bottom of a long line.
 * `null` when the selection covers other lines, or ends at the start of
 * the line after them (a triple click): then the button goes under the
 * whole last line.
 */
export function selectionEnd(state: EditorState, lines: LineRange): number | null {
  const covered = selectedLines(state);
  if (covered?.firstLine !== lines.firstLine || covered.lastLine !== lines.lastLine) return null;
  const { to } = state.selection.main;
  return state.doc.lineAt(to).number === lines.lastLine ? to : null;
}

/**
 * The selection to offer "Ask why" for, after `side`'s editor reported its
 * selection (`lines`, or `null` for none). The one made last counts. When
 * the user moves the cursor in one side (`byUser`: a click or a key), the
 * other side's pick goes too (CD-382), and that side's selection is cleared
 * (`clearSelection`): one selection at a time, and the button with it. A
 * change that isn't the user's (the file read again) keeps it.
 */
export function nextPick(
  current: AskLines | null,
  side: AskLines["side"],
  lines: LineRange | null,
  byUser: boolean,
): AskLines | null {
  if (lines) return { side, ...lines };
  return current?.side === side || byUser ? null : current;
}

/**
 * What clears the other side's selection when the user moves the cursor in
 * one side (CD-382, see `nextPick`): its cursor stays where the selection
 * ended, and nothing scrolls. `null` when it has no selection.
 */
export function clearSelection(state: EditorState): TransactionSpec | null {
  const { head, empty } = state.selection.main;
  if (empty && state.selection.ranges.length === 1) return null;
  return { selection: EditorSelection.cursor(head) };
}

/** Whether `one` and `other` are the same lines of the same side. */
export function sameLines(one: AskLines | null | undefined, other: AskLines | null | undefined) {
  if (!one || !other) return false;
  return (
    one.side === other.side && one.firstLine === other.firstLine && one.lastLine === other.lastLine
  );
}

/**
 * The lines the "Ask why" button is for, or `null` for no button (CD-381):
 * the latest selection (`pick`), once the pointer is released (`selecting`
 * is false). It shows also while a card is open, so a new selection can be
 * asked about; not for the open card's own lines (`cardLines`).
 */
export function buttonLines(
  pick: AskLines | null,
  selecting: boolean,
  cardLines: AskLines | null | undefined,
): AskLines | null {
  if (selecting || !pick || sameLines(pick, cardLines)) return null;
  return pick;
}

/**
 * Whether a click outside the card closes it (CD-381): only when nothing
 * would be lost, so the question is the suggested one and nothing was
 * asked yet. A typed question, an ask still running, an answer or an error
 * keep the card open until Esc or Close: the user may be clicking around
 * the code while reading it.
 */
export function closesOnOutsideClick(card: { question: string; phase: AskPhase }): boolean {
  return card.phase.kind === "compose" && card.question === DEFAULT_QUESTION;
}

export function lineCount(lines: LineRange): number {
  return lines.lastLine - lines.firstLine + 1;
}

/** "line 12 of B" or "lines 12–18 of B". */
export function linesLabel(lines: AskLines): string {
  const side = lines.side.toUpperCase();
  return lines.firstLine === lines.lastLine
    ? `line ${lines.firstLine} of ${side}`
    : `lines ${lines.firstLine}–${lines.lastLine} of ${side}`;
}

/**
 * Where the reason for the change may be written, which an ask sends too:
 * B's commit message, a whole pull request's title and description (its
 * newest commit's message explains only a part), or nowhere: a worktree has
 * none.
 */
export type AskReason = "commit" | "pull" | null;

const REASONS = { commit: "B's commit message", pull: "the pull request's title and description" };

/**
 * What an ask sends and where, said before it is sent, in few words: the
 * card's header names the lines and says it is a preview. Of a
 * large file only the part around the lines goes (see docs/architecture.md, "Ask why"): "the
 * file" says more, never less. The path is named because it can hold private
 * names the code doesn't (CD-420); a renamed file's old path goes too, which
 * the guide says ("Learn more").
 */
export function sentNote(reason: AskReason, agent: AgentKind): string {
  const what = reason
    ? `your question, these lines, the file, its path, its diff and ${REASONS[reason]}`
    : "your question, these lines, the file, its path and its diff";
  return `Sends ${what} to ${agentWithModel(agent)}, on your account, only when you ask.`;
}

/** Why these lines and this question can't be asked, or `null` when they can. */
export function cannotAsk(lines: AskLines, question: string): string | null {
  if (lineCount(lines) > MAX_ASK_LINES) return `Select at most ${MAX_ASK_LINES} lines to ask about.`;
  if (question.trim() === "") return "Type a question.";
  if ([...question.trim()].length > MAX_QUESTION_CHARS) {
    return `The question is longer than ${MAX_QUESTION_CHARS.toLocaleString("en")} characters.`;
  }
  return null;
}

/**
 * What the card shows: the question to edit, the wait for `agent`, its
 * answer, or what went wrong. An `example` answer is one written for the
 * online demo (see `AskExample`), not an agent's: it has no `agent`.
 */
export type AskPhase =
  | { kind: "compose" }
  | { kind: "asking"; ticket: number; agent: AgentKind }
  | { kind: "answer"; answer: AskAnswer; agent?: AgentKind; example?: boolean }
  | { kind: "error"; error: string };

/**
 * A prepared "ask why" for the online demo (T220): a question about some
 * lines of a file, with an answer written for the demo. A dot marks the
 * lines; clicking it opens the card with both, labelled as an example. The
 * lines are given by their text, so the dot goes wherever the file shown
 * has them, and nowhere when it doesn't.
 */
export interface AskExample {
  /** The file's path in B (`ChangedFile.path`). */
  path: string;
  side: AskLines["side"];
  /** The lines' text, in order, without line ends. */
  lines: readonly string[];
  /**
   * Lines the other side must have too: the change the answer describes. The
   * dot doesn't show on another comparison that has `lines` in a different
   * change (another branch as A, say).
   */
  otherLines?: readonly string[];
  question: string;
  answer: string;
}

/** Under an example answer, in place of the note under an agent's answer. */
export const EXAMPLE_NOTE =
  "An example written for this demo. In the app, your own Claude Code or Codex answers here. It " +
  "works the answer out from the diff, so treat it as a likely reason, not a fact.";

/** Where `lines` first appear in `doc`, one after another, or `null`. */
export function findLines(doc: Text, lines: readonly string[]): LineRange | null {
  if (lines.length === 0) return null;
  for (let first = 1; first + lines.length - 1 <= doc.lines; first++) {
    if (lines.every((text, n) => doc.line(first + n).text === text)) {
      return { firstLine: first, lastLine: first + lines.length - 1 };
    }
  }
  return null;
}

/**
 * The top of the card (or its button), in px of the scrolling area: under
 * the lines (`under`), unless it would reach past `end`, the bottom of the
 * diff, and so add empty room under the last line. Then above them, ending
 * at `over`, when it fits there and in view (from `visibleTop`, the
 * scrolling area's scroll position): a long selection that starts off
 * screen keeps it under its last line, where the user is.
 */
export function cardTop(
  under: number,
  over: number,
  height: number,
  end: number,
  visibleTop: number,
): number {
  if (under + height <= end || over - height < Math.max(0, visibleTop)) return under;
  return over - height;
}

/**
 * The left of the card (or its button), in px of the scrolling area: at
 * `start`, the start of the side's text, moved left only as far as its own
 * `width` needs to end `gap` px before the area's right edge (`room`). So
 * with a narrow side B the card reaches over A, and its small button stays
 * under the lines (CD-446).
 */
export function placeLeft(start: number, width: number, room: number, gap: number): number {
  return Math.max(gap, Math.min(start, room - width - gap));
}

/** A point, or how far something moves, in px. */
export interface Point {
  x: number;
  y: number;
}

/** A width and a height, in px. */
export interface Size {
  width: number;
  height: number;
}

/**
 * Where a card the user moved goes (CD-477): at `at`, its top left counted
 * from the top left of the visible part of the diff (`view`), or as near as
 * keeps the whole card in view, `gap` px from the edges. A card larger than
 * the view keeps its top left in it: the header, which moves and closes it.
 */
export function keepInView(at: Point, card: Size, view: Size, gap: number): Point {
  return {
    x: Math.round(Math.max(gap, Math.min(at.x, view.width - card.width - gap))),
    y: Math.round(Math.max(gap, Math.min(at.y, view.height - card.height - gap))),
  };
}

/** How far an arrow key moves the card, and with Shift, in px. */
export const MOVE_STEP = 16;
export const MOVE_BIG_STEP = 64;

/** How far a key moves the card, or `null` when it isn't an arrow key alone or with Shift. */
export function moveKey(event: {
  key: string;
  shiftKey: boolean;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
}): Point | null {
  if (event.altKey || event.ctrlKey || event.metaKey) return null;
  const step = event.shiftKey ? MOVE_BIG_STEP : MOVE_STEP;
  switch (event.key) {
    case "ArrowLeft":
      return { x: -step, y: 0 };
    case "ArrowRight":
      return { x: step, y: 0 };
    case "ArrowUp":
      return { x: 0, y: -step };
    case "ArrowDown":
      return { x: 0, y: step };
    default:
      return null;
  }
}

/** How far the pointer goes before a press on the card's header is a drag, in px. */
const DRAG_START = 4;

/** Whether a press that went `by` is a drag: a click with a trembling hand moves nothing. */
export function isDrag(by: Point): boolean {
  return Math.hypot(by.x, by.y) >= DRAG_START;
}

/**
 * How far to scroll the scrolling area down so that what is placed at `top`,
 * `height` px tall, ends in view (CD-369): 0 when it already does. Under the
 * last line of a selection that ends at the bottom edge of the view, the
 * button would otherwise wait out of sight. `visibleTop` and `visibleHeight`
 * are the scrolling area's scroll position and height.
 *
 * Only when its top is in view or at most `reach` px below it: right under
 * lines at the bottom edge. Further down (under a long wrapped line, or a
 * selection that ends far from where the user is), scrolling there would
 * take the lines just selected out of view. Never so far that its top leaves
 * the view, and never when its top is above the view: the user has scrolled
 * away from it.
 */
export function scrollToShow(
  top: number,
  height: number,
  visibleTop: number,
  visibleHeight: number,
  reach: number,
): number {
  const bottom = visibleTop + visibleHeight;
  const below = top + height - bottom;
  if (below <= 0 || top > bottom + reach) return 0;
  return Math.max(0, Math.min(below, top - visibleTop));
}

/** What `cardTakesFocus` needs of an element. */
interface Holder {
  contains(other: never): boolean;
}

/**
 * Whether the card takes the keyboard focus when what it shows changes (the
 * wait, the answer, an error). `active` is the element that has the focus
 * now, `body` the page's body, where the focus falls back to when the
 * control that had it is removed. The card takes it then, and keeps it if
 * it was inside the card. An answer that arrives while the user is
 * elsewhere, back in the diff, leaves the focus there.
 */
export function cardTakesFocus<E extends Holder>(
  active: E | null,
  body: E,
  card: Holder | null,
): boolean {
  return active === null || active === body || (card?.contains(active as never) ?? false);
}

let lastTicket = 0;

/** A number for a new ask: the backend stops an ask by it. */
export function nextTicket(): number {
  lastTicket += 1;
  return lastTicket;
}

/** Marks the lines an open card is about (`null`: none). */
export const setAskedLines = StateEffect.define<LineRange | null>();

const askedLine = Decoration.line({ class: "wl-askedLine" });

/**
 * The mark on the asked lines: they stay marked while the card is open, when
 * the focus (and with it the selection's highlight) is in the card. More
 * lines than can be asked about get no marks: the card only says so, and a
 * whole large file selected would mean a mark for each of its lines.
 */
export const askedLines = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, transaction) {
    let next = marks.map(transaction.changes);
    for (const effect of transaction.effects) {
      if (!effect.is(setAskedLines)) continue;
      const builder = new RangeSetBuilder<Decoration>();
      if (effect.value && lineCount(effect.value) <= MAX_ASK_LINES) {
        const doc = transaction.state.doc;
        const last = Math.min(effect.value.lastLine, doc.lines);
        for (let n = Math.max(1, effect.value.firstLine); n <= last; n++) {
          const { from } = doc.line(n);
          builder.add(from, from, askedLine);
        }
      }
      next = builder.finish();
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});
