import type { MergeView } from "@codemirror/merge";
import { Compartment, RangeSetBuilder, StateEffect } from "@codemirror/state";
import { EditorView, GutterMarker, gutter } from "@codemirror/view";
import { type CSSProperties, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  type AskExample,
  type AskPhase,
  type AskReason,
  afterChoices,
  askedLines,
  buttonLines,
  cardTop,
  clearSelection,
  closesOnOutsideClick,
  DEFAULT_QUESTION,
  findLines,
  keepInView,
  linesLabel,
  nextPick,
  nextTicket,
  type Point,
  placeLeft,
  saveChoice,
  scrollToShow,
  selectedLines,
  selectionEnd,
  setAskedLines,
} from "./ask";
import { AskCard } from "./AskCard";
import { type AskPlace, agentPrompt } from "./agentPrompt";
import type { AgentKind, AskAgents, AskAnswer, AskLines, ComparisonId } from "./backend";
import { errorMessage } from "./compare";
import { Button } from "./ui";

/** How "ask why" reaches the agent for the file shown (see `Backend.askWhy`). */
export interface Asker {
  /** The comparison the diff shown was read from. */
  comparison: ComparisonId;
  /** Whether it is still kept (see `Backend.comparisonKept`). */
  kept: () => Promise<boolean>;
  /** Reads the diff shown again, from a new comparison. */
  reload: () => void;
  ask: (lines: AskLines, question: string, ticket: number, agent: AgentKind) => Promise<AskAnswer>;
  stop: (ticket: number) => void;
  /** The agents installed and the one to ask (see `Backend.askAgents`). */
  agents: () => Promise<AskAgents>;
  /** Keeps the user's choice of agent (see `Backend.chooseAskAgent`). */
  chooseAgent: (agent: AgentKind) => Promise<void>;
  /** What an ask sends besides the file: B's commit message, say (see `AskReason`). */
  reason: AskReason;
  /** Prepared examples for the file shown: the online demo's (see `AskExample`). */
  examples?: readonly AskExample[];
  /** Where the file shown is, for "Copy for agent" (CD-390); without it, no such button. */
  place?: AskPlace;
  /** Opens the guide's "What Ask why sends" (CD-414). */
  openGuide: () => void;
}

/** An example found in the file shown: the lines its dot opens the card about. */
interface Found {
  example: AskExample;
  lines: AskLines;
}

/**
 * Keeps room for an example's dot next to the text, in a gutter of its own.
 * The dot itself is drawn over it, in `AskWhy`'s layer: CodeMirror hides its
 * gutters from screen readers, and the dot is a button they must find.
 */
class DotSlot extends GutterMarker {}
const DOT_SLOT = new DotSlot();

/** The dot's size, in px (`.ask-dot` in App.css). */
const DOT = 12;

/**
 * The examples found in the file shown, by the text of their lines: an
 * example whose lines aren't in its side, or whose `otherLines` aren't in the
 * other side, gets no dot.
 */
function findExamples(merge: MergeView, examples: readonly AskExample[]): Found[] {
  const found: Found[] = [];
  for (const example of examples) {
    const [editor, other] = example.side === "a" ? [merge.a, merge.b] : [merge.b, merge.a];
    const range = findLines(editor.state.doc, example.lines);
    const changeMatches = !example.otherLines || findLines(other.state.doc, example.otherLines);
    if (range && changeMatches) found.push({ example, lines: { side: example.side, ...range } });
  }
  return found;
}

/**
 * Where an example's dot goes: in its gutter, centred on the first line of
 * its lines, in the scrolling area's coordinates like `placeUnder`.
 */
function placeDot(
  merge: MergeView,
  scroller: HTMLElement,
  lines: AskLines,
): { top: number; left: number } | null {
  const editor = lines.side === "a" ? merge.a : merge.b;
  const column = editor.dom.querySelector(".cm-askDots");
  if (!column) return null;
  const block = editor.lineBlockAt(editor.state.doc.line(lines.firstLine).from);
  const area = scroller.getBoundingClientRect();
  const slot = column.getBoundingClientRect();
  const height = Math.min(block.height, editor.defaultLineHeight);
  return {
    top: Math.round(
      editor.documentTop + block.top - area.top + scroller.scrollTop + (height - DOT) / 2,
    ),
    left: Math.round(slot.left - area.left + scroller.scrollLeft + (slot.width - DOT) / 2),
  };
}

