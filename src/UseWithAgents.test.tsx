import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { type ActionError, AgentSection, CommandStep, type ErrorPlace } from "./UseWithAgents";
import type { AgentKind, PluginStatus, UseWithAgents } from "./backend";
import { createDemoBackend } from "./backend/demo";

/** The panel's facts, with each plugin's state (`null`: its agent hasn't answered yet). */
type Shown = UseWithAgents & { statuses: Record<AgentKind, PluginStatus | null> };

function setup(claude: boolean, codex: boolean): Shown {
  const status = (found: boolean, name: string): PluginStatus =>
    found ? { kind: "missing" } : { kind: "unavailable", error: "Get " + name };
  const agent = (name: string) => ({
    commands: [name + " plugin marketplace add", name + " plugin add"],
    removeSource: name + " plugin marketplace remove cluediff",
  });
  return {
    statuses: { claude: status(claude, "claude"), codex: status(codex, "codex") },
    link: "/usr/local/bin/cluediff",
    command: { state: { kind: "installed" }, terminal: null, problem: null, mustMove: false },
    claude: agent("claude"),
    codex: agent("codex"),
    pluginId: "open-in-cluediff@cluediff",
    skill: "The shared skill",
    handler: codex ? { kind: "available", launcher: "/Applications/ClueDiff.app/Contents/Resources/cluediff" } : null,
  };
}

function show(
  facts: Shown,
  agent: AgentKind,
  turnedOn = false,
  busy: AgentKind | null = null,
  error: ActionError = null,
) {
  return renderToStaticMarkup(
    <AgentSection
      facts={facts}
      status={facts.statuses[agent]}
      agent={agent}
      step={agent === "claude" ? 2 : 3}
      busy={busy}
      copied={null}
      turnedOn={turnedOn}
      error={error}
      install={() => {}}
      enable={() => {}}
      copy={() => {}}
      learnMore={() => {}}
    />,
  );
}

function showCommand(facts: Shown, error: ActionError = null) {
  return renderToStaticMarkup(
    <CommandStep
      facts={facts}
      busy={null}
      copied={null}
      error={error}
      install={() => {}}
      remove={() => {}}
      checkAgain={() => {}}
      copy={() => {}}
      learnMore={() => {}}
    />,
  );
}

/**
 * The section's action buttons, by the name screen readers hear, with whether each is disabled.
 * "Learn more" (a link to the guide, in each Details box) is left out: see its own test.
 */
function buttons(html: string): string[] {
  const all = [...html.matchAll(/<button([^>]*)>(.*?)<\/button>/g)];
  return all.filter(([, attributes]) => !attributes.includes("learn-more")).map(([, attributes, inner]) => {
    const name = inner.replace(/<[^>]+>/g, "");
    return attributes.includes(" disabled") ? `${name} (disabled)` : name;
  });
}

