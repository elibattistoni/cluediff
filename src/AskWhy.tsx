import type { MergeView } from "@codemirror/merge";
import { Compartment, RangeSetBuilder, StateEffect } from "@codemirror/state";
import { EditorView, GutterMarker, gutter } from "@codemirror/view";
import { type CSSProperties, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  type AskExample,
  type AskPhase,
  afterChoices,
  askedLines,
  cardTop,
  DEFAULT_QUESTION,
  findLines,
  linesLabel,
  nextPick,
  nextTicket,
  saveChoice,
  scrollToShow,
  selectedLines,
  setAskedLines,
} from "./ask";
import { AskCard } from "./AskCard";
import { type AskPlace, agentPrompt } from "./agentPrompt";
import type { AgentKind, AskAgents, AskAnswer, AskLines } from "./backend";
import { errorMessage } from "./compare";
import { Button } from "./ui";

/** How "ask why" reaches the agent for the file shown (see `Backend.askWhy`). */
export interface Asker {
  ask: (lines: AskLines, question: string, ticket: number, agent: AgentKind) => Promise<AskAnswer>;
  stop: (ticket: number) => void;
  /** The agents installed and the one to ask (see `Backend.askAgents`). */
  agents: () => Promise<AskAgents>;
  /** Keeps the user's choice of agent (see `Backend.chooseAskAgent`). */
  chooseAgent: (agent: AgentKind) => Promise<void>;
  /** Whether an ask sends B's commit message: B is a commit, not a worktree. */
  commitMessage: boolean;
  /** Prepared examples for the file shown: the online demo's (see `AskExample`). */
  examples?: readonly AskExample[];
  /** Where the file shown is, for "Copy for agent" (CD-390); without it, no such button. */
  place?: AskPlace;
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
  /** Under the last of the lines. */
  top: number;
  /** Where it ends when it goes above the first of the lines instead (see `cardTop`). */
  over: number;
  /** The bottom of the diff, or of the scrolling area when the diff is shorter. */
  end: number;
  /** The scroll position when it was placed: the top of what is in view. */
  visibleTop: number;
  left: number;
  width: number;
}

/**
 * Under the last of `lines`, at the start of that side's text: below and to
 * the side of the lines, never over them (or above the first of them, near
 * the end of the file: see `cardTop`). Measured in the scrolling area's
 * own coordinates, so what is placed there scrolls with the lines.
 */
