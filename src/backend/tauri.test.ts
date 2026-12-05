import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RepoId, Side } from "./types";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { createTauriBackend } from "./tauri";

const repo = "repo-1" as RepoId;
const a: Side = { kind: "rev", rev: "main" };
const b: Side = { kind: "worktree", path: "/wt" };

describe("tauri backend: changedFiles", () => {
  beforeEach(() => invoke.mockReset());

  it("asks for no ignored names unless the caller does", async () => {
    const backend = createTauriBackend();
    await backend.changedFiles(repo, a, b);
    await backend.changedFiles(repo, a, b, {});
    await backend.changedFiles(repo, a, b, { showIgnored: false });
    for (const call of invoke.mock.calls) {
      expect(call).toEqual(["changed_files", { repo, a, b, showIgnored: false }]);
    }
    expect(invoke).toHaveBeenCalledTimes(3);
  });

  it("asks for them when the caller turns the option on", async () => {
    await createTauriBackend().changedFiles(repo, a, b, { showIgnored: true });
    expect(invoke).toHaveBeenCalledWith("changed_files", { repo, a, b, showIgnored: true });
  });
});
