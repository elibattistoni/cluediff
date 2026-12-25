import { Chunk } from "@codemirror/merge";
import { Text } from "@codemirror/state";
import { describe, expect, it, vi } from "vitest";
import type { Backend, Branch, BranchBase, ChangedFile, Commit, FileId, RepoId, Worktree } from "./backend";
import {
  changedWordRanges,
  defaultSides,
  errorMessage,
  formatSize,
  headedBy,
  ignoredCutShortNote,
  ignoredOnlyIn,
  ignoredTooltip,
  branchLabel,
  lastCommitOf,
  lineEndingNote,
  lineEndings,
  NO_COMMITS,
  notShownReason,
  openedFile,
  reviewStart,
  shortLabel,
  sideOptions,
  sideTitle,
  splitPath,
  startOf,
  startShare,
  textOf,
  visibleBranch,
  visibleText,
} from "./compare";
import { commitOptions, NOTHING_LABEL, shownOption } from "./history";
import { type GroupMarks, lineFirstDiff } from "./lineDiff";
import { sameDeps } from "./useAsync";

const branch = (name: string, remote = false): Branch => ({
  name,
  refname: remote ? `refs/remotes/${name}` : `refs/heads/${name}`,
  commit: "c0ffee",
  remote,
  current: false,
});

const worktrees: Worktree[] = [
  { path: "/code/app", head: "aaaaaaaa", branch: "main", main: true, opened: false },
  { path: "/code/app-agent", head: "bbbbbbbb", branch: "agent/x", main: false, opened: false },
  { path: "/code/app/nested", head: "cccccccc", branch: null, main: false, opened: false },
];

/** The sample worktrees, as listed when the folder at `path` was opened. */
const openedAt = (path: string) => worktrees.map((w) => ({ ...w, opened: w.path === path }));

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

  it("tags the opened and the main worktree, and the current branch", () => {
    const current = { ...branch("agent/x"), current: true };
    const options = sideOptions(openedAt("/code/app-agent"), [current, branch("main")]);
    expect(options.map((o) => o.tags)).toEqual([
      ["main worktree"],
      ["opened"],
      [],
      ["current"],
      [],
    ]);
    const both = sideOptions(openedAt("/code/app"), []);
    expect(both[0].tags).toEqual(["opened", "main worktree"]);
    // A merged branch, and the worktree on it.
    const merged = sideOptions(worktrees, [branch("agent/x")], new Map([["refs/heads/agent/x", { unclear: false }]]));
    expect(merged.map((o) => o.tags)).toEqual([["main worktree"], ["merged"], [], ["merged"]]);
    // Not one that may never have had a commit (CD-476).
    const unclear = sideOptions(worktrees, [branch("agent/x")], new Map([["refs/heads/agent/x", { unclear: true }]]));
    expect(unclear.map((o) => o.tags)).toEqual([["main worktree"], [], [], []]);
  });
});

