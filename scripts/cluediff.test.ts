/**
 * The `cluediff` launcher (scripts/cluediff), with stand-ins for macOS's `open`
 * and `uname`, so nothing is opened and the tests run on any system.
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { spawnSync } from "node:child_process";
// @ts-expect-error type error without @types/node package
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
// @ts-expect-error type error without @types/node package
import { tmpdir } from "node:os";
// @ts-expect-error type error without @types/node package
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

const LAUNCHER = fileURLToPath(new URL("cluediff", import.meta.url));
const REPOSITORY = fileURLToPath(new URL("..", import.meta.url));

let bin: string;

beforeAll(() => {
  bin = mkdtempSync(`${tmpdir()}/cluediff-test-`);
  const stubs = {
    uname: "echo Darwin",
    open: 'if [ -n "$OPEN_ERROR" ]; then echo "$OPEN_ERROR" >&2; exit 1; fi',
  };
  for (const [name, body] of Object.entries(stubs)) {
    writeFileSync(`${bin}/${name}`, `#!/bin/sh\n${body}\n`);
    chmodSync(`${bin}/${name}`, 0o755);
  }
});

afterAll(() => rmSync(bin, { recursive: true, force: true }));

/** Runs the launcher on this repository; `openError` makes `open` fail with it. */
const launch = (openError = "") =>
  spawnSync("/bin/sh", [LAUNCHER, REPOSITORY], {
    encoding: "utf8",
    env: { PATH: `${bin}:/usr/bin:/bin`, CLUEDIFF_APP: bin, OPEN_ERROR: openError },
  });

describe("cluediff", () => {
  it("says what was sent", () => {
    const run = launch();
    expect(run.status).toBe(0);
    expect(run.stdout).toBe(`Sent to ClueDiff: ${REPOSITORY}\n`);
  });

  it("names a sandbox as a cause of the missing executable error", () => {
    const run = launch('Code=-10827 "kLSNoExecutableErr: The executable is missing"');
    expect(run.status).toBe(1);
    // macOS's own message stays: the skill looks for it.
    expect(run.stderr).toContain("-10827");
    expect(run.stderr).toContain("sandbox");
  });

  it("doesn't blame a sandbox for another error", () => {
    // A file name that holds the number isn't the error code.
    const run = launch("The file /repo/Notes-10827.txt does not exist.");
    expect(run.status).toBe(1);
    expect(run.stderr).toContain("Notes-10827.txt");
    expect(run.stderr).not.toContain("sandbox");
  });
});
