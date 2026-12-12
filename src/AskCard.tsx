import {
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";
import {
  AGENT_NAME,
  AGENT_WITH_MODEL,
  type AskPhase,
  cannotAsk,
  cardTakesFocus,
  EXAMPLE_NOTE,
  linesLabel,
  MAX_QUESTION_CHARS,
  PREVIEW_NOTE,
  sentNote,
} from "./ask";
import { answerBlocks, type Inline } from "./askAnswer";
import type { AskLines } from "./backend";
import { copyText } from "./clipboard";
import { errorMessage } from "./compare";
import { Button, CloseIcon, IconButton } from "./ui";

interface Props {
  /** The lines the question is about. */
  lines: AskLines;
  question: string;
  phase: AskPhase;
  /** Whether an ask sends B's commit message: B is a commit, not a worktree. */
  commitMessage: boolean;
  /** Where the card goes (see `AskWhy`). */
  style?: CSSProperties;
  onQuestion: (question: string) => void;
  onAsk: () => void;
  onStop: () => void;
  /** Back to the question, to change it or ask again. */
  onAgain: () => void;
  onClose: () => void;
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
  commitMessage,
  style,
  onQuestion,
  onAsk,
  onStop,
  onAgain,
  onClose,
  focusKey,
  agentPrompt,
}: Props) {
  const card = useRef<HTMLElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const problem = cannotAsk(lines, question);
  const example = phase.kind === "answer" && phase.example === true;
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
  // so its answer is read out.
  useEffect(() => {
    const clicked = focusKey !== undefined && focusKey !== focusedFor.current;
    focusedFor.current = focusKey;
    if (phase.kind === "compose") {
      field.current?.focus();
      field.current?.select();
    } else if (clicked || cardTakesFocus(document.activeElement, document.body, card.current)) {
      card.current?.focus();
    }
  }, [phase.kind, focusKey]);

  // Enter asks; Shift+Enter starts a new line.
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
    event.preventDefault();
    if (!problem) onAsk();
  };

  return (
    <section
      ref={card}
      className="ask-card"
      role="dialog"
      aria-label={`Ask why${example ? ", an example" : ""}: ${linesLabel(lines)}`}
      aria-describedby={phase.kind === "answer" ? answerId : undefined}
      tabIndex={-1}
      style={style}
    >
      <header className="ask-card-header">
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
      {phase.kind === "compose" ? (
        <form
          className="ask-card-body"
          onSubmit={(event) => {
            event.preventDefault();
            if (!problem) onAsk();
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
          <p className="ask-card-note muted">
            {sentNote(lines, commitMessage)} {PREVIEW_NOTE}
          </p>
          {problem && <p className="ask-card-problem">{problem}</p>}
          <div className="ask-card-actions">
            <Button submit variant="primary" disabled={problem !== null}>
              Ask {AGENT_NAME}
            </Button>
          </div>
        </form>
      ) : (
        <div className="ask-card-body">
          <p className="ask-card-asked">{question}</p>
          <div className="ask-card-result" aria-live="polite">
            {phase.kind === "asking" && <p className="ask-card-wait muted">Asking {AGENT_NAME}…</p>}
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
                  {example ? (
                    EXAMPLE_NOTE
                  ) : (
                    <>
                      {AGENT_WITH_MODEL} worked this out from the diff. It didn't write the change and
                      doesn't remember it, so treat it as a likely reason, not a fact.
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