describe("startOf", () => {
  const [onMain, agent, detached] = worktrees;
  const base: BranchBase = {
    base: "refs/remotes/origin/main",
    fork: "0123456789abcdef",
    synced: false,
    only: ["bbbbbbbb"],
    more: false,
  };

  const at = "A stays at this commit as new commits are made.";

  it("is the commit the branch split off from, named after its base", () => {
    expect(startOf(agent, base)).toEqual({
      key: "rev:0123456789abcdef",
      label: "origin/main · start of this branch · 0123456",
      words: { name: "origin/main", role: "start of this branch", id: "0123456" },
      names: "refs/remotes/origin/main",
      tooltip: `Where agent/x starts: the newest commit of origin/main it has. ${at}`,
      group: "Commits",
      side: { kind: "rev", rev: "0123456789abcdef" },
      tags: [],
    });
  });

  it("is the base's commit merged in last, once it was", () => {
    expect(startOf(agent, { ...base, synced: true })).toMatchObject({
      key: "rev:0123456789abcdef",
      label: "origin/main · last synced · 0123456",
      tooltip: `The newest commit of origin/main that was merged into agent/x. ${at}`,
    });
  });

  it("is named after the trunk it sits on when the branch has no commits of its own, never after itself", () => {
    const tip = (refname: string, commit = "bbbbbbbb") => ({ refname, commit });
    const own = tip("refs/heads/agent/x");
    const remote = tip("refs/remotes/origin/main");
    expect(startOf(agent, null, [own, remote, tip("refs/heads/main", "older")])).toMatchObject({
      key: "rev:bbbbbbbb",
      label: "origin/main · start of this branch · bbbbbbb",
      names: "refs/remotes/origin/main",
    });
    // Local before remote when both are there, whatever their order.
    expect(startOf(agent, null, [remote, own, tip("refs/heads/main")])?.label).toBe(
      "main · start of this branch · bbbbbbb",
    );
    // `main` itself starts from nothing, not from its copy on the remote.
    expect(startOf(onMain, null, [tip("refs/remotes/origin/main", "aaaaaaaa")])?.label).toBe(
      "main · last commit · aaaaaaa",
    );
  });

  it("is the last commit when the branch has no base, so only uncommitted changes show", () => {
    expect(startOf(agent, null)).toMatchObject({
      key: "rev:bbbbbbbb",
      label: "agent/x · last commit · bbbbbbb",
      names: "refs/heads/agent/x",
      tooltip: `The last commit of agent/x when this review started. ${at}`,
    });
    expect(startOf(agent, null)).toEqual(lastCommitOf(agent));
  });

  it("names a detached commit by its id, and by its base when it has one", () => {
    expect(startOf(detached, null)).toMatchObject({
      key: "rev:cccccccc",
      label: "ccccccc · detached commit",
      tooltip: `The commit checked out in this folder when this review started. ${at}`,
    });
    expect(startOf(detached, null)?.names).toBeUndefined();
    expect(startOf(detached, base)?.label).toBe("origin/main · start of these commits · 0123456");
    expect(startOf(detached, null, [{ refname: "refs/heads/main", commit: "cccccccc" }])?.label).toBe(
      "main · start of these commits · ccccccc",
    );
  });

  it("stays that commit once the changes are committed, so they stay in the comparison", () => {
    const start = startOf(agent, null);
    // A after the branch moved on: offered as a commit, so still the choice.
    const moved = worktrees.map((w) => (w === agent ? { ...w, head: "dddddddd" } : w));
    const options = sideOptions(moved, [branch("agent/x"), branch("main")]);
    const shown = shownOption(start?.key ?? null, start, options, "rev:refs/heads/main");
    expect(shown?.side).toEqual({ kind: "rev", rev: "bbbbbbbb" });
    expect(shown?.label).toBe("agent/x · last commit · bbbbbbb");
    expect(shown?.tooltip).toBe(start?.tooltip);
  });

  it("is nothing when the worktree has no commits", () => {
    expect(startOf({ ...onMain, head: null }, null)).toBe(NO_COMMITS);
  });

  it("is the default when the worktree isn't known", () => {
    expect(startOf(undefined, null)).toBeNull();
  });

  it("shows no hidden characters of the branch's or the base's name", () => {
    const own = startOf({ ...onMain, branch: "a\u202Eb" }, null);
    expect(own?.label).toBe("a⟨U+202E⟩b · last commit · aaaaaaa");
    expect(own?.tooltip).toContain("a⟨U+202E⟩b");
    const based = startOf(agent, { ...base, base: "refs/heads/a\u202Eb" });
    expect(based?.label).toBe("a⟨U+202E⟩b · start of this branch · 0123456");
    expect(based?.tooltip).toContain("a⟨U+202E⟩b");
  });

  it("asks for the branches only when there is no base", async () => {
    const listBranches = vi.fn(async () => [branch("main")].map((b) => ({ ...b, commit: "bbbbbbbb" })));
    const backend = (found: BranchBase | null) =>
      ({ branchBase: async () => found, listBranches }) as unknown as Backend;
    const repo = "repo-1" as RepoId;
    expect((await reviewStart(backend(base), repo, agent))?.label).toBe("origin/main · start of this branch · 0123456");
    expect(listBranches).not.toHaveBeenCalled();
    expect((await reviewStart(backend(null), repo, agent))?.label).toBe("main · start of this branch · bbbbbbb");
  });

  it("leaves the id out above the diff, and gives a label the bar cuts in full in the tooltip", () => {
    const start = startOf(agent, base)!;
    expect(shortLabel(start)).toBe("origin/main · start of this branch");
    expect(sideTitle(start)).toBe(start.tooltip);
    const long = startOf(agent, { ...base, base: "refs/remotes/origin/release/2026-12-winter-cleanup" })!;
    expect(sideTitle(long)).toBe(`${long.label}\n${long.tooltip}`);
    const plain = sideOptions([], [branch("main")])[0];
    expect([shortLabel(plain), sideTitle(plain)]).toEqual(["main", "main"]);
  });
});

