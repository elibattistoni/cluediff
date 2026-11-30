import { isTauri } from "@tauri-apps/api/core";
import { createDemoBackend } from "./demo";
import { createTauriBackend } from "./tauri";
import type { Backend, BackendKind } from "./types";

export type { Backend, BackendKind } from "./types";

/**
 * Picks the backend: `VITE_BACKEND=demo` forces the demo; otherwise Tauri
 * when running inside the desktop app, the demo in a plain browser.
 */
export function selectBackendKind(
  forced: string | undefined,
  inTauri: boolean,
): BackendKind {
  if (forced === "demo" || forced === "tauri") return forced;
  return inTauri ? "tauri" : "demo";
}

export function createBackend(
  kind: BackendKind = selectBackendKind(import.meta.env.VITE_BACKEND, isTauri()),
): Backend {
  return kind === "tauri" ? createTauriBackend() : createDemoBackend();
}
