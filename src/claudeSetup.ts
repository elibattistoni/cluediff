import type { CommandState, PluginStatus } from "./backend";

/** What the panel says about the `cluediff` command, at `link`. */
export function commandLine(state: CommandState, link: string): string {
  switch (state.kind) {
    case "installed":
      return `Installed at ${link}.`;
    case "missing":
      return `Not installed. ClueDiff links it at ${link}; macOS may ask for your password.`;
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
