// `npm run tauri`: Tauri's own command, with the home folder's path kept out
// of what `build` makes (see build-flags.mjs, and docs/build.md, "Build the
// macOS app").
import { homedir } from "node:os";
import process from "node:process";
import { buildFlags, isBuild } from "./build-flags.mjs";

if (isBuild(process.argv.slice(2))) {
  process.env.CARGO_ENCODED_RUSTFLAGS = buildFlags(process.env, homedir());
}
await import("@tauri-apps/cli/tauri.js");
