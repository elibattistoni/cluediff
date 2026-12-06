/**
 * The arithmetic of `VirtualList`: a list of rows of one fixed height where
 * only the rows in view (and a few around them) are drawn, so thousands of
 * rows scroll as smoothly as twenty. No React, so it is easy to test.
 */

/** Rows drawn above and below the ones in view, so a fast scroll shows no gap. */
export const OVERSCAN = 8;

/**
 * The rows to draw, from `start` to `end` (not included): the ones a
 * viewport `height` tall shows at `scrollTop`, plus `overscan` on each side.
 */
export function visibleRange(
  scrollTop: number,
  height: number,
  rowHeight: number,
  count: number,
  overscan = OVERSCAN,
): { start: number; end: number } {
  if (count <= 0 || rowHeight <= 0) return { start: 0, end: 0 };
  const top = Math.max(0, scrollTop);
  const first = Math.min(Math.floor(top / rowHeight), count - 1);
  const last = Math.ceil((top + Math.max(0, height)) / rowHeight);
  return {
    start: Math.max(0, first - overscan),
    end: Math.min(count, Math.max(last, first + 1) + overscan),
  };
}

/**
 * The scroll position that shows row `index` whole, moving as little as
 * possible: unchanged when it is already in view.
 */
export function scrollToRow(
  index: number,
  scrollTop: number,
  height: number,
  rowHeight: number,
): number {
  const top = index * rowHeight;
  const bottom = top + rowHeight;
  if (top < scrollTop) return top;
  if (bottom > scrollTop + height) return Math.max(0, Math.min(top, bottom - height));
  return scrollTop;
}

/**
 * The first row wholly in view (or the one partly in view when nothing else
 * is): where the keyboard starts when the list is reached with Tab and
 * nothing is selected. `-1` for an empty list.
 */
export function firstRowInView(scrollTop: number, rowHeight: number, count: number): number {
  if (count <= 0) return -1;
  return Math.min(Math.ceil(Math.max(scrollTop, 0) / rowHeight), count - 1);
}

/** How many whole rows fit in the viewport: what Page Up and Page Down move by. */
export function pageRows(height: number, rowHeight: number): number {
  return Math.max(1, Math.floor(height / rowHeight));
}

/**
 * The row a key moves the active row to, or `null` when the key doesn't
 * move it: Up/Down by one, Page Up/Page Down by `page`, Home and End to
 * the ends. Stops at the ends, like a native list. With no active row
 * (`-1`), any of them goes to the first.
 */
export function listKey(key: string, active: number, count: number, page: number): number | null {
  if (count <= 0) return null;
  const last = count - 1;
  if (active < 0 || active > last) {
    return ["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home"].includes(key)
      ? 0
      : key === "End"
        ? last
        : null;
  }
  let to: number;
  switch (key) {
    case "ArrowDown":
      to = active + 1;
      break;
    case "ArrowUp":
      to = active - 1;
      break;
    case "PageDown":
      to = active + page;
      break;
    case "PageUp":
      to = active - page;
      break;
    case "Home":
      to = 0;
      break;
    case "End":
      to = last;
      break;
    default:
      return null;
  }
  to = Math.min(Math.max(to, 0), last);
  return to === active ? null : to;
}

/**
 * Whether to ask for the next page: the drawn rows reach within `ahead`
 * rows of the end, more may come, and none is being asked for yet.
 */
export function wantsMore(end: number, count: number, more: boolean, loading: boolean, ahead = 50): boolean {
  return more && !loading && end >= count - ahead;
}
