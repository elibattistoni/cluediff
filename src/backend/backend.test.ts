import { afterEach, describe, expect, it, vi } from "vitest";
import { Text } from "@codemirror/state";
import { findLines } from "../ask";
import {
  AGENT_REPO_ID,
  AGENT_WORKTREE,
  DEMO_ANSWER_MS,
  DEMO_ASK_EXAMPLES,
  DEMO_HISTORY_LENGTH,
  DEMO_REPO_ID,
  DEMO_START_FILE,
} from "./demo";
import {
  type ComparisonId,
  createBackend,
  type FileId,
  type FolderId,
  type PullsWhich,
  type RepoId,
  selectBackendKind,
  type Side,
} from "./index";
import { SYNTAX_SIZE_LIMIT } from "../syntax";
import { GRAPH_OPTIONS } from "../history";
import { LaneLayout } from "../graph/lanes";
import { MAX_COMMIT_SKIP } from "./types";

/** A file id as the page would send it (for files the list didn't give). */
const id = (file: string) => file as FileId;

describe("selectBackendKind", () => {
  it("uses Tauri inside the desktop app", () => {
    expect(selectBackendKind(undefined, true)).toBe("tauri");
  });

  it("uses the demo in a plain browser", () => {
    expect(selectBackendKind(undefined, false)).toBe("demo");
  });

  it("lets VITE_BACKEND force the demo", () => {
    expect(selectBackendKind("demo", true)).toBe("demo");
  });

  it("can't force Tauri in a plain browser", () => {
    expect(selectBackendKind("tauri", false)).toBe("demo");
  });

  it("ignores unknown VITE_BACKEND values", () => {
    expect(selectBackendKind("nope", false)).toBe("demo");
  });
});

