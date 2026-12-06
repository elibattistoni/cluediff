import { describe, expect, it } from "vitest";
import {
  clampShare,
  createDrag,
  grabArea,
  shareAt,
  shareRange,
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

  it("keeps the first pane within maxShare (the left panel: half the window)", () => {
    expect(shareRange({ width: 1000, minPane: 200, maxShare: 0.5 })).toEqual([0.2, 0.5]);
    expect(clampShare(0.7, { width: 1000, minPane: 200, maxShare: 0.5 })).toBe(0.5);
    // Too narrow for the minimum within the maximum: half each.
    expect(shareRange({ width: 500, minPane: 200, maxShare: 0.3 })).toEqual([0.5, 0.5]);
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
  it("moves 2 % with Left and Right, 10 % with Shift", () => {
    expect(splitKey(key("ArrowLeft"), 0.5, limits)).toBeCloseTo(0.48);
    expect(splitKey(key("ArrowRight"), 0.5, limits)).toBeCloseTo(0.52);
    expect(splitKey(key("ArrowLeft", true), 0.5, limits)).toBeCloseTo(0.4);
    expect(splitKey(key("ArrowRight", true), 0.5, limits)).toBeCloseTo(0.6);
  });

  it("moves a horizontal splitter with Up and Down, not Left and Right", () => {
    expect(splitKey(key("ArrowUp"), 0.5, limits, "horizontal")).toBeCloseTo(0.48);
    expect(splitKey(key("ArrowDown", true), 0.5, limits, "horizontal")).toBeCloseTo(0.6);
    expect(splitKey(key("ArrowLeft"), 0.5, limits, "horizontal")).toBeNull();
    expect(splitKey(key("ArrowDown"), 0.5, limits)).toBeNull();
  });

  it("goes to the narrowest first or second pane with Home and End", () => {
    expect(splitKey(key("Home"), 0.5, limits)).toBe(0.1);
    expect(splitKey(key("End"), 0.5, limits)).toBe(0.9);
  });

  it("resets with Enter, also where it already is", () => {
    expect(splitKey(key("Enter"), 0.3, limits)).toBe("reset");
    expect(splitKey(key("Enter"), 0.5, limits)).toBe("reset");
  });

  it("stops at the minimum widths", () => {
    expect(splitKey(key("ArrowLeft", true), 0.15, limits)).toBe(0.1);
    expect(splitKey(key("ArrowRight", true), 0.85, limits)).toBe(0.9);
  });

  it("does nothing at an end", () => {
    expect(splitKey(key("ArrowLeft"), 0.1, limits)).toBeNull();
    expect(splitKey(key("ArrowRight"), 0.9, limits)).toBeNull();
    expect(splitKey(key("Home"), 0.1, limits)).toBeNull();
    expect(splitKey(key("End"), 0.9, limits)).toBeNull();
  });

  it("moves a share outside the range only into the range", () => {
    expect(splitKey(key("ArrowRight"), 0, limits)).toBe(0.1);
    expect(splitKey(key("ArrowLeft"), 0, limits)).toBeNull();
    expect(splitKey(key("ArrowLeft"), 1, limits)).toBe(0.9);
    expect(splitKey(key("ArrowRight"), 1, limits)).toBeNull();
  });

  it("ignores other keys", () => {
    expect(splitKey(key("ArrowUp"), 0.5, limits)).toBeNull();
    expect(splitKey(key(" "), 0.5, limits)).toBeNull();
    expect(splitKey(key("a"), 0.5, limits)).toBeNull();
  });
});

describe("createDrag", () => {
  /** Frames that run only when the test says so, and the positions applied. */
  function setup() {
    const queued = new Map<number, () => void>();
    let next = 1;
    const frames = {
      request: (run: () => void) => {
        queued.set(next, run);
        return next++;
      },
      cancel: (id: number) => void queued.delete(id),
    };
    const applied: number[] = [];
    const drag = createDrag(frames, (x) => applied.push(x));
    const runFrames = () => {
      const runs = [...queued.values()];
      queued.clear();
      for (const run of runs) run();
    };
    return { drag, applied, runFrames, queued };
  }

  it("applies the latest position once per frame", () => {
    const { drag, applied, runFrames } = setup();
    drag.start(1);
    drag.move(1, 100);
    drag.move(1, 120);
    expect(applied).toEqual([]);
    runFrames();
    expect(applied).toEqual([120]);
    runFrames();
    expect(applied).toEqual([120]);
  });

  it("applies the last position at once when the pointer goes up before the frame", () => {
    const { drag, applied, runFrames, queued } = setup();
    drag.start(1);
    drag.move(1, 640);
    expect(drag.end(1)).toBe(true);
    expect(applied).toEqual([640]);
    expect(queued.size).toBe(0);
    runFrames();
    expect(applied).toEqual([640]);
    expect(drag.active).toBe(false);
  });

  it("applies where the pointer goes up, after a move", () => {
    const { drag, applied, runFrames } = setup();
    drag.start(1);
    drag.move(1, 640);
    runFrames();
    drag.end(1, 690);
    expect(applied).toEqual([640, 690]);
  });

  it("leaves the splitter where it is after a click without a move", () => {
    const { drag, applied } = setup();
    drag.start(1);
    drag.end(1, 503);
    expect(applied).toEqual([]);
    // The next drag starts afresh: no move, nothing applied either.
    drag.start(1);
    drag.move(1, 300);
    drag.end(1, 310);
    drag.start(1);
    drag.end(1, 503);
    expect(applied).toEqual([310]);
  });

  it("drops a position not yet applied when the drag is cancelled", () => {
    const { drag, applied, runFrames } = setup();
    drag.start(1);
    drag.move(1, 100);
    runFrames();
    drag.move(1, 300);
    expect(drag.cancel(1)).toBe(true);
    runFrames();
    expect(applied).toEqual([100]);
    expect(drag.active).toBe(false);
  });

  it("lets only the pointer that started the drag move or end it", () => {
    const { drag, applied, runFrames } = setup();
    expect(drag.start(1)).toBe(true);
    expect(drag.start(2)).toBe(false);
    drag.move(2, 900);
    expect(drag.end(2)).toBe(false);
    expect(drag.cancel(2)).toBe(false);
    runFrames();
    expect(applied).toEqual([]);
    expect(drag.active).toBe(true);
    drag.move(1, 200);
    drag.end(1);
    expect(applied).toEqual([200]);
  });

  it("ignores moves without a drag, and a capture lost after the pointer went up", () => {
    const { drag, applied, runFrames } = setup();
    drag.move(1, 100);
    runFrames();
    drag.start(1);
    drag.end(1);
    expect(drag.cancel(1)).toBe(false);
    expect(applied).toEqual([]);
  });

  it("stops everything on unmount (cancel without a pointer)", () => {
    const { drag, applied, runFrames } = setup();
    drag.start(1);
    drag.move(1, 100);
    expect(drag.cancel()).toBe(true);
    runFrames();
    expect(applied).toEqual([]);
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
