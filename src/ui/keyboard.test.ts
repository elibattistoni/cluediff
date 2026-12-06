import { describe, expect, it } from "vitest";
import { dropdownKey, nextIndex, radioIndex, tabStopIndex, typeAheadIndex } from "./keyboard";

describe("nextIndex", () => {
  it("moves with Up/Down in a vertical group", () => {
    expect(nextIndex("ArrowDown", 1, 5, "vertical")).toBe(2);
    expect(nextIndex("ArrowUp", 1, 5, "vertical")).toBe(0);
  });

  it("moves with Left/Right in a horizontal group", () => {
    expect(nextIndex("ArrowRight", 1, 5, "horizontal")).toBe(2);
    expect(nextIndex("ArrowLeft", 1, 5, "horizontal")).toBe(0);
  });

  it("ignores the other axis's arrows", () => {
    expect(nextIndex("ArrowRight", 1, 5, "vertical")).toBeNull();
    expect(nextIndex("ArrowDown", 1, 5, "horizontal")).toBeNull();
  });

  it("goes to the ends with Home and End", () => {
    expect(nextIndex("Home", 3, 5, "vertical")).toBe(0);
    expect(nextIndex("End", 1, 5, "horizontal")).toBe(4);
  });

  it("stops at the ends instead of wrapping around", () => {
    expect(nextIndex("ArrowUp", 0, 5, "vertical")).toBeNull();
    expect(nextIndex("ArrowDown", 4, 5, "vertical")).toBeNull();
    expect(nextIndex("Home", 0, 5, "vertical")).toBeNull();
    expect(nextIndex("End", 4, 5, "vertical")).toBeNull();
  });

  it("wraps around at the ends when asked (tabs)", () => {
    expect(nextIndex("ArrowRight", 4, 5, "horizontal", true)).toBe(0);
    expect(nextIndex("ArrowLeft", 0, 5, "horizontal", true)).toBe(4);
    expect(nextIndex("ArrowRight", 1, 5, "horizontal", true)).toBe(2);
    // A single tab has nowhere to go.
    expect(nextIndex("ArrowRight", 0, 1, "horizontal", true)).toBeNull();
  });

  it("starts at the first item when none is current", () => {
    expect(nextIndex("ArrowDown", -1, 5, "vertical")).toBe(0);
    expect(nextIndex("ArrowUp", -1, 5, "vertical")).toBe(0);
    expect(nextIndex("ArrowDown", 9, 5, "vertical")).toBe(0);
  });

  it("does nothing in an empty group or for other keys", () => {
    expect(nextIndex("ArrowDown", 0, 0, "vertical")).toBeNull();
    expect(nextIndex("Enter", 1, 5, "vertical")).toBeNull();
    expect(nextIndex("a", 1, 5, "vertical")).toBeNull();
  });
});

describe("radioIndex", () => {
  it("moves back with Left and Up, forward with Right and Down, wrapping", () => {
    for (const key of ["ArrowLeft", "ArrowUp"]) {
      expect(radioIndex(key, 1, 2)).toBe(0);
      expect(radioIndex(key, 0, 2)).toBe(1);
    }
    for (const key of ["ArrowRight", "ArrowDown"]) {
      expect(radioIndex(key, 0, 2)).toBe(1);
      expect(radioIndex(key, 1, 2)).toBe(0);
    }
    expect(radioIndex("Home", 1, 3)).toBe(0);
    expect(radioIndex("End", 0, 3)).toBe(2);
    expect(radioIndex("a", 0, 2)).toBeNull();
  });
});

describe("tabStopIndex", () => {
  it("is the selected item", () => {
    expect(tabStopIndex(2, 5)).toBe(2);
  });

  it("is the first item when nothing (valid) is selected", () => {
    expect(tabStopIndex(-1, 5)).toBe(0);
    expect(tabStopIndex(7, 5)).toBe(0);
  });
});

