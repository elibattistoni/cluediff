import { describe, expect, it } from "vitest";
import { commandActions, commandLine, pluginBlocked, terminalLines } from "./claudeSetup";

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
    const terminal = { install: "sudo ln -s a b", remove: "sudo rm b" };
    expect(terminalLines({ kind: "missing" }, null)).toEqual([]);
    expect(terminalLines({ kind: "missing" }, terminal)).toEqual([
      { label: "To install it:", line: "sudo ln -s a b" },
    ]);
    expect(terminalLines({ kind: "installed" }, terminal)).toEqual([{ label: "To remove it:", line: "sudo rm b" }]);
    expect(terminalLines({ kind: "otherApp", target: "/x" }, terminal)).toHaveLength(2);
    expect(terminalLines({ kind: "taken" }, terminal)).toEqual([]);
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
  });
});
