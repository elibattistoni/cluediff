import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { AgentSection } from "./UseWithAgents";
import type { AgentKind, PluginStatus, UseWithAgents } from "./backend";
import { createDemoBackend } from "./backend/demo";

function setup(claude: boolean, codex: boolean): UseWithAgents {
  const agent = (found: boolean, name: string) => ({
    status: (found ? { kind: "missing" } : { kind: "unavailable", error: "Get " + name }) as PluginStatus,
    commands: [name + " plugin marketplace add", name + " plugin add"],
  });
  return {
    link: "/usr/local/bin/cluediff",
    command: { state: { kind: "installed" }, terminal: null, problem: null },
    claude: agent(claude, "claude"),
    codex: agent(codex, "codex"),
    pluginId: "open-in-cluediff@cluediff",
    skill: "The shared skill",
    handler: codex ? { kind: "available", launcher: "/Applications/ClueDiff.app/Contents/Resources/cluediff" } : null,
  };
}

function show(facts: UseWithAgents, agent: AgentKind) {
  return renderToStaticMarkup(
    <AgentSection facts={facts} agent={agent} busy={null} install={() => {}} enable={() => {}} />,
  );
}

describe("setup panel", () => {
  it.each([[true, true], [true, false], [false, true], [false, false]])(
    "offers only installed agents (Claude Code %s, Codex %s)",
    (claude, codex) => {
      const facts = setup(claude, codex);
      const html = show(facts, "claude") + show(facts, "codex");
      expect(html.includes("Install Claude Code plugin")).toBe(claude);
      expect(html.includes("Install Codex plugin")).toBe(codex);
      expect(html.includes("Enable Open with ClueDiff")).toBe(codex);
      expect(html.includes("Get claude")).toBe(!claude);
      expect(html.includes("Get codex")).toBe(!codex);
      expect(html.includes("button above the prompt")).toBe(claude);
    },
  );

  it("previews the skill and the agent's own commands", () => {
    const html = show(setup(true, true), "codex");
    expect(html).toContain("The shared skill");
    expect(html).toContain("codex plugin marketplace add");
    expect(html).not.toContain("claude plugin");
    expect(html).toContain("/Applications/ClueDiff.app/Contents/Resources/cluediff");
  });

  it("lets a user enable Open with independently of the command or plugin", () => {
    const facts = setup(false, true);
    facts.command.state = { kind: "missing" };
    expect(show(facts, "codex")).toContain("Install the cluediff command first");
    facts.codex.status = { kind: "unknown", error: "Could not list plugins" };
    const html = show(facts, "codex");
    expect(html).toContain("Could not list plugins");
    expect(html).toContain("Enable Open with ClueDiff");
    expect(html).not.toContain("Install Codex plugin");
  });

  it("explains disabled plugins and existing settings without offering to replace them", () => {
    const facts = setup(false, true);
    facts.codex.status = { kind: "turnedOff" };
    facts.handler = { kind: "blocked", error: "Existing handler" };
    const html = show(facts, "codex");
    expect(html).toContain("turned off");
    expect(html).toContain("Existing handler");
    expect(html).not.toContain("<button");
    facts.handler = { kind: "enabled" };
    facts.codex.status = { kind: "installed" };
    const enabled = show(facts, "codex");
    expect(enabled).toContain("Restart ChatGPT");
    expect(enabled).toContain("new Codex session");
    expect(enabled).not.toContain("<button");
  });

  it("keeps all setup actions desktop-only", async () => {
    const demo = createDemoBackend();
    for (const action of [demo.useWithAgents, demo.installCommand, demo.removeCommand,
      () => demo.installPlugin("claude"), () => demo.installPlugin("codex"), demo.enableCodexHandler]) {
      await expect(action()).rejects.toThrow("desktop app only");
    }
  });
});
