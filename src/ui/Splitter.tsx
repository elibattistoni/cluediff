import {
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
  useEffect,
  useRef,
  useState,
} from "react";
import { grabArea, type SplitLimits, shareAt, shareRange, splitKey } from "./splitterState";

/** How wide the grab area is, around the 1 px line, in px. */
const GRAB = 8;

interface Props {
  /** The first pane's share of the width (0–1). */
  share: number;
  /** The two panes' width together and a pane's minimum, in px. */
  limits: SplitLimits;
  /** The share that Enter and a double-click go back to. */
  reset: number;
  onChange: (share: number) => void;
  /** What it splits, for screen readers. */
  label: string;
  /** The id of the first pane (`aria-controls`). */
  controls: string;
  /** The value as screen readers say it, from the first pane's percent. */
  valueText?: (percent: number) => string;
}

/**
 * A vertical line between two panes that a person drags, or moves with the
 * keyboard (see `splitKey`), to share the width between them. Placed over
 * the panes: its parent must be positioned, with the panes' left edge.
 */
export function Splitter({ share, limits, reset, onChange, label, controls, valueText }: Props) {
  const [dragging, setDragging] = useState(false);
  // One width change per frame while dragging, from the last pointer position.
  const pending = useRef<number | null>(null);
  const frame = useRef(0);
  useEffect(() => () => cancelAnimationFrame(frame.current), []);

  const position = Math.round(share * limits.width);
  const { left, line } = grabArea(position, limits.width, GRAB);
  const [lo, hi] = shareRange(limits);
  const percent = Math.round(share * 100);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    // No text selection while dragging; the separator still takes the focus.
    event.preventDefault();
    event.currentTarget.focus();
    event.currentTarget.setPointerCapture(event.pointerId);
    setDragging(true);
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    const parent = event.currentTarget.parentElement;
    if (!parent) return;
    pending.current = event.clientX - parent.getBoundingClientRect().left;
    if (frame.current) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = 0;
      if (pending.current !== null) onChange(shareAt(pending.current, limits));
    });
  };

  const stop = () => {
    setDragging(false);
    pending.current = null;
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const next = splitKey(event, share, reset, limits);
    if (next === null) return;
    event.preventDefault();
    onChange(next);
  };

  const style = { left, width: GRAB, "--splitter-line": `${line}px` } as CSSProperties;

  return (
    // A focusable separator is a widget in WAI-ARIA (it has a value), so it
    // takes the focus and keys like a slider; an <hr> can't.
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-controls={controls}
      aria-valuenow={percent}
      aria-valuemin={Math.round(lo * 100)}
      aria-valuemax={Math.round(hi * 100)}
      aria-valuetext={valueText?.(percent)}
      tabIndex={0}
      className={dragging ? "splitter splitter-dragging" : "splitter"}
      style={style}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={stop}
      onPointerCancel={stop}
      onLostPointerCapture={stop}
      onDoubleClick={() => onChange(reset)}
      onKeyDown={onKeyDown}
    />
  );
}
