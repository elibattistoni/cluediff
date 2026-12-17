// `npm run tauri`: Tauri's own command, with the home folder's path kept out
// of what `build` makes (see build-flags.mjs, and the README, "Build the
// macOS app").
import { homedir } from "node:os";
import process from "node:process";
import { buildFlags } from "./build-flags.mjs";

if (process.argv[2] === "build") {
  process.env.CARGO_ENCODED_RUSTFLAGS = buildFlags(process.env, homedir());
}
await import("@tauri-apps/cli/tauri.js");
