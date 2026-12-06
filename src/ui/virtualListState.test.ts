import { describe, expect, it } from "vitest";
import { firstRowInView, listKey, pageRows, scrollToRow, visibleRange, wantsMore } from "./virtualListState";

describe("visibleRange", () => {
  it("draws the rows in view and a few around them", () => {
    // 48 px rows, a 480 px viewport: 10 rows in view.
    expect(visibleRange(0, 480, 48, 5_000, 8)).toEqual({ start: 0, end: 18 });
    expect(visibleRange(4_800, 480, 48, 5_000, 8)).toEqual({ start: 92, end: 118 });
    // Half a row scrolled: that row is still drawn, and the one below too.
    expect(visibleRange(24, 480, 48, 5_000, 0)).toEqual({ start: 0, end: 11 });
  });

  it("stays inside the list", () => {
    expect(visibleRange(0, 480, 48, 3, 8)).toEqual({ start: 0, end: 3 });
    // Scrolled past the end (the list got shorter): the last rows.
    expect(visibleRange(100_000, 480, 48, 20, 2)).toEqual({ start: 17, end: 20 });
    expect(visibleRange(-50, 480, 48, 20, 0)).toEqual({ start: 0, end: 10 });
  });

  it("draws nothing for an empty list, and one row in a viewport not measured yet", () => {
    expect(visibleRange(0, 480, 48, 0)).toEqual({ start: 0, end: 0 });
    expect(visibleRange(0, 0, 48, 100, 0)).toEqual({ start: 0, end: 1 });
  });
});

describe("scrollToRow", () => {
  it("moves as little as possible to show the row whole", () => {
    // In view: no move.
    expect(scrollToRow(3, 0, 480, 48)).toBe(0);
    // Above: its top at the top.
    expect(scrollToRow(2, 200, 480, 48)).toBe(96);
    // Below: its bottom at the bottom.
    expect(scrollToRow(20, 0, 480, 48)).toBe(21 * 48 - 480);
  });

  it("puts the top first in a viewport shorter than a row", () => {
    expect(scrollToRow(5, 0, 30, 48)).toBe(240);
  });
});

describe("pageRows", () => {
  it("counts whole rows, at least one", () => {
    expect(pageRows(480, 48)).toBe(10);
    expect(pageRows(500, 48)).toBe(10);
    expect(pageRows(10, 48)).toBe(1);
  });
});

describe("firstRowInView", () => {
  it("is the first row wholly in view", () => {
    expect(firstRowInView(0, 48, 100)).toBe(0);
    expect(firstRowInView(48 * 10, 48, 100)).toBe(10);
    // Row 10 is partly scrolled away: row 11 is the first one wholly in view.
    expect(firstRowInView(48 * 10 + 5, 48, 100)).toBe(11);
  });

  it("stays in the list", () => {
    expect(firstRowInView(48 * 99 + 5, 48, 100)).toBe(99);
    expect(firstRowInView(0, 48, 0)).toBe(-1);
  });
});

describe("listKey", () => {
  it("moves by one, by a page and to the ends, stopping there", () => {
    expect(listKey("ArrowDown", 0, 100, 10)).toBe(1);
    expect(listKey("ArrowUp", 5, 100, 10)).toBe(4);
    expect(listKey("PageDown", 5, 100, 10)).toBe(15);
    expect(listKey("PageUp", 5, 100, 10)).toBe(0);
    expect(listKey("PageDown", 95, 100, 10)).toBe(99);
    expect(listKey("Home", 50, 100, 10)).toBe(0);
    expect(listKey("End", 50, 100, 10)).toBe(99);
    expect(listKey("ArrowUp", 0, 100, 10)).toBeNull();
    expect(listKey("ArrowDown", 99, 100, 10)).toBeNull();
    expect(listKey("End", 99, 100, 10)).toBeNull();
  });

  it("starts at the first row when none is active, except End", () => {
    expect(listKey("ArrowDown", -1, 100, 10)).toBe(0);
    expect(listKey("ArrowUp", -1, 100, 10)).toBe(0);
    expect(listKey("End", -1, 100, 10)).toBe(99);
    expect(listKey("Enter", -1, 100, 10)).toBeNull();
  });

  it("ignores other keys and empty lists", () => {
    expect(listKey("a", 3, 100, 10)).toBeNull();
    expect(listKey("ArrowDown", -1, 0, 10)).toBeNull();
  });
});

describe("wantsMore", () => {
  it("asks near the end, once, while more may come", () => {
    expect(wantsMore(150, 200, true, false)).toBe(true);
    expect(wantsMore(149, 200, true, false)).toBe(false);
    expect(wantsMore(200, 200, true, true)).toBe(false);
    expect(wantsMore(200, 200, false, false)).toBe(false);
  });
});
