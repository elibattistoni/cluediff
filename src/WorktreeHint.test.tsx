import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import type { Worktree } from "./backend";
import { AGENT_REPO_ID, createDemoBackend } from "./backend/demo";
import { WorktreeHint, hintText, otherWorktrees } from "./WorktreeHint";

const wt = (path: string, main: boolean, opened: boolean): Worktree => ({
  path, head: "abc1234", branch: main ? "main" : path, main, opened,
});

it("counts the other worktrees only when the open landed on the main one", () => {
  expect(otherWorktrees([wt("/r", true, true), wt("/r-a", false, false), wt("/r-b", false, false)])).toBe(2);
  expect(otherWorktrees([wt("/r", true, false), wt("/r-a", false, true)])).toBe(0);
  expect(otherWorktrees([wt("/r", true, true)])).toBe(0);
  expect(otherWorktrees([])).toBe(0);
});

it("says 1 worktree and 2 worktrees", () => {
  expect(hintText(1)).toBe("1 other worktree");
  expect(hintText(2)).toBe("2 other worktrees");
});

it("names the picker and its shortcut, and can be dismissed", () => {
  const markup = renderToStaticMarkup(
    <WorktreeHint others={2} shortcut="⌘⇧O" onReview={() => {}} onDismiss={() => {}} />,
  );
  expect(markup).toContain("2 other worktrees");
  expect(markup).toContain("Review a worktree…");
  expect(markup).toContain("(⌘⇧O)");
  expect(markup).toContain('aria-label="Dismiss"');
});

it("shows in the demo when its main folder is opened, not its agent worktree", async () => {
  const backend = createDemoBackend();
  const rows = await backend.listWorktrees(AGENT_REPO_ID);
  expect(rows.find((w) => w.opened)?.main).toBe(false);
  expect(otherWorktrees(rows)).toBe(0);
  const main = await backend.reviewWorktree(AGENT_REPO_ID, rows[0].path);
  expect(otherWorktrees(await backend.listWorktrees(main.id))).toBe(1);
});

it("leaves out the shortcut where the key isn't handled", () => {
  const markup = renderToStaticMarkup(<WorktreeHint others={1} onReview={() => {}} onDismiss={() => {}} />);
  expect(markup).toContain("1 other worktree");
  expect(markup).toContain("Review a worktree…");
  expect(markup).not.toContain("(");
});

it("follows the refreshed list: nothing once the last other worktree is gone", () => {
  const before = [wt("/r", true, true), wt("/r-a", false, false)];
  expect(otherWorktrees(before)).toBe(1);
  expect(otherWorktrees(before.slice(0, 1))).toBe(0);
});
