import { type DependencyList, useEffect, useState } from "react";
import { errorMessage } from "./compare";

export type AsyncState<T> =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "ok"; data: T }
  | { status: "error"; error: string };

/** Same inputs: same length and each item `Object.is`, like React's own check. */
export function sameDeps(a: DependencyList, b: DependencyList): boolean {
  return a.length === b.length && a.every((item, i) => Object.is(item, b[i]));
}

/**
 * Runs `load` whenever `deps` change and tracks its result. `load = null`
 * means there is nothing to load.
 *
 * Each result remembers the inputs it was loaded for. When the inputs have
 * changed, the hook returns "loading" (or "idle") in that same render, never
 * the previous result: otherwise, for one render, a new file's header would
 * show the old file's text, and the next request would start with a mix of
 * old and new inputs. A result that arrives after the inputs changed again is
 * dropped.
 */
export function useAsync<T>(
  load: (() => Promise<T>) | null,
  deps: DependencyList,
): AsyncState<T> {
  const [result, setResult] = useState<{ deps: DependencyList; state: AsyncState<T> }>({
    deps: [],
    state: { status: "idle" },
  });

  useEffect(() => {
    if (!load) {
      setResult({ deps, state: { status: "idle" } });
      return;
    }
    let current = true;
    setResult({ deps, state: { status: "loading" } });
    load().then(
      (data) => current && setResult({ deps, state: { status: "ok", data } }),
      (error: unknown) =>
        current && setResult({ deps, state: { status: "error", error: errorMessage(error) } }),
    );
    return () => {
      current = false;
    };
    // `load` is a new function on every render; `deps` says when to rerun.
  }, deps);

  if (sameDeps(result.deps, deps)) return result.state;
  return load ? { status: "loading" } : { status: "idle" };
}
