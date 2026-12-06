import {
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import {
  createDrag,
  type Drag,
  grabArea,
  type SplitLimits,
  type SplitOrientation,
  shareAt,
  shareRange,
  splitKey,
} from "./splitterState";
import { classes } from "./Button";

/** How wide the grab area is, around the 1 px line, in px. */
const GRAB = 8;

interface Props {
  /** The first pane's share of the width (0–1). */
  share: number;
  /** The two panes' width together and a pane's minimum, in px. */
  limits: SplitLimits;
  /** A share set by hand: dragged or moved with the keys. */
  onChange: (share: number) => void;
  /** Enter or a double-click: back to where the splitter started. */
  onReset: () => void;
  /** What it splits, for screen readers. */
  label: string;
  /** The id of the first pane (`aria-controls`). */
  controls: string;
  /** The value as screen readers say it, from the first pane's percent. */
  valueText?: (percent: number) => string;
  /**
   * `vertical` (the default): a line between panes side by side, sharing
   * the width. `horizontal`: between panes one above the other, sharing the
   * height; `limits.width` is then the height.
   */
  orientation?: SplitOrientation;
}

const animationFrames = {
  request: (run: () => void) => requestAnimationFrame(run),
  cancel: (id: number) => cancelAnimationFrame(id),
};

/**
 * A line between two panes that a person drags, or moves with the keyboard
 * (see `splitKey`), to share the width (or height) between them. Placed over
 * the panes: its parent must be positioned, with the panes' left (top) edge.
 */
export function Splitter({
  share,
  limits,
  onChange,
  onReset,
  label,
  controls,
  valueText,
  orientation = "vertical",
}: Props) {
  const across = orientation === "horizontal";
  const [dragging, setDragging] = useState(false);
  // Read when a drag applies a position: the width and handler of the latest
  // committed render, not of the render the pointer moved in.
  const latest = useRef({ limits, onChange });
  useLayoutEffect(() => {
    latest.current = { limits, onChange };
  });
  const drag = useRef<Drag | null>(null);
  drag.current ??= createDrag(animationFrames, (x) =>
    latest.current.onChange(shareAt(x, latest.current.limits)),
  );
  useEffect(() => () => void drag.current?.cancel(), []);

  const position = Math.round(share * limits.width);
  const { left, line } = grabArea(position, limits.width, GRAB);
  const [lo, hi] = shareRange(limits);
  const percent = Math.round(share * 100);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || !drag.current?.start(event.pointerId)) return;
    // No text selection while dragging; the separator still takes the focus.
    event.preventDefault();
    event.currentTarget.focus();
    event.currentTarget.setPointerCapture(event.pointerId);
    setDragging(true);
  };

  /** How far the pointer is from the panes' left (top) edge, in px. */
  const offset = (event: PointerEvent<HTMLDivElement>, parent: HTMLElement) => {
    const box = parent.getBoundingClientRect();
    return across ? event.clientY - box.top : event.clientX - box.left;
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const parent = event.currentTarget.parentElement;
    if (!parent || !drag.current?.active) return;
    drag.current.move(event.pointerId, offset(event, parent));
  };

  const onPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    const parent = event.currentTarget.parentElement;
    const x = parent ? offset(event, parent) : undefined;
    if (drag.current?.end(event.pointerId, x)) setDragging(false);
  };

  // A reset ends a drag still going on (Enter with the button down), so a
  // position waiting for its frame can't undo the reset.
  const reset = () => {
    if (drag.current?.cancel()) setDragging(false);
    onReset();
  };

  const onPointerStop = (event: PointerEvent<HTMLDivElement>) => {
    if (drag.current?.cancel(event.pointerId)) setDragging(false);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const next = splitKey(event, share, limits, orientation);
    if (next === null) return;
    event.preventDefault();
    if (next === "reset") reset();
    else onChange(next);
  };

  const place: CSSProperties = across ? { top: left, height: GRAB } : { left, width: GRAB };
  const style = { ...place, "--splitter-line": `${line}px` } as CSSProperties;

  return (
    // A focusable separator is a widget in WAI-ARIA (it has a value), so it
    // takes the focus and keys like a slider; an <hr> can't.
    <div
      role="separator"
      aria-orientation={orientation}
      aria-label={label}
      aria-controls={controls}
      aria-valuenow={percent}
      aria-valuemin={Math.round(lo * 100)}
      aria-valuemax={Math.round(hi * 100)}
      aria-valuetext={valueText?.(percent)}
      tabIndex={0}
      className={classes("splitter", across && "splitter-horizontal", dragging && "splitter-dragging")}
      style={style}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerStop}
      onLostPointerCapture={onPointerStop}
      onDoubleClick={reset}
      onKeyDown={onKeyDown}
    />
  );
}
