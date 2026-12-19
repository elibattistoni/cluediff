import { expect, it, vi } from "vitest";
import { initialRow, reviewDetails } from "./WorktreePicker";
import { AGENT_REPO_ID, AGENT_WORKTREE, createDemoBackend, DEMO_REPO_ID } from "./backend/demo";
import { reviewStart } from "./compare";

it("starts from the opened folder on either branch and reuses the destination tab", async () => {
  const backend = createDemoBackend();
  const rows = await backend.listWorktrees(AGENT_REPO_ID);
  expect(initialRow(rows)).toBe(1);
  const main = await backend.reviewWorktree(AGENT_REPO_ID, rows[0].path);
  expect(main.id).toBe(DEMO_REPO_ID);
  expect(initialRow(await backend.listWorktrees(main.id))).toBe(0);
  expect(await backend.reviewWorktree(main.id, AGENT_WORKTREE)).toEqual(await backend.pickRepo());
  await expect(backend.reviewWorktree(main.id, "/missing")).rejects.toThrow("no longer available");
});

it("counts from each starting point without evicting an existing comparison", async () => {
  const backend = createDemoBackend();
  const repo = AGENT_REPO_ID;
  const rows = await backend.listWorktrees(repo);
  const kept = await backend.changedFiles(repo, { kind: "rev", rev: "main" }, {
    kind: "worktree", path: AGENT_WORKTREE,
  });
  const report = vi.fn();
  await reviewDetails(backend, repo, [...rows, ...rows], () => false, report);
  expect(report).toHaveBeenCalledWith(rows[0].path, {
    base: expect.stringMatching(/^[0-9a-f]{7} · Latest commit on main$/), count: "0 changed files",
  });
  expect(report).toHaveBeenCalledWith(rows[1].path, {
    base: expect.stringMatching(/^[0-9a-f]{7} · Branching point from main$/), count: "13 changed files",
  });
  await expect(backend.fileContents(kept.comparison, kept.files[0].id)).resolves.toBeDefined();
});

it("does not start a comparison if the picker closes during a base lookup", async () => {
  const backend = createDemoBackend();
  const rows = await backend.listWorktrees(DEMO_REPO_ID);
  const count = vi.spyOn(backend, "changeCount");
  let closed = false;
  const pending = reviewDetails(backend, DEMO_REPO_ID, rows, () => closed, vi.fn());
  closed = true;
  await pending;
  expect(count).not.toHaveBeenCalled();
});

it("keeps the rest of the list usable if one preview fails", async () => {
  const backend = createDemoBackend();
  const rows = await backend.listWorktrees(DEMO_REPO_ID);
  vi.spyOn(backend, "changeCount").mockRejectedValueOnce(new Error("gone"));
  const report = vi.fn();
  await reviewDetails(backend, DEMO_REPO_ID, rows, () => false, report);
  expect(report).toHaveBeenCalledWith(rows[0].path, {
    base: expect.stringMatching(/^[0-9a-f]{7} · Latest commit on main$/), count: "Count unavailable",
  });
  expect(report).toHaveBeenLastCalledWith(rows[1].path, {
    base: expect.stringMatching(/^[0-9a-f]{7} · Branching point from main$/), count: "13 changed files",
  });
});

it("looks up a detached commit by id and skips the lookup for an empty worktree", async () => {
  const backend = createDemoBackend();
  const [main] = await backend.listWorktrees(DEMO_REPO_ID);
  const base = vi.spyOn(backend, "branchBase");
  await reviewStart(backend, DEMO_REPO_ID, { ...main, branch: null });
  expect(base).toHaveBeenCalledWith(DEMO_REPO_ID, main.head);
  const empty = await reviewStart(backend, DEMO_REPO_ID, { ...main, head: null });
  expect(empty?.side.kind).toBe("empty");
  expect(base).toHaveBeenCalledTimes(1);
});
