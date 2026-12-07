import { describe, expect, it } from "vitest";
import { type TreeItem, focusHeir, selectable, treeKey, treeTabStop } from "./treeState";

/**
 * a/          0  open
 *   b/        1  closed
 *   c.txt     2
 * d.txt       3
 */
const rows: TreeItem[] = [
  { key: "d:a", depth: 0, parent: null, position: 1, siblings: 2, open: true },
  { key: "d:a/b", depth: 1, parent: "d:a", position: 1, siblings: 2, open: false },
  { key: "f:a/c.txt", depth: 1, parent: "d:a", position: 2, siblings: 2, open: null },
  { key: "f:d.txt", depth: 0, parent: null, position: 2, siblings: 2, open: null },
];

describe("treeKey", () => {
  it("moves up and down the shown rows, stopping at the ends", () => {
    expect(treeKey("ArrowDown", rows, 0)).toEqual({ type: "focus", index: 1 });
    expect(treeKey("ArrowUp", rows, 2)).toEqual({ type: "focus", index: 1 });
    expect(treeKey("ArrowDown", rows, 3)).toBeNull();
    expect(treeKey("ArrowUp", rows, 0)).toBeNull();
    expect(treeKey("Home", rows, 2)).toEqual({ type: "focus", index: 0 });
    expect(treeKey("End", rows, 0)).toEqual({ type: "focus", index: 3 });
  });

  it("starts at the first row when nothing has the focus", () => {
    expect(treeKey("ArrowDown", rows, -1)).toEqual({ type: "focus", index: 0 });
    expect(treeKey("ArrowRight", rows, -1)).toBeNull();
    expect(treeKey("Enter", rows, -1)).toBeNull();
  });

  it("Right opens a closed folder, then goes into an open one", () => {
    expect(treeKey("ArrowRight", rows, 1)).toEqual({ type: "toggle", index: 1, open: true });
    expect(treeKey("ArrowRight", rows, 0)).toEqual({ type: "focus", index: 1 });
  });

  it("Right does nothing on a file, or on an open folder with nothing shown inside", () => {
    expect(treeKey("ArrowRight", rows, 2)).toBeNull();
    const empty: TreeItem[] = [{ ...rows[0] }, { ...rows[3] }];
    expect(treeKey("ArrowRight", empty, 0)).toBeNull();
  });

  it("Left closes an open folder, else goes to the folder the row is in", () => {
    expect(treeKey("ArrowLeft", rows, 0)).toEqual({ type: "toggle", index: 0, open: false });
    expect(treeKey("ArrowLeft", rows, 1)).toEqual({ type: "focus", index: 0 });
    expect(treeKey("ArrowLeft", rows, 2)).toEqual({ type: "focus", index: 0 });
    expect(treeKey("ArrowLeft", rows, 3)).toBeNull();
  });

  it("Enter and Space act on the focused row", () => {
    expect(treeKey("Enter", rows, 2)).toEqual({ type: "activate", index: 2 });
    expect(treeKey(" ", rows, 1)).toEqual({ type: "activate", index: 1 });
  });

  it("ignores other keys", () => {
    expect(treeKey("a", rows, 0)).toBeNull();
    expect(treeKey("Tab", rows, 0)).toBeNull();
  });

  it("moves onto a disabled leaf, but Enter and Space do nothing there", () => {
    const withIgnored: TreeItem[] = [
      ...rows,
      { key: "i:x.log", depth: 0, parent: null, position: 3, siblings: 3, open: null, disabled: true },
    ];
    expect(treeKey("ArrowDown", withIgnored, 3)).toEqual({ type: "focus", index: 4 });
    expect(treeKey("End", withIgnored, 0)).toEqual({ type: "focus", index: 4 });
    expect(treeKey("Enter", withIgnored, 4)).toBeNull();
    expect(treeKey(" ", withIgnored, 4)).toBeNull();
    expect(treeKey("ArrowLeft", withIgnored, 4)).toBeNull();
  });
});

describe("selectable", () => {
  it("is a leaf that isn't disabled", () => {
    expect(rows.map(selectable)).toEqual([false, false, true, true]);
    expect(selectable({ ...rows[3], disabled: true })).toBe(false);
    expect(selectable({ ...rows[3], disabled: false })).toBe(true);
  });
});

describe("treeTabStop", () => {
  it("is the row last focused, else the selected one, else the first", () => {
    expect(treeTabStop(rows, "d:a/b", "f:d.txt")).toBe(1);
    expect(treeTabStop(rows, null, "f:d.txt")).toBe(3);
    expect(treeTabStop(rows, "gone", "also gone")).toBe(0);
    expect(treeTabStop(rows, null, undefined)).toBe(0);
  });
});

describe("focusHeir", () => {
  const merged: TreeItem = { ...rows[0], key: "d:.github/workflows", aliases: ["d:.github", "d:.github/workflows"] };

  it("is the row the lost folder merged into", () => {
    expect(focusHeir([rows[3], merged], "d:.github", 0)).toBe(1);
  });

  it("else the Tab stop", () => {
    expect(focusHeir([rows[3], merged], "f:gone.txt", 0)).toBe(0);
  });
});
