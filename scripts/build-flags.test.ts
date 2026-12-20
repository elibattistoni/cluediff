/** The compiler flags `npm run tauri build` adds (docs/build.md, "Build the macOS app"). */
import { describe, expect, it } from "vitest";
// @ts-expect-error a plain script, without types
import { buildFlags, isBuild } from "./build-flags.mjs";

const REMAP = "--remap-path-prefix=/Users/someone=/build";

describe("isBuild", () => {
  it("finds build, also after Tauri's own options", () => {
    expect(isBuild(["build", "--bundles", "app"])).toBe(true);
    expect(isBuild(["--verbose", "build"])).toBe(true);
  });

  it("leaves other commands alone", () => {
    expect(isBuild(["dev"])).toBe(false);
    expect(isBuild([])).toBe(false);
  });
});

describe("buildFlags", () => {
  it("replaces the home folder's path", () => {
    expect(buildFlags({}, "/Users/someone")).toBe(REMAP);
  });

  it("keeps a home folder with spaces in one flag", () => {
    expect(buildFlags({}, "/Users/some one")).toBe("--remap-path-prefix=/Users/some one=/build");
  });

  it("keeps the flags of RUSTFLAGS", () => {
    expect(buildFlags({ RUSTFLAGS: "-C  debuginfo=1" }, "/Users/someone")).toBe(
      ["-C", "debuginfo=1", REMAP].join("\x1f"),
    );
  });

  it("keeps the encoded flags, which cargo prefers to RUSTFLAGS", () => {
    const env = { CARGO_ENCODED_RUSTFLAGS: "--cfg\x1fa b", RUSTFLAGS: "-g" };
    expect(buildFlags(env, "/Users/someone")).toBe(["--cfg", "a b", REMAP].join("\x1f"));
  });
});
