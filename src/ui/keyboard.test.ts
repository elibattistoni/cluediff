import { describe, expect, it } from "vitest";
import { nextIndex, tabStopIndex } from "./keyboard";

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

describe("tabStopIndex", () => {
  it("is the selected item", () => {
    expect(tabStopIndex(2, 5)).toBe(2);
  });

  it("is the first item when nothing (valid) is selected", () => {
    expect(tabStopIndex(-1, 5)).toBe(0);
    expect(tabStopIndex(7, 5)).toBe(0);
  });
});
