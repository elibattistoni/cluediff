import { dropdownKey, typeAheadIndex } from "./keyboard";

/**
 * What a dropdown does, as plain functions: `Dropdown.tsx` only renders and
 * passes events in. Tested without a DOM in `dropdownState.test.ts`.
 */

/** How long typed letters add up to one search, as in a native menu. */
export const TYPE_AHEAD_MS = 500;

export interface DropdownState {
  open: boolean;
  /**
   * The option the keys or the mouse are on, by key: an option list that
   * changes while the menu is open can't move it to another option. A key
   * that is no longer listed means no active option (Enter then picks nothing).
   */
  activeKey: string | null;
  /** The letters typed so far, and when the last one came (ms). */
  typed: string;
  typedAt: number;
}

export const CLOSED: DropdownState = { open: false, activeKey: null, typed: "", typedAt: 0 };

export type DropdownInput =
  | {
      type: "key";
      key: string;
      altKey: boolean;
      ctrlKey: boolean;
      metaKey: boolean;
      /** The event's time stamp, in ms. */
      now: number;
    }
  /** A click on the dropdown itself. */
  | { type: "click" }
  /** The mouse moved onto an option. */
  | { type: "hover"; key: string }
  /** A click on an option. */
  | { type: "choose"; key: string }
  /** The focus left the dropdown (a click elsewhere, a window switch). */
  | { type: "blur" };

export interface DropdownStep {
  state: DropdownState;
  /** The key of a newly picked option: pass it to `onChange`. */
  commit?: string;
  /** The key was used: prevent its default action. */
  handled: boolean;
}

/**
 * The next state of a dropdown after an input. `options` in the order the
 * menu shows them; `value` the picked key; `enabled` false when disabled or
 * empty: then it stays closed and ignores input.
 *
 * Keys: see `dropdownKey`; typing a letter or digit jumps to the option that
 * starts with the letters typed in the last 500 ms. Space is never part of a
 * search (it opens and picks), and the search starts over after a miss, a
 * pick or a close.
 *
 * Tab picks the active option and moves on; any other way of leaving (a
 * click elsewhere, a window switch) closes without picking, as a Mac menu
 * does, so a stray click never reloads the diff.
 */
export function dropdownStep(
  state: DropdownState,
  input: DropdownInput,
  options: readonly { key: string; label: string }[],
  value: string | undefined,
  enabled: boolean,
): DropdownStep {
  if (!enabled || options.length === 0) return { state: CLOSED, handled: false };
  const picked = options.findIndex((o) => o.key === value);
  const active = state.open ? options.findIndex((o) => o.key === state.activeKey) : -1;
  const openAt = (index: number): DropdownState => ({
    open: true,
    activeKey: options[index].key,
    typed: "",
    typedAt: 0,
  });
  const choose = (key: string): DropdownStep => ({
    state: CLOSED,
    commit: key === value ? undefined : key,
    handled: true,
  });

  switch (input.type) {
    case "click":
      return { state: state.open ? CLOSED : openAt(Math.max(picked, 0)), handled: true };
    case "hover":
      return {
        state: state.open && options.some((o) => o.key === input.key)
          ? { ...state, activeKey: input.key }
          : state,
        handled: false,
      };
    case "choose":
      return options.some((o) => o.key === input.key)
        ? choose(input.key)
        : { state: CLOSED, handled: true };
    case "blur":
      return { state: CLOSED, handled: false };
    case "key":
      break;
  }

  const printable =
    input.key.length === 1 &&
    input.key !== " " &&
    !input.ctrlKey &&
    !input.metaKey &&
    !input.altKey;
  if (printable) {
    const fresh = input.now - state.typedAt > TYPE_AHEAD_MS;
    const typed = (fresh ? "" : state.typed) + input.key;
    const match = typeAheadIndex(
      options.map((o) => o.label),
      typed,
      state.open ? active : picked,
    );
    if (match === -1) return { state: { ...state, typed: "", typedAt: 0 }, handled: true };
    return {
      state: { open: true, activeKey: options[match].key, typed, typedAt: input.now },
      handled: true,
    };
  }

  const action = dropdownKey(input, state.open, state.open ? active : picked, options.length);
  if (!action) return { state, handled: false };
  switch (action.type) {
    case "open":
      return { state: openAt(action.active), handled: true };
    case "move":
      return { state: { ...state, activeKey: options[action.active].key }, handled: true };
    case "pick":
      return { ...choose(options[action.index].key), handled: !action.keepDefault };
    case "close":
      return { state: CLOSED, handled: !action.keepDefault };
  }
}

/** Options grouped as the menu shows them: groups in the order their first option comes. */
export function groupOptions<T extends { group?: string }>(
  options: readonly T[],
): { name: string | undefined; items: T[] }[] {
  const groups: { name: string | undefined; items: T[] }[] = [];
  for (const option of options) {
    let group = groups.find((g) => g.name === option.group);
    if (!group) {
      group = { name: option.group, items: [] };
      groups.push(group);
    }
    group.items.push(option);
  }
  return groups;
}

/**
 * Where the menu goes, below its dropdown: `left`, from the dropdown's left
 * edge (negative: shifted left so it stays `margin` inside the window), and
 * `maxHeight`, the room down to `margin` above the window's bottom.
 */
export function menuPlacement(
  trigger: { left: number; bottom: number },
  menuWidth: number,
  viewport: { width: number; height: number },
  gap = 4,
  margin = 16,
): { left: number; maxHeight: number } {
  const overflow = trigger.left + menuWidth - (viewport.width - margin);
  const left = Math.max(overflow > 0 ? -overflow : 0, margin - trigger.left);
  // Never past the window's bottom, even in a window too short for a row.
  const maxHeight = Math.max(viewport.height - trigger.bottom - gap - margin, 0);
  return { left, maxHeight };
}

/**
 * The scroll position that shows the part from `top` to `bottom` in a list
 * `height` tall scrolled to `scrollTop`, moving as little as possible.
 */
export function revealScrollTop(
  scrollTop: number,
  height: number,
  top: number,
  bottom: number,
): number {
  if (top < scrollTop) return top;
  if (bottom > scrollTop + height) return Math.min(top, bottom - height);
  return scrollTop;
}