function placeUnder(merge: MergeView, scroller: HTMLElement, lines: AskLines): Place {
  const editor = lines.side === "a" ? merge.a : merge.b;
  const doc = editor.state.doc;
  const line = doc.line(Math.min(Math.max(lines.lastLine, 1), doc.lines));
  const block = editor.lineBlockAt(line.from);
  const first = editor.lineBlockAt(doc.line(Math.min(Math.max(lines.firstLine, 1), doc.lines)).from);
  const area = scroller.getBoundingClientRect();
  const side = editor.scrollDOM.getBoundingClientRect();
  const gutters = editor.dom.querySelector(".cm-gutters")?.getBoundingClientRect().width ?? 0;
  const room = scroller.clientWidth;
  const width = Math.max(0, Math.min(CARD_WIDTH, room - 2 * GAP));
  const start = side.left - area.left + scroller.scrollLeft + gutters + GAP;
  const diffEnd = merge.dom.getBoundingClientRect().bottom - area.top + scroller.scrollTop;
  return {
    top: Math.round(editor.documentTop + block.bottom - area.top + scroller.scrollTop + GAP / 2),
    over: Math.round(editor.documentTop + first.top - area.top + scroller.scrollTop - GAP / 2),
    end: Math.round(Math.max(diffEnd, scroller.clientHeight)),
    visibleTop: Math.round(scroller.scrollTop),
    left: Math.round(Math.max(GAP, Math.min(start, room - width - GAP))),
    width: Math.round(width),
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
}

/**
 * "Ask why" on a diff (T330): an "Ask why" button under the selected lines
 * of either side, then the card with the question and the answer. One card
 * at a time; Esc closes it. The asked lines stay marked while it is open.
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
  /** Where the button or the card goes, and what it was measured for (see `placedFor`). */
  const [place, setPlace] = useState<(Place & { for: string }) | null>(null);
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
          setPick((current) => nextPick(current, side, lines));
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

  const chooseAgent = (agent: AgentKind) => {
    setAgents((now) => (now ? { ...now, chosen: agent } : now));
    // Not kept if saving fails: this card still asks the one picked.
    saveChoice(() => askerNow.current.chooseAgent(agent)).catch(() => {});
  };

  // The mark on the asked lines, while the card is open.
  const asked = card?.lines;
  useEffect(() => {
    merge.a.dispatch({ effects: setAskedLines.of(asked?.side === "a" ? asked : null) });
    merge.b.dispatch({ effects: setAskedLines.of(asked?.side === "b" ? asked : null) });
  }, [merge, asked]);

  // Where the button or the card goes: measured before the paint, and again
  // when the layout changes or the card opens (with the scroll position then).
  const shown = asked ?? (selecting ? null : pick);
  const isCard = card !== null;
  /** The button or the card, and the lines it is about. */
  const placedFor = shown ? `${shown.side}:${shown.firstLine}:${shown.lastLine}:${isCard}` : null;
  useLayoutEffect(() => {
    setPlace(
      shown && host && placedFor ? { ...placeUnder(merge, scroller, shown), for: placedFor } : null,
    );
  }, [merge, scroller, host, layout, placedFor]);

  // The height of the button or the card, measured before the paint and
  // again when it changes (the answer arrives): near the end of the file, it
  // goes above the lines (see `cardTop`).
  const [height, setHeight] = useState(0);
  const isPlaced = place !== null;
  useLayoutEffect(() => {
    const element = host?.querySelector<HTMLElement>(":scope > .ask-card, :scope > .ask-button");
    if (!element) {
      setHeight(0);
      return;
    }
    const measure = () => setHeight(element.offsetHeight);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [host, isCard, isPlaced]);

  // Scrolls the button or the card into view when it would end below the
  // visible part of the diff (CD-369): once for each new selection's button,
  // and once each time a card opens (also an example's card over another
  // card, or the same dot clicked again: `focus` counts the clicks). WebKit
  // doesn't scroll the card into view when its field takes the focus.
  // Nothing else scrolls again: not layout changes, not the answer arriving,
  // and not a click that only hides the button for a moment (a click in the
  // other side keeps the same selection, see `nextPick`). The user may have
  // scrolled away on purpose.
  const scrolledButton = useRef<AskLines | null>(null);
  const scrolledCard = useRef<{ lines: AskLines; focus?: number } | null>(null);
  const cardLines = card?.lines;
  const cardFocus = card?.focus;
  useLayoutEffect(() => {
    if (!cardLines) scrolledCard.current = null;
    // Wait for the place measured for what is shown now.
    if (!shown || !place || place.for !== placedFor) return;
    const done = cardLines
      ? scrolledCard.current?.lines === cardLines && scrolledCard.current.focus === cardFocus
      : scrolledButton.current === shown;
    if (done) return;
    const element = host?.querySelector<HTMLElement>(":scope > .ask-card, :scope > .ask-button");
    // Wait for the height measured for this element: it decides where it goes.
    if (!element || element.offsetHeight !== height) return;
    if (cardLines) scrolledCard.current = { lines: cardLines, focus: cardFocus };
    else scrolledButton.current = shown;
    const top = cardTop(place.top, place.over, height, place.end, place.visibleTop);
    // The button appears by itself: only when it is about one line below the
    // view at most, right under lines at its bottom edge. The card opens on
    // a click (its button may be above the lines, in view): always.
    const reach = cardLines
      ? Number.POSITIVE_INFINITY
      : (shown.side === "a" ? merge.a : merge.b).defaultLineHeight + GAP;
    // At the very end of the diff, the scroll can stop up to `GAP` short: the
    // button itself ends the scrolling area there, and is still all in view.
    const by = scrollToShow(top, height + GAP, scroller.scrollTop, scroller.clientHeight, reach);
    if (by > 0) scroller.scrollTop += by;
  }, [merge, host, scroller, shown, cardLines, cardFocus, place, placedFor, height]);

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
  // Close puts the focus back on one.
  const style: CSSProperties | null = place && {
    top: cardTop(place.top, place.over, height, place.end, place.visibleTop),
    left: place.left,
  };
  return createPortal(
    <>
      {exampleDots}
      {!style || !place || !shown ? null : card ? (
        <AskCard
          lines={card.lines}
          question={card.question}
          phase={card.phase}
          commitMessage={asker.commitMessage}
          agents={agents}
          onAgent={chooseAgent}
          style={{ ...style, width: place.width }}
          onQuestion={(question) => setCard({ ...card, question })}
          onAsk={ask}
          onStop={() => {
            stop();
            setCard({ ...card, phase: { kind: "compose" } });
          }}
          onAgain={() => setCard({ ...card, phase: { kind: "compose" } })}
          onClose={close}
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
      ) : (
        <Button
          className="ask-button"
          style={style}
          title={`Ask why about ${linesLabel(shown)}`}
          onClick={() =>
            setCard({ lines: shown, question: DEFAULT_QUESTION, phase: { kind: "compose" } })
          }
        >
          Ask why
        </Button>
      )}
    </>,
    host,
  );
}
