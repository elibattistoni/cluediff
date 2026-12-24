import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { Backend, FolderState, RepoId } from "./backend";
import { FolderGone, folderProblem, readOrGone } from "./FolderGone";
import { Gate } from "./gate";
import type { AsyncState } from "./useAsync";

const repo = "repo-1" as RepoId;
const backend = (folderState: () => Promise<FolderState>) => ({ folderState }) as unknown as Backend;
const failed = () => Promise.reject(new Error("No such file or directory (os error 2)"));

/** The state the page holds after `read` fails. */
const after = async (read: Promise<unknown>): Promise<AsyncState<unknown>> =>
  read.then(
    (data) => ({ status: "ok", data }),
    (error: Error) => ({ status: "error", error: error.message }),
  );

describe("a tab whose folder is gone", () => {
  it("is told apart from another failed read", async () => {
    for (const problem of ["gone", "elsewhere"] as const) {
      const read = await after(readOrGone(backend(async () => problem), repo, failed));
      expect(folderProblem(null, read)).toBe(problem);
    }
    const unreadable = await after(readOrGone(backend(async () => "here"), repo, failed));
    expect(unreadable).toEqual({ status: "error", error: "No such file or directory (os error 2)" });
    expect(folderProblem("gone", unreadable)).toBeNull();
  });

  it("keeps the read's error when the question fails too", async () => {
    const answer = readOrGone(backend(() => Promise.reject("no")), repo, failed);
    await expect(answer).rejects.toThrow("os error 2");
  });

  it("asks nothing when the read works", async () => {
    const asked = vi.fn(async () => "gone" as const);
    await expect(readOrGone(backend(asked), repo, async () => 1)).resolves.toBe(1);
    expect(asked).not.toHaveBeenCalled();
  });

  it("asks only once a hidden tab is shown", async () => {
    const gate = new Gate();
    gate.set(false);
    const asked = vi.fn(async () => "gone" as const);
    const answer = readOrGone(backend(asked), repo, failed, gate);
    const outcome = expect(answer).rejects.toThrow("folder-gone");
    await new Promise((resolve) => setTimeout(resolve));
    expect(asked).not.toHaveBeenCalled();
    gate.set(true);
    await outcome;
    expect(asked).toHaveBeenCalledTimes(1);
  });

  it("stays so while it tries again, until the repository reads", () => {
    expect(folderProblem("gone", { status: "loading" })).toBe("gone");
    expect(folderProblem("elsewhere", { status: "loading" })).toBe("elsewhere");
    expect(folderProblem(null, { status: "loading" })).toBeNull();
    expect(folderProblem("gone", { status: "ok", data: null })).toBeNull();
  });

  it("says so once, with the path, and offers to close or try again", () => {
    const markup = renderToStaticMarkup(
      <FolderGone problem="gone" path="/work/gone" onOpen={() => {}} onClose={() => {}} onRetry={() => {}} />,
    );
    expect(markup).toContain("This folder is gone: <code>/work/gone</code>");
    expect(markup).toContain("Close tab");
    expect(markup).toContain("Try again");
    expect(markup).not.toContain("Open repository…");
  });

  it("asks to open a folder again that leads elsewhere", () => {
    const markup = renderToStaticMarkup(
      <FolderGone problem="elsewhere" path="/work/app" onOpen={() => {}} onClose={() => {}} onRetry={() => {}} />,
    );
    expect(markup).toContain("This folder now leads somewhere else: <code>/work/app</code>");
    expect(markup).toContain("check what replaced it first");
    expect(markup).toContain("open it again");
    expect(markup).toContain("Open repository…");
  });
});
