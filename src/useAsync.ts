import { type DependencyList, useEffect, useState } from "react";
import { errorMessage } from "./compare";

export type AsyncState<T> =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "ok"; data: T }
  | { status: "error"; error: string };

/**
 * Runs `load` whenever `deps` change and tracks its result. `load = null`
 * means there is nothing to load. A result that arrives after the inputs
 * changed again is dropped, so a slow old request can't overwrite a newer one.
 */
export function useAsync<T>(
  load: (() => Promise<T>) | null,
  deps: DependencyList,
): AsyncState<T> {
  const [state, setState] = useState<AsyncState<T>>({ status: "idle" });

  useEffect(() => {
    if (!load) {
      setState({ status: "idle" });
      return;
    }
    let current = true;
    setState({ status: "loading" });
    load().then(
      (data) => current && setState({ status: "ok", data }),
      (error: unknown) => current && setState({ status: "error", error: errorMessage(error) }),
    );
    return () => {
      current = false;
    };
    // `load` is a new function on every render; `deps` says when to rerun.
  }, deps);

  return state;
}
