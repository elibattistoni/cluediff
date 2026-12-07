import type { MergeView } from "@codemirror/merge";
import { Compartment, StateEffect } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { type CSSProperties, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  type AskPhase,
  askedLines,
  DEFAULT_QUESTION,
  linesLabel,
  nextPick,
  nextTicket,
  selectedLines,
  setAskedLines,
} from "./ask";
import { AskCard } from "./AskCard";
import type { AskAnswer, AskLines } from "./backend";
import { errorMessage } from "./compare";
import { Button } from "./ui";

/** How "ask why" reaches the agent for the file shown (see `Backend.askWhy`). */
export interface Asker {
  ask: (lines: AskLines, question: string, ticket: number) => Promise<AskAnswer>;
  stop: (ticket: number) => void;
}

/** The card's widest, and its distance from the edges and the lines, in px. */
const CARD_WIDTH = 520;
const GAP = 8;

/** Where the button or the card goes, in px from the scrolling area's top left. */
interface Place {
  top: number;
  left: number;
  width: number;
}

/**
 * Under the last of `lines`, at the start of that side's text: below and to
 * the side of the lines, never over them. Measured in the scrolling area's
 * own coordinates, so what is placed there scrolls with the lines.
 */
function placeUnder(merge: MergeView, scroller: HTMLElement, lines: AskLines): Place {
  const editor = lines.side === "a" ? merge.a : merge.b;
  const doc = editor.state.doc;
  const line = doc.line(Math.min(Math.max(lines.lastLine, 1), doc.lines));
  const block = editor.lineBlockAt(line.from);
  const area = scroller.getBoundingClientRect();
  const side = editor.scrollDOM.getBoundingClientRect();
  const gutters = editor.dom.querySelector(".cm-gutters")?.getBoundingClientRect().width ?? 0;
  const room = scroller.clientWidth;
  const width = Math.max(0, Math.min(CARD_WIDTH, room - 2 * GAP));
  const start = side.left - area.left + scroller.scrollLeft + gutters + GAP;
  return {
    top: Math.round(editor.documentTop + block.bottom - area.top + scroller.scrollTop + GAP / 2),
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
  /** Inside the scrolling area: what is placed there scrolls with the lines. */
  const [host, setHost] = useState<HTMLElement | null>(null);
  /** Counts the times the editors' layout changed (Wrap lines, the divider, the window). */
  const [layout, setLayout] = useState(0);
  const [place, setPlace] = useState<Place | null>(null);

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

  // The mark on the asked lines, while the card is open.
  const asked = card?.lines;
  useEffect(() => {
    merge.a.dispatch({ effects: setAskedLines.of(asked?.side === "a" ? asked : null) });
    merge.b.dispatch({ effects: setAskedLines.of(asked?.side === "b" ? asked : null) });
  }, [merge, asked]);

  // Where the button or the card goes: measured before the paint, and again
  // when the layout changes.
  const shown = asked ?? (selecting ? null : pick);
  useLayoutEffect(() => {
    setPlace(shown && host ? placeUnder(merge, scroller, shown) : null);
  }, [merge, scroller, host, layout, shown?.side, shown?.firstLine, shown?.lastLine]);

  const stop = useCallback(() => {
    if (running.current !== null) askerNow.current.stop(running.current);
  }, []);

  const close = useCallback(() => {
    stop();
    const side = card?.lines.side;
    setCard(null);
    // Back to the lines the card was about.
    if (side) (side === "a" ? merge.a : merge.b).focus();
  }, [card?.lines.side, merge, stop]);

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
    if (!card) return;
    const ticket = nextTicket();
    setCard({ ...card, phase: { kind: "asking", ticket } });
    // Only this ask's own answer shows: a stopped or replaced one is dropped.
    const settle = (phase: AskPhase) =>
      setCard((now) =>
        now?.phase.kind === "asking" && now.phase.ticket === ticket ? { ...now, phase } : now,
      );
    asker.ask(card.lines, card.question.trim(), ticket).then(
      (answer) => settle({ kind: "answer", answer }),
      (error: unknown) => settle({ kind: "error", error: errorMessage(error) }),
    );
  };

  if (!host || !place || !shown) return null;
  const style: CSSProperties = { top: place.top, left: place.left };
  return createPortal(
    card ? (
      <AskCard
        lines={card.lines}
        question={card.question}
        phase={card.phase}
        style={{ ...style, width: place.width }}
        onQuestion={(question) => setCard({ ...card, question })}
        onAsk={ask}
        onStop={() => {
          stop();
          setCard({ ...card, phase: { kind: "compose" } });
        }}
        onAgain={() => setCard({ ...card, phase: { kind: "compose" } })}
        onClose={close}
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
    ),
    host,
  );
}
