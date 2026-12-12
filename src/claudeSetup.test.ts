import { describe, expect, it } from "vitest";
import { commandActions, commandLine, latestOnly, pluginBlocked, terminalLines } from "./claudeSetup";

const LINK = "/usr/local/bin/cluediff";

describe("use with Claude Code: the command", () => {
  it("says what is at the link", () => {
    expect(commandLine({ kind: "installed" }, LINK)).toBe(`Installed at ${LINK}.`);
    expect(commandLine({ kind: "missing" }, LINK)).toBe(`Not installed. ClueDiff links it at ${LINK}.`);
    expect(commandLine({ kind: "otherApp", target: "/x/ClueDiff.app" }, LINK)).toContain("/x/ClueDiff.app");
    expect(commandLine({ kind: "taken" }, LINK)).toContain("isn't ClueDiff's");
  });

  it("offers Install and Remove only where they do something", () => {
    expect(commandActions({ kind: "missing" })).toEqual({ install: true, remove: false });
    expect(commandActions({ kind: "installed" })).toEqual({ install: false, remove: true });
    expect(commandActions({ kind: "otherApp", target: "/x" })).toEqual({ install: true, remove: true });
    // Someone else's file: neither.
    expect(commandActions({ kind: "taken" })).toEqual({ install: false, remove: false });
  });

  it("gives the Terminal lines only when the folder needs a password", () => {
    const install = { install: "sudo ln -s a b/", remove: null };
    const remove = { install: null, remove: "sudo rm b" };
    expect(terminalLines({ kind: "missing" }, null)).toEqual([]);
    expect(terminalLines({ kind: "missing" }, install)).toEqual([{ label: "To install it:", line: "sudo ln -s a b/" }]);
    expect(terminalLines({ kind: "installed" }, remove)).toEqual([{ label: "To remove it:", line: "sudo rm b" }]);
    expect(terminalLines({ kind: "otherApp", target: "/x" }, remove)[0].label).toContain("other copy");
    expect(terminalLines({ kind: "taken" }, { install: null, remove: null })).toEqual([]);
  });
});

describe("use with Claude Code: the plugin", () => {
  it("needs the command first, and Claude Code", () => {
    expect(pluginBlocked({ kind: "installed" }, { kind: "missing" })).toBeNull();
    expect(pluginBlocked({ kind: "missing" }, { kind: "missing" })).toContain("command first");
    expect(pluginBlocked({ kind: "taken" }, { kind: "missing" })).toContain("command first");
    expect(pluginBlocked({ kind: "installed" }, { kind: "unknown", error: "Claude Code not found." })).toBe(
      "Claude Code not found.",
    );
    expect(pluginBlocked({ kind: "missing" }, { kind: "installed" })).toBeNull();
    expect(pluginBlocked({ kind: "missing" }, { kind: "turnedOff" })).toBeNull();
  });
});

describe("use with Claude Code: reading the state again", () => {
  /** A promise and the functions that settle it, to settle them in any order. */
  function deferred<T>() {
    let resolve!: (value: T) => void;
    let reject!: (error: unknown) => void;
    const promise = new Promise<T>((yes, no) => {
      resolve = yes;
      reject = no;
    });
    return { promise, resolve, reject };
  }

  it("keeps only the latest answer, whatever order they come back in", async () => {
    const latest = latestOnly<string>();
    const shown: string[] = [];
    const errors: unknown[] = [];
    const first = deferred<string>();
    const second = deferred<string>();
    const a = latest.track(first.promise, (v) => shown.push(v), (e) => errors.push(e));
    const b = latest.track(second.promise, (v) => shown.push(v), (e) => errors.push(e));
    second.resolve("after the install");
    first.resolve("before the install");
    await Promise.all([a, b]);
    expect(shown).toEqual(["after the install"]);
    expect(errors).toEqual([]);
  });

  it("drops what was asked before an install started", async () => {
    const latest = latestOnly<string>();
    const shown: string[] = [];
    const errors: unknown[] = [];
    const before = deferred<string>();
    const read = latest.track(before.promise, (v) => shown.push(v), (e) => errors.push(e));
    latest.invalidate();
    before.reject(new Error("too slow"));
    await read;
    expect(shown).toEqual([]);
    expect(errors).toEqual([]);
  });
});