describe("dropdownKey", () => {
  const key = (k: string, altKey = false) => ({ key: k, altKey });

  it("opens on the picked option with Down, Up, Enter, Space and Alt+Down", () => {
    for (const k of ["ArrowDown", "ArrowUp", "Enter", " "]) {
      expect(dropdownKey(key(k), false, 2, 5)).toEqual({ type: "open", active: 2 });
    }
    expect(dropdownKey(key("ArrowDown", true), false, 2, 5)).toEqual({ type: "open", active: 2 });
  });

  it("opens on the first option when none is picked", () => {
    expect(dropdownKey(key("ArrowDown"), false, -1, 5)).toEqual({ type: "open", active: 0 });
  });

  it("opens on the first or last option with Home and End", () => {
    expect(dropdownKey(key("Home"), false, 2, 5)).toEqual({ type: "open", active: 0 });
    expect(dropdownKey(key("End"), false, 2, 5)).toEqual({ type: "open", active: 4 });
  });

  it("ignores Escape, Tab and other keys while closed", () => {
    expect(dropdownKey(key("Escape"), false, 2, 5)).toBeNull();
    expect(dropdownKey(key("Tab"), false, 2, 5)).toBeNull();
    expect(dropdownKey(key("ArrowRight"), false, 2, 5)).toBeNull();
  });

  it("moves with the arrows, stopping at the ends", () => {
    expect(dropdownKey(key("ArrowDown"), true, 2, 5)).toEqual({ type: "move", active: 3 });
    expect(dropdownKey(key("ArrowUp"), true, 2, 5)).toEqual({ type: "move", active: 1 });
    expect(dropdownKey(key("ArrowDown"), true, 4, 5)).toEqual({ type: "move", active: 4 });
    expect(dropdownKey(key("ArrowUp"), true, 0, 5)).toEqual({ type: "move", active: 0 });
  });

  it("jumps with Home, End, Page Up and Page Down", () => {
    expect(dropdownKey(key("Home"), true, 3, 30)).toEqual({ type: "move", active: 0 });
    expect(dropdownKey(key("End"), true, 3, 30)).toEqual({ type: "move", active: 29 });
    expect(dropdownKey(key("PageDown"), true, 3, 30)).toEqual({ type: "move", active: 13 });
    expect(dropdownKey(key("PageDown"), true, 25, 30)).toEqual({ type: "move", active: 29 });
    expect(dropdownKey(key("PageUp"), true, 3, 30)).toEqual({ type: "move", active: 0 });
  });

  it("picks the active option with Enter, Space and Alt+Up", () => {
    expect(dropdownKey(key("Enter"), true, 3, 5)).toEqual({ type: "pick", index: 3 });
    expect(dropdownKey(key(" "), true, 3, 5)).toEqual({ type: "pick", index: 3 });
    expect(dropdownKey(key("ArrowUp", true), true, 3, 5)).toEqual({ type: "pick", index: 3 });
  });

  it("picks with Tab and lets focus move on", () => {
    expect(dropdownKey(key("Tab"), true, 3, 5)).toEqual({
      type: "pick",
      index: 3,
      keepDefault: true,
    });
  });

  it("closes without picking on Escape", () => {
    expect(dropdownKey(key("Escape"), true, 3, 5)).toEqual({ type: "close" });
  });

  it("closes an open menu that has no options, and never opens an empty one", () => {
    expect(dropdownKey(key("ArrowDown"), false, -1, 0)).toBeNull();
    expect(dropdownKey(key("Enter"), true, -1, 0)).toEqual({ type: "close" });
  });
});

describe("typeAheadIndex", () => {
  const labels = ["main · app", "agent/x · app-agent", "main", "origin/main", "Agent/y"];

  it("goes to the next label that starts with the letter, case ignored", () => {
    expect(typeAheadIndex(labels, "a", -1)).toBe(1);
    expect(typeAheadIndex(labels, "o", 0)).toBe(3);
  });

  it("cycles through the matches when the same letter is typed again", () => {
    expect(typeAheadIndex(labels, "m", 0)).toBe(2);
    expect(typeAheadIndex(labels, "mm", 2)).toBe(0);
    expect(typeAheadIndex(labels, "a", 1)).toBe(4);
  });

  it("stays on the current option while longer text still matches it", () => {
    expect(typeAheadIndex(labels, "ma", 0)).toBe(0);
    expect(typeAheadIndex(labels, "main ", 2)).toBe(0);
  });

  it("is -1 when nothing matches", () => {
    expect(typeAheadIndex(labels, "zz", 0)).toBe(-1);
    expect(typeAheadIndex(labels, "x", 0)).toBe(-1);
    expect(typeAheadIndex([], "a", -1)).toBe(-1);
  });
});
