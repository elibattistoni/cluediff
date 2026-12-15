import { type KeyboardEvent, type ReactNode, useLayoutEffect, useRef } from "react";
import { classes } from "./Button";
import { nextIndex, tabStopIndex } from "./keyboard";

interface SelectListProps<T> {
  /** The list's name for screen readers (e.g. "Changed files"). */
  label: string;
  items: readonly T[];
  /** A stable, unique key per item. */
  itemKey: (item: T) => string;
  selectedKey: string | undefined;
  onSelect: (item: T) => void;
  /**
   * Makes the rows something to open: a click, Enter, Space or Right does,
   * and the arrows only move the selection (`onSelect`).
   */
  onOpen?: (item: T) => void;
  /** The row's content. */
  renderItem: (item: T, selected: boolean) => ReactNode;
  /** The row's tooltip, e.g. the full path when the row is cut. */
  itemTitle?: (item: T) => string;
}

/**
 * A list with one selected row (e.g. the changed files): 32 px rows, one Tab
 * stop. Up/Down, Home and End move the selection and the focus together, like
 * the sidebar of a native app; Enter, Space and a click select the row (or open
 * it, see `onOpen`).
 */
export function SelectList<T>({
  label,
  items,
  itemKey,
  selectedKey,
  onSelect,
  onOpen,
  renderItem,
  itemTitle,
}: SelectListProps<T>) {
  const choose = onOpen ?? onSelect;
  const rows = useRef<(HTMLLIElement | null)[]>([]);
  /** The key of the row that has focus, kept while focus is in the list. */
  const focusedKey = useRef<string | null>(null);
  const selected = items.findIndex((item) => itemKey(item) === selectedKey);
  const tabStop = tabStopIndex(selected, items.length);

  // When the focused row goes away (the list changed under it), the browser
  // drops focus to the page: give it to the list's Tab stop instead.
  useLayoutEffect(() => {
    const key = focusedKey.current;
    if (key === null || items.some((item) => itemKey(item) === key)) return;
    focusedKey.current = null;
    const active = document.activeElement;
    if (active === null || active === document.body) rows.current[tabStop]?.focus();
  });

  const onKeyDown = (event: KeyboardEvent<HTMLUListElement>) => {
    const focused = rows.current.indexOf(event.target as HTMLLIElement);
    if (event.key === "Enter" || event.key === " " || (onOpen && event.key === "ArrowRight")) {
      event.preventDefault();
      if (focused !== -1) choose(items[focused]);
      return;
    }
    const to = nextIndex(event.key, focused, items.length, "vertical");
    // Arrows and Home/End would scroll the panel: the list handles them.
    if (["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) event.preventDefault();
    if (to === null) return;
    onSelect(items[to]);
    rows.current[to]?.focus();
  };

  return (
    <ul
      className="select-list"
      role="listbox"
      aria-label={label}
      onKeyDown={onKeyDown}
      onBlur={(event) => {
        // Focus moved somewhere else. A row removed while focused gives no
        // other element, so its key stays for the effect above.
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) {
          focusedKey.current = null;
        }
      }}
    >
      {items.map((item, index) => {
        const isSelected = index === selected;
        const key = itemKey(item);
        return (
          <li
            key={key}
            ref={(el) => {
              rows.current[index] = el;
            }}
            role="option"
            aria-selected={isSelected}
            tabIndex={index === tabStop ? 0 : -1}
            title={itemTitle?.(item)}
            className={classes("list-row", isSelected && "selected")}
            onFocus={() => {
              focusedKey.current = key;
            }}
            onClick={() => choose(item)}
          >
            {renderItem(item, isSelected)}
          </li>
        );
      })}
    </ul>
  );
}