describe("setup panel", () => {
  it("shows where to move the app as an instruction, not an error", () => {
    const facts = setup(false, true);
    const move = "Move ClueDiff to your Applications folder and open it from there, then install the command.";
    facts.command = { state: { kind: "missing" }, terminal: null, problem: move, mustMove: true };
    facts.handler = { kind: "blocked", error: move };
    const step1 = showCommand(facts);
    expect(step1).toContain(`<p>${move}</p>`);
    expect(step1).not.toContain("ask-card-problem");
    const codex = show(facts, "codex");
    expect(codex).toContain(`<p>${move}</p>`);
    expect(codex).not.toContain("ask-card-problem");
  });

  it("keeps a missing launcher red, as moving the app wouldn't help", () => {
    const facts = setup(false, true);
    const missing = "ClueDiff's command is missing from this app.";
    facts.command = { state: { kind: "missing" }, terminal: null, problem: missing, mustMove: false };
    facts.handler = { kind: "blocked", error: missing };
    expect(showCommand(facts)).toContain('class="ask-card-problem"');
    expect(show(facts, "codex")).toContain('class="ask-card-problem"');
  });

  it("links each agent's Details box to its section of the guide", () => {
    const facts = setup(true, true);
    const section = (agent: AgentKind) =>
      renderToStaticMarkup(
        <AgentSection
          facts={facts}
          status={facts.statuses[agent]}
          agent={agent}
          step={2}
          busy={null}
          copied={null}
          turnedOn={false}
          error={null}
          install={() => {}}
          enable={() => {}}
          copy={() => {}}
          learnMore={() => {}}
        />,
      );
    expect(section("claude")).toContain('aria-label="Learn more about using ClueDiff with Claude Code, in the guide"');
    expect(section("codex")).toContain('aria-label="Learn more about using ClueDiff with Codex, in the guide"');
  });

  it.each([[true, true], [true, false], [false, true], [false, false]])(
    "offers only installed agents (Claude Code %s, Codex %s)",
    (claude, codex) => {
      const facts = setup(claude, codex);
      const html = show(facts, "claude") + show(facts, "codex");
      expect(buttons(show(facts, "claude"))).toEqual(claude ? ["Install plugin for Claude Code"] : []);
      // The Environment action needs only the ChatGPT app and the command, not a Codex CLI.
      expect(buttons(show(facts, "codex"))).toEqual(codex ? ["Install plugin for Codex", "Turn on", "Copy"] : ["Copy"]);
      expect(html.includes("Get claude")).toBe(!claude);
      expect(html.includes("Get codex")).toBe(!codex);
      expect(html.includes("button above the prompt")).toBe(claude);
      expect(html.includes("Ctrl+X")).toBe(claude);
      expect(show(facts, "codex")).toContain("Detached worktree → Environment → Add action");
    },
  );

  it("explains how to get Open with before the first Codex chat", () => {
    const facts = setup(false, false);
    const html = show(facts, "codex");
    expect(html).toContain("open Codex in the ChatGPT app once");
    expect(html).toContain('aria-label="Learn more about using ClueDiff with Codex, in the guide"');
    expect(buttons(html)).toEqual(["Copy"]);
    expect(show(facts, "claude")).not.toContain("open Codex");
  });

  it.each([true, false])("explains the shortcut independently of Codex CLI (installed %s)", (installed) => {
    const facts = setup(true, installed);
    const html = show(facts, "codex");
    expect(html).toContain("cluediff &quot;$PWD&quot;");
    expect(html).toContain("Settings → Keyboard shortcuts");
    expect(html).toContain("<strong>Coding</strong>");
    expect(html).toContain("<strong>Environment action 1</strong>");
    expect(html).toContain("a different command in another project");
    expect(html).toContain("check that ClueDiff opens the chat’s folder");
    expect(html).toContain("try updating the ChatGPT app");
    expect(html).toContain("only action listed");
    expect(html).toContain("If several actions are listed, choose <strong>Open in ClueDiff</strong> from the menu");
    expect(html).toContain("different folder");
    expect(show(facts, "claude")).not.toContain("Environment action 1");
  });

  it("offers Open with independently of the Codex CLI plugin", () => {
    const facts = setup(false, false);
    facts.command.state = { kind: "missing" };
    facts.handler = { kind: "available", launcher: "/Applications/ClueDiff.app/Contents/Resources/cluediff" };
    const html = show(facts, "codex");
    expect(buttons(html)).toEqual(["Turn on", "Copy"]);
    expect(html).toContain("Only the plugin needs Codex CLI");
    expect(html).toContain("Plugin not available");
    expect(html).not.toContain("open Codex in the ChatGPT app once");
    expect(html).toContain('aria-label="Learn more about using ClueDiff with Codex, in the guide"');
    facts.handler = { kind: "enabled" };
    expect(buttons(show(facts, "codex"))).toEqual(["Copy"]);
    expect(show(facts, "codex")).toContain("Quit and reopen the ChatGPT app");
  });

  it("previews the skill, the agent's own commands and how to remove the plugin", () => {
    const html = show(setup(true, true), "codex");
    expect(html).toContain("The shared skill");
    expect(html).toContain("codex plugin marketplace add");
    expect(html).toContain("codex plugin remove open-in-cluediff@cluediff");
    expect(html).not.toContain("claude plugin");
    expect(html).toContain("/Applications/ClueDiff.app/Contents/Resources/cluediff");
    expect(html).toContain("cluediff &quot;$PWD&quot;");
    expect(show(setup(true, true), "claude")).toContain("claude plugin uninstall open-in-cluediff@cluediff --scope user");
  });

  it("disables Install plugin with a hint, not an error, until the command is installed", () => {
    const facts = setup(true, false);
    facts.command.state = { kind: "missing" };
    const html = show(facts, "claude");
    expect(buttons(html)).toEqual(["Install plugin for Claude Code (disabled)"]);
    expect(html).toContain("Needs the terminal command");
    expect(html).not.toContain("ask-card-problem");
  });

  it.each<[AgentKind, string]>([["claude", "Claude Code"], ["codex", "Codex"]])(
    "offers to update an older plugin (%s, CD-408)",
    (agent, name) => {
      const facts = setup(true, true);
      facts.statuses[agent] = { kind: "outdated", installed: "0.2.2", shipped: "0.3.0" };
      const html = show(facts, agent);
      expect(html).toContain("Update available");
      expect(html).toContain("version 0.3.0 of the plugin; you have 0.2.2");
      expect(html).toContain(`${agent} plugin marketplace remove cluediff`);
      // Removing the source from Codex uninstalls nothing.
      expect(html.includes("a copy installed for one project only")).toBe(agent === "claude");
      expect(html).not.toContain("ask-card-problem");
      expect(buttons(html)[0]).toBe(`Update plugin for ${name}`);
      expect(buttons(show(facts, agent, false, agent))[0]).toBe(`Updating plugin for ${name}… (disabled)`);
      // As for an install: the plugin does nothing without the command.
      facts.command.state = { kind: "missing" };
      expect(buttons(show(facts, agent))[0]).toBe(`Update plugin for ${name} (disabled)`);
      expect(show(facts, agent)).toContain("Needs the terminal command");
    },
  );

  it("keeps the agent's name in the button while its plugin installs", () => {
    const facts = setup(true, true);
    expect(buttons(show(facts, "claude", false, "claude"))).toEqual(["Installing plugin for Claude Code… (disabled)"]);
    expect(buttons(show(facts, "codex", false, "codex"))[0]).toBe("Installing plugin for Codex… (disabled)");
  });

  it("marks only the plugin being installed as busy (CD-482)", () => {
    const facts = setup(true, true);
    for (const [busy, other] of [["claude", "codex"], ["codex", "claude"]] as const) {
      const working = show(facts, busy, false, busy);
      expect(working.match(/aria-busy="true"/g)).toHaveLength(1);
      expect(working).toContain("use-with-agents-spinner");
      const waiting = show(facts, other, false, busy);
      expect(waiting).not.toContain("aria-busy");
      expect(waiting).not.toContain("use-with-agents-spinner");
      expect(buttons(waiting)[0]).toMatch(/^Install plugin for .* \(disabled\)$/);
    }
  });

  it("lets a user enable Open with independently of the command or plugin", () => {
    const facts = setup(false, true);
    facts.command.state = { kind: "missing" };
    expect(buttons(show(facts, "codex"))).toEqual(["Install plugin for Codex (disabled)", "Turn on", "Copy"]);
    facts.statuses.codex = { kind: "unknown", error: "Could not list plugins" };
    const html = show(facts, "codex");
    expect(html).toContain("Could not list plugins");
    expect(buttons(html)).toEqual(["Turn on", "Copy"]);
  });

  it("shows everything but the plugin's state while the agent hasn't answered", () => {
    const facts = setup(true, true);
    facts.statuses.codex = null;
    const html = show(facts, "codex");
    expect(html).toContain("Checking…");
    expect(html).not.toContain("ask-card-problem");
    expect(buttons(html)).toEqual(["Turn on", "Copy"]);
    // The other agent's step doesn't wait for it.
    expect(buttons(show(facts, "claude"))).toEqual(["Install plugin for Claude Code"]);
  });

  it("explains disabled plugins and existing settings without offering to replace them", () => {
    const facts = setup(false, true);
    facts.statuses.codex = { kind: "turnedOff" };
    facts.handler = { kind: "blocked", error: "Existing handler" };
    const html = show(facts, "codex");
    expect(html).toContain("turned off");
    expect(html).toContain("Existing handler");
    expect(buttons(html)).toEqual(["Copy"]);
    facts.handler = { kind: "enabled" };
    facts.statuses.codex = { kind: "installed" };
    const enabled = show(facts, "codex");
    expect(enabled).toContain("Quit and reopen the ChatGPT app");
    expect(enabled).toContain("new Codex session");
    expect(enabled).toContain(">On<");
    expect(buttons(enabled)).toEqual(["Copy"]);
    // Said to screen readers only right after Turn on, in a status line that was already there.
    expect(enabled).toContain('<span class="visually-hidden" role="status"></span>');
    expect(show(facts, "codex", true)).toContain("Open with → ClueDiff is on.");
    // Saved, but the re-read after it failed and still says off: said all the same.
    facts.handler = { kind: "available", launcher: "/Applications/ClueDiff.app/Contents/Resources/cluediff" };
    expect(show(facts, "codex", true)).toContain("Open with → ClueDiff is on.");
  });

  // Where each message must be: after the first text, before the next second one (CD-471).
  // A button's is above its row, so an open Details box can't part them.
  const learnMore = (topic: string) => `aria-label="Learn more about ${topic}, in the guide"`;
  it.each<[ErrorPlace, string, string]>([
    ["command", 'id="use-with-agents-command"', "<summary>Details"],
    ["claude", 'id="use-with-agents-claude"', "<summary>What it installs"],
    ["codex", 'id="use-with-agents-codex"', "<summary>What it installs"],
    ["handler", 'id="use-with-agents-open-with"', "<summary>Details"],
    ["command-guide", learnMore("the cluediff command"), "Install command</button>"],
    ["claude-guide", learnMore("using ClueDiff with Claude Code"), "for Claude Code</span></button>"],
    ["codex-guide", learnMore("using ClueDiff with Codex"), "for Codex</span></button>"],
    ["environment", "Copy</button>", "Check the <strong>Environment</strong>"],
  ])("shows a failed action's message by what was pressed, and nowhere else (%s)", (at, after, before) => {
    const facts = setup(true, true);
    facts.command.state = { kind: "missing" };
    facts.statuses.claude = { kind: "missing" };
    const error = { at, text: "It failed." };
    const html =
      showCommand(facts, error) +
      show(facts, "claude", false, null, error) +
      show(facts, "codex", false, null, error);
    expect(html.match(/role="alert"/g)).toHaveLength(1);
    const start = html.indexOf(after);
    expect(start).toBeGreaterThan(-1);
    const end = html.indexOf(before, start);
    expect(end).toBeGreaterThan(-1);
    expect(html.indexOf("It failed.")).toBeGreaterThan(start);
    expect(html.indexOf("It failed.")).toBeLessThan(end);
  });

  it.each<ErrorPlace>(["codex", "codex-guide"])(
    "keeps the message where the Codex plugin isn't available (%s)",
    (at) => {
      const facts = setup(false, false);
      const html = show(facts, "codex", false, null, { at, text: "It failed." });
      expect(html.indexOf("It failed.")).toBeGreaterThan(html.indexOf("Only the plugin needs Codex CLI"));
      expect(html.indexOf("It failed.")).toBeLessThan(html.indexOf('id="use-with-agents-environment"'));
    },
  );

  it("keeps all setup actions desktop-only", async () => {
    const demo = createDemoBackend();
    for (const action of [demo.useWithAgents, () => demo.pluginStatus("claude"), demo.installCommand, demo.removeCommand,
      () => demo.installPlugin("claude"), () => demo.installPlugin("codex"), demo.enableCodexHandler]) {
      await expect(action()).rejects.toThrow("desktop app only");
    }
  });
});
