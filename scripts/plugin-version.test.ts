/**
 * The Open in ClueDiff plugin has two manifests, one for Claude Code and one
 * for Codex, that ship the same skill. Each tool gives users a new copy only
 * when its manifest's version changes, so both must carry one shared version
 * (docs/build.md, "Release"). The tests live here because Vitest skips
 * claude-code-plugin/ (vite.config.ts).
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const MANIFESTS = {
  "Claude Code": "../claude-code-plugin/.claude-plugin/plugin.json",
  Codex: "../claude-code-plugin/plugin.json",
};

const versionOf = (path: string): unknown =>
  JSON.parse(readFileSync(new URL(path, import.meta.url), "utf8")).version;

describe("plugin version", () => {
  it("is the same in the Claude Code and Codex manifests", () => {
    const versions = Object.fromEntries(
      Object.entries(MANIFESTS).map(([tool, path]) => [tool, versionOf(path)]),
    );
    expect(versions["Claude Code"]).toMatch(/^\d+\.\d+\.\d+$/);
    expect(versions).toEqual({
      "Claude Code": versions["Claude Code"],
      Codex: versions["Claude Code"],
    });
  });
});
