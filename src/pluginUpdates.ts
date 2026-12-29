import { version } from "../claude-code-plugin/.claude-plugin/plugin.json";
import { pluginReadersOf } from "./agentSetup";
import type { AgentKind, Backend } from "./backend";

/** The plugin version whose updates the user already heard about. */
const HEARD_KEY = "cluediff.pluginUpdate";

function heard(): string | null {
  try {
    return localStorage.getItem(HEARD_KEY);
  } catch {
    return null;
  }
}

/** Not again for this version of the plugin: the next one has its own notice. */
export function rememberHeard() {
  try {
    localStorage.setItem(HEARD_KEY, version);
  } catch {
    // Not remembered: the notice comes back at the next start.
  }
}

/**
 * The agents whose plugin is older than the one this app ships (CD-408). The
 * agents are asked only until their answer for this version is known: after
 * an app update with a newer plugin, not at every start.
 */
export async function pluginsToUpdate(backend: Backend): Promise<AgentKind[]> {
  if (heard() === version) return [];
  const agents = ["claude", "codex"] as const;
  const readers = pluginReadersOf(backend);
  const statuses = await Promise.all(
    agents.map((agent) => readers[agent].read().catch(() => ({ kind: "unknown" }) as const)),
  );
  const outdated = agents.filter((_, i) => statuses[i].kind === "outdated");
  // One that didn't answer is asked again at the next start.
  if (outdated.length === 0 && statuses.every(({ kind }) => kind !== "unknown")) rememberHeard();
  return outdated;
}
