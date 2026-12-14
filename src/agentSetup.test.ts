import { describe, expect, it } from "vitest";
import {
  commandActions,
  commandNote,
  commandPill,
  latestOnly,
  pluginBlocked,
  pluginPill,
  removePlugin,
  terminalLines,
} from "./agentSetup";

const LINK = "/usr/local/bin/cluediff";

describe("use with Claude Code: the command", () => {
  it("labels its state, and says more only where the label isn't enough", () => {
    expect(commandPill({ kind: "installed" })).toEqual({ label: "Installed", on: true });
    expect(commandPill({ kind: "missing" })).toEqual({ label: "Not installed", on: false });
    expect(commandPill({ kind: "otherApp", target: "/x" }).on).toBe(false);
    expect(commandPill({ kind: "taken" }).on).toBe(false);
    expect(commandNote({ kind: "installed" }, LINK)).toBeNull();
    expect(commandNote({ kind: "missing" }, LINK)).toBeNull();
    expect(commandNote({ kind: "otherApp", target: "/x/ClueDiff.app" }, LINK)).toContain("/x/ClueDiff.app");
    expect(commandNote({ kind: "taken" }, LINK)).toContain("isn't ClueDiff's");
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
  it("needs the command first (a hint, not an error), and Claude Code", () => {
    const hint = { hint: "Needs the terminal command" };
    expect(pluginBlocked({ kind: "installed" }, { kind: "missing" })).toBeNull();
    expect(pluginBlocked({ kind: "missing" }, { kind: "missing" })).toEqual(hint);
    expect(pluginBlocked({ kind: "taken" }, { kind: "missing" })).toEqual(hint);
    expect(pluginBlocked({ kind: "installed" }, { kind: "unknown", error: "Claude Code not found." })).toEqual({
      error: "Claude Code not found.",
    });
    expect(pluginBlocked({ kind: "missing" }, { kind: "installed" })).toBeNull();
    expect(pluginBlocked({ kind: "missing" }, { kind: "turnedOff" })).toBeNull();
  });

  it("labels the plugin's state", () => {
    expect(pluginPill({ kind: "installed" })).toEqual({ label: "Installed", on: true });
    expect(pluginPill({ kind: "turnedOff" })).toEqual({ label: "Turned off", on: false });
    expect(pluginPill({ kind: "missing" })).toEqual({ label: "Not installed", on: false });
    expect(pluginPill({ kind: "unavailable", error: "x" }).on).toBe(false);
  });

  it("says how to remove each plugin, as each CLI spells it", () => {
    const id = "open-in-cluediff@cluediff";
    expect(removePlugin("claude", id)).toBe("claude plugin uninstall open-in-cluediff@cluediff --scope user");
    expect(removePlugin("codex", id)).toBe("codex plugin remove open-in-cluediff@cluediff");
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
