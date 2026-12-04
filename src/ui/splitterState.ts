/**
 * A splitter between two panes side by side (the diff's A and B; later the
 * left panel): where it sits, as the first pane's share of the width (0–1),
 * and what the pointer and the keys do to it. Kept apart from the component
 * (Splitter.tsx), so it is tested without a DOM.
 */

/** The width of the two panes together and the narrowest a pane may get, in px. */
export interface SplitLimits {
  width: number;
  minPane: number;
}

/**
 * The lowest and highest share a person can give the first pane: both panes
 * keep `minPane`. When the container is too narrow for two minimums, the
 * only share is 0.5.
 */
export function shareRange({ width, minPane }: SplitLimits): [number, number] {
  if (!(width > 0) || 2 * minPane >= width) return [0.5, 0.5];
  return [minPane / width, 1 - minPane / width];
}

/** `share` moved into the range (see `shareRange`). */
export function clampShare(share: number, limits: SplitLimits): number {
  const [lo, hi] = shareRange(limits);
  return Math.min(Math.max(share, lo), hi);
}

/**
 * The share to show for one a person set (`null`: none yet): kept in the
 * range, which moves with the width, except the reset share itself, which
 * may give a pane the whole width.
 */
export function shownShare(set: number | null, reset: number, limits: SplitLimits): number {
  return set === null || set === reset ? reset : clampShare(set, limits);
}

/** The share for a pointer `x` px from the left edge of the panes. */
export function shareAt(x: number, limits: SplitLimits): number {
  return limits.width > 0 ? clampShare(x / limits.width, limits) : 0.5;
}

/** How far an arrow key moves the splitter: a share of the width. */
export const STEP = 0.02;
/** How far Shift + an arrow key moves it. */
export const BIG_STEP = 0.1;

/**
 * The share after a key, or `null` when the key doesn't move the splitter
 * (WAI-ARIA "window splitter"): Left and Right move it by `STEP` (`BIG_STEP`
 * with Shift), Home and End to the narrowest first or second pane, Enter
 * back to `reset`.
 *
 * A share outside the range (a pane given the whole width because the other
 * side is missing) only moves into the range: Right from 0 goes to the
 * narrowest first pane, Left from 0 does nothing.
 */
export function splitKey(
  event: { key: string; shiftKey: boolean },
  share: number,
  reset: number,
  limits: SplitLimits,
): number | null {
  const step = event.shiftKey ? BIG_STEP : STEP;
  const [lo, hi] = shareRange(limits);
  let next: number;
  switch (event.key) {
    case "ArrowLeft":
      next = Math.min(share, clampShare(share - step, limits));
      break;
    case "ArrowRight":
      next = Math.max(share, clampShare(share + step, limits));
      break;
    case "Home":
      next = lo;
      break;
    case "End":
      next = hi;
      break;
    case "Enter":
      next = reset;
      break;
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