describe("openedFile", () => {
  const changed = (path: string, oldPath: string | null = null): ChangedFile => ({
    kind: oldPath === null ? "modified" : "renamed",
    id: (oldPath === null ? path : `${oldPath}\0${path}`) as FileId,
    path,
    oldPath,
  });
  const files = [changed("src/a.ts"), changed("src/new.ts", "src/old.ts")];

  it("finds a changed file, and a renamed one by its new path", () => {
    expect(openedFile(files, "src/a.ts" as FileId)).toBe(files[0]);
    expect(openedFile(files, "src/new.ts" as FileId)).toBe(files[1]);
  });

  it("finds a name with accents, as macOS sends it", () => {
    const accented = [changed("caff\u00E8.ts"), changed("pi\u00F9.ts", "old.ts")];
    expect(openedFile(accented, "caffe\u0300.ts" as FileId)).toBe(accented[0]);
    expect(openedFile(accented, "piu\u0300.ts" as FileId)).toBe(accented[1]);
  });

  it("finds nothing for a file that didn't change", () => {
    expect(openedFile(files, "src/old.ts" as FileId)).toBeUndefined();
    expect(openedFile(files, "README.md" as FileId)).toBeUndefined();
  });
});

describe("defaultSides", () => {
  it("compares main with the worktree git marked as opened", () => {
    const sides = defaultSides(openedAt("/code/app-agent"), [branch("agent/x"), branch("main")]);
    expect(sides).toEqual({ a: "rev:refs/heads/main", b: "wt:/code/app-agent" });
    expect(defaultSides(openedAt("/code/app/nested"), []).b).toBe("wt:/code/app/nested");
  });

  it("falls back to master, then the main worktree's branch", () => {
    expect(defaultSides(worktrees, [branch("master")]).a).toBe("rev:refs/heads/master");
    const trunk = [{ ...worktrees[0], branch: "trunk" }];
    expect(defaultSides(trunk, [branch("dev"), branch("trunk")]).a).toBe("rev:refs/heads/trunk");
  });

  it("never picks a remote branch by name for A", () => {
    expect(defaultSides(worktrees, [branch("origin/main", true)]).a).toBeNull();
  });

  it("uses the main worktree for B when none is marked as opened", () => {
    expect(defaultSides(worktrees, []).b).toBe("wt:/code/app");
    expect(defaultSides([], [])).toEqual({ a: null, b: null });
  });

  // Elisa's case: `main` without commits, a feature branch in another worktree.
  const unborn = openedAt("/code/app").map((w) => (w.opened ? { ...w, head: null } : w));

  it("compares a worktree without commits with nothing, not with another branch", () => {
    const sides = { a: "empty", b: "wt:/code/app" };
    expect(defaultSides(unborn, [branch("agent/x")])).toEqual(sides);
    expect(defaultSides([unborn[0]], [])).toEqual(sides);
    // Only the opened worktree counts.
    const agent = unborn.map((w) => ({ ...w, opened: w.branch === "agent/x" }));
    expect(defaultSides(agent, [branch("agent/x")]).a).toBe("rev:refs/heads/agent/x");
  });

  it("stays on nothing after the first commit, so the new files stay in the comparison", () => {
    const branches = [branch("agent/x"), branch("main")];
    expect(defaultSides(openedAt("/code/app"), branches, true).a).toBe("empty");
    expect(defaultSides(openedAt("/code/app"), branches).a).toBe("rev:refs/heads/main");
  });

  it("gives a key A's dropdown offers", () => {
    const options = headedBy(NO_COMMITS, sideOptions(unborn, [branch("agent/x")]));
    const { a } = defaultSides(unborn, [branch("agent/x")]);
    expect(shownOption(null, null, options, a)).toBe(NO_COMMITS);
  });
});