/** The card's widest, and its distance from the edges and the lines, in px. */
const CARD_WIDTH = 520;
const GAP = 8;

/** Where the button or the card goes, in px from the scrolling area's top left. */
interface Place {
  /** Under the last of the lines (or the row of text `end` is on, see `placeUnder`). */
  top: number;
  /** Where it ends when it goes above the first of the lines instead (see `cardTop`). */
  over: number;
  /** The bottom of the diff, or of the scrolling area when the diff is shorter. */
  end: number;
  /** The scroll position when it was placed: the top of what is in view. */
  visibleTop: number;
  /** The start of the side's text: the left of what is placed, if it fits there (see `placeLeft`). */
  start: number;
  /** The width of the scrolling area. */
  room: number;
}

/**
 * Under the last of `lines`, at the start of that side's text: below and to
 * the side of the lines, never over them (or above the first of them, near
 * the end of the file: see `cardTop`). Measured in the scrolling area's
 * own coordinates, so what is placed there scrolls with the lines.
 *
 * With `end`, a position in the last line, under the row of text there
 * instead (CD-383): with Wrap lines on, the rest of a long line can reach
 * far below what was selected. Under the whole line when that row isn't
 * drawn.
 */
function placeUnder(
  merge: MergeView,
  scroller: HTMLElement,
  lines: AskLines,
  end: number | null,
): Place {
  const editor = lines.side === "a" ? merge.a : merge.b;
  const doc = editor.state.doc;
  const line = doc.line(Math.min(Math.max(lines.lastLine, 1), doc.lines));
  const block = editor.lineBlockAt(line.from);
  const first = editor.lineBlockAt(doc.line(Math.min(Math.max(lines.firstLine, 1), doc.lines)).from);
  const area = scroller.getBoundingClientRect();
  const side = editor.scrollDOM.getBoundingClientRect();
  const gutters = editor.dom.querySelector(".cm-gutters")?.getBoundingClientRect().width ?? 0;
  const start = side.left - area.left + scroller.scrollLeft + gutters + GAP;
  const diffEnd = merge.dom.getBoundingClientRect().bottom - area.top + scroller.scrollTop;
  // The row before `end` when it falls where a line wraps: the one it ends.
  const row = end !== null && end >= line.from && end <= line.to ? editor.coordsAtPos(end, -1) : null;
  const bottom = row ? row.bottom : editor.documentTop + block.bottom;
  return {
    top: Math.round(bottom - area.top + scroller.scrollTop + GAP / 2),
    over: Math.round(editor.documentTop + first.top - area.top + scroller.scrollTop - GAP / 2),
    end: Math.round(Math.max(diffEnd, scroller.clientHeight)),
    visibleTop: Math.round(scroller.scrollTop),
    start: Math.round(start),
    room: scroller.clientWidth,
  };
}

/** What `usePlaced` measured: where the card or the button goes, and its size. */
interface Placed {
  place: Place;
  height: number;
  width: number;
  /** The element placed there, once it is drawn. */
  element: HTMLElement | null;
}

/**
 * Where the card or the button (`className`) goes for `lines`, measured
 * before the paint and again when the layout changes or the lines do (with
 * the scroll position then); and its size, measured again when it changes
 * (the answer arrives): near the end of the file, it goes above the lines
 * (see `cardTop`), and near the right edge, further left (see `placeLeft`).
 * `null` without lines, or until measured for these lines. `end`: see
 * `placeUnder`.
 */
