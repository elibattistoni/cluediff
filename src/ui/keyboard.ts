/**
 * Arrow-key movement in a group of items with one Tab stop (a list, a row of
 * tabs): the arrow keys move between the items, Tab leaves the group.
 */
export type Orientation = "vertical" | "horizontal";

/**
 * The item the key moves to, or `null` when the key doesn't move. Up/Down in
 * a vertical group, Left/Right in a horizontal one; Home and End go to the
 * first and last item. Stops at the ends (no wrap-around), like a native list.
 */
export function nextIndex(
  key: string,
  current: number,
  count: number,
  orientation: Orientation,
): number | null {
  if (count <= 0) return null;
  const back = orientation === "vertical" ? "ArrowUp" : "ArrowLeft";
  const forward = orientation === "vertical" ? "ArrowDown" : "ArrowRight";
  // An item outside the group (e.g. none selected yet) counts as "before the first".
  const from = current >= 0 && current < count ? current : -1;
  let to: number;
  switch (key) {
    case back:
      to = from === -1 ? 0 : Math.max(from - 1, 0);
      break;
    case forward:
      to = Math.min(from + 1, count - 1);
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
