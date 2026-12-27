import { configDefaults, defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

/**
 * Whether features still being built are in this build of the page (T291),
 * as `CLUEDIFF_UNFINISHED` says (`1` or `0`), else only in development and
 * in tests, never in a page built for an app. `src-tauri/build.rs` decides
 * for the Rust side; see docs/build.md, "Unfinished features", also for the
 * two commands where the sides differ unless the variable is set.
 */
function unfinished(command: "build" | "serve"): boolean {
  const asked = process.env.CLUEDIFF_UNFINISHED;
  if (asked === "1" || asked === "0") return asked === "1";
  if (asked) throw new Error("CLUEDIFF_UNFINISHED must be 1 or 0");
  return command === "serve";
}

// https://vite.dev/config/
export default defineConfig(({ command }) => ({
  plugins: [react()],

  define: { "import.meta.env.VITE_UNFINISHED": JSON.stringify(unfinished(command)) },

  // The Claude Code plugin's tests run with `claude plugin test` (docs/testing.md).
  // The time limit per test only ends a test that hangs: some take seconds on
  // a busy computer. A test that checks speed measures processor time
  // (src/testing/cpuMs.ts).
  test: { exclude: [...configDefaults.exclude, "claude-code-plugin/**"], testTimeout: 30_000 },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