function usePlaced(
  merge: MergeView,
  scroller: HTMLElement,
  host: HTMLElement | null,
  layout: number,
  lines: AskLines | null | undefined,
  className: "ask-card" | "ask-button",
  end: number | null = null,
): Placed | null {
  const key = lines ? `${lines.side}:${lines.firstLine}:${lines.lastLine}:${end}` : null;
  const [place, setPlace] = useState<(Place & { for: string }) | null>(null);
  useLayoutEffect(() => {
    setPlace(lines && host && key ? { ...placeUnder(merge, scroller, lines, end), for: key } : null);
  }, [merge, scroller, host, layout, key]);

  const [height, setHeight] = useState(0);
  const [width, setWidth] = useState(0);
  const [element, setElement] = useState<HTMLElement | null>(null);
  // Measured again for each new element: a card for other lines is drawn anew.
  const isPlaced = place !== null && place.for === key;
  useLayoutEffect(() => {
    const drawn = host?.querySelector<HTMLElement>(`:scope > .${className}`) ?? null;
    setElement(drawn);
    if (!drawn) {
      setHeight(0);
      setWidth(0);
      return;
    }
    const measure = () => {
      setHeight(drawn.offsetHeight);
      setWidth(drawn.offsetWidth);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(drawn);
    return () => observer.disconnect();
  }, [host, isPlaced, className]);

  return place && place.for === key ? { place, height, width, element } : null;
}

/**
 * Whether a press on `target` is a click outside the open card in `host`
 * (CD-381): not in the card, not on a divider (it resizes a panel), and not
 * on a scrollbar (it scrolls). A scrollbar drawn over the content, as macOS
 * does by default, can't be told apart from the content under it.
 */
function isOutsideClick(event: PointerEvent, target: Element, host: HTMLElement): boolean {
  if (host.querySelector(":scope > .ask-card")?.contains(target)) return false;
  if (target.closest('[role="separator"]')) return false;
  const box = target.getBoundingClientRect();
  const x = event.clientX - box.left - target.clientLeft;
  const y = event.clientY - box.top - target.clientTop;
  const onVertical = target.scrollHeight > target.clientHeight && x >= target.clientWidth;
  const onHorizontal = target.scrollWidth > target.clientWidth && y >= target.clientHeight;
  return !onVertical && !onHorizontal;
}

/** The card's width: `CARD_WIDTH`, or less when the scrolling area (`room` px) is narrower. */
function cardWidth(room: number): number {
  return Math.max(0, Math.min(CARD_WIDTH, room - 2 * GAP));
}

/** Where `placed` goes when `width` px wide: its top and left in the scrolling area. */
function styleOf({ place, height }: Placed, width: number): CSSProperties {
  return {
    top: cardTop(place.top, place.over, height, place.end, place.visibleTop),
    left: placeLeft(place.start, width, place.room, GAP),
  };
}

/** The visible part of the diff: where it is in the window, and its size without scrollbars. */
interface View {
  left: number;
  top: number;
  width: number;
  height: number;
}

function viewOf(scroller: HTMLElement): View {
  const { left, top } = scroller.getBoundingClientRect();
  return { left, top, width: scroller.clientWidth, height: scroller.clientHeight };
}

/**
 * Where a card the user moved to `at` goes (CD-477): fixed in the window, so
 * the lines scroll behind it, and always all in `view` (see `keepInView`).
 * Taller than the view, it scrolls inside: scrolling the diff can't show
 * the rest of it.
 */
function movedStyle(at: Point, height: number, view: View): CSSProperties {
  const width = cardWidth(view.width);
  const { x, y } = keepInView(at, { width, height }, view, GAP);
  return {
    position: "fixed",
    left: view.left + x,
    top: view.top + y,
    width,
    maxHeight: Math.max(0, view.height - 2 * GAP),
  };
}

interface Props {
  /** The diff's two editors. */
  merge: MergeView;
  /** The element that scrolls them (and holds the merge view). */
  scroller: HTMLElement;
  asker: Asker;
}

/** An open card: the lines it is about stay the same while the selection moves on. */
interface Card {
  lines: AskLines;
  question: string;
  phase: AskPhase;
  /** The example whose dot opened it (its index in `found`): Close goes back to that dot. */
  example?: number;
  /** Counts the dots' clicks: each one moves the focus into the card. */
  focus?: number;
  /**
   * Where the file was when the question was asked (or the example opened):
   * "Copy for agent" names the versions the answer is about, even if A or B
   * changed since.
   */
  place?: AskPlace;
  /**
   * Where the user moved it (CD-477), from the top left of the visible part
   * of the diff: it stays there while the diff scrolls. Without it, the card
   * is by its lines and scrolls with them, as each new card is.
   */
  moved?: Point;
}

/**
 * "Ask why" on a diff (T330): an "Ask why" button under the selected lines
 * of either side, then the card with the question and the answer. One card
 * at a time; Esc and Close close it, and so does a click outside it when
 * nothing would be lost (CD-381). A new selection gets its own button while
 * a card is open; clicking it replaces the card. The asked lines stay marked
 * while it is open.
 *
 * Mount it with a `key` that changes with the merge view and the file: a new
 * view or file starts without a selection or a card, and an ask still
 * running is stopped.
 */
export function AskWhy({ merge, scroller, asker }: Props) {
  /** The latest selection of either side. */
  const [pick, setPick] = useState<AskLines | null>(null);
  /** The pointer is down in the diff: the selection is still being made. */
  const [selecting, setSelecting] = useState(false);
  const [card, setCard] = useState<Card | null>(null);
  /** The agents for the open card, looked up each time a card opens; `null` until then. */
  const [agents, setAgents] = useState<AskAgents | null>(null);
  /** Inside the scrolling area: what is placed there scrolls with the lines. */
  const [host, setHost] = useState<HTMLElement | null>(null);
  /** Counts the times the editors' layout changed (Wrap lines, the divider, the window). */
  const [layout, setLayout] = useState(0);
  /** The examples found in the file shown, and where their dots go. */
  const [found, setFound] = useState<Found[]>([]);
  const [dotPlaces, setDotPlaces] = useState<({ top: number; left: number } | null)[]>([]);
  const dots = useRef<(HTMLButtonElement | null)[]>([]);
  const dotClicks = useRef(0);

  // The ask in flight, for the clean-up below.
  const running = useRef<number | null>(null);
  running.current = card?.phase.kind === "asking" ? card.phase.ticket : null;
  const askerNow = useRef(asker);
  askerNow.current = asker;

  // Listens to both editors and adds the host element.
  useEffect(() => {
    let frame = 0;
    const listen = (side: AskLines["side"]) =>
      EditorView.updateListener.of((update) => {
        if (update.selectionSet || update.docChanged) {
          const lines = selectedLines(update.state);
          // A click or a key in this side: the other side's selection goes (CD-382).
          const byUser = update.transactions.some((tr) => tr.isUserEvent("select"));
          setPick((current) => nextPick(current, side, lines, byUser));
          if (byUser) {
            const other = side === "a" ? merge.b : merge.a;
            // After this update: the other editor may still be updating.
            queueMicrotask(() => {
              const clear = clearSelection(other.state);
              if (clear) other.dispatch(clear);
            });
          }
        }
        if (update.geometryChanged && !frame) {
          frame = requestAnimationFrame(() => {
            frame = 0;
            setLayout((n) => n + 1);
          });
        }
      });
    // In a compartment, so the clean-up takes them out again.
    const added = new Compartment();
    merge.a.dispatch({ effects: StateEffect.appendConfig.of(added.of([askedLines, listen("a")])) });
    merge.b.dispatch({ effects: StateEffect.appendConfig.of(added.of([askedLines, listen("b")])) });

    const element = document.createElement("div");
    element.className = "ask-host";
    scroller.appendChild(element);
    setHost(element);

    // While the pointer is down in the text, the selection is being made:
    // the button waits, so it doesn't jump from line to line under it.
    const down = (event: PointerEvent) => {
      if (!(event.target instanceof Node) || element.contains(event.target)) return;
      setSelecting(true);
    };
    const up = () => setSelecting(false);
    scroller.addEventListener("pointerdown", down);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
    return () => {
      cancelAnimationFrame(frame);
      scroller.removeEventListener("pointerdown", down);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      element.remove();
      // (A view already destroyed ignores this.)
      merge.a.dispatch({ effects: added.reconfigure([]) });
      merge.b.dispatch({ effects: added.reconfigure([]) });
      // The view or the file is gone: nobody waits for this answer.
      if (running.current !== null) askerNow.current.stop(running.current);
    };
  }, [merge, scroller]);

  // The examples' room, in a gutter of their own on the side they are about.
  const examples = asker.examples;
  useEffect(() => {
    if (!examples?.length) return;
    const all = findExamples(merge, examples);
    setFound(all);
    const room = new Compartment();
    for (const side of ["a", "b"] as const) {
      const editor = side === "a" ? merge.a : merge.b;
      const firsts = all
        .filter((one) => one.lines.side === side)
        .map((one) => editor.state.doc.line(one.lines.firstLine).from)
        .sort((x, y) => x - y);
      if (firsts.length === 0) continue;
      const builder = new RangeSetBuilder<GutterMarker>();
      for (const from of firsts) builder.add(from, from, DOT_SLOT);
      // The texts never change: the slots stay where they were found.
      const markers = builder.finish();
      editor.dispatch({
        effects: StateEffect.appendConfig.of(
          room.of(gutter({ class: "cm-askDots", markers: () => markers })),
        ),
      });
    }
    return () => {
      setFound([]);
      merge.a.dispatch({ effects: room.reconfigure([]) });
      merge.b.dispatch({ effects: room.reconfigure([]) });
    };
  }, [merge, examples]);

  // Where the dots go: measured before the paint, and again when the layout changes.
  useLayoutEffect(() => {
    setDotPlaces(host ? found.map((one) => placeDot(merge, scroller, one.lines)) : []);
  }, [merge, scroller, host, layout, found]);

  /** Opens the card with example `n`'s question and answer, and moves the focus into it. */
  const openExample = (n: number) => {
    const one = found[n];
    if (!one) return;
    if (running.current !== null) askerNow.current.stop(running.current);
    dotClicks.current += 1;
    setCard({
      lines: one.lines,
      question: one.example.question,
      phase: { kind: "answer", answer: { text: one.example.answer, cutShort: false }, example: true },
      example: n,
      focus: dotClicks.current,
      place: askerNow.current.place,
    });
  };

  // Which agents are installed, each time a card opens: one installed (or
  // removed) while the app runs counts at the next card.
  const isOpen = card !== null;
  useEffect(() => {
    if (!isOpen) return;
    let current = true;
    afterChoices(() => askerNow.current.agents()).then(
      (found) => current && setAgents(found),
      (error: unknown) =>
        current && setAgents({ available: [], chosen: null, refused: [errorMessage(error)] }),
    );
    return () => {
      current = false;
      setAgents(null);
    };
  }, [isOpen]);

  const asked = card?.lines;
  // Whether the diff's comparison was dropped since it was read: checked when
  // a card opens or changes (also after an ask failed), and for a diff read
  // again. Without an answer, the ask says itself what is wrong.
  const [dropped, setDropped] = useState<ComparisonId | null>(null);
  const comparison = asker.comparison;
  const phaseKind = card?.phase.kind;
  useEffect(() => {
    if (!asked) return;
    let current = true;
    askerNow.current.kept().then(
      (kept) => current && setDropped(kept ? null : comparison),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [asked, phaseKind, comparison]);

  const chooseAgent = (agent: AgentKind) => {
    setAgents((now) => (now ? { ...now, chosen: agent } : now));
    // Not kept if saving fails: this card still asks the one picked.
    saveChoice(() => askerNow.current.chooseAgent(agent)).catch(() => {});
  };

  // The mark on the asked lines, while the card is open.
  useEffect(() => {
    merge.a.dispatch({ effects: setAskedLines.of(asked?.side === "a" ? asked : null) });
    merge.b.dispatch({ effects: setAskedLines.of(asked?.side === "b" ? asked : null) });
  }, [merge, asked]);

  // Where the card and the button go. The button follows a new selection
  // also while a card is open (CD-381): clicking it replaces the card.
  const forButton = buttonLines(pick, selecting, asked);
  const cardPlaced = usePlaced(merge, scroller, host, layout, asked, "ask-card");
  // The button goes under the row the selection ends on (CD-383); the card
  // under the whole lines, so it doesn't cover the rest of a wrapped line.
  const buttonEnd = forButton
    ? selectionEnd((forButton.side === "a" ? merge.a : merge.b).state, forButton)
    : null;
  const buttonPlaced = usePlaced(merge, scroller, host, layout, forButton, "ask-button", buttonEnd);

  // Scrolls the button or the card into view when it would end below the
  // visible part of the diff (CD-369): once for each new selection's button,
  // and once each time a card opens (also an example's card over another
  // card, or the same dot clicked again: `focus` counts the clicks). WebKit
  // doesn't scroll the card into view when its field takes the focus.
  // Nothing else scrolls again: not layout changes, not the answer arriving,
  // and not the click in the other side that drops the selection and its
  // button (CD-382, see `nextPick`). The user may have scrolled away on purpose.
  const scrolledButton = useRef<AskLines | null>(null);
  const scrolledCard = useRef<{ lines: AskLines; focus?: number } | null>(null);
  const cardFocus = card?.focus;
  useLayoutEffect(() => {
    if (!asked) scrolledCard.current = null;
    /** Scrolls to show `placed`; false while it waits to be measured. */
    const show = (placed: Placed | null, reach: number) => {
      // Wait for the height measured for the element drawn there: it decides where it goes.
      if (!placed?.element?.isConnected || placed.element.offsetHeight !== placed.height) {
        return false;
      }
      const { place, height } = placed;
      const top = cardTop(place.top, place.over, height, place.end, place.visibleTop);
      // At the very end of the diff, the scroll can stop up to `GAP` short: the
      // button itself ends the scrolling area there, and is still all in view.
      const by = scrollToShow(top, height + GAP, scroller.scrollTop, scroller.clientHeight, reach);
      if (by > 0) scroller.scrollTop += by;
      return true;
    };
    // The card opens on a click (its button may be above the lines, in
    // view): always. The button appears by itself: only when it is about one
    // line below the view at most, right under lines at its bottom edge.
    const cardDone = scrolledCard.current?.lines === asked && scrolledCard.current?.focus === cardFocus;
    if (asked && !cardDone && show(cardPlaced, Number.POSITIVE_INFINITY)) {
      scrolledCard.current = { lines: asked, focus: cardFocus };
    }
    if (forButton && scrolledButton.current !== forButton) {
      const reach = (forButton.side === "a" ? merge.a : merge.b).defaultLineHeight + GAP;
      if (show(buttonPlaced, reach)) scrolledButton.current = forButton;
    }
  }, [merge, scroller, asked, cardFocus, forButton, cardPlaced, buttonPlaced]);

  // A card that was moved is placed in the visible part of the diff, measured
  // again when that changes: the window or a panel resized.
  const moved = card?.moved;
  const isMoved = moved !== undefined;
  const [view, setView] = useState<View | null>(null);
  useLayoutEffect(() => {
    if (!isMoved) {
      setView(null);
      return;
    }
    const measure = () => setView(viewOf(scroller));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(scroller);
    window.addEventListener("resize", measure);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [scroller, isMoved]);

  /** Moves the card's top left to `to`, in the window, as far as it stays in view. */
  const moveCard = (to: Point) => {
    const element = cardPlaced?.element;
    if (!element) return;
    const now = viewOf(scroller);
    const size = { width: cardWidth(now.width), height: element.offsetHeight };
    const at = keepInView({ x: to.x - now.left, y: to.y - now.top }, size, now, GAP);
    setCard((current) => current && { ...current, moved: at });
  };
  /** Set when the card goes back by its lines, which may be out of view by now. */
  const movedBack = useRef(false);
  const moveCardBack = () => {
    // Also when it isn't drawn as moved yet: a drag's first position may be waiting.
    movedBack.current = true;
    setCard((current) => current && { ...current, moved: undefined });
  };
  useLayoutEffect(() => {
    if (!cardPlaced) movedBack.current = false;
    if (isMoved || !movedBack.current || !cardPlaced?.element) return;
    const { place, height, element } = cardPlaced;
    // Wait for its full height, no longer limited to the view's: it decides where it goes.
    if (element.offsetHeight !== height) return;
    movedBack.current = false;
    // Up or down, with room around it; a card taller than the view shows its header.
    const top = cardTop(place.top, place.over, height, place.end, place.visibleTop) - GAP;
    if (top < scroller.scrollTop) scroller.scrollTop = top;
    else {
      scroller.scrollTop += scrollToShow(
        top,
        height + 2 * GAP,
        scroller.scrollTop,
        scroller.clientHeight,
        Number.POSITIVE_INFINITY,
      );
    }
  }, [scroller, isMoved, cardPlaced]);

  // A click outside the card closes it, only when nothing would be lost
  // (CD-381, see `closesOnOutsideClick`). Anywhere in the window: in the
  // diff, its other side, or elsewhere in the app. The focus stays where
  // the click puts it. Not a press that only resizes or scrolls: on a
  // divider, on a scrollbar, or a touch the browser takes over to scroll
  // (the card stays open while the diff scrolls).
  const idle = card !== null && closesOnOutsideClick(card);
  useEffect(() => {
    if (!idle || !host) return;
    const dismiss = () => setCard((now) => (now && closesOnOutsideClick(now) ? null : now));
    /** A touch outside the card, waiting to see whether it is a tap or a scroll. */
    let touch: number | null = null;
    const down = (event: PointerEvent) => {
      touch = null;
      if (!(event.target instanceof Element) || !isOutsideClick(event, event.target, host)) return;
      if (event.pointerType === "touch") touch = event.pointerId;
      else dismiss();
    };
    const up = (event: PointerEvent) => {
      if (event.pointerId === touch) dismiss();
      touch = null;
    };
    const cancel = () => {
      touch = null;
    };
    // Before anything else handles it: a click that stops there still counts.
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointerup", up, true);
    window.addEventListener("pointercancel", cancel, true);
    return () => {
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointerup", up, true);
      window.removeEventListener("pointercancel", cancel, true);
    };
  }, [idle, host]);

  const stop = useCallback(() => {
    if (running.current !== null) askerNow.current.stop(running.current);
  }, []);

  const close = useCallback(() => {
    stop();
    const side = card?.lines.side;
    const dot = card?.example === undefined ? null : dots.current[card.example];
    setCard(null);
    // Back to the dot that opened it, or to the lines it was about.
    if (dot?.isConnected) dot.focus();
    else if (side) (side === "a" ? merge.a : merge.b).focus();
  }, [card?.lines.side, card?.example, merge, stop]);

  // Esc closes the card from anywhere in the diff.
  useEffect(() => {
    if (!card) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      close();
    };
    scroller.addEventListener("keydown", onKey);
    return () => scroller.removeEventListener("keydown", onKey);
  }, [card !== null, close, scroller]);

  const ask = () => {
    const agent = agents?.chosen;
    if (!card || !agent) return;
    const ticket = nextTicket();
    setCard({ ...card, phase: { kind: "asking", ticket, agent }, place: asker.place });
    // Only this ask's own answer shows: a stopped or replaced one is dropped.
    const settle = (phase: AskPhase) =>
      setCard((now) =>
        now?.phase.kind === "asking" && now.phase.ticket === ticket ? { ...now, phase } : now,
      );
    asker.ask(card.lines, card.question.trim(), ticket, agent).then(
      (answer) => settle({ kind: "answer", answer, agent }),
      (error: unknown) => settle({ kind: "error", error: errorMessage(error) }),
    );
  };

  if (!host) return null;
  const exampleDots = found.map((one, n) => {
    const at = dotPlaces[n];
    if (!at) return null;
    const what = `Ask why, an example: ${one.example.question}`;
    return (
      <button
        // The examples of a file never change while it is shown.
        key={n}
        ref={(element) => {
          dots.current[n] = element;
        }}
        type="button"
        className="ask-dot"
        style={{ top: at.top, left: at.left }}
        title={what}
        aria-label={`${what} (${linesLabel(one.lines)})`}
        onClick={() => openExample(n)}
      />
    );
  });
  // One shape with or without the card, so the dots stay the same elements:
  // Close puts the focus back on one. The button comes after the card, so a
  // new selection's button stays on top where the two meet.
  return createPortal(
    <>
      {exampleDots}
      {card && cardPlaced ? (
        <AskCard
          lines={card.lines}
          question={card.question}
          phase={card.phase}
          reason={asker.reason}
          agents={agents}
          onAgent={chooseAgent}
          style={
            moved && view
              ? movedStyle(moved, cardPlaced.height, view)
              : {
                  ...styleOf(cardPlaced, cardWidth(cardPlaced.place.room)),
                  width: cardWidth(cardPlaced.place.room),
                }
          }
          moved={isMoved}
          onMove={moveCard}
          onMoveBack={moveCardBack}
          onQuestion={(question) => setCard({ ...card, question })}
          onAsk={ask}
          onStop={() => {
            stop();
            setCard({ ...card, phase: { kind: "compose" } });
          }}
          onAgain={() => setCard({ ...card, phase: { kind: "compose" } })}
          onClose={close}
          onLearnMore={asker.openGuide}
          onReload={
            dropped === asker.comparison && card.example === undefined
              ? () => {
                  // Why the last ask failed belongs to the diff being left.
                  setCard({ ...card, phase: { kind: "compose" } });
                  asker.reload();
                }
              : undefined
          }
          focusKey={card.focus}
          agentPrompt={
            card.place && card.phase.kind === "answer"
              ? agentPrompt(
                  card.place,
                  card.lines,
                  card.question,
                  card.phase.answer.text,
                  card.phase.example === true || !card.phase.agent ? "example" : card.phase.agent,
                )
              : undefined
          }
        />
      ) : null}
      {forButton && buttonPlaced ? (
        <Button
          className="ask-button"
          style={styleOf(buttonPlaced, buttonPlaced.width)}
          title={`Ask why about ${linesLabel(forButton)}`}
          onClick={() => {
            // A new card in place of the open one: its ask, if still running, stops.
            stop();
            setCard({ lines: forButton, question: DEFAULT_QUESTION, phase: { kind: "compose" } });
          }}
        >
          Ask why
        </Button>
      ) : null}
    </>,
    host,
  );
}
