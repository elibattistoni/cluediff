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
import { type TreeItem, treeKey, treeTabStop } from "./treeState";

interface TreeProps<R extends TreeItem> {
  /** The tree's name for screen readers (e.g. "Changed files"). */
  label: string;
  /** The shown rows, in order: rows inside a closed folder are left out. */
  rows: readonly R[];
  /** The selected leaf's key. */
  selectedKey: string | undefined;
  /** A leaf is chosen: clicked, or reached with the keys. */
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
 * click on a folder opens or closes it.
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
  /** The key of the row that has (or last had) the focus: it keeps the Tab stop. */
  const [focusedKey, setFocusedKey] = useState<string | null>(null);
  /** Whether the focus is in the tree, for the effect below. */
  const focusInside = useRef(false);
  const tabStop = treeTabStop(rows, focusedKey, selectedKey);

  // When the focused row goes away (a Refresh removed it), the browser drops
  // focus to the page: give it to the tree's Tab stop instead.
  useLayoutEffect(() => {
    if (!focusInside.current || focusedKey === null) return;
    if (rows.some((row) => row.key === focusedKey)) return;
    const active = document.activeElement;
    if (active === null || active === document.body) elements.current[tabStop]?.focus();
  });

  const focusRow = (index: number) => {
    const row = rows[index];
    if (!row) return;
    if (row.open === null) onSelect(row);
    elements.current[index]?.focus();
  };

  const activate = (row: R) => {
    if (row.open === null) onSelect(row);
    else onToggle(row, !row.open);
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
        // A row removed while focused gives no other element: the focus is
        // still "inside" for the effect above.
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) {
          focusInside.current = false;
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
            aria-selected={isFolder ? undefined : isSelected}
            tabIndex={index === tabStop ? 0 : -1}
            title={rowTitle?.(row)}
            className={classes(
              "list-row",
              "tree-row",
              isFolder && "tree-folder",
              isSelected && "selected",
            )}
            style={{ "--tree-depth": row.depth } as CSSProperties}
            onFocus={() => setFocusedKey(row.key)}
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
