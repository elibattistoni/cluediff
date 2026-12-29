/**
 * A splitter between two panes side by side (the left panel and the diff),
 * or one above the other (`horizontal`: History's commits and files): where
 * it sits, as the first pane's share of the width or height (0–1), and what
 * the pointer and the keys do to it. "Width" below is the height for a
 * horizontal splitter. Kept apart from the component
 * (Splitter.tsx), so it is tested without a DOM.
 */

/** The width of the two panes together and the narrowest a pane may get, in px. */
export interface SplitLimits {
  width: number;
  minPane: number;
  /** The largest share of the first pane (the left panel: half the window); none when left out. */
  maxShare?: number;
}

/**
 * The lowest and highest share a person can give the first pane: both panes
 * keep `minPane`, and the first one stays within `maxShare`. When the
 * container is too narrow for that, the only share is 0.5.
 */
export function shareRange({ width, minPane, maxShare = 1 }: SplitLimits): [number, number] {
  if (!(width > 0) || 2 * minPane >= width) return [0.5, 0.5];
  const lo = minPane / width;
  const hi = Math.min(1 - minPane / width, maxShare);
  return hi < lo ? [0.5, 0.5] : [lo, hi];
}

/** `share` moved into the range (see `shareRange`). */
export function clampShare(share: number, limits: SplitLimits): number {
  const [lo, hi] = shareRange(limits);
  return Math.min(Math.max(share, lo), hi);
}

/** The share for a pointer `x` px from the left edge of the panes. */
export function shareAt(x: number, limits: SplitLimits): number {
  return limits.width > 0 ? clampShare(x / limits.width, limits) : 0.5;
}

/**
 * Which way the splitter's line runs, as `aria-orientation` says it:
 * `vertical` between panes side by side, `horizontal` between panes one
 * above the other.
 */
export type SplitOrientation = "vertical" | "horizontal";

/** How far an arrow key moves the splitter: a share of the width. */
export const STEP = 0.02;
/** How far Shift + an arrow key moves it. */
export const BIG_STEP = 0.1;

/**
 * The share after a key, `"reset"` for Enter, or `null` when the key doesn't
 * move the splitter. As in the WAI-ARIA "window splitter": Left and Right
 * move it by `STEP` (`BIG_STEP` with Shift), Home and End to the narrowest
 * first or second pane. Enter differs on purpose: the pattern collapses and
 * restores a pane, ClueDiff puts the splitter back where it started (Elisa's
 * choice). Enter always resets, even where the splitter already is: a share
 * set by hand that happens to equal the start is still dropped.
 *
 * A share outside the range only moves into the range: Right from 0 goes to
 * the narrowest first pane, Left from 0 does nothing.
 */
export function splitKey(
  event: { key: string; shiftKey: boolean },
  share: number,
  limits: SplitLimits,
  orientation: SplitOrientation = "vertical",
): number | "reset" | null {
  const step = event.shiftKey ? BIG_STEP : STEP;
  const [lo, hi] = shareRange(limits);
  // A horizontal splitter moves with Up and Down instead.
  const [less, more] = orientation === "vertical" ? ["ArrowLeft", "ArrowRight"] : ["ArrowUp", "ArrowDown"];
  let next: number;
  switch (event.key) {
    case less:
      next = Math.min(share, clampShare(share - step, limits));
      break;
    case more:
      next = Math.max(share, clampShare(share + step, limits));
      break;
    case "Home":
      next = lo;
      break;
    case "End":
      next = hi;
      break;
    case "Enter":
      return "reset";
    default:
      return null;
  }
  return next === share ? null : next;
}

/**
 * Where the splitter's grab area sits, `grab` px wide: centred on the line
 * between the panes (`position` px from the left), but kept inside the
 * panes, so it can still be grabbed when one pane has the whole width.
 * `left`: the grab area's left edge; `line`: where the 1 px line starts
 * inside it, on the last pixel of the first pane.
 */
export function grabArea(
  position: number,
  width: number,
  grab: number,
): { left: number; line: number } {
  const left = Math.min(Math.max(position - grab / 2, 0), Math.max(width - grab, 0));
  const line = Math.min(Math.max(position - 1 - left, 0), grab - 1);
  return { left, line };
}

/** The browser's frames, for `createDrag`. */
export const animationFrames: Frames = {
  request: (run) => requestAnimationFrame(run),
  cancel: (id) => cancelAnimationFrame(id),
};

/** How a drag waits for the next frame: `requestAnimationFrame` in the app, a queue in tests. */
export interface Frames {
  request(run: () => void): number;
  cancel(id: number): void;
}

/**
 * One drag, by one pointer (see `createDrag`): of a splitter, whose position
 * is a number, or of the Ask why card, whose position (`P`) is a point.
 */
export interface Drag<P = number> {
  /** Whether a pointer is dragging. */
  readonly active: boolean;
  /** A pointer goes down on the splitter; `false` when another one already drags it. */
  start(pointer: number): boolean;
  /** A pointer moves to `x` px from the panes' left edge; only the dragging one counts. */
  move(pointer: number, x: P): void;
  /**
   * The dragging pointer goes up at `x`: if it moved during the drag, `x` is
   * applied now (else the last move's position, or nothing); a click without
   * a move leaves the splitter where it is. `false` for another pointer.
   */
  end(pointer: number, x?: P): boolean;
  /**
   * The drag stops without its last position (pointer cancelled, capture
   * lost, unmounted): positions already applied stay. With a pointer, only
   * that pointer's drag; `false` for another pointer.
   */
  cancel(pointer?: number): boolean;
}

/**
 * A drag that applies at most one position per frame, the latest, through
 * `apply`. The caller turns `x` into a share in `apply`, with the width as
 * it is then, not as it was when the pointer moved. Other pointers (a second
 * finger) can't move or end it.
 */
export function createDrag<P = number>(frames: Frames, apply: (x: P) => void): Drag<P> {
  let pointer: number | null = null;
  let pending: P | null = null;
  let moved = false;
  let frame = 0;
  const flush = () => {
    frame = 0;
    if (pending === null) return;
    const x = pending;
    pending = null;
    apply(x);
  };
  const clear = () => {
    if (frame) frames.cancel(frame);
    frame = 0;
    pending = null;
    moved = false;
    pointer = null;
  };
  return {
    get active() {
      return pointer !== null;
    },
    start(id) {
      if (pointer !== null) return false;
      pointer = id;
      return true;
    },
    move(id, x) {
      if (id !== pointer) return;
      moved = true;
      pending = x;
      if (!frame) frame = frames.request(flush);
    },
    end(id, x) {
      if (id !== pointer) return false;
      if (frame) frames.cancel(frame);
      if (moved && x !== undefined) pending = x;
      flush();
      clear();
      return true;
    },
    cancel(id) {
      if (pointer === null || (id !== undefined && id !== pointer)) return false;
      clear();
      return true;
    },
  };
}
