/**
 * Arrow-key movement in a group of items with one Tab stop (a list, a row of
 * tabs): the arrow keys move between the items, Tab leaves the group.
 */
export type Orientation = "vertical" | "horizontal";

/**
 * The item the key moves to, or `null` when the key doesn't move. Up/Down in
 * a vertical group, Left/Right in a horizontal one; Home and End go to the
 * first and last item. Stops at the ends, like a native list, unless `wrap`
 * (tabs): then past the last item comes the first, and the other way round.
 */
export function nextIndex(
  key: string,
  current: number,
  count: number,
  orientation: Orientation,
  wrap = false,
): number | null {
  if (count <= 0) return null;
  const back = orientation === "vertical" ? "ArrowUp" : "ArrowLeft";
  const forward = orientation === "vertical" ? "ArrowDown" : "ArrowRight";
  // An item outside the group (e.g. none selected yet) counts as "before the first".
  const from = current >= 0 && current < count ? current : -1;
  let to: number;
  switch (key) {
    case back:
      if (from === -1) to = 0;
      else if (from === 0) to = wrap ? count - 1 : 0;
      else to = from - 1;
      break;
    case forward:
      if (from === count - 1) to = wrap ? 0 : from;
      else to = from + 1;
      break;
    case "Home":
      to = 0;
      break;
    case "End":
      to = count - 1;
      break;
    default:
      return null;
  }
  return to === from ? null : to;
}

/**
 * The item that gets the group's Tab stop (`tabIndex` 0): the selected one,
 * else the first, so the group is always reachable with Tab.
 */
export function tabStopIndex(selected: number, count: number): number {
  return selected >= 0 && selected < count ? selected : 0;
}
