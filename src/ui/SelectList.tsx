import { type KeyboardEvent, type ReactNode, useId, useRef } from "react";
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
  /** The row's content. */
  renderItem: (item: T, selected: boolean) => ReactNode;
  /** The row's tooltip, e.g. the full path when the row is cut. */
  itemTitle?: (item: T) => string;
}

/**
 * A list with one selected row (e.g. the changed files): 32 px rows, one Tab
 * stop. Up/Down, Home and End move the selection and the focus together, like
 * the sidebar of a native app; a click selects too.
 */
export function SelectList<T>({
  label,
  items,
  itemKey,
  selectedKey,
  onSelect,
  renderItem,
  itemTitle,
}: SelectListProps<T>) {
  const rows = useRef<(HTMLLIElement | null)[]>([]);
  const idBase = useId();
  const selected = items.findIndex((item) => itemKey(item) === selectedKey);
  const tabStop = tabStopIndex(selected, items.length);

  const onKeyDown = (event: KeyboardEvent<HTMLUListElement>) => {
    const focused = rows.current.indexOf(event.target as HTMLLIElement);
    const to = nextIndex(event.key, focused, items.length, "vertical");
    // Arrows and Home/End would scroll the panel: the list handles them.
    if (["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) event.preventDefault();
    if (to === null) return;
    onSelect(items[to]);
    rows.current[to]?.focus();
  };

  return (
    <ul className="select-list" role="listbox" aria-label={label} onKeyDown={onKeyDown}>
      {items.map((item, index) => {
        const isSelected = index === selected;
        return (
          <li
            key={itemKey(item)}
            id={`${idBase}-${index}`}
            ref={(el) => {
              rows.current[index] = el;
            }}
            role="option"
            aria-selected={isSelected}
            tabIndex={index === tabStop ? 0 : -1}
            title={itemTitle?.(item)}
            className={classes("list-row", isSelected && "selected")}
            onClick={() => onSelect(item)}
          >
            {renderItem(item, isSelected)}
          </li>
        );
      })}
    </ul>
  );
}
