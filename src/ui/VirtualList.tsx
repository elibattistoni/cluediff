import {
  type KeyboardEvent,
  type ReactNode,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { classes } from "./Button";
import { listKey, pageRows, scrollToRow, visibleRange } from "./virtualListState";

interface VirtualListProps<T> {
  /** The list's name for screen readers (e.g. "Commits"). */
  label: string;
  items: readonly T[];
  /** Every row's height, in px. */
  rowHeight: number;
  /** Stable and unique within the list. */
  itemKey: (item: T) => string;
  /** The selected item's key; none, or one not in the list: nothing is selected. */
  selectedKey: string | undefined;
  /** An item is chosen: clicked, or reached with the keys. */
  onSelect: (item: T) => void;
  renderRow: (item: T, selected: boolean) => ReactNode;
  /** The row's tooltip. */
  rowTitle?: (item: T) => string;
  /**
   * One more row after the items, never selected: "Loading…". For the eye
   * only (a listbox holds only options): screen readers hear `busy`, and
   * errors belong outside the list.
   */
  footer?: ReactNode;
  /** More items may come: screen readers hear an unknown size. */
  more?: boolean;
  /** Something is loading: the list is busy. */
  busy?: boolean;
  /** The drawn rows changed: the index after the last one (to load more near the end). */
  onRangeEnd?: (end: number) => void;
}

/**
 * A list of rows of one fixed height that draws only the rows in view and a
 * few around them (see `visibleRange`), so thousands scroll smoothly: the
 * History tab's commits. A WAI-ARIA listbox with one Tab stop: the focus
 * stays on the list and the selected row is announced through
 * `aria-activedescendant`, since rows out of view aren't in the page at
 * all. Up/Down, Page Up/Page Down, Home and End move the selection and
 * scroll it into view; a click selects.
 */
export function VirtualList<T>({
  label,
  items,
  rowHeight,
  itemKey,
  selectedKey,
  onSelect,
  renderRow,
  rowTitle,
  footer,
  more = false,
  busy = false,
  onRangeEnd,
}: VirtualListProps<T>) {
  const id = useId();
  const list = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [height, setHeight] = useState(0);

  /** The last scroll position, to put back when the list is shown again after being hidden. */
  const lastScroll = useRef(0);

  useLayoutEffect(() => {
    const element = list.current;
    if (!element) return;
    const measure = () => {
      setHeight(element.clientHeight);
      // A hidden list (another view of the panel) can lose its scroll position.
      if (element.clientHeight > 0 && element.scrollTop !== lastScroll.current) {
        element.scrollTop = lastScroll.current;
      }
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const count = items.length;
  const rows = count + (footer ? 1 : 0);
  const { start, end } = visibleRange(scrollTop, height, rowHeight, rows);
  const selected = selectedKey === undefined ? -1 : items.findIndex((item) => itemKey(item) === selectedKey);
  const rowId = (index: number) => `${id}-row-${index}`;

  useEffect(() => {
    if (end > 0) onRangeEnd?.(end);
  }, [end, onRangeEnd]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const element = list.current;
    if (!element || event.altKey || event.ctrlKey || event.metaKey) return;
    const to = listKey(event.key, selected, count, pageRows(element.clientHeight, rowHeight));
    if (to === null) return;
    event.preventDefault();
    onSelect(items[to]);
    element.scrollTop = scrollToRow(to, element.scrollTop, element.clientHeight, rowHeight);
  };

  // The rows in view, and the selected one wherever it is, so
  // `aria-activedescendant` always names a row that is in the page.
  const drawn: number[] = [];
  if (selected >= 0 && (selected < start || selected >= end)) drawn.push(selected);
  for (let index = start; index < Math.min(end, count); index++) drawn.push(index);

  return (
    <div
      ref={list}
      className={classes("virtual-list", selected >= 0 && "has-selection")}
      role="listbox"
      aria-label={label}
      aria-activedescendant={selected >= 0 ? rowId(selected) : undefined}
      aria-busy={busy || undefined}
      tabIndex={count > 0 ? 0 : -1}
      onKeyDown={onKeyDown}
      onFocus={(event) => {
        // Reached with Tab, the selected row comes into view, so the focus
        // ring isn't on a row scrolled away (Codex review of PR #50). Not on
        // a click: the list would move under the pointer.
        const element = event.currentTarget;
        if (event.target !== element || selected < 0 || !element.matches(":focus-visible")) return;
        element.scrollTop = scrollToRow(selected, element.scrollTop, element.clientHeight, rowHeight);
      }}
      onScroll={(event) => {
        const top = event.currentTarget.scrollTop;
        // Hidden, a list reads 0: keep the position it had.
        if (event.currentTarget.clientHeight === 0) return;
        lastScroll.current = top;
        setScrollTop(top);
      }}
    >
      <div className="virtual-list-space" style={{ height: rows * rowHeight }}>
        {drawn.map((index) => {
          const item = items[index];
          const isSelected = index === selected;
          return (
            <div
              key={itemKey(item)}
              id={rowId(index)}
              role="option"
              aria-selected={isSelected}
              aria-setsize={more ? -1 : count}
              aria-posinset={index + 1}
              className={classes("list-row", "virtual-row", isSelected && "selected")}
              style={{ top: index * rowHeight, height: rowHeight }}
              title={rowTitle?.(item)}
              onClick={() => onSelect(item)}
            >
              {renderRow(item, isSelected)}
            </div>
          );
        })}
        {footer && end > count && (
          <div
            className="virtual-row virtual-list-footer"
            aria-hidden="true"
            style={{ top: count * rowHeight, height: rowHeight }}>
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}
