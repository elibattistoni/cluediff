import { describe, expect, it } from "vitest";
import { commandActions, commandLine, pluginBlocked } from "./claudeSetup";

const LINK = "/usr/local/bin/cluediff";

describe("use with Claude Code: the command", () => {
  it("says what is at the link", () => {
    expect(commandLine({ kind: "installed" }, LINK)).toBe(`Installed at ${LINK}.`);
    expect(commandLine({ kind: "missing" }, LINK)).toContain("may ask for your password");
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
