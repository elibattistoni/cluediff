import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { version } from "../claude-code-plugin/.claude-plugin/plugin.json";
import type { AgentKind, Backend, PluginStatus } from "./backend";
import { PluginNotice } from "./PluginNotice";
import { findPluginUpdates, rememberHeard } from "./pluginUpdates";

const OUTDATED: PluginStatus = { kind: "outdated", installed: "0.0.1", shipped: version };

function backendWith(statuses: Record<AgentKind, PluginStatus | Error>) {
  const pluginStatus = vi.fn(async (agent: AgentKind) => {
    const status = statuses[agent];
    if (status instanceof Error) throw status;
    return status;
  });
  return { pluginStatus, backend: { pluginStatus } as unknown as Backend };
}

async function pluginsToUpdate(backend: Backend): Promise<AgentKind[]> {
  const agents: AgentKind[] = [];
  await findPluginUpdates(backend, (agent) => agents.push(agent));
  return agents;
}

describe("plugin updates at start (CD-408)", () => {
  const stored = new Map<string, string>();
  beforeEach(() => {
    stored.clear();
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => stored.set(key, value),
    });
    return () => vi.unstubAllGlobals();
  });

  it("names the agents with an older plugin, until the user has heard", async () => {
    const { backend } = backendWith({ claude: OUTDATED, codex: { kind: "installed" } });
    expect(await pluginsToUpdate(backend)).toEqual(["claude"]);
    // Quit without looking at it: said again at the next start.
    expect(await pluginsToUpdate(backend)).toEqual(["claude"]);
    rememberHeard("claude");
    rememberHeard("codex");
    const next = backendWith({ claude: OUTDATED, codex: OUTDATED });
    expect(await pluginsToUpdate(next.backend)).toEqual([]);
    expect(next.pluginStatus).not.toHaveBeenCalled();
  });

  it("asks again when the app ships another version of the plugin", async () => {
    stored.set("cluediff.pluginUpdate.claude", "0.0.1");
    stored.set("cluediff.pluginUpdate.codex", "0.0.1");
    const { backend } = backendWith({ claude: OUTDATED, codex: OUTDATED });
    expect(await pluginsToUpdate(backend)).toEqual(["claude", "codex"]);
  });

  it("asks only once when nothing is out of date", async () => {
    const { backend, pluginStatus } = backendWith({
      claude: { kind: "installed" },
      codex: { kind: "unavailable", error: "Codex CLI not found." },
    });
    expect(await pluginsToUpdate(backend)).toEqual([]);
    expect(await pluginsToUpdate(backend)).toEqual([]);
    expect(pluginStatus).toHaveBeenCalledTimes(2);
  });

  it.each([new Error("gone"), { kind: "unknown", error: "didn't answer" } as const])(
    "asks again at the next start when an agent didn't answer",
    async (codex) => {
      const { backend, pluginStatus } = backendWith({ claude: { kind: "installed" }, codex });
      expect(await pluginsToUpdate(backend)).toEqual([]);
      expect(await pluginsToUpdate(backend)).toEqual([]);
      expect(pluginStatus.mock.calls).toEqual([["claude"], ["codex"], ["codex"]]);
    },
  );

  it("keeps one agent's update when the user has heard about the other's", async () => {
    const first = backendWith({ claude: OUTDATED, codex: { kind: "unknown", error: "didn't answer" } });
    expect(await pluginsToUpdate(first.backend)).toEqual(["claude"]);
    rememberHeard("claude");
    const next = backendWith({ claude: OUTDATED, codex: OUTDATED });
    expect(await pluginsToUpdate(next.backend)).toEqual(["codex"]);
  });

  it("tells about one agent without waiting for the other", async () => {
    const pluginStatus = (agent: AgentKind) =>
      agent === "claude" ? Promise.resolve(OUTDATED) : new Promise<PluginStatus>(() => {});
    const told = vi.fn();
    void findPluginUpdates({ pluginStatus } as unknown as Backend, told);
    await vi.waitFor(() => expect(told.mock.calls).toEqual([["claude"]]));
  });

  it("shows one line for one or both agents, and nothing without any", () => {
    const show = (agents: AgentKind[]) =>
      renderToStaticMarkup(<PluginNotice agents={agents} onOpen={() => {}} onDismiss={() => {}} />);
    expect(show([])).toBe("");
    expect(show(["codex"])).toContain("The ClueDiff plugin for Codex has an update.");
    expect(show(["claude", "codex"])).toContain("The ClueDiff plugins for Claude Code and Codex have an update.");
  });
});
