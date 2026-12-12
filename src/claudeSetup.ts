import type { CommandState, PluginStatus, UseWithClaude } from "./backend";

/** What the panel says about the `cluediff` command, at `link`. */
export function commandLine(state: CommandState, link: string): string {
  switch (state.kind) {
    case "installed":
      return `Installed at ${link}.`;
    case "missing":
      return `Not installed. ClueDiff links it at ${link}.`;
    case "otherApp":
      return `${link} opens another copy of ClueDiff (${state.target}). Installing points it to this one.`;
    case "taken":
      return `${link} is already there and isn't ClueDiff's: ClueDiff leaves it as it is.`;
  }
}

/** Which of Install and Remove the command has. */
export function commandActions(state: CommandState): { install: boolean; remove: boolean } {
  return {
    install: state.kind === "missing" || state.kind === "otherApp",
    remove: state.kind === "installed" || state.kind === "otherApp",
  };
}

/** A line to paste into Terminal, and what it does. */
export interface TerminalLine {
  label: string;
  line: string;
}

/**
 * The Terminal lines for what the command's state allows (as
 * `commandActions`), when the user may not change its folder without a
 * password; empty when the buttons can do it.
 */
export function terminalLines(
  state: CommandState,
  terminal: UseWithClaude["command"]["terminal"],
): TerminalLine[] {
  if (terminal === null) return [];
  const actions = commandActions(state);
  const lines: TerminalLine[] = [];
  if (actions.install) lines.push({ label: "To install it:", line: terminal.install });
  if (actions.remove) lines.push({ label: "To remove it:", line: terminal.remove });
  return lines;
}

/**
 * Why the plugin can't be installed now, or `null` when it can. Its button
 * runs the command, so the command comes first.
 */
export function pluginBlocked(command: CommandState, plugin: PluginStatus): string | null {
  if (plugin.kind === "installed") return null;
  if (plugin.kind === "unknown") return plugin.error;
  if (command.kind !== "installed") return "Install the cluediff command first: the plugin's button runs it.";
  return null;
}