describe("demo backend", () => {
  const backend = createBackend("demo");
  const main: Side = { kind: "rev", rev: "main" };
  const agentBranch: Side = { kind: "rev", rev: "agent/fix-login" };

  it("returns fake data without Tauri", async () => {
    expect(backend.kind).toBe("demo");
    const info = await backend.gitInfo();
    expect(info.git?.version).toMatch(/^git version /);
    expect(info).toMatchObject({ chosen: false, error: null });
  });

  it("finds where a branch split off, like the desktop app", async () => {
    const agent = await backend.branchBase(DEMO_REPO_ID, "refs/heads/agent/fix-login");
    const [newest, login] = await backend.listCommits(DEMO_REPO_ID, "agent/fix-login", { limit: 2 });
    expect(agent).toEqual({
      base: "refs/heads/main",
      fork: login.id,
      synced: false,
      only: [newest.id],
      more: false,
    });
    // `main` has none; `docs/notes` is merged into it.
    expect(await backend.branchBase(DEMO_REPO_ID, "refs/heads/main")).toBeNull();
    expect(await backend.branchBase(DEMO_REPO_ID, "refs/heads/docs/notes")).toBeNull();
    // A base chosen by hand.
    const fromNotes = await backend.branchBase(DEMO_REPO_ID, "refs/heads/agent/fix-login", "refs/heads/docs/notes");
    expect(fromNotes?.base).toBe("refs/heads/docs/notes");
    expect(fromNotes?.only).toHaveLength(12);
    await expect(backend.branchBase(DEMO_REPO_ID, "refs/heads/main", "HEAD")).rejects.toThrow("not a branch");
  });

  it("lists the merged branches", async () => {
    expect(await backend.mergedBranches(DEMO_REPO_ID)).toEqual([
      { refname: "refs/heads/docs/notes", into: "refs/heads/main", squashed: false, unclear: false },
    ]);
  });

  it("lists branches, commits and worktrees", async () => {
    expect((await backend.listBranches(DEMO_REPO_ID)).map((b) => b.name)).toEqual([
      "agent/fix-login",
      "docs/notes",
      "main",
      "origin/main",
    ]);
    const commits = await backend.listCommits(DEMO_REPO_ID, "agent/fix-login");
    expect(commits).toHaveLength(100);
    // Newest first, each commit's first parent right after it (no merge here).
    expect(commits.slice(0, 3).map((c) => c.parents)).toEqual([
      [commits[1].id],
      [commits[2].id],
      [commits[3].id],
    ]);
    expect(await backend.listCommits(DEMO_REPO_ID, "agent/fix-login", { limit: 1 })).toEqual([
      commits[0],
    ]);
    expect(await backend.listCommits(DEMO_REPO_ID, commits[0].id, { skip: 1, limit: 1 })).toEqual([
      commits[1],
    ]);
    // "main" is "Add login" and the generated history.
    const total = DEMO_HISTORY_LENGTH + 1;
    expect(await backend.listCommits(DEMO_REPO_ID, "main", { skip: total })).toEqual([]);
    expect(await backend.listCommits(DEMO_REPO_ID, "main", { skip: total - 1 })).toHaveLength(1);
    expect(
      await backend.listCommits(DEMO_REPO_ID, "main", { skip: MAX_COMMIT_SKIP }),
    ).toEqual([]);
    await expect(
      backend.listCommits(DEMO_REPO_ID, "main", { skip: MAX_COMMIT_SKIP + 1 }),
    ).rejects.toThrow(/skip/);
    const worktrees = await backend.listWorktrees(DEMO_REPO_ID);
    expect(worktrees.map((w) => w.main)).toEqual([true, false]);
  });

  it("has a long history of small, varied commits", async () => {
    const page = await backend.listCommits(DEMO_REPO_ID, "main", { skip: 1_000, limit: 1_000 });
    expect(page).toHaveLength(1_000);
    expect(page.filter((c) => c.parents.length > 1)).toHaveLength(53);
    expect(new Set(page.map((c) => c.id)).size).toBe(1_000);
    expect(new Set(page.map((c) => c.summary)).size).toBeGreaterThan(100);
    // Each commit, compared with its first parent: 1 to 3 files when the
    // parent is the commit before it, more on a topic branch; all kinds seen.
    const kinds = new Set<string>();
    for (const [i, commit] of page.slice(0, 120).entries()) {
      const parent: Side = { kind: "rev", rev: commit.parents[0] };
      const { files } = await backend.changedFiles(DEMO_REPO_ID, parent, { kind: "rev", rev: commit.id });
      expect(files.length, commit.summary).toBeGreaterThanOrEqual(1);
      if (page[i + 1].id === commit.parents[0]) expect(files.length, commit.summary).toBeLessThanOrEqual(3);
      for (const f of files) kinds.add(f.kind);
    }
    expect([...kinds].sort()).toEqual(["added", "deleted", "modified", "renamed"]);
  });

  it("has topic branches for the git graph, listed as --topo-order would", async () => {
    const all = await backend.listCommits(DEMO_REPO_ID, "main", { limit: 1_000 });
    for (let skip = 1_000; skip <= DEMO_HISTORY_LENGTH; skip += 1_000) {
      all.push(...(await backend.listCommits(DEMO_REPO_ID, all[0].id, { skip, limit: 1_000 })));
    }
    expect(all).toHaveLength(DEMO_HISTORY_LENGTH + 1);
    // Every parent comes after its child, and every commit is reachable.
    const at = new Map(all.map((c, i) => [c.id, i]));
    for (const [i, c] of all.entries()) {
      for (const p of c.parents) expect(at.get(p), c.summary).toBeGreaterThan(i);
    }
    // Up to four lanes at once (the long topic beside two short ones), and long lines the graph cuts.
    const layout = new LaneLayout(GRAPH_OPTIONS);
    layout.add(all);
    expect(layout.maxWidth).toBe(4);
    expect(layout.rows.some((r) => r.cuts.length > 0)).toBe(true);
    expect(layout.rows.some((r) => r.resumes)).toBe(true);
    expect(layout.parentsAbove).toBe(0);
  });

  it("adds only the login file in \"Add login\", the app's other files earlier", async () => {
    const [addLogin] = await backend.listCommits(DEMO_REPO_ID, "main", { limit: 1 });
    expect(addLogin.summary).toBe("Add login");
    const parent: Side = { kind: "rev", rev: addLogin.parents[0] };
    const { files } = await backend.changedFiles(DEMO_REPO_ID, parent, main);
    expect(files.map((f) => `${f.kind} ${f.path}`)).toEqual(["added src/login.ts"]);
    // The oldest is a first commit, with a few files.
    const [first] = await backend.listCommits(DEMO_REPO_ID, "main", { skip: DEMO_HISTORY_LENGTH });
    expect(first.parents).toEqual([]);
    const added = await backend.changedFiles(DEMO_REPO_ID, { kind: "empty" }, { kind: "rev", rev: first.id });
    expect(added.files.map((f) => f.path)).toEqual([
      "CHANGELOG.md",
      "package.json",
      "README.md",
      ...Array.from({ length: 8 }, (_, k) => `src/parts/part-${k}.ts`),
    ]);
  });

  it("compares a first commit with the empty side: every file added", async () => {
    const { files } = await backend.changedFiles(DEMO_REPO_ID, { kind: "empty" }, main);
    expect(files.length).toBeGreaterThan(0);
    expect(files.every((f) => f.kind === "added")).toBe(true);
    const back = await backend.changedFiles(DEMO_REPO_ID, main, { kind: "empty" });
    expect(back.files.every((f) => f.kind === "deleted")).toBe(true);
    expect(back.files).toHaveLength(files.length);
  });

  it("compares two branches, with a rename, a copy, a deletion and a type change", async () => {
    const { files } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    expect(
      files.map((f) => `${f.kind} ${f.oldPath ? `${f.oldPath} -> ` : ""}${f.path}`),
    ).toEqual([
      "typeChanged docs/latest.md",
      "deleted src/legacy.ts",
      "modified src/login.ts",
      "renamed src/utils.ts -> src/math.ts",
      "copied tools/stats.py -> tools/stats_v2.py",
    ]);
  });

  it("names ignored files of worktree sides only when asked", async () => {
    const worktrees = await backend.listWorktrees(DEMO_REPO_ID);
    const agent: Side = { kind: "worktree", path: worktrees[1].path };
    const asked = await backend.changedFiles(DEMO_REPO_ID, main, agent, { showIgnored: true });
    expect(asked.ignored).toEqual({
      a: [],
      b: [".env.local", "dist/", "node_modules/", "src/debug.log"],
    });
    expect(asked.ignoredCutShort).toEqual({ a: null, b: null });
    const both: Side = { kind: "worktree", path: worktrees[0].path };
    const two = await backend.changedFiles(DEMO_REPO_ID, both, agent, { showIgnored: true });
    expect(two.ignored.a).toEqual(["dist/", "node_modules/"]);
    for (const options of [undefined, { showIgnored: false }]) {
      const { ignored } = await backend.changedFiles(DEMO_REPO_ID, main, agent, options);
      expect(ignored).toEqual({ a: [], b: [] });
    }
  });

  it("shows every change kind between main and the agent's worktree", async () => {
    const worktrees = await backend.listWorktrees(DEMO_REPO_ID);
    const agent: Side = { kind: "worktree", path: worktrees[1].path };
    const { files } = await backend.changedFiles(DEMO_REPO_ID, main, agent);
    expect(new Set(files.map((f) => f.kind))).toEqual(
      new Set(["added", "modified", "deleted", "renamed", "copied", "typeChanged"]),
    );
  });

  it("shows a symlink's target as its content", async () => {
    const { comparison, files } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    const link = files.find((f) => f.kind === "typeChanged")!;
    const contents = await backend.fileContents(comparison, link.id);
    expect(contents.new).toEqual({ kind: "text", text: "v2.md" });
  });

  it("counts the lines each changed file adds and removes", async () => {
    const worktrees = await backend.listWorktrees(DEMO_REPO_ID);
    const agent: Side = { kind: "worktree", path: worktrees[1].path };
    const { comparison, files } = await backend.changedFiles(DEMO_REPO_ID, main, agent);
    const ids = files.map((f) => f.id);
    const counts = await backend.lineCounts(comparison, ids);
    expect(counts).toHaveLength(ids.length);
    const added = files.findIndex((f) => f.kind === "added");
    expect(counts[added]).toEqual(expect.objectContaining({ removed: 0 }));
    expect(counts[added]!.added).toBeGreaterThan(0);
    await expect(backend.lineCounts(comparison, [id("nope.txt")])).rejects.toThrow(
      "not a changed file",
    );
    await expect(backend.lineCounts(comparison, Array(51).fill(ids[0]))).rejects.toThrow("at most 50");
  });

  it("compares a branch with a worktree, uncommitted files included", async () => {
    const worktrees = await backend.listWorktrees(DEMO_REPO_ID);
    const agent: Side = { kind: "worktree", path: worktrees[1].path };
    const { files } = await backend.changedFiles(DEMO_REPO_ID, agentBranch, agent);
    expect(files).toContainEqual({ kind: "modified", id: "logo.png", path: "logo.png", oldPath: null });
    expect(files).toContainEqual({
      kind: "added",
      id: "src/login.test.ts",
      path: "src/login.test.ts",
      oldPath: null,
    });
    // One edited sample per coloured language, and a large file (T120).
    expect(files.map((f) => `${f.kind} ${f.path}`)).toEqual([
      "modified logo.png",
      "modified package.json",
      "modified README.md",
      "modified src-tauri/src/main.rs",
      "modified src/app.css",
      "added src/login.test.ts",
      "modified src/routes.ts",
      "modified tools/stats.py",
    ]);
  });

  it("has a large file over the syntax colour limit on both sides", async () => {
    const worktrees = await backend.listWorktrees(DEMO_REPO_ID);
    const agent: Side = { kind: "worktree", path: worktrees[1].path };
    const { comparison } = await backend.changedFiles(DEMO_REPO_ID, main, agent);
    const { old, new: next } = await backend.fileContents(comparison, id("src/routes.ts"));
    for (const side of [old, next]) {
      expect(side.kind).toBe("text");
      if (side.kind === "text") expect(side.text.length).toBeGreaterThan(SYNTAX_SIZE_LIMIT);
    }
  });

  it("returns old and new file contents from the comparison", async () => {
    const { comparison, files } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    const rename = files.find((f) => f.kind === "renamed")!;
    const renamed = await backend.fileContents(comparison, rename.id);
    expect(renamed.old).toEqual(renamed.new);
    expect(renamed.new.kind).toBe("text");

    const back = await backend.changedFiles(DEMO_REPO_ID, agentBranch, main);
    const reverse = back.files.find((f) => f.kind === "renamed")!;
    expect(reverse).toEqual({
      kind: "renamed",
      id: "src/math.ts\u0000src/utils.ts",
      path: "src/utils.ts",
      oldPath: "src/math.ts",
    });
    // A rename and an added file at the same path are two files.
    expect(reverse.id).not.toBe(id("src/utils.ts"));
    const undone = await backend.fileContents(back.comparison, reverse.id);
    expect(undone).toEqual(renamed);

    // `src/login.test.ts` exists only in the agent's worktree.
    const worktrees = await backend.listWorktrees(DEMO_REPO_ID);
    const agent: Side = { kind: "worktree", path: worktrees[1].path };
    const gone = await backend.changedFiles(DEMO_REPO_ID, agent, agentBranch);
    expect(gone.files).toContainEqual({
      kind: "deleted",
      id: "src/login.test.ts",
      path: "src/login.test.ts",
      oldPath: null,
    });
    const deleted = await backend.fileContents(gone.comparison, id("src/login.test.ts"));
    expect(deleted.old.kind).toBe("text");
    expect(deleted.new).toEqual({ kind: "missing" });
  });

  it("can't be tricked into reading another file by changing the returned list", async () => {
    const { comparison, files } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    files[0].path = "README.md";
    files[0].id = id("README.md");
    await expect(backend.fileContents(comparison, id("README.md"))).rejects.toThrow(
      /not a changed file/,
    );
  });

  it("reads only files the comparison listed, like the real backend", async () => {
    const { comparison } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    // `src/math.ts` is listed only as the new path of a rename.
    for (const file of ["README.md", "src/math.ts", "toString", "src/utils.ts\u0000src/login.ts"]) {
      await expect(backend.fileContents(comparison, id(file))).rejects.toThrow(
        /not a changed file/,
      );
    }
  });

  it("lists B's folders with their unchanged files only, like the real backend", async () => {
    const { comparison, files } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    const changed = new Set(files.filter((f) => f.kind !== "deleted").map((f) => f.path));
    const [top, src, nope] = await backend.folderEntries(comparison, [
      "" as FolderId,
      "src" as FolderId,
      "nope" as FolderId,
    ]);
    expect(top.folder).toBe("");
    expect(top.entries.filter((e) => e.kind === "folder").map((e) => e.path)).toContain("src");
    expect(src.entries.length).toBeGreaterThan(0);
    for (const entry of [...top.entries, ...src.entries]) {
      if (entry.kind !== "folder") expect(changed.has(entry.path), entry.path).toBe(false);
      expect(entry.id).toBe(entry.path);
    }
    expect(nope).toEqual({ folder: "nope", entries: [], cutShort: false, missing: true, later: false });
    const unchangedFile = src.entries.find((e) => e.kind === "file");
    expect(unchangedFile).toBeDefined();
    const content = await backend.unchangedFile(comparison, unchangedFile!.id as FileId);
    expect(content.kind).toBe("text");
  });

  it("reads only B's unchanged files", async () => {
    const { comparison, files } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    const changedB = files.find((f) => f.kind !== "deleted")!;
    for (const file of [changedB.path, "src", "nope.txt", "toString", ""]) {
      await expect(backend.unchangedFile(comparison, id(file))).rejects.toThrow(
        /not an unchanged file/,
      );
    }
    await expect(backend.unchangedFile("comparison-999" as ComparisonId, id("README.md"))).rejects.toThrow(
      /out of date/,
    );
  });

  it("keeps only the latest comparisons, and rejects ids it never issued", async () => {
    const { comparison: oldest } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    for (let i = 0; i < 4; i++) await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    for (const id of [oldest, "comparison-999" as ComparisonId, "" as ComparisonId]) {
      await expect(backend.fileContents(id, "src/login.ts" as FileId)).rejects.toThrow(
        /out of date/,
      );
    }
  });

  it("says whether a comparison is still kept", async () => {
    const { comparison: oldest } = await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    expect(await backend.comparisonKept(oldest)).toBe(true);
    for (let i = 0; i < 4; i++) await backend.changedFiles(DEMO_REPO_ID, main, agentBranch);
    expect(await backend.comparisonKept(oldest)).toBe(false);
  });

  it("picks the agent's worktree and returns an id, not just a path", async () => {
    const picked = await backend.pickRepo();
    expect(picked).toEqual({ id: AGENT_REPO_ID, path: AGENT_WORKTREE });
    const worktrees = await backend.listWorktrees(AGENT_REPO_ID);
    expect(worktrees.find((w) => w.opened)?.path).toBe(AGENT_WORKTREE);
  });

  it("starts the story on a file the agent changed", async () => {
    const picked = await backend.pickRepo();
    const agent: Side = { kind: "worktree", path: AGENT_WORKTREE };
    const { files } = await backend.changedFiles(picked!.id, main, agent);
    expect(files.map((f) => f.id)).toContain(DEMO_START_FILE);
  });

  it("has its Ask why examples on lines the agent changed, in the agent's worktree", async () => {
    const picked = await backend.pickRepo();
    const agent: Side = { kind: "worktree", path: AGENT_WORKTREE };
    const { comparison, files } = await backend.changedFiles(picked!.id, main, agent);
    expect(DEMO_ASK_EXAMPLES.map((example) => example.path)).toContain(DEMO_START_FILE);
    for (const example of DEMO_ASK_EXAMPLES) {
      const file = files.find((f) => f.path === example.path);
      expect(file, example.path).toBeDefined();
      const contents = await backend.fileContents(comparison, file!.id);
      const side = example.side === "a" ? contents.old : contents.new;
      expect(side.kind).toBe("text");
      const doc = Text.of(side.kind === "text" ? side.text.split("\n") : []);
      const found = findLines(doc, example.lines);
      expect(found, example.path).not.toBeNull();
      // On changed lines: not in the other side, so the merge view never folds them away.
      const other = example.side === "a" ? contents.new : contents.old;
      // A side without the file is shown as one empty line.
      const otherText = other.kind === "text" ? other.text.split("\n") : [""];
      for (const line of example.lines) expect(otherText).not.toContain(line);
      if (example.otherLines) {
        expect(findLines(Text.of(otherText), example.otherLines), example.path).not.toBeNull();
      }
      expect(example.answer.split(/\s+/).length).toBeLessThanOrEqual(90);
      // B is a worktree: the desktop app sends no commit message for it.
      expect(example.answer).not.toMatch(/commit message/i);
    }
  });

  it("ties the login example to the change it describes, not to another side A", async () => {
    const picked = await backend.pickRepo();
    const notes: Side = { kind: "rev", rev: "docs/notes" };
    const agent: Side = { kind: "worktree", path: AGENT_WORKTREE };
    const { comparison, files } = await backend.changedFiles(picked!.id, notes, agent);
    const login = files.find((f) => f.path === DEMO_START_FILE);
    expect(login).toBeDefined();
    const contents = await backend.fileContents(comparison, login!.id);
    const example = DEMO_ASK_EXAMPLES.find((e) => e.path === DEMO_START_FILE)!;
    // A side without the file is shown as one empty line.
    const a = contents.old.kind === "text" ? contents.old.text.split("\n") : [""];
    const b = contents.new.kind === "text" ? contents.new.text.split("\n") : [""];
    // B still has the lines, but A doesn't have the old code the answer explains.
    expect(findLines(Text.of(b), example.lines)).not.toBeNull();
    expect(findLines(Text.of(a), example.otherLines!)).toBeNull();
  });

  it("rejects repository ids it never issued, and paths", async () => {
    for (const forged of ["repo-9", "", "/demo/notes-app", "toString"] as RepoId[]) {
      await expect(backend.listBranches(forged)).rejects.toThrow(/unknown repository/);
      await expect(backend.listWorktrees(forged)).rejects.toThrow(/unknown repository/);
      await expect(backend.listCommits(forged, "main")).rejects.toThrow(/unknown repository/);
      await expect(backend.changedFiles(forged, main, main)).rejects.toThrow(
        /unknown repository/,
      );
    }
  });

  it("rejects unknown sides like the real backend", async () => {
    await expect(
      backend.changedFiles(DEMO_REPO_ID, main, { kind: "rev", rev: "nope" }),
    ).rejects.toThrow(/unknown revision/);
    for (const rev of ["", "-p", "1f3"]) {
      await expect(backend.changedFiles(DEMO_REPO_ID, main, { kind: "rev", rev })).rejects.toThrow();
    }
  });

  it("accepts full refs and commit prefixes, and never reads inherited properties", async () => {
    const byRef: Side = { kind: "rev", rev: "refs/heads/main" };
    expect((await backend.changedFiles(DEMO_REPO_ID, main, byRef)).files).toEqual([]);
    const byPrefix: Side = { kind: "rev", rev: "1f3a" };
    expect((await backend.changedFiles(DEMO_REPO_ID, main, byPrefix)).files).toEqual([]);
  });
});

