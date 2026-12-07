import {
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { classes } from "./Button";
import { ChevronIcon } from "./icons";
import { type TreeItem, focusHeir, selectable, treeKey, treeTabStop } from "./treeState";

interface TreeProps<R extends TreeItem> {
  /** The tree's name for screen readers (e.g. "Changed files"). */
  label: string;
  /** The shown rows, in order: rows inside a closed folder are left out. */
  rows: readonly R[];
  /** The selected leaf's key. */
  selectedKey: string | undefined;
  /** A leaf is chosen: clicked, or reached with the keys. Never a disabled one. */
  onSelect: (row: R) => void;
  /** A folder is opened or closed. */
  onToggle: (row: R, open: boolean) => void;
  /** The row's content, after the folder's chevron. */
  renderRow: (row: R, selected: boolean) => ReactNode;
  /** The row's tooltip, e.g. the full path when the row is cut. */
  rowTitle?: (row: R) => string;
}

/**
 * A tree of folders and leaves (the Files tab): 32 px rows like
 * `SelectList`, one Tab stop. Up/Down, Home and End move the focus, and on a
 * file the selection with it, like the list it replaces; Right and Left
 * open, close and move between a folder and its rows (see `treeKey`). A
 * click on a folder opens or closes it. A disabled leaf (an ignored name)
 * gets the focus, so screen readers read it, but is never selected.
 */
export function Tree<R extends TreeItem>({
  label,
  rows,
  selectedKey,
  onSelect,
  onToggle,
  renderRow,
  rowTitle,
}: TreeProps<R>) {
  const elements = useRef<(HTMLLIElement | null)[]>([]);
  /**
   * The row that has the focus, while the focus is in the tree: it keeps the
   * Tab stop. Forgotten when the focus leaves, so Tab comes back to the
   * selected file (WAI-ARIA tree view), not to a folder the user passed.
   */
  const [focusedKey, setFocusedKey] = useState<string | null>(null);
  /** The row focused last and whether the focus may still be in the tree, for the effect below. */
  const lastFocused = useRef<string | null>(null);
  const focusInside = useRef(false);
  const tabStop = treeTabStop(rows, focusedKey, selectedKey);

  // When the focused row goes away (the rows changed under it), the browser
  // drops focus to the page: give it to the row that replaced it, or to the
  // tree's Tab stop. Without scrolling: the user may be looking elsewhere
  // than where that row is.
  useLayoutEffect(() => {
    const key = lastFocused.current;
    if (!focusInside.current || key === null) return;
    if (rows.some((row) => row.key === key)) return;
    lastFocused.current = null;
    const active = document.activeElement;
    if (active === null || active === document.body) {
      elements.current[focusHeir(rows, key, tabStop)]?.focus({ preventScroll: true });
    }
  });

  const focusRow = (index: number) => {
    const row = rows[index];
    if (!row) return;
    if (selectable(row)) onSelect(row);
    elements.current[index]?.focus();
  };

  const activate = (row: R) => {
    if (row.open !== null) onToggle(row, !row.open);
    else if (selectable(row)) onSelect(row);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLUListElement>) => {
    const focused = elements.current.indexOf(event.target as HTMLLIElement);
    const action = treeKey(event.key, rows, focused);
    // Arrows, Home/End and Space would scroll the panel: the tree handles them.
    if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", " ", "Enter"].includes(event.key)) {
      event.preventDefault();
    }
    if (action === null) return;
    if (action.type === "focus") focusRow(action.index);
    else if (action.type === "toggle") onToggle(rows[action.index], action.open);
    else activate(rows[action.index]);
  };

  return (
    <ul
      className="tree"
      role="tree"
      aria-label={label}
      onKeyDown={onKeyDown}
      onFocus={() => {
        focusInside.current = true;
      }}
      onBlur={(event) => {
        const to = event.relatedTarget;
        if (to && event.currentTarget.contains(to)) return; // Row to row.
        setFocusedKey(null);
        // A row removed while it had the focus (if the browser sends a blur
        // for that at all) is no longer in the page: keep it for the effect
        // above, which restores the focus. A row still in the page lost the
        // focus to another control, or to the page itself (a click on plain
        // text, `relatedTarget` null): a real exit, so nothing is restored
        // later, even if that row goes away then.
        if (event.target.isConnected) {
          focusInside.current = false;
          lastFocused.current = null;
        }
      }}
    >
      {rows.map((row, index) => {
        const isFolder = row.open !== null;
        const isSelected = !isFolder && row.key === selectedKey;
        return (
          <li
            key={row.key}
            ref={(el) => {
              elements.current[index] = el;
            }}
            role="treeitem"
            aria-level={row.depth + 1}
            aria-setsize={row.siblings}
            aria-posinset={row.position}
            aria-expanded={isFolder ? row.open === true : undefined}
            aria-selected={selectable(row) ? isSelected : undefined}
            aria-disabled={row.disabled || undefined}
            tabIndex={index === tabStop ? 0 : -1}
            title={rowTitle?.(row)}
            className={classes(
              "list-row",
              "tree-row",
              isFolder && "tree-folder",
              row.disabled && "disabled",
              isSelected && "selected",
            )}
            style={{ "--tree-depth": row.depth } as CSSProperties}
            onFocus={() => {
              lastFocused.current = row.key;
              setFocusedKey(row.key);
            }}
            onClick={() => activate(row)}
          >
            {isFolder && (
              <span className={classes("tree-chevron", !row.open && "closed")} aria-hidden="true">
                <ChevronIcon size={12} />
              </span>
            )}
            {renderRow(row, isSelected)}
          </li>
        );
      })}
    </ul>
  );
}
