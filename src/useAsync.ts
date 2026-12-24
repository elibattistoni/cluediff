import { type DependencyList, useEffect, useState } from "react";
import { errorMessage } from "./compare";
import type { Gate } from "./gate";

export type AsyncState<T> =
  | { status: "idle" }
  | { status: "loading" }
  /** `reloading`: loading again for a reload; `data` is the last result until the new one arrives. */
  | { status: "ok"; data: T; reloading?: boolean }
  | { status: "error"; error: string };

/** Same inputs: same length and each item `Object.is`, like React's own check. */
export function sameDeps(a: DependencyList, b: DependencyList): boolean {
  return a.length === b.length && a.every((item, i) => Object.is(item, b[i]));
}

/** What `useAsync` holds: the inputs of the current load, its state, and the result shown meanwhile. */
export interface Loaded<T> {
  deps: DependencyList;
  reload: unknown;
  state: AsyncState<T>;
  /** The last result for the same `deps`, shown while a reload runs. */
  kept?: { data: T };
}

export const NOTHING_LOADED: Loaded<never> = {
  deps: [],
  reload: undefined,
  state: { status: "idle" },
};

/** The result `loaded` can show while loading again for the same `deps`, if any. */
function lastResult<T>(loaded: Loaded<T>): { data: T } | undefined {
  if (loaded.state.status === "ok") return { data: loaded.state.data };
  if (loaded.state.status === "loading") return loaded.kept;
  // An error: an older result never comes back after it.
  return undefined;
}

/**
 * A load starting for `deps` and `reload`. The last result is kept only when
 * `deps` are the same, i.e. only `reload` changed.
 */
export function startLoad<T>(before: Loaded<T>, deps: DependencyList, reload: unknown): Loaded<T> {
  const kept = sameDeps(before.deps, deps) ? lastResult(before) : undefined;
  return { deps, reload, state: { status: "loading" }, kept };
}

/** What the page sees for `deps` and `reload`, given what was loaded so far. */
export function shownState<T>(
  loaded: Loaded<T>,
  deps: DependencyList,
  reload: unknown,
  canLoad: boolean,
): AsyncState<T> {
  const nothing: AsyncState<T> = canLoad ? { status: "loading" } : { status: "idle" };
  if (!sameDeps(loaded.deps, deps)) return nothing;
  const reloading = !Object.is(loaded.reload, reload) || loaded.state.status === "loading";
  if (!reloading) return loaded.state;
  const kept = canLoad ? lastResult(loaded) : undefined;
  return kept ? { status: "ok", data: kept.data, reloading: true } : nothing;
}

/**
 * Runs `load` whenever `deps` or `reload` change and tracks its result.
 * `load = null` means there is nothing to load.
 *
 * Each result remembers the inputs it was loaded for. When `deps` have
 * changed, the hook returns "loading" (or "idle") in that same render, never
 * the previous result: otherwise, for one render, a new file's header would
 * show the old file's text, and the next request would start with a mix of
 * old and new inputs. A result that arrives after the inputs changed again is
 * dropped.
 *
 * When only `reload` changed (e.g. the Refresh counter), the last result
 * stays, with `reloading: true`, until the new one arrives: the page keeps
 * what it shows, with its scroll position and focus, instead of a "loading"
 * placeholder. An error replaces it as usual.
 *
 * With a `gate` (a repo tab's), a load starting while it is closed waits for
 * it to open, showing "loading" meanwhile.
 */
export function useAsync<T>(
  load: (() => Promise<T>) | null,
  deps: DependencyList,
  reload?: unknown,
  gate?: Gate,
): AsyncState<T> {
  const [loaded, setLoaded] = useState<Loaded<T>>(NOTHING_LOADED);

  useEffect(() => {
    if (!load) {
      setLoaded({ deps, reload, state: { status: "idle" } });
      return;
    }
    let current = true;
    setLoaded((before) => startLoad(before, deps, reload));
    const done = (state: AsyncState<T>) => current && setLoaded({ deps, reload, state });
    const run = () => {
      // The inputs may have changed while the gate was closed.
      if (!current) return;
      load().then(
        (data) => done({ status: "ok", data }),
        (error: unknown) => done({ status: "error", error: errorMessage(error) }),
      );
    };
    if (gate) void gate.opened().then(run);
    else run();
    return () => {
      current = false;
    };
    // `load` is a new function on every render; `deps` and `reload` say when to rerun.
  }, [...deps, reload]);

  return shownState(loaded, deps, reload, load !== null);
}
