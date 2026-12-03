import { describe, expect, it } from "vitest";
import {
  CLOSED,
  type DropdownInput,
  type DropdownState,
  dropdownStep,
  groupOptions,
  menuPlacement,
  revealScrollTop,
  TYPE_AHEAD_MS,
} from "./dropdownState";

const options = [
  { key: "rev:agent/x", label: "agent/x" },
  { key: "wt:x", label: "agent/x · app-agent" },
  { key: "rev:main", label: "main" },
];
// Picked: "main".
const VALUE = "rev:main";

const key = (k: string, now = 1000, mods: Partial<{ altKey: boolean }> = {}): DropdownInput => ({
  type: "key",
  key: k,
  altKey: false,
  ctrlKey: false,
  metaKey: false,
  now,
  ...mods,
});

/** Runs inputs from `start`, collecting what was committed. */
function run(inputs: DropdownInput[], start: DropdownState = CLOSED, opts = options) {
  let state = start;
  const commits: string[] = [];
  let handled = false;
  for (const input of inputs) {
    const step = dropdownStep(state, input, opts, VALUE, true);
    state = step.state;
    handled = step.handled;
    if (step.commit !== undefined) commits.push(step.commit);
  }
  return { state, commits, handled };
}

const openOn = (activeKey: string): DropdownState => ({
  open: true,
  activeKey,
  typed: "",
  typedAt: 0,
});

describe("dropdownStep", () => {
  it("opens on the picked option with a click, Down or Space", () => {
    for (const input of [{ type: "click" } as const, key("ArrowDown"), key(" ")]) {
      expect(run([input]).state).toMatchObject({ open: true, activeKey: VALUE });
    }
  });

  it("picks with Space right after typing, instead of adding it to the search", () => {
    // "agent/x" then Space: picks "agent/x", doesn't jump to "agent/x · app-agent".
    const typed = [..."agent/x"].map((c, i) => key(c, 1000 + i * 10));
    const { state, commits } = run([...typed, key(" ", 1100)]);
    expect(commits).toEqual(["rev:agent/x"]);
    expect(state.open).toBe(false);
  });

  it("starts the search over after 500 ms, a miss, or a close", () => {
    // "m" then, after the window, "a": a new search for "a", not "ma".
    expect(run([key("m", 1000), key("a", 1000 + TYPE_AHEAD_MS + 1)]).state.activeKey).toBe(
      "rev:agent/x",
    );
    // A miss changes nothing and clears the search: "z" then "m" finds "main".
    const miss = run([key("z", 1000)]);
    expect(miss.state).toEqual(CLOSED);
    expect(miss.handled).toBe(true);
    expect(run([key("z", 1000), key("m", 1010)]).state.activeKey).toBe("rev:main");
    // Escape then a quick letter: a new search, not "ma…".
    const afterEscape = run([key("m", 1000), key("Escape", 1010)]).state;
    expect(afterEscape.typed).toBe("");
  });

  it("picks once with Tab and lets the focus move on", () => {
    const step = dropdownStep(openOn("wt:x"), key("Tab"), options, VALUE, true);
    expect(step.commit).toBe("wt:x");
    expect(step.handled).toBe(false); // no preventDefault: the focus moves
    // The blur that follows commits nothing more.
    expect(run([key("Tab"), { type: "blur" }], openOn("wt:x")).commits).toEqual(["wt:x"]);
  });

  it("closes without picking on Escape or when the focus leaves", () => {
    for (const input of [key("Escape"), { type: "blur" } as const]) {
      const { state, commits } = run([input], openOn("wt:x"));
      expect(state.open).toBe(false);
      expect(commits).toEqual([]);
    }
  });

  it("picks a clicked option, and nothing when it is already picked", () => {
    expect(run([{ type: "choose", key: "wt:x" }], openOn(VALUE)).commits).toEqual(["wt:x"]);
    expect(run([{ type: "choose", key: VALUE }], openOn(VALUE)).commits).toEqual([]);
  });

  it("follows the mouse only while open", () => {
    expect(run([{ type: "hover", key: "wt:x" }], openOn(VALUE)).state.activeKey).toBe("wt:x");
    expect(run([{ type: "hover", key: "wt:x" }]).state).toEqual(CLOSED);
  });

  it("keeps the active option by key when the list changes while open", () => {
    // Reordered: Enter still picks "agent/x", not what is now at its index.
    const reordered = [options[2], options[0], options[1]];
    expect(run([key("Enter")], openOn("rev:agent/x"), reordered).commits).toEqual(["rev:agent/x"]);
    // Removed: Enter picks nothing and closes.
    const without = options.filter((o) => o.key !== "rev:agent/x");
    const { state, commits } = run([key("Enter")], openOn("rev:agent/x"), without);
    expect(commits).toEqual([]);
    expect(state.open).toBe(false);
  });

  it("lets Tab move the focus on when the active option left the list", () => {
    // Shift+Tab is the same key ("Tab"), so it takes the same path.
    const without = options.filter((o) => o.key !== "rev:agent/x");
    const tab = dropdownStep(openOn("rev:agent/x"), key("Tab"), without, VALUE, true);
    expect(tab).toEqual({ state: CLOSED, handled: false });
  });

  it("does nothing when disabled or empty", () => {
    expect(dropdownStep(CLOSED, { type: "click" }, options, VALUE, false)).toEqual({
      state: CLOSED,
      handled: false,
    });
    expect(dropdownStep(openOn(VALUE), key("ArrowDown"), [], VALUE, true).state).toEqual(CLOSED);
  });
});

