import { describe, expect, it } from "vitest";
import type { Branch, Worktree } from "./backend";
import {
  defaultSides,
  errorMessage,
  fileKey,
  formatSize,
  notShownReason,
  sideOptions,
  splitPath,
  textOf,
  worktreeOf,
} from "./compare";

const branch = (name: string, remote = false): Branch => ({
  name,
  refname: remote ? `refs/remotes/${name}` : `refs/heads/${name}`,
  commit: "c0ffee",
  remote,
  current: false,
});

const worktrees: Worktree[] = [
  { path: "/code/app", head: "aaaaaaaa", branch: "main", main: true },
  { path: "/code/app-agent", head: "bbbbbbbb", branch: "agent/x", main: false },
  { path: "/code/app/nested", head: "cccccccc", branch: null, main: false },
];

describe("sideOptions", () => {
  it("lists worktrees, then local, then remote branches", () => {
    const options = sideOptions(worktrees, [branch("origin/main", true), branch("main")]);
    expect(options.map((o) => [o.group, o.key])).toEqual([
      ["Worktrees", "wt:/code/app"],
      ["Worktrees", "wt:/code/app-agent"],
      ["Worktrees", "wt:/code/app/nested"],
      ["Local branches", "rev:refs/heads/main"],
      ["Remote branches", "rev:refs/remotes/origin/main"],
    ]);
    expect(options[1].label).toBe("agent/x · app-agent");
    expect(options[2].label).toBe("detached at ccccccc · nested");
  });
});

describe("worktreeOf", () => {
  it("finds the worktree that contains the folder, the deepest one first", () => {
    expect(worktreeOf("/code/app-agent", worktrees)?.path).toBe("/code/app-agent");
    expect(worktreeOf("/code/app-agent/src/", worktrees)?.path).toBe("/code/app-agent");
    expect(worktreeOf("/code/app/nested/x", worktrees)?.path).toBe("/code/app/nested");
    expect(worktreeOf("/code/app/src", worktrees)?.path).toBe("/code/app");
  });

  it("doesn't match a sibling folder that only shares a prefix", () => {
    expect(worktreeOf("/code/app-other", worktrees)).toBeUndefined();
  });

  it("handles Windows separators", () => {
    const win: Worktree[] = [{ path: "C:\\code\\app", head: null, branch: null, main: true }];
    expect(worktreeOf("C:\\code\\app\\src", win)?.path).toBe("C:\\code\\app");
  });
});

describe("defaultSides", () => {
  it("compares main with the opened worktree", () => {
    const sides = defaultSides("/code/app-agent", worktrees, [branch("agent/x"), branch("main")]);
    expect(sides).toEqual({ a: "rev:refs/heads/main", b: "wt:/code/app-agent" });
  });

  it("falls back to master, then the main worktree's branch", () => {
    expect(defaultSides("/code/app", worktrees, [branch("master")]).a).toBe(
      "rev:refs/heads/master",
    );
    const trunk = [{ ...worktrees[0], branch: "trunk" }];
    expect(defaultSides("/code/app", trunk, [branch("dev"), branch("trunk")]).a).toBe(
      "rev:refs/heads/trunk",
    );
  });

  it("never picks a remote branch by name for A", () => {
    expect(defaultSides("/code/app", worktrees, [branch("origin/main", true)]).a).toBeNull();
  });

  it("uses the main worktree for B when the folder is outside every worktree", () => {
    expect(defaultSides("/elsewhere", worktrees, []).b).toBe("wt:/code/app");
    expect(defaultSides("/elsewhere", [], [])).toEqual({ a: null, b: null });
  });
});

describe("splitPath", () => {
  it("splits the name from its folder", () => {
    expect(splitPath("src/a/b.ts")).toEqual({ name: "b.ts", dir: "src/a" });
    expect(splitPath("README.md")).toEqual({ name: "README.md", dir: "" });
    expect(splitPath("/code/app-agent/")).toEqual({ name: "app-agent", dir: "/code" });
    expect(splitPath("C:\\code\\app")).toEqual({ name: "app", dir: "C:\\code" });
  });
});

describe("file helpers", () => {
  it("keys a rename by both paths", () => {
    const renamed = { kind: "renamed" as const, path: "b", oldPath: "a", binary: false };
    const added = { kind: "added" as const, path: "b", oldPath: null, binary: false };
    expect(fileKey(renamed)).not.toBe(fileKey(added));
  });

  it("formats sizes", () => {
    expect(formatSize(512)).toBe("512 B");
    expect(formatSize(2048)).toBe("2.0 KiB");
    expect(formatSize(5.5 * 1024 * 1024)).toBe("5.5 MiB");
  });

  it("says why a side isn't shown as text", () => {
    expect(notShownReason({ kind: "binary", size: 2048 })).toBe("binary file, 2.0 KiB");
    expect(notShownReason({ kind: "tooLarge", size: 6 * 1024 * 1024 })).toBe(
      "too large to show, 6.0 MiB",
    );
    expect(notShownReason({ kind: "missing" })).toBeNull();
    expect(textOf({ kind: "missing" })).toBe("");
  });

  it("reads Tauri string errors and Error objects", () => {
    expect(errorMessage("not a git repository")).toBe("not a git repository");
    expect(errorMessage(new Error("boom"))).toBe("boom");
  });
});
