import type { Backend } from "./types";

/** Backend with fake data, for the browser-only demo. No git, no network. */
export function createDemoBackend(): Backend {
  return {
    kind: "demo",
    gitVersion: async () => "git version 2.50.1 (demo)",
  };
}
