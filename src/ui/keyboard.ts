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
 * The option a key moves to in a radio group (WAI-ARIA): Left and Up go
 * back, Right and Down forward, wrapping at the ends; Home and End.
 */
export function radioIndex(key: string, current: number, count: number): number | null {
  const horizontal = key === "ArrowUp" ? "ArrowLeft" : key === "ArrowDown" ? "ArrowRight" : key;
  return nextIndex(horizontal, current, count, "horizontal", true);
}

/**
 * The item that gets the group's Tab stop (`tabIndex` 0): the selected one,
 * else the first, so the group is always reachable with Tab.
 */
export function tabStopIndex(selected: number, count: number): number {
  return selected >= 0 && selected < count ? selected : 0;
}

/** What a key does to a dropdown (see `dropdownKey`). */
export type DropdownAction =
  /** Open the menu with this option active. */
  | { type: "open"; active: number }
  /** Make another option active (the menu stays open). */
  | { type: "move"; active: number }
  /** Pick this option and close; `keepDefault`: let the key do its usual job too (Tab). */
  | { type: "pick"; index: number; keepDefault?: boolean }
  /** Close without picking; `keepDefault`: let the key do its usual job too (Tab). */
  | { type: "close"; keepDefault?: boolean };

/** How far Page Up and Page Down move in a menu. */
const PAGE = 10;

/**
 * The keyboard of a dropdown (a "select-only combobox" in WAI-ARIA terms):
 * focus stays on the dropdown, and the active option is the one the keys
 * move between. `active` is the active option when open, else the picked
 * one (-1: none). Typing to search is `typeAheadIndex`.
 *
 * Closed: Down, Up, Enter, Space (and Alt+Down) open it on the picked
 * option; Home and End open it on the first and last. Open: Up/Down, Home,
 * End, Page Up/Down move; Enter, Space and Alt+Up pick and close; Tab picks
 * and moves on; Escape closes without picking.
 */
export function dropdownKey(
  event: { key: string; altKey: boolean },
  open: boolean,
  active: number,
  count: number,
): DropdownAction | null {
  if (count <= 0) return open ? { type: "close" } : null;
  const last = count - 1;
  const from = active >= 0 && active < count ? active : -1;
  const clamp = (i: number) => Math.min(Math.max(i, 0), last);
  if (!open) {
    switch (event.key) {
      case "ArrowDown":
      case "ArrowUp":
      case "Enter":
      case " ":
        return { type: "open", active: from === -1 ? 0 : from };
      case "Home":
        return { type: "open", active: 0 };
      case "End":
        return { type: "open", active: last };
      default:
        return null;
    }
  }
  const pick = (keepDefault?: boolean): DropdownAction =>
    // No active option (it left the list): close, and Tab still moves the focus.
    from === -1 ? { type: "close", keepDefault } : { type: "pick", index: from, keepDefault };
  switch (event.key) {
    case "ArrowUp":
      return event.altKey ? pick() : { type: "move", active: from === -1 ? 0 : clamp(from - 1) };
    case "ArrowDown":
      return { type: "move", active: from === -1 ? 0 : clamp(from + 1) };
    case "Home":
      return { type: "move", active: 0 };
    case "End":
      return { type: "move", active: last };
    case "PageUp":
      return { type: "move", active: clamp(from - PAGE) };
    case "PageDown":
      return { type: "move", active: clamp(from + PAGE) };
    case "Enter":
    case " ":
      return pick();
    case "Tab":
      return pick(true);
    case "Escape":
      return { type: "close" };
    default:
      return null;
  }
}

/**
 * The option that typed text goes to, or -1: the next label that starts with
 * `query` (case ignored), from `from`. One letter, or the same letter typed
 * again ("mmm"), goes to the next match after `from`, so repeating a letter
 * cycles through the options that start with it; longer text may stay on
 * `from` while it still matches.
 */
export function typeAheadIndex(labels: readonly string[], query: string, from: number): number {
  const count = labels.length;
  if (count === 0 || query === "") return -1;
  const q = query.toLowerCase();
  const repeated = [...q].every((c) => c === q[0]);
  const search = repeated ? q[0] : q;
  const start = (repeated ? from + 1 : Math.max(from, 0)) % count;
  for (let i = 0; i < count; i++) {
    const index = (((start + i) % count) + count) % count;
    if (labels[index].toLowerCase().startsWith(search)) return index;
  }
  return -1;
}
