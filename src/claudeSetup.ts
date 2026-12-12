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
 * The Terminal lines, when the user may not change the command's folder
 * without a password; empty when the buttons can do it. Which apply comes
 * from what is at the link (Rust `install::terminal`).
 */
export function terminalLines(
  state: CommandState,
  terminal: UseWithClaude["command"]["terminal"],
): TerminalLine[] {
  if (terminal === null) return [];
  const lines: TerminalLine[] = [];
  if (terminal.install !== null) lines.push({ label: "To install it:", line: terminal.install });
  if (terminal.remove !== null) {
    const label =
      state.kind === "otherApp" ? "First remove the link to the other copy, then install it here:" : "To remove it:";
    lines.push({ label, line: terminal.remove });
  }
  return lines;
}

/**
 * Why the plugin can't be installed now, or `null` when it can. Its button
 * runs the command, so the command comes first.
 */
export function pluginBlocked(command: CommandState, plugin: PluginStatus): string | null {
  if (plugin.kind === "installed" || plugin.kind === "turnedOff") return null;
  if (plugin.kind === "unknown") return plugin.error;
  if (command.kind !== "installed") return "Install the cluediff command first: the plugin's button runs it.";
  return null;
}

/**
 * Applies only the answer to the latest request: an earlier one that comes
 * back later is dropped. `invalidate` drops every request still waiting
 * (e.g. when an install starts, the state read before it is out of date).
 */
export function latestOnly<T>() {
  let last = 0;
  return {
    invalidate: () => {
      last += 1;
    },
    track: (request: Promise<T>, onValue: (value: T) => void, onError: (error: unknown) => void) => {
      last += 1;
      const mine = last;
      return request.then(
        (value) => {
          if (mine === last) onValue(value);
        },
        (error: unknown) => {
          if (mine === last) onError(error);
        },
      );
    },
  };
}