describe("demo backend: askWhy", () => {
  afterEach(() => vi.useRealTimers());

  const main: Side = { kind: "rev", rev: "refs/heads/main" };
  const agent: Side = { kind: "worktree", path: AGENT_WORKTREE };
  const routes = id("src/routes.ts");

  it("answers after a moment with what the desktop app would send", async () => {
    vi.useFakeTimers();
    const backend = createBackend("demo");
    const { comparison } = await backend.changedFiles(DEMO_REPO_ID, main, agent);
    const asked = backend.askWhy(comparison, routes, { side: "b", firstLine: 1, lastLine: 2 }, "Why?", 1, "claude");
    await vi.advanceTimersByTimeAsync(DEMO_ANSWER_MS);
    const answer = await asked;
    expect(answer.cutShort).toBe(false);
    expect(answer.text).toContain("It gets your question, lines 1 to 2 of src/routes.ts in side B, the file's path and diff");
    expect(answer.text).toContain("no agent was asked");
    expect(answer.text).toContain("your own Claude Code answers here");
  });

  it("offers both agents, and names the one chosen in its answer", async () => {
    vi.useFakeTimers();
    const backend = createBackend("demo");
    expect(await backend.askAgents()).toEqual({
      available: ["claude", "codex"],
      chosen: "claude",
      refused: [],
    });
    await backend.chooseAskAgent("codex");
    expect((await backend.askAgents()).chosen).toBe("codex");
    const { comparison } = await backend.changedFiles(DEMO_REPO_ID, main, agent);
    const lines = { side: "b" as const, firstLine: 1, lastLine: 1 };
    const asked = backend.askWhy(comparison, routes, lines, "Why?", 1, "codex");
    await vi.advanceTimersByTimeAsync(DEMO_ANSWER_MS);
    expect((await asked).text).toContain("your own Codex answers here");
  });

  it("refuses what the desktop app refuses", async () => {
    const backend = createBackend("demo");
    const { comparison } = await backend.changedFiles(DEMO_REPO_ID, main, agent);
    const b = (firstLine: number, lastLine: number) => ({ side: "b" as const, firstLine, lastLine });
    await expect(backend.askWhy(comparison, id("nope.txt"), b(1, 1), "Why?", 1, "claude")).rejects.toThrow(
      "not a changed file",
    );
    await expect(backend.askWhy(comparison, routes, b(1, 1), "  ", 1, "claude")).rejects.toThrow("type a question");
    await expect(backend.askWhy(comparison, routes, b(1, 1), "é".repeat(2001), 1, "claude")).rejects.toThrow(
      "longer than 2000",
    );
    for (const [first, last] of [
      [0, 1],
      [2, 1],
      [1, 100_000],
    ]) {
      await expect(backend.askWhy(comparison, routes, b(first, last), "Why?", 1, "claude")).rejects.toThrow(
        "are not in this side",
      );
    }
    await expect(
      backend.askWhy("comparison-999" as ComparisonId, routes, b(1, 1), "Why?", 1, "claude"),
    ).rejects.toThrow("out of date");
  });

  it("stops the ask it is told to, and a new ask stops the one before", async () => {
    vi.useFakeTimers();
    const backend = createBackend("demo");
    const { comparison } = await backend.changedFiles(DEMO_REPO_ID, main, agent);
    const lines = { side: "b" as const, firstLine: 1, lastLine: 1 };

    const first = backend.askWhy(comparison, routes, lines, "Why?", 1, "claude");
    const stopped = expect(first).rejects.toThrow("stopped");
    // A stop for another ask does nothing.
    await backend.stopAsk(2);
    await backend.stopAsk(1);
    await stopped;

    const second = backend.askWhy(comparison, routes, lines, "Why?", 2, "claude");
    const replaced = expect(second).rejects.toThrow("stopped");
    const third = backend.askWhy(comparison, routes, lines, "Why?", 3, "claude");
    await replaced;
    await vi.advanceTimersByTimeAsync(DEMO_ANSWER_MS);
    expect((await third).text).toContain("line 1 of src/routes.ts");
  });
});

