import {
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import {
  type AskPhase,
  type AskReason,
  agentName,
  agentWithModel,
  cannotAsk,
  cardTakesFocus,
  DROPPED_NOTE,
  EXAMPLE_NOTE,
  isDrag,
  linesLabel,
  MAX_QUESTION_CHARS,
  moveKey,
  NO_AGENT,
  type Point,
  PREVIEW_NOTE,
  sentNote,
} from "./ask";
import { answerBlocks, type Inline } from "./askAnswer";
import { LearnMore } from "./LearnMore";
import type { AgentKind, AskAgents, AskLines } from "./backend";
import { copyText } from "./clipboard";
import { errorMessage } from "./compare";
import { Button, classes, CloseIcon, GripIcon, IconButton, Segmented } from "./ui";
import { animationFrames, createDrag, type Drag } from "./ui/splitterState";

interface Props {
  /** The lines the question is about. */
  lines: AskLines;
  question: string;
  phase: AskPhase;
  /** What an ask sends besides the file: B's commit message, say (see `AskReason`). */
  reason: AskReason;
  /**
   * The agents installed and the one to ask (`chosen`); `null` until the
   * backend has said. With both installed, the card offers the choice.
   */
  agents: AskAgents | null;
  /** The user picked another agent to ask. */
  onAgent: (agent: AgentKind) => void;
  /** Where the card goes (see `AskWhy`). */
  style?: CSSProperties;
  /** The user moved it: it no longer scrolls with the lines, but inside when it is too tall. */
  moved?: boolean;
  /**
   * The user moved the card (CD-477): where its top left should go, in the
   * window. Called while the card is dragged by its header, and for each
   * arrow key on its grip.
   */
  onMove: (to: Point) => void;
  /** Back to its place by the lines: a double-click on the header, or Enter on the grip. */
  onMoveBack: () => void;
  onQuestion: (question: string) => void;
  onAsk: () => void;
  onStop: () => void;
  /** Back to the question, to change it or ask again. */
  onAgain: () => void;
  onClose: () => void;
  /** Opens the guide's "What Ask why sends" (CD-414); without it, no "Learn more". */
  onLearnMore?: () => void;
  /**
   * Set when the diff's comparison was dropped: instead of a question to ask,
   * the card says so and offers to load the diff again (under why the last
   * ask failed, if one did).
   */
  onReload?: () => void;
  /** Changes each time the card must take the focus (an example's dot was clicked). */
  focusKey?: number;
  /**
   * With an answer: the text "Copy for agent" copies (see `agentPrompt.ts`).
   * Without it, there's no such button.
   */
  agentPrompt?: string;
}

/** What "Copy for agent" did last: nothing yet, copied, or why it couldn't. */
type Copy = { kind: "idle" } | { kind: "copied" } | { kind: "failed"; error: string };
const IDLE: Copy = { kind: "idle" };
/** How long "Copied" stays before the button reads "Copy for agent" again. */
const COPIED_MS = 2500;

/**
 * The "ask why" card (T330): the question about the selected lines, then the
 * agent's answer. It says what is sent before anything is, and that the
 * answer is a reconstruction. A dialog that doesn't block the page: the diff
 * stays usable next to it.
 */
export function AskCard({
  lines,
  question,
  phase,
  reason,
  agents,
  onAgent,
  style,
  moved = false,
  onMove,
  onMoveBack,
  onQuestion,
  onAsk,
  onStop,
  onAgain,
  onClose,
  onLearnMore,
  onReload,
  focusKey,
  agentPrompt,
}: Props) {
  const card = useRef<HTMLElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const agent = agents?.chosen ?? null;
  const problem = cannotAsk(lines, question);
  const example = phase.kind === "answer" && phase.example === true;
  /** An answer already here stays; a running ask has what it needs. */
  const reload = phase.kind === "compose" || phase.kind === "error" ? onReload : undefined;
  const focusedFor = useRef<number | undefined>(undefined);
  /** The answer describes the card: read with its name when the card has the focus. */
  const answerId = useId();
  const [copy, setCopy] = useState<Copy>(IDLE);

  // A new answer, or none, starts again from "Copy for agent".
  useEffect(() => setCopy(IDLE), [agentPrompt]);
  useEffect(() => {
    if (copy.kind !== "copied") return;
    const timer = setTimeout(() => setCopy(IDLE), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copy]);
  const copyForAgent = (text: string) => {
    copyText(text).then(
      () => setCopy({ kind: "copied" }),
      (error: unknown) => setCopy({ kind: "failed", error: errorMessage(error) }),
    );
  };

  // The focus follows the card: to the question while it can be edited (its
  // text selected, so typing replaces the suggested one), else to the card
  // itself when the control that had the focus is gone. Not when the answer
  // arrives while the user is elsewhere: the live region announces it.
  // An example's dot moves the focus into the card each time it is clicked,
  // so its answer is read out. The grip keeps it: it is there in every state,
  // and the user may be moving the card while the agent works.
  useEffect(() => {
    const clicked = focusKey !== undefined && focusKey !== focusedFor.current;
    focusedFor.current = focusKey;
    if (phase.kind === "compose" && !reload) {
      field.current?.focus();
      field.current?.select();
    } else if (
      clicked ||
      (!document.activeElement?.classList.contains("ask-card-grip") &&
        cardTakesFocus(document.activeElement, document.body, card.current))
    ) {
      card.current?.focus();
    }
  }, [phase.kind, focusKey, reload !== undefined]);

  // Dragged by the header (CD-477). The handler is read when a position is
  // applied, a frame later: that of the latest render.
  const moveTo = useRef(onMove);
  useLayoutEffect(() => {
    moveTo.current = onMove;
  });
  const drag = useRef<Drag<Point> | null>(null);
  drag.current ??= createDrag<Point>(animationFrames, (to) => moveTo.current(to));
  useEffect(() => () => void drag.current?.cancel(), []);
  /** Where the press started, and the card's top left then; `moving` once it is a drag. */
  const press = useRef({ pointer: -1, from: { x: 0, y: 0 }, corner: { x: 0, y: 0 }, moving: false });
  const [dragging, setDragging] = useState(false);

  const onPointerDown = (event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0 || !card.current) return;
    // Close stays a button; the grip is a part of the header to drag by.
    if (event.target instanceof Element && event.target.closest(".ask-card-close")) return;
    if (!drag.current?.start(event.pointerId)) return;
    // No text selection, and the focus stays where it is (in the question, say).
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    const box = card.current.getBoundingClientRect();
    press.current = {
      pointer: event.pointerId,
      from: { x: event.clientX, y: event.clientY },
      corner: { x: box.left, y: box.top },
      moving: false,
    };
  };
  /** The card's top left for the pointer, or `undefined` while the press isn't a drag (or another pointer's). */
  const dragged = (event: PointerEvent<HTMLElement>): Point | undefined => {
    const { pointer, from, corner } = press.current;
    if (event.pointerId !== pointer) return undefined;
    const by = { x: event.clientX - from.x, y: event.clientY - from.y };
    if (isDrag(by)) press.current.moving = true;
    return press.current.moving ? { x: corner.x + by.x, y: corner.y + by.y } : undefined;
  };
  const onPointerMove = (event: PointerEvent<HTMLElement>) => {
    if (!drag.current?.active) return;
    const to = dragged(event);
    if (!to) return;
    setDragging(true);
    drag.current.move(event.pointerId, to);
  };
  const onPointerUp = (event: PointerEvent<HTMLElement>) => {
    if (drag.current?.active && drag.current.end(event.pointerId, dragged(event))) setDragging(false);
  };
  const onPointerStop = (event: PointerEvent<HTMLElement>) => {
    if (drag.current?.cancel(event.pointerId)) setDragging(false);
  };
  /** Also ends a drag still going on, so it can't move the card again. */
  const moveBack = () => {
    if (drag.current?.cancel()) setDragging(false);
    onMoveBack();
  };
  const onGripKey = (event: KeyboardEvent<HTMLElement>) => {
    const by = moveKey(event);
    if (!by || !card.current) return;
    // The arrows would scroll the diff too.
    event.preventDefault();
    const box = card.current.getBoundingClientRect();
    onMove({ x: box.left + by.x, y: box.top + by.y });
  };

  // Enter asks; Shift+Enter starts a new line.
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
    event.preventDefault();
    if (!problem && agent) onAsk();
  };

  return (
    <section
      ref={card}
      className={classes("ask-card", moved && "ask-card-moved")}
      role="dialog"
      aria-label={`Ask why${example ? ", an example" : ""}: ${linesLabel(lines)}`}
      aria-describedby={phase.kind === "answer" ? answerId : undefined}
      tabIndex={-1}
      style={style}
    >
      <header
        className={classes("ask-card-header", "ask-card-drag", dragging && "ask-card-dragging")}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerStop}
        onLostPointerCapture={onPointerStop}
        onDoubleClick={(event) => {
          if (!(event.target as Element).closest(".ask-card-close")) moveBack();
        }}
      >
        <IconButton
          className="ask-card-grip"
          icon={<GripIcon />}
          label="Move the card with the arrow keys, or put it back with Enter"
          title="Drag to move the card. Double-click to put it back by its lines."
          onKeyDown={onGripKey}
          onClick={(event) => {
            // From the keyboard (or a screen reader) only: a mouse's click does nothing alone.
            if (event.detail === 0) moveBack();
          }}
        />
        <span className="ask-card-title">Ask why</span>
        <span className="ask-card-tag" title={PREVIEW_NOTE}>
          Preview
        </span>
        {example && <span className="ask-card-tag ask-card-example">Example</span>}
        <span className="ask-card-lines muted">{linesLabel(lines)}</span>
        <IconButton
          className="ask-card-close"
          icon={<CloseIcon />}
          label="Close"
          title="Close (Esc)"
          onClick={onClose}
        />
      </header>
      {reload ? (
        <div className="ask-card-body">
          <p className="ask-card-asked">{question}</p>
          {phase.kind === "error" && <p className="ask-card-problem">{phase.error}</p>}
          <p className="ask-card-note" role="status">
            {DROPPED_NOTE}
          </p>
          <div className="ask-card-actions">
            <Button variant="primary" onClick={reload}>
              Reload
            </Button>
          </div>
        </div>
      ) : phase.kind === "compose" ? (
        <form
          className="ask-card-body"
          onSubmit={(event) => {
            event.preventDefault();
            if (!problem && agent) onAsk();
          }}
        >
          <textarea
            ref={field}
            className="ask-card-question"
            aria-label="Your question"
            rows={2}
            maxLength={MAX_QUESTION_CHARS}
            value={question}
            onChange={(event) => onQuestion(event.target.value)}
            onKeyDown={onKeyDown}
          />
          {agent && (
            <p className="ask-card-note muted">
              {sentNote(reason, agent)}
              {onLearnMore && (
                <>
                  {" "}
                  <LearnMore topic="what Ask why sends" onOpen={onLearnMore} />
                </>
              )}
            </p>
          )}
          {agents && !agent && (
            <>
              <p className="ask-card-problem">{NO_AGENT}</p>
              {agents.refused.map((why) => (
                <p key={why} className="ask-card-problem">
                  {why}
                </p>
              ))}
            </>
          )}
          {problem && <p className="ask-card-problem">{problem}</p>}
          <div className="ask-card-actions">
            {agent && agents && agents.available.length > 1 && (
              <Segmented
                label="Agent to ask"
                options={agents.available.map((key) => ({ key, label: agentName(key) }))}
                value={agent}
                onChange={onAgent}
              />
            )}
            <Button submit variant="primary" disabled={problem !== null || agent === null}>
              {agent ? `Ask ${agentName(agent)}` : "Ask"}
            </Button>
          </div>
        </form>
      ) : (
        <div className="ask-card-body">
          <p className="ask-card-asked">{question}</p>
          <div className="ask-card-result" aria-live="polite">
            {phase.kind === "asking" && (
              <p className="ask-card-wait muted">Asking {agentName(phase.agent)}…</p>
            )}
            {phase.kind === "answer" && (
              <>
                <div className="ask-card-answer" id={answerId}>
                  {answerBlocks(phase.answer.text).map((block, n) =>
                    // The index is the key: an answer's blocks never change.
                    block.kind === "code" ? (
                      <pre key={n}>{block.text}</pre>
                    ) : (
                      <p key={n}>{formatted(block.parts)}</p>
                    ),
                  )}
                </div>
                <p className="ask-card-note muted">
                  {example || !phase.agent ? (
                    EXAMPLE_NOTE
                  ) : (
                    <>
                      {agentWithModel(phase.agent)} worked this out from the diff. It didn't write the
                      change and doesn't remember it, so treat it as a likely reason, not a fact.
                    </>
                  )}
                  {phase.answer.cutShort && " The answer was too long and is cut short."}
                </p>
              </>
            )}
            {phase.kind === "error" && <p className="ask-card-problem">{phase.error}</p>}
          </div>
          {copy.kind === "failed" && <p className="ask-card-problem">Couldn't copy: {copy.error}</p>}
          <div className="ask-card-actions">
            {phase.kind === "answer" && agentPrompt !== undefined && (
              <>
                {/* Always on the page, so screen readers announce what appears in it. */}
                <span className="ask-card-copied muted" role="status">
                  {copy.kind === "copied" ? "Copied: paste it into your agent." : ""}
                </span>
                <Button
                  title="Copy where these lines are, your question and the answer, to ask more in your own coding agent"
                  onClick={() => copyForAgent(agentPrompt)}
                >
                  Copy for agent
                </Button>
              </>
            )}
            {phase.kind === "asking" ? (
              <Button onClick={onStop}>Stop</Button>
            ) : (
              <Button onClick={onAgain}>
                {phase.kind === "answer" ? "Ask again" : "Back to the question"}
              </Button>
            )}
          </div>
        </div>
      )}
    </section>
  );
}

/**
 * A line of the answer with its code, bold and italic (see `askAnswer.ts`).
 * Every piece goes on the page as text: nothing in an answer is ever HTML.
 */
function formatted(parts: Inline[]): ReactNode[] {
  return parts.map((part, n) => {
    if (part.kind === "text") return part.text;
    if (part.kind === "code") return <code key={n}>{part.text}</code>;
    if (part.kind === "bold") return <strong key={n}>{formatted(part.parts)}</strong>;
    return <em key={n}>{formatted(part.parts)}</em>;
  });
}