describe("groupOptions", () => {
  it("keeps each group's options together, groups in order of first appearance", () => {
    const groups = groupOptions([
      { key: "1", group: "G1" },
      { key: "2", group: "G2" },
      { key: "3", group: "G1" },
      { key: "4" },
    ]);
    expect(groups.map((g) => [g.name, g.items.map((i) => i.key)])).toEqual([
      ["G1", ["1", "3"]],
      ["G2", ["2"]],
      [undefined, ["4"]],
    ]);
  });
});

describe("menuPlacement", () => {
  const viewport = { width: 800, height: 500 };

  it("stays under the dropdown when it fits", () => {
    expect(menuPlacement({ left: 100, bottom: 46 }, 300, viewport)).toEqual({
      left: 0,
      maxHeight: 500 - 46 - 4 - 16,
    });
  });

  it("shifts left to stay 16 px inside the window's right edge", () => {
    // B at 450 px with a 512 px menu: would end at 962 px in an 800 px window.
    expect(menuPlacement({ left: 450, bottom: 46 }, 512, viewport).left).toBe(800 - 16 - 512 - 450);
  });

  it("never shifts past the window's left edge", () => {
    expect(menuPlacement({ left: 40, bottom: 46 }, 900, viewport).left).toBe(16 - 40);
  });

  it("never reaches past the window's bottom, even in a very short window", () => {
    for (const height of [150, 60, 40]) {
      const { maxHeight } = menuPlacement({ left: 0, bottom: 46 }, 300, { width: 800, height });
      expect(maxHeight).toBeGreaterThanOrEqual(0);
      if (maxHeight > 0) expect(46 + 4 + maxHeight).toBeLessThanOrEqual(height - 16);
    }
  });
});

describe("revealScrollTop", () => {
  it("doesn't move when the row is in view", () => {
    expect(revealScrollTop(100, 300, 150, 182)).toBe(100);
  });

  it("scrolls up to a row above, down to a row below", () => {
    expect(revealScrollTop(100, 300, 40, 72)).toBe(40);
    expect(revealScrollTop(100, 300, 420, 452)).toBe(152);
  });

  it("shows the top of a part taller than the list", () => {
    expect(revealScrollTop(0, 100, 200, 400)).toBe(200);
  });
});
