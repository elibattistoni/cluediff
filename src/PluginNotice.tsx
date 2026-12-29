import type { AgentKind } from "./backend";
import { Button, CloseIcon, IconButton } from "./ui";

interface Props {
  /** The agents whose plugin is out of date; nothing shows without any. */
  agents: readonly AgentKind[];
  /** Opens the "Use with Claude Code / Codex" panel, which updates them. */
  onOpen: () => void;
  onDismiss: () => void;
}

const NAMES: Record<AgentKind, string> = { claude: "Claude Code", codex: "Codex" };

/**
 * After an app update that brings a newer plugin (CD-408): the plugins don't
 * update with the app, and nothing else would say so.
 */
export function PluginNotice({ agents, onOpen, onDismiss }: Props) {
  if (agents.length === 0) return null;
  const names = agents.map((agent) => NAMES[agent]).join(" and ");
  return (
    <div className="notice plugin-notice" role="status">
      <span>
        {agents.length === 1
          ? `The ClueDiff plugin for ${names} has an update.`
          : `The ClueDiff plugins for ${names} have an update.`}
      </span>
      <Button onClick={onOpen}>Show update{agents.length === 1 ? "" : "s"}…</Button>
      <IconButton className="plugin-notice-close" icon={<CloseIcon />} label="Dismiss" onClick={onDismiss} />
    </div>
  );
}
