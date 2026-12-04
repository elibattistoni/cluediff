import { describe, expect, it } from "vitest";
import {
  BIG_STEP,
  clampShare,
  grabArea,
  shareAt,
  shareRange,
  shownShare,
  STEP,
  splitKey,
} from "./splitterState";

/** 1000 px wide, at least 100 px a pane: shares from 0.1 to 0.9. */
const limits = { width: 1000, minPane: 100 };
const key = (key: string, shiftKey = false) => ({ key, shiftKey });

describe("shareRange", () => {
  it("keeps the minimum width for both panes", () => {
    expect(shareRange(limits)).toEqual([0.1, 0.9]);
  });

  it("is only half each when there is no room for two minimums", () => {
    expect(shareRange({ width: 200, minPane: 100 })).toEqual([0.5, 0.5]);
    expect(shareRange({ width: 150, minPane: 100 })).toEqual([0.5, 0.5]);
  });

  it("is only half each before the width is known", () => {
    expect(shareRange({ width: 0, minPane: 100 })).toEqual([0.5, 0.5]);
    expect(shareRange({ width: Number.NaN, minPane: 100 })).toEqual([0.5, 0.5]);
  });
});

describe("clampShare", () => {
  it("leaves a share inside the range alone", () => {
    expect(clampShare(0.3, limits)).toBe(0.3);
  });

  it("stops each pane at its minimum width", () => {
    expect(clampShare(0, limits)).toBe(0.1);
    expect(clampShare(0.02, limits)).toBe(0.1);
    expect(clampShare(1, limits)).toBe(0.9);
  });

  it("follows the width: a narrower window raises the minimum share", () => {
    expect(clampShare(0.15, { width: 500, minPane: 100 })).toBe(0.2);
  });
});

describe("shownShare", () => {
  it("is the reset share until a person sets one", () => {
    expect(shownShare(null, 0.5, limits)).toBe(0.5);
    expect(shownShare(null, 0, limits)).toBe(0);
  });

  it("keeps a share set by hand in the range, as the width changes", () => {
    expect(shownShare(0.3, 0.5, limits)).toBe(0.3);
    expect(shownShare(0.15, 0.5, { width: 500, minPane: 100 })).toBe(0.2);
  });

  it("goes back to a whole-width reset share (a missing side), not the minimum", () => {
    expect(shownShare(0, 0, limits)).toBe(0);
    expect(shownShare(1, 1, limits)).toBe(1);
  });
});

describe("shareAt", () => {
  it("is the pointer's place as a share of the width", () => {
    expect(shareAt(250, limits)).toBe(0.25);
  });

  it("stops at the minimum widths, also past the panes' edges", () => {
    expect(shareAt(40, limits)).toBe(0.1);
    expect(shareAt(-300, limits)).toBe(0.1);
    expect(shareAt(1400, limits)).toBe(0.9);
  });

  it("is half each before the width is known", () => {
    expect(shareAt(250, { width: 0, minPane: 100 })).toBe(0.5);
  });
});

describe("splitKey", () => {
  it("moves with Left and Right, further with Shift", () => {
    expect(splitKey(key("ArrowLeft"), 0.5, 0.5, limits)).toBeCloseTo(0.5 - STEP);
    expect(splitKey(key("ArrowRight"), 0.5, 0.5, limits)).toBeCloseTo(0.5 + STEP);
    expect(splitKey(key("ArrowLeft", true), 0.5, 0.5, limits)).toBeCloseTo(0.5 - BIG_STEP);
    expect(splitKey(key("ArrowRight", true), 0.5, 0.5, limits)).toBeCloseTo(0.5 + BIG_STEP);
  });

  it("goes to the narrowest first or second pane with Home and End", () => {
    expect(splitKey(key("Home"), 0.5, 0.5, limits)).toBe(0.1);
    expect(splitKey(key("End"), 0.5, 0.5, limits)).toBe(0.9);
  });

  it("goes back to the reset share with Enter", () => {
    expect(splitKey(key("Enter"), 0.3, 0.5, limits)).toBe(0.5);
    expect(splitKey(key("Enter"), 0.3, 0, limits)).toBe(0);
  });

  it("stops at the minimum widths", () => {
    expect(splitKey(key("ArrowLeft", true), 0.15, 0.5, limits)).toBe(0.1);
    expect(splitKey(key("ArrowRight", true), 0.85, 0.5, limits)).toBe(0.9);
  });

  it("does nothing at an end, or when already there", () => {
    expect(splitKey(key("ArrowLeft"), 0.1, 0.5, limits)).toBeNull();
    expect(splitKey(key("ArrowRight"), 0.9, 0.5, limits)).toBeNull();
    expect(splitKey(key("Home"), 0.1, 0.5, limits)).toBeNull();
    expect(splitKey(key("End"), 0.9, 0.5, limits)).toBeNull();
    expect(splitKey(key("Enter"), 0.5, 0.5, limits)).toBeNull();
  });

  it("moves a pane that has the whole width only into the range", () => {
    // A is missing (share 0): Right opens A at its minimum, Left does nothing.
    expect(splitKey(key("ArrowRight"), 0, 0, limits)).toBe(0.1);
    expect(splitKey(key("ArrowLeft"), 0, 0, limits)).toBeNull();
    // B is missing (share 1): the other way round.
    expect(splitKey(key("ArrowLeft"), 1, 1, limits)).toBe(0.9);
    expect(splitKey(key("ArrowRight"), 1, 1, limits)).toBeNull();
  });

  it("ignores other keys", () => {
    expect(splitKey(key("ArrowUp"), 0.5, 0.5, limits)).toBeNull();
    expect(splitKey(key(" "), 0.5, 0.5, limits)).toBeNull();
    expect(splitKey(key("a"), 0.5, 0.5, limits)).toBeNull();
  });
});

describe("grabArea", () => {
  it("is centred on the line, with the line on the first pane's last pixel", () => {
    expect(grabArea(500, 1000, 8)).toEqual({ left: 496, line: 3 });
  });

  it("stays inside the panes when one has the whole width", () => {
    expect(grabArea(0, 1000, 8)).toEqual({ left: 0, line: 0 });
    expect(grabArea(1000, 1000, 8)).toEqual({ left: 992, line: 7 });
  });
});
