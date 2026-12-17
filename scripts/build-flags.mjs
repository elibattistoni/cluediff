// The Rust compiler flags of a build, used by tauri.mjs.

// What cargo puts between the flags in CARGO_ENCODED_RUSTFLAGS, so that a
// flag can hold spaces (a home folder's path may).
const SEPARATOR = "\x1f";

/** Whether Tauri's arguments ask for a build: options may come before `build`. */
export const isBuild = (args) => args.includes("build");

/**
 * The value of CARGO_ENCODED_RUSTFLAGS for a build: the flags `env` already
 * asks for, then one that writes `/build` in place of the home folder's path.
 * Rust puts the path of each source file in the program, for its error
 * messages, and the packages and the standard library are in the home folder:
 * without this, the app would show the account name of whoever built it.
 */
export function buildFlags(env, home) {
  // As cargo reads them: the encoded ones win, and RUSTFLAGS is split at spaces.
  const asked =
    env.CARGO_ENCODED_RUSTFLAGS !== undefined
      ? env.CARGO_ENCODED_RUSTFLAGS.split(SEPARATOR)
      : (env.RUSTFLAGS ?? "").split(" ");
  return [...asked.filter(Boolean), `--remap-path-prefix=${home}=/build`].join(SEPARATOR);
}
