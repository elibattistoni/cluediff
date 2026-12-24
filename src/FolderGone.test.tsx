import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { Backend, RepoId } from "./backend";
import { FolderGone, readOrGone, staysGone } from "./FolderGone";
import { Gate } from "./gate";
import type { AsyncState } from "./useAsync";

const repo = "repo-1" as RepoId;
const backend = (folderGone: () => Promise<boolean>) => ({ folderGone }) as unknown as Backend;
const failed = () => Promise.reject(new Error("No such file or directory (os error 2)"));

/** The state the page holds after `read` fails. */
const after = async (read: Promise<unknown>): Promise<AsyncState<unknown>> =>
  read.then(
    (data) => ({ status: "ok", data }),
    (error: Error) => ({ status: "error", error: error.message }),
  );

describe("a tab whose folder is gone", () => {
  it("is told apart from another failed read", async () => {
    const gone = await after(readOrGone(backend(async () => true), repo, failed));
    expect(staysGone(false, gone)).toBe(true);
    const unreadable = await after(readOrGone(backend(async () => false), repo, failed));
    expect(unreadable).toEqual({ status: "error", error: "No such file or directory (os error 2)" });
    expect(staysGone(true, unreadable)).toBe(false);
  });

  it("keeps the read's error when the question fails too", async () => {
    const answer = readOrGone(backend(() => Promise.reject("no")), repo, failed);
    await expect(answer).rejects.toThrow("os error 2");
  });

  it("asks nothing when the read works", async () => {
    const asked = vi.fn(async () => true);
    await expect(readOrGone(backend(asked), repo, async () => 1)).resolves.toBe(1);
    expect(asked).not.toHaveBeenCalled();
  });

  it("asks only once a hidden tab is shown", async () => {
    const gate = new Gate();
    gate.set(false);
    const asked = vi.fn(async () => true);
    const answer = readOrGone(backend(asked), repo, failed, gate);
    const outcome = expect(answer).rejects.toThrow("folder-gone");
    await new Promise((resolve) => setTimeout(resolve));
    expect(asked).not.toHaveBeenCalled();
    gate.set(true);
    await outcome;
    expect(asked).toHaveBeenCalledTimes(1);
  });

  it("stays gone while it tries again, until the repository reads", () => {
    expect(staysGone(true, { status: "loading" })).toBe(true);
    expect(staysGone(false, { status: "loading" })).toBe(false);
    expect(staysGone(true, { status: "ok", data: null })).toBe(false);
  });

  it("says so once, with the path, and offers to close or try again", () => {
    const markup = renderToStaticMarkup(
      <FolderGone path="/work/gone" onClose={() => {}} onRetry={() => {}} />,
    );
    expect(markup).toContain("This folder is gone: <code>/work/gone</code>");
    expect(markup).toContain("Close tab");
    expect(markup).toContain("Try again");
  });
});
