import { describe, expect, it } from "vitest";
import type { Branch, Worktree } from "./backend";
import {
  defaultSides,
  errorMessage,
  fileKey,
  formatSize,
  lineEndingNote,
  lineEndings,
  notShownReason,
  sideOptions,
  splitPath,
  textOf,
  visibleText,
  worktreeOf,
} from "./compare";
import { sameDeps } from "./useAsync";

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

  it("matches a picker path with backslashes to git's forward slashes", () => {
    const git: Worktree[] = [
      { path: "C:/src/app", head: null, branch: "main", main: true },
      { path: "C:/src/app-agent", head: null, branch: "agent", main: false },
    ];
    expect(worktreeOf("C:\\src\\app-agent", git)?.path).toBe("C:/src/app-agent");
    expect(worktreeOf("C:\\src\\app-agent\\", git)?.path).toBe("C:/src/app-agent");
    expect(worktreeOf("C:\\src\\app-other", git)).toBeUndefined();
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

describe("visibleText", () => {
  it("shows direction overrides, zero-width characters and line breaks", () => {
    expect(visibleText("invoice\u202Efdp.exe")).toBe("invoice⟨U+202E⟩fdp.exe");
    expect(visibleText("a\u200Bb\nc\u2066d\uFEFF")).toBe(
      "a⟨U+200B⟩b⟨U+000A⟩c⟨U+2066⟩d⟨U+FEFF⟩",
    );
  });

  it("leaves ordinary names, accents and other scripts alone", () => {
    expect(visibleText("src/città/日本語.ts")).toBe("src/città/日本語.ts");
  });

  it("is applied to branch labels and error messages", () => {
    const evil = { name: "fix\u202Egnp.sh", refname: "refs/heads/x", commit: "c", remote: false, current: false };
    expect(sideOptions([], [evil])[0].label).toBe("fix⟨U+202E⟩gnp.sh");
    expect(errorMessage("bad name: a\u202Eb")).toBe("bad name: a⟨U+202E⟩b");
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

describe("line endings", () => {
  it("names the line endings a text uses", () => {
    expect(lineEndings("a\nb\n")).toBe("LF");
    expect(lineEndings("a\r\nb\r\n")).toBe("CRLF");
    expect(lineEndings("a\rb")).toBe("CR");
    expect(lineEndings("a\r\nb\n")).toBe("mixed");
    expect(lineEndings("one line")).toBe("none");
  });

  it("explains a change that is only in line endings", () => {
    expect(lineEndingNote("a\r\nb\r\n", "a\nb\n")).toBe(
      "Only line endings changed: A uses CRLF, B uses LF.",
    );
    expect(lineEndingNote("a\r\nb\n", "a\nb\r\n")).toBe(
      "Only line endings changed (both mixed, in different places).",
    );
  });

  it("mentions line endings next to other changes", () => {
    expect(lineEndingNote("a\r\nb\r\n", "a\nc\n")).toBe(
      "Line endings also changed: A uses CRLF, B uses LF.",
    );
  });

  it("says nothing when line endings don't differ or a side has none", () => {
    expect(lineEndingNote("a\nb\n", "a\nc\n")).toBeNull();
    expect(lineEndingNote("", "a\r\nb\r\n")).toBeNull();
    expect(lineEndingNote("same", "same")).toBeNull();
  });
});

describe("sameDeps", () => {
  it("compares inputs item by item, like React", () => {
    const backend = {};
    expect(sameDeps([backend, "repo", 1], [backend, "repo", 1])).toBe(true);
    expect(sameDeps([backend, "repo", 1], [backend, "repo", 2])).toBe(false);
    expect(sameDeps([{}], [{}])).toBe(false);
    expect(sameDeps([NaN], [NaN])).toBe(true);
    expect(sameDeps([], ["repo"])).toBe(false);
  });
});
