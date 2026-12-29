import { version } from "../claude-code-plugin/.claude-plugin/plugin.json";
import { pluginReadersOf } from "./agentSetup";
import type { AgentKind, Backend } from "./backend";

/** For each agent, the plugin version whose update the user already heard about. */
const heardKey = (agent: AgentKind) => `cluediff.pluginUpdate.${agent}`;

function heard(agent: AgentKind): boolean {
  try {
    return localStorage.getItem(heardKey(agent)) === version;
  } catch {
    return false;
  }
}

/** Not again for this version of the plugin: the next one has its own notice. */
export function rememberHeard(agent: AgentKind) {
  try {
    localStorage.setItem(heardKey(agent), version);
  } catch {
    // Not remembered: the notice comes back at the next start.
  }
}

/**
 * Calls `onOutdated` for each agent whose plugin is older than the one this
 * app ships (CD-408). An agent is asked only until its answer for this version
 * is known: after an app update with a newer plugin, not at every start. Each
 * is told as soon as it answers, so a slow one can't hold back an answer until
 * the panel has made it out of date.
 */
export async function findPluginUpdates(backend: Backend, onOutdated: (agent: AgentKind) => void): Promise<void> {
  const readers = pluginReadersOf(backend);
  await Promise.all(
    (["claude", "codex"] as const)
      .filter((agent) => !heard(agent))
      .map(async (agent) => {
        // One that doesn't answer is asked again at the next start.
        const kind = await readers[agent].read().then((status) => status.kind, () => "unknown" as const);
        if (kind === "outdated") onOutdated(agent);
        else if (kind !== "unknown") rememberHeard(agent);
      }),
  );
}
