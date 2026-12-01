import { describe, expect, it } from "vitest";
import { DEMO_REPO } from "./demo";
import { createBackend, selectBackendKind, type Side } from "./index";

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
    expect(await backend.gitVersion()).toMatch(/^git version /);
  });

  it("lists branches, commits and worktrees", async () => {
    expect((await backend.listBranches(DEMO_REPO)).map((b) => b.name)).toEqual([
      "agent/fix-login",
      "main",
    ]);
    expect(await backend.listCommits(DEMO_REPO, "agent/fix-login")).toHaveLength(2);
    expect(await backend.listCommits(DEMO_REPO, "agent/fix-login", 1)).toHaveLength(1);
    const worktrees = await backend.listWorktrees(DEMO_REPO);
    expect(worktrees.map((w) => w.main)).toEqual([true, false]);
  });

  it("compares two branches, with a rename", async () => {
    const files = await backend.changedFiles(DEMO_REPO, main, agentBranch);
    expect(
      files.map((f) => `${f.kind} ${f.oldPath ? `${f.oldPath} -> ` : ""}${f.path}`),
    ).toEqual(["modified src/login.ts", "renamed src/utils.ts -> src/math.ts"]);
  });

  it("compares a branch with a worktree, uncommitted files included", async () => {
    const worktrees = await backend.listWorktrees(DEMO_REPO);
    const agent: Side = { kind: "worktree", path: worktrees[1].path };
    const files = await backend.changedFiles(DEMO_REPO, agentBranch, agent);
    expect(files).toEqual([
      { kind: "modified", path: "logo.png", oldPath: null, binary: true },
      { kind: "added", path: "src/login.test.ts", oldPath: null, binary: false },
    ]);
  });

  it("returns old and new file contents", async () => {
    const renamed = await backend.fileContents(
      DEMO_REPO,
      main,
      agentBranch,
      "src/math.ts",
      "src/utils.ts",
    );
    expect(renamed.old).toEqual(renamed.new);
    expect(renamed.new.kind).toBe("text");

    const deleted = await backend.fileContents(DEMO_REPO, main, agentBranch, "src/utils.ts");
    expect(deleted.new).toEqual({ kind: "missing" });
  });

  it("rejects unknown sides like the real backend", async () => {
    await expect(
      backend.changedFiles(DEMO_REPO, main, { kind: "rev", rev: "nope" }),
    ).rejects.toThrow(/unknown revision/);
    for (const rev of ["", "-p", "1f3"]) {
      await expect(backend.changedFiles(DEMO_REPO, main, { kind: "rev", rev })).rejects.toThrow();
    }
  });

  it("accepts full refs and commit prefixes, and never reads inherited properties", async () => {
    const byRef: Side = { kind: "rev", rev: "refs/heads/main" };
    expect(await backend.changedFiles(DEMO_REPO, main, byRef)).toEqual([]);
    const byPrefix: Side = { kind: "rev", rev: "1f3a" };
    expect(await backend.changedFiles(DEMO_REPO, main, byPrefix)).toEqual([]);
    const c = await backend.fileContents(DEMO_REPO, main, main, "toString");
    expect(c).toEqual({ old: { kind: "missing" }, new: { kind: "missing" } });
  });
});
