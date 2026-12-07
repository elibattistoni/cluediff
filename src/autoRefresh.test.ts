import { describe, expect, it } from "vitest";
import {
  AUTO_IDLE,
  type AutoEvent,
  type AutoState,
  nextAuto,
  retries,
  sameContent,
  staleNote,
  staleness,
  type Viewed,
} from "./autoRefresh";
import type { ComparisonId, FileContent } from "./backend";

/** Runs `events` from idle: the refreshes started, and the state at the end. */
function run(events: AutoEvent[], from: AutoState = AUTO_IDLE) {
  let state = from;
  const started: number[] = [];
  events.forEach((event, i) => {
    const next = nextAuto(state, event);
    state = next.state;
    if (next.start) started.push(i);
  });
  return { started, state };
}

describe("nextAuto", () => {
  it("starts a refresh on a signal", () => {
    expect(run(["signal"])).toEqual({ started: [0], state: { ...AUTO_IDLE, running: true } });
  });

  it("never runs two at once: signals while one runs make one more after it", () => {
    const { started, state } = run(["signal", "signal", "signal", "signal", "done", "done"]);
    expect(started).toEqual([0, 4]);
    expect(state).toEqual(AUTO_IDLE);
  });

  it("waits while the window is hidden, then refreshes once when shown", () => {
    const { started } = run(["hidden", "signal", "signal", "shown", "done"]);
    expect(started).toEqual([3]);
  });

  it("shown without a signal meanwhile refreshes nothing", () => {
    expect(run(["hidden", "shown"]).started).toEqual([]);
  });

  it("a refresh running when the window is hidden finishes; the next waits for shown", () => {
    const { started, state } = run(["signal", "hidden", "signal", "done"]);
    expect(started).toEqual([0]);
    expect(state).toEqual({ running: false, pending: true, hidden: true });
    expect(nextAuto(state, "shown").start).toBe(true);
  });

  it("shown while one still runs waits for it", () => {
    const { started } = run(["signal", "hidden", "signal", "shown", "done"]);
    expect(started).toEqual([0, 4]);
  });

  it("done without a refresh running (a manual Refresh ended) changes nothing", () => {
    expect(run(["done"])).toEqual({ started: [], state: AUTO_IDLE });
  });
});

const text = (t: string): FileContent => ({ kind: "text", text: t });

function diff(key: string, oldText: string, newText: string): Viewed<string, string> {
  return {
    kind: "diff",
    key,
    file: key,
    contents: { old: text(oldText), new: text(newText) },
    from: "comparison-1" as ComparisonId,
  };
}

describe("staleness", () => {
  const held = diff("f:a.ts", "one", "two");

  it("waits while the list or the file loads", () => {
    expect(staleness(held, "loading")).toBe("waiting");
  });

  it("lets go when the same file has the same content", () => {
    expect(staleness(held, diff("f:a.ts", "one", "two"))).toBe("same");
  });

  it("says the file changed when either side's content differs", () => {
    expect(staleness(held, diff("f:a.ts", "one", "three"))).toBe("changed");
    expect(staleness(held, diff("f:a.ts", "zero", "two"))).toBe("changed");
  });

  it("says the file is gone when the list moved on to another file, or to none", () => {
    expect(staleness(held, diff("f:b.ts", "one", "two"))).toBe("gone");
    expect(staleness(held, null)).toBe("gone");
  });

  it("a changed file that is now unchanged (reverted) is gone from the changed files", () => {
    const unchanged: Viewed<string, string> = { kind: "unchanged", key: "u:a.ts", node: "a.ts", content: text("two") };
    expect(staleness(held, unchanged)).toBe("gone");
  });

  it("an unchanged file compares its one content", () => {
    const shown: Viewed<string, string> = { kind: "unchanged", key: "u:r.md", node: "r.md", content: text("x") };
    expect(staleness(shown, { ...shown, content: text("x") })).toBe("same");
    expect(staleness(shown, { ...shown, content: text("y") })).toBe("changed");
  });

  it("a file that can no longer be read keeps the held one, saying so", () => {
    expect(staleness(held, "error")).toBe("unreadable");
  });

  it("a failed refresh keeps the file, saying so", () => {
    expect(staleness(held, "failed")).toBe("failed");
  });
});

describe("sameContent", () => {
  it("compares what the viewer shows", () => {
    expect(sameContent({ kind: "missing" }, { kind: "missing" })).toBe(true);
    expect(sameContent(text("a"), text("a"))).toBe(true);
    expect(sameContent(text("a"), text("b"))).toBe(false);
    expect(sameContent(text(""), { kind: "missing" })).toBe(false);
    // A binary file shows only its size.
    expect(sameContent({ kind: "binary", size: 3 }, { kind: "binary", size: 3 })).toBe(true);
    expect(sameContent({ kind: "binary", size: 3 }, { kind: "binary", size: 4 })).toBe(false);
    expect(sameContent({ kind: "binary", size: 3 }, { kind: "tooLarge", size: 3 })).toBe(false);
  });
});

describe("staleNote", () => {
  it("says something only for a changed or gone file", () => {
    expect(staleNote("waiting")).toBeNull();
    expect(staleNote("same")).toBeNull();
    expect(staleNote("changed")).toMatch(/changed/);
    expect(staleNote("gone")).toMatch(/no longer/);
    expect(staleNote("failed")).toMatch(/Couldn't compare again/);
    expect(staleNote("unreadable")).toMatch(/Couldn't read this file again/);
  });

  it("Reload compares again only when there is nothing newer to show", () => {
    expect(retries("failed")).toBe(true);
    expect(retries("unreadable")).toBe(true);
    expect(retries("changed")).toBe(false);
    expect(retries("gone")).toBe(false);
    expect(retries(null)).toBe(false);
  });
});
