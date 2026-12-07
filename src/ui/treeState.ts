/**
 * The keyboard of a tree (the Files tab's folders and files), as in the
 * WAI-ARIA "tree view" pattern. Kept apart from the component (Tree.tsx), so
 * it is tested without a DOM.
 */
import { nextIndex } from "./keyboard";

/** What the tree needs to know about a shown row. */
export interface TreeItem {
  /** Unique among the rows. */
  key: string;
  /** 0 at the top. */
  depth: number;
  /** The key of the folder row it is in; `null` at the top. */
  parent: string | null;
  /** Its place among the rows of its folder (1-based) and how many there are. */
  position: number;
  siblings: number;
  /** A folder: whether it is open. `null` for a leaf (a file). */
  open: boolean | null;
  /** A leaf that is shown but can't be chosen (e.g. an ignored name). */
  disabled?: boolean;
  /** A row that stands for several folders (`a/b`): the key each of them has alone. */
  aliases?: readonly string[];
}

/** Whether choosing the row (a click, Enter, or the keys reaching it) selects it: a leaf that isn't disabled. */
export function selectable(row: TreeItem): boolean {
  return row.open === null && !row.disabled;
}

export type TreeAction =
  /** Move the focus to this row; on a leaf that isn't disabled, select it too. */
  | { type: "focus"; index: number }
  /** Open or close this folder. */
  | { type: "toggle"; index: number; open: boolean }
  /** Enter or Space: select a leaf, open or close a folder (never on a disabled leaf). */
  | { type: "activate"; index: number };

/**
 * What a key does on the focused row (`focused`, -1 when none):
 * - Up/Down, Home and End move between the shown rows, stopping at the ends.
 * - Right opens a closed folder; on an open one it goes to its first row.
 * - Left closes an open folder; elsewhere it goes to the folder the row is in.
 * - Enter and Space select a file, or open or close a folder; nothing on a
 *   disabled leaf.
 */
export function treeKey(
  key: string,
  rows: readonly TreeItem[],
  focused: number,
): TreeAction | null {
  const row = focused >= 0 && focused < rows.length ? rows[focused] : undefined;
  switch (key) {
    case "ArrowRight":
      if (!row || row.open === null) return null;
      if (!row.open) return { type: "toggle", index: focused, open: true };
      return rows[focused + 1]?.parent === row.key ? { type: "focus", index: focused + 1 } : null;
    case "ArrowLeft": {
      if (!row) return null;
      if (row.open) return { type: "toggle", index: focused, open: false };
      if (row.parent === null) return null;
      const parent = rows.findIndex((r) => r.key === row.parent);
      return parent === -1 ? null : { type: "focus", index: parent };
    }
    case "Enter":
    case " ":
      return row && !row.disabled ? { type: "activate", index: focused } : null;
    default: {
      const to = nextIndex(key, focused, rows.length, "vertical");
      return to === null ? null : { type: "focus", index: to };
    }
  }
}

/**
 * The row that gets the tree's Tab stop (`tabIndex` 0), among the shown
 * rows: the focused one while the focus is in the tree (`focusedKey`), else
 * the selected one, else the first, as the WAI-ARIA tree view says for
 * entering a single-select tree.
 */
export function treeTabStop(
  rows: readonly TreeItem[],
  focusedKey: string | null,
  selectedKey: string | undefined,
): number {
  const focused = focusedKey === null ? -1 : rows.findIndex((r) => r.key === focusedKey);
  if (focused !== -1) return focused;
  const selected = selectedKey === undefined ? -1 : rows.findIndex((r) => r.key === selectedKey);
  return selected !== -1 ? selected : 0;
}

/**
 * The row that takes the focus when the focused one (`lost`) is no longer
 * shown: the row that now stands for it (a folder merged with its only
 * folder once listed), else the tree's Tab stop.
 */
export function focusHeir(rows: readonly TreeItem[], lost: string, tabStop: number): number {
  const heir = rows.findIndex((r) => r.aliases?.includes(lost));
  return heir !== -1 ? heir : tabStop;
}
