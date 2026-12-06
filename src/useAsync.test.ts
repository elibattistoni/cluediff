import { describe, expect, it } from "vitest";
import { type Loaded, NOTHING_LOADED, shownState, startLoad } from "./useAsync";

const deps = ["repo", "main", "worktree"];
const ok = (data: string, reload: unknown = 0): Loaded<string> => ({
  deps,
  reload,
  state: { status: "ok", data },
});

describe("useAsync's states", () => {
  it("shows a result for the inputs it was loaded for", () => {
    expect(shownState(ok("list"), deps, 0, true)).toEqual({ status: "ok", data: "list" });
  });

  it("shows loading, never the old result, when the inputs changed", () => {
    const other = ["repo", "main", "other"];
    expect(shownState(ok("list"), other, 0, true)).toEqual({ status: "loading" });
    expect(shownState(ok("list"), other, 0, false)).toEqual({ status: "idle" });
    // A load for new inputs keeps nothing either.
    expect(startLoad(ok("list"), other, 0).kept).toBeUndefined();
  });

  it("keeps the last result while a reload runs", () => {
    // The render where only the reload counter changed, before the load starts.
    expect(shownState(ok("list"), deps, 1, true)).toEqual({
      status: "ok",
      data: "list",
      reloading: true,
    });
    // The load has started.
    const loading = startLoad(ok("list"), deps, 1);
    expect(shownState(loading, deps, 1, true)).toEqual({
      status: "ok",
      data: "list",
      reloading: true,
    });
    // A second reload before the first one ends still keeps it.
    const again = startLoad(loading, deps, 2);
    expect(shownState(again, deps, 2, true)).toMatchObject({ data: "list", reloading: true });
  });

  it("drops the kept result when the inputs change during a reload", () => {
    const loading = startLoad(ok("list"), deps, 1);
    expect(shownState(loading, ["repo", "main", "other"], 1, true)).toEqual({ status: "loading" });
  });

  it("never brings an older result back after an error", () => {
    const failed: Loaded<string> = { deps, reload: 1, state: { status: "error", error: "gone" } };
    expect(shownState(failed, deps, 1, true)).toEqual({ status: "error", error: "gone" });
    expect(shownState(failed, deps, 2, true)).toEqual({ status: "loading" });
    expect(startLoad(failed, deps, 2).kept).toBeUndefined();
  });

  it("shows nothing kept when there is nothing to load any more", () => {
    expect(shownState(ok("list"), deps, 1, false)).toEqual({ status: "idle" });
  });

  it("starts idle", () => {
    expect(shownState(NOTHING_LOADED, [], undefined, false)).toEqual({ status: "idle" });
    expect(shownState(NOTHING_LOADED, deps, undefined, true)).toEqual({ status: "loading" });
  });
});
