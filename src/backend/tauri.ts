import { invoke } from "@tauri-apps/api/core";
import type { Backend } from "./types";

/** Backend for the desktop app: each method calls one Rust command. */
export function createTauriBackend(): Backend {
  return {
    kind: "tauri",
    gitVersion: () => invoke<string>("git_version"),
  };
}