describe("headedBy", () => {
  const options = sideOptions(worktrees, []);

  it("puts the option first, if any", () => {
    expect(headedBy(NO_COMMITS, options)).toEqual([NO_COMMITS, ...options]);
    expect(headedBy(null, options)).toBe(options);
  });

  it("offers nothing only once, with a first commit clicked in History", () => {
    const first = commitOptions(
      { id: "a1", shortId: "a1", parents: [], summary: "First" } as unknown as Commit,
      undefined,
    ).a;
    const offered = headedBy(first, headedBy(NO_COMMITS, options));
    expect(offered.filter((o) => o.key === "empty").map((o) => o.label)).toEqual([NOTHING_LABEL]);
  });
});

describe("visibleText", () => {
  it("shows direction overrides, zero-width characters and line breaks", () => {
    expect(visibleText("invoice\u202Efdp.exe")).toBe("invoice⟨U+202E⟩fdp.exe");
    expect(visibleText("a\u200Bb\nc\u2066d\uFEFF")).toBe(
      "a⟨U+200B⟩b⟨U+000A⟩c⟨U+2066⟩d⟨U+FEFF⟩",
    );
  });

  it("shows soft hyphens, variation selectors, tag characters and Hangul fillers", () => {
    expect(visibleText("a\u00ADb\uFE0Fc\u{E0061}d\u3164e")).toBe(
      "a⟨U+00AD⟩b⟨U+FE0F⟩c⟨U+E0061⟩d⟨U+3164⟩e",
    );
  });

  it("keeps a literal marker distinguishable from a real hidden character", () => {
    expect(visibleText("a⟨U+200B⟩b")).not.toBe(visibleText("a\u200Bb"));
    expect(visibleText("a⟨U+200B⟩b")).toBe("a⟨U+27E8⟩U+200B⟩b");
  });

  it("leaves ordinary names, accents and other scripts alone", () => {
    expect(visibleText("src/città/日本語.ts")).toBe("src/città/日本語.ts");
    expect(visibleText("notes 😀 ✓.md")).toBe("notes 😀 ✓.md");
  });

  it("shows the other spaces git allows in a branch name, which could imitate A's label", () => {
    expect(visibleBranch("main\u00A0·\u2003start")).toBe("main⟨U+00A0⟩·⟨U+2003⟩start");
    expect(visibleBranch("feat/città\u202E")).toBe("feat/città⟨U+202E⟩");
    const fake = "main\u00A0·\u00A0start";
    const at = { path: "/r", head: "c".repeat(40), branch: fake, main: false, opened: true };
    expect(lastCommitOf(at).label).toBe("main⟨U+00A0⟩·⟨U+00A0⟩start · last commit · ccccccc");
    expect(branchLabel(`refs/heads/${fake}`)).toBe("main⟨U+00A0⟩·⟨U+00A0⟩start");
    // A file's name can have one: macOS puts U+202F in its screenshots' names.
    expect(visibleText("Screenshot 9.41\u202FAM.png")).toBe("Screenshot 9.41\u202FAM.png");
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

  it("gives the whole width to the only side that has the file", () => {
    expect(startShare(false, false)).toBe(0.5);
    expect(startShare(true, false)).toBe(0);
    expect(startShare(false, true)).toBe(1);
    expect(startShare(true, true)).toBe(0.5);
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
      "Line endings differ: A uses CRLF, B uses LF.",
    );
    // One CRLF line added to an LF file: no existing ending changed.
    expect(lineEndingNote("a\nb\n", "a\nb\nc\r\n")).toBe(
      "Line endings differ: A uses LF, B uses mixed.",
    );
  });

  it("treats a lone \\r and a final line without a break correctly", () => {
    expect(lineEndingNote("a\rb", "a\nb")).toBe("Only line endings changed: A uses CR, B uses LF.");
    expect(lineEndingNote("a\r\n", "a")).toBeNull();
    expect(lineEndingNote("a\r\nb", "a\nbc")).toBe("Line endings differ: A uses CRLF, B uses LF.");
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

describe("changedWordRanges", () => {
  const chunks = (a: string, b: string) => Chunk.build(Text.of(a.split("\n")), Text.of(b.split("\n")));

  it("marks the changed words of a modified line on both sides", () => {
    const c = chunks("one two\n", "one three\n");
    expect(changedWordRanges(c, true)).toEqual([[4, 7]]);
    expect(changedWordRanges(c, false)).toEqual([[4, 9]]);
  });

  it("marks nothing in lines that were only added or only deleted", () => {
    const added = chunks("x\ny", "x\nnew1\nnew2\ny");
    expect(changedWordRanges(added, true)).toEqual([]);
    expect(changedWordRanges(added, false)).toEqual([]);
    const deleted = chunks("x\nold\ny", "x\ny");
    expect(changedWordRanges(deleted, true)).toEqual([]);
    expect(changedWordRanges(deleted, false)).toEqual([]);
  });

  it("marks nothing in a file that is new or gone", () => {
    expect(changedWordRanges(chunks("", "a\nb"), false)).toEqual([]);
    expect(changedWordRanges(chunks("a\nb", ""), true)).toEqual([]);
  });
});

describe("changedWordRanges, edge cases", () => {
  const chunks = (a: string, b: string) => Chunk.build(Text.of(a.split("\n")), Text.of(b.split("\n")));

  it("marks words added inside a line that kept its other words", () => {
    const c = chunks("one two\n", "one new two\n");
    expect(changedWordRanges(c, false).length).toBeGreaterThan(0);
  });

  it("marks no words in a chunk changed as a whole (the line tint says it)", () => {
    const c = chunks("a", "b");
    expect(changedWordRanges(c, true)).toEqual([]);
    expect(changedWordRanges(c, false)).toEqual([]);
  });

  it("marks the changed words next to a chunk changed as a whole", () => {
    // A block too large for word marks, and a one-word edit further down.
    const big = "x".repeat(30_000);
    const [a, b] = [`${big}\nkeep\nkeep\nkeep\nold word\n`, `${big}y\nkeep\nkeep\nkeep\nnew word\n`];
    const c = Chunk.build(Text.of(a.split("\n")), Text.of(b.split("\n")), { override: lineFirstDiff });
    expect(c).toHaveLength(2);
    const ranges = changedWordRanges(c, true);
    expect(ranges).toHaveLength(1);
    expect(ranges[0][1] - ranges[0][0]).toBe(3);
  });

  /** The text marked on each side, with the diff's own groups (as `DiffView.tsx` does). */
  function markedText(a: string, b: string): [string[], string[]] {
    const marks: GroupMarks = { whole: [], words: [] };
    const override = (x: string, y: string) => lineFirstDiff(x, y, marks);
    const c = Chunk.build(Text.of(a.split("\n")), Text.of(b.split("\n")), { override });
    const text = (doc: string, isA: boolean) => changedWordRanges(c, isA, marks).map(([from, to]) => doc.slice(from, to));
    return [text(a, true), text(b, false)];
  }

  it("marks only the small edit that a blank line separates from a too-large line (T268)", () => {
    const big = "x".repeat(30_000);
    // CodeMirror joins the two into one change, or into one chunk.
    expect(markedText(`${big}\n\nold word\n`, `${big}y\n\nnew word\n`)).toEqual([["old"], ["new"]]);
    expect(markedText(`${big}\n\nword old\n`, `${big}y\n\nword new\n`)).toEqual([["old"], ["new"]]);
    expect(markedText(`word old\n\n${big}\n`, `word new\n\n${big}y\n`)).toEqual([["old"], ["new"]]);
    // Also when the joined change covers the whole chunk.
    expect(markedText(`${big}\n\n!old\n`, `${big}y\n\n!new\n`)).toEqual([["old"], ["new"]]);
    // Whole words, as in any other change.
    expect(markedText(`${big}\n\ncold word\n`, `${big}y\n\nbold word\n`)).toEqual([["cold"], ["bold"]]);
  });

  it("marks only the small edit that a blank line separates from an added or deleted line (T268)", () => {
    for (const line of ["x".repeat(30_000), "a short line"]) {
      expect(markedText(`${line}\n\nold word\n`, "\nnew word\n")).toEqual([["old"], ["new"]]);
      expect(markedText("\nold word\n", `${line}\n\nnew word\n`)).toEqual([["old"], ["new"]]);
      expect(markedText(`${line}\n\n!old\n`, "\n!new\n")).toEqual([["old"], ["new"]]);
      expect(markedText("\n!old\n", `${line}\n\n!new\n`)).toEqual([["old"], ["new"]]);
    }
  });

  it("keeps a changed word that a moved change boundary cuts through (T268)", () => {
    // CodeMirror moves the deletion's start past the "b" both sides share.
    const [a, b] = ["old word\nb\ncat\nb!\n", "new word\nb!\ndog"];
    const [markedA, markedB] = markedText(a, b);
    expect(markedA.map((text) => text.trim())).toEqual(["old", "cat"]);
    expect(markedB).toEqual(["new"]);
  });

  it("marks the small edits around and between too-large lines (T268)", () => {
    const big = "x".repeat(30_000);
    const a = `one old\n\n${big}\n\ntwo old\n\n${big}\n\nold three\nkeep\nkeep\nfour old\n`;
    const b = `one new\n\n${big}y\n\ntwo new\n\n${big}z\n\nnew three\nkeep\nkeep\nfour new\n`;
    expect(markedText(a, b)).toEqual([Array(4).fill("old"), Array(4).fill("new")]);
  });
});

describe("ignoredCutShortNote", () => {
  const names = (n: number) => Array.from({ length: n }, (_, i) => `f${i}.o`);
  const tooMany = "a folder with tracked files had too many entries to list them all";

  it("says nothing when no side was cut short", () => {
    expect(ignoredCutShortNote({ a: [], b: names(3) }, { a: null, b: null })).toBeNull();
  });

  it("at the size limit, names the side and how many names it shows", () => {
    expect(ignoredCutShortNote({ a: [], b: names(10_000) }, { a: null, b: "limit" })).toBe(
      "Ignored names cut short in B: showing the first 10,000.",
    );
    expect(ignoredCutShortNote({ a: names(9_812), b: [] }, { a: "limit", b: null })).toBe(
      "Ignored names cut short in A: showing the first 9,812.",
    );
    expect(
      ignoredCutShortNote({ a: names(10_000), b: names(812) }, { a: "limit", b: "limit" }),
    ).toBe(
      "Ignored names cut short in A and B: showing the first 10,000 in A and the first 812 in B.",
    );
  });

  it("when a folder wasn't fully listed, doesn't say \"the first\"", () => {
    expect(ignoredCutShortNote({ a: [], b: names(5) }, { a: null, b: "walk" })).toBe(
      `Ignored names cut short in B: ${tooMany}.`,
    );
    expect(ignoredCutShortNote({ a: names(5), b: names(5) }, { a: "walk", b: "walk" })).toBe(
      `Ignored names cut short in A and B: ${tooMany}.`,
    );
  });

  it("gives each side its own reason when they differ", () => {
    expect(ignoredCutShortNote({ a: names(10), b: names(10_000) }, { a: "walk", b: "limit" })).toBe(
      `Ignored names cut short in A: ${tooMany}. Ignored names cut short in B: showing the first 10,000.`,
    );
  });
});

describe("ignoredOnlyIn", () => {
  it("is the one side ignoring a name, when both sides are worktrees", () => {
    expect(ignoredOnlyIn(["b"], true)).toBe("B");
    expect(ignoredOnlyIn(["a"], true)).toBe("A");
    expect(ignoredOnlyIn(["a", "b"], true)).toBeNull();
  });

  it("is nothing with a single worktree side", () => {
    expect(ignoredOnlyIn(["b"], false)).toBeNull();
  });
});

describe("ignoredTooltip", () => {
  const why = "Listed by name only: never opened or compared.";

  it("names the one side ignoring a name, and the other that doesn't", () => {
    expect(ignoredTooltip(["a"], true)).toBe(`Ignored in A only, not in B. ${why}`);
    expect(ignoredTooltip(["b"], true)).toBe(`Ignored in B only, not in A. ${why}`);
  });

  it("names both sides when both ignore it", () => {
    expect(ignoredTooltip(["a", "b"], true)).toBe(`Ignored in A and B. ${why}`);
  });

  it("names the worktree side when it is the only one", () => {
    expect(ignoredTooltip(["b"], false)).toBe(`Ignored in B. ${why}`);
  });
});