describe("the demo's pull requests", () => {
  const backend = createBackend("demo");
  const listed = async (which: PullsWhich = "open") => {
    const answer = await backend.pullRequests(AGENT_REPO_ID, which);
    if (answer.kind !== "listed") throw new Error("not listed");
    return answer;
  };

  it("finds a new commit on a refresh, and still opens the ones listed before", async () => {
    const fresh = createBackend("demo");
    const commitsOf = async () => {
      const answer = await fresh.pullRequests(AGENT_REPO_ID, "open");
      if (answer.kind !== "listed") throw new Error("not listed");
      const listed = answer.pulls.find((p) => p.number === 41)!;
      const opened = await fresh.pullCommits(AGENT_REPO_ID, answer.github, listed);
      expect(opened.head).toBe(listed.ends.head);
      return opened;
    };
    const [before, after] = [await commitsOf(), await commitsOf()];
    expect(after.commits.slice(0, -1)).toEqual(before.commits);
    expect(after.pull).not.toBe(before.pull);
    await expect(fresh.pullFiles(AGENT_REPO_ID, before.pull, null)).resolves.toBeDefined();
  });

  it("says what an ask sends: the pull request's text for the whole, a commit's message for one", async () => {
    const { github, pulls } = await listed();
    const { pull, commits } = await backend.pullCommits(AGENT_REPO_ID, github, pulls.find((p) => p.number === 42)!);
    const answer = async (commit: string | null) => {
      const { comparison, files } = await backend.pullFiles(AGENT_REPO_ID, pull, commit);
      const lines = { side: "b" as const, firstLine: 1, lastLine: 1 };
      return (await backend.askWhy(comparison, files[0].id, lines, "Why?", 1, "claude")).text;
    };
    expect(await answer(null)).toContain("and the pull request's title and description, and answers");
    expect(await answer(commits[0].id)).toContain("when side B is a commit, its message, and answers");
  });

  it("opens one, whole and by commit", async () => {
    await listed();
    const { github, pulls } = await listed();
    const long = pulls.find((p) => p.number === 41)!;
    const opened = await backend.pullCommits(AGENT_REPO_ID, github, long);
    // Only as listed.
    for (const other of [
      { ends: { ...long.ends, head: "0".repeat(40) } },
      { ends: { ...long.ends, base: "0".repeat(40) } },
      { version: 1 },
    ]) {
      const unlisted = { ...long, ...other };
      await expect(backend.pullCommits(AGENT_REPO_ID, github, unlisted)).rejects.toThrow("press Refresh");
    }
    expect(opened.head).toBe(long.ends.head);
    expect(opened.commits).toHaveLength(5);
    // Each one follows the one before it, from where the branch split off.
    expect(opened.commits.map((c) => c.parents[0])).toEqual([
      opened.splitOff,
      ...opened.commits.slice(0, -1).map((c) => c.id),
    ]);
    const whole = await backend.pullFiles(AGENT_REPO_ID, opened.pull, null);
    const one = await backend.pullFiles(AGENT_REPO_ID, opened.pull, opened.commits[0].id);
    expect(one.files.length).toBeGreaterThan(0);
    expect(one.files.length).toBeLessThan(whole.files.length);
    const contents = await backend.fileContents(whole.comparison, whole.files[0].id);
    expect(contents.old).not.toEqual(contents.new);
    await expect(backend.pullFiles(AGENT_REPO_ID, opened.pull, "0".repeat(40))).rejects.toThrow("not a commit");
  });

  it("has closed ones too, which open like the others", async () => {
    expect((await listed()).pulls.every((p) => p.state === "open")).toBe(true);
    const { github, pulls } = await listed("closed");
    expect(pulls.map((p) => p.state)).toEqual(["merged", "closed"]);
    for (const listed of pulls) {
      const { pull, commits } = await backend.pullCommits(AGENT_REPO_ID, github, listed);
      for (const c of commits) {
        expect((await backend.pullFiles(AGENT_REPO_ID, pull, c.id)).files.length).toBeGreaterThan(0);
      }
    }
  });

  // The online demo shows them: none may look broken.
  it("opens every open one, the draft too", async () => {
    const { github, pulls } = await listed();
    expect(pulls.map((p) => p.draft)).toEqual([false, false, true]);
    for (const open of pulls) {
      const { pull } = await backend.pullCommits(AGENT_REPO_ID, github, open);
      expect((await backend.pullFiles(AGENT_REPO_ID, pull, null)).files.length).toBeGreaterThan(0);
    }
  });

  it("keeps the Files tab's comparison while going through the commits", async () => {
    const side = (rev: string): Side => ({ kind: "rev", rev });
    const inFiles = await backend.changedFiles(AGENT_REPO_ID, side("main"), side("agent/fix-login"));
    const { github, pulls } = await listed();
    const { pull, commits } = await backend.pullCommits(AGENT_REPO_ID, github, pulls.find((p) => p.number === 41)!);
    for (const c of commits) await backend.pullFiles(AGENT_REPO_ID, pull, c.id);
    await expect(backend.fileContents(inFiles.comparison, inFiles.files[0].id)).resolves.toBeDefined();
  });
});
