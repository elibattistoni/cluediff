import type { AgentKind, Backend, CommandState, PluginStatus, UseWithAgents } from "./backend";

/**
 * A section's state at a glance, next to its heading (CD-418): `on` when it's
 * set up and working.
 */
export interface Pill {
  label: string;
  on: boolean;
}

/** The command's label. */
export function commandPill(state: CommandState): Pill {
  switch (state.kind) {
    case "installed":
      return { label: "Installed", on: true };
    case "missing":
      return { label: "Not installed", on: false };
    case "otherApp":
      return { label: "Another copy", on: false };
    case "taken":
      return { label: "Name taken", on: false };
  }
}

/** A plugin's label; `null` while its agent hasn't answered yet. */
export function pluginPill(status: PluginStatus | null): Pill {
  if (status === null) return { label: "Checking…", on: false };
  switch (status.kind) {
    case "installed":
      return { label: "Installed", on: true };
    case "outdated":
      return { label: "Update available", on: false };
    case "turnedOff":
      return { label: "Turned off", on: false };
    case "missing":
      return { label: "Not installed", on: false };
    case "unavailable":
      return { label: "Not available", on: false };
    case "unknown":
      return { label: "Unknown", on: false };
  }
}

/**
 * What the panel says about the `cluediff` command at `link`, when the label
 * isn't enough; `null` when it is (the link itself is in Details).
 */
export function commandNote(state: CommandState, link: string): string | null {
  switch (state.kind) {
    case "installed":
    case "missing":
      return null;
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
  terminal: UseWithAgents["command"]["terminal"],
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
 * What stands in the way of the Install or Update plugin button: an error to show, a
 * hint under the disabled button (a normal step still to do, not an error:
 * both skills need the shared command), or `null` when it can be pressed.
 */
export type PluginBlock = null | { error: string } | { hint: string };

export function pluginBlocked(command: CommandState, plugin: PluginStatus | null): PluginBlock {
  if (plugin === null || plugin.kind === "installed" || plugin.kind === "turnedOff") return null;
  if (plugin.kind === "unknown" || plugin.kind === "unavailable") return { error: plugin.error };
  if (command.kind !== "installed") return { hint: "Needs the terminal command" };
  return null;
}

/** The command that removes the plugin, shown in its Details (checked with each CLI). */
export function removePlugin(agent: AgentKind, pluginId: string): string {
  return agent === "claude"
    ? `claude plugin uninstall ${pluginId} --scope user`
    : `codex plugin remove ${pluginId}`;
}

/** The command of the Environment action that opens a ChatGPT app chat's worktree. */
export const ENVIRONMENT_ACTION = 'cluediff "$PWD"';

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

/** Reads something slow, one read at a time (see `oneAtATime`). */
export interface Reader<T> {
  /** The read still running, or a new one. */
  read: () => Promise<T>;
  /** A read that starts after this call: once the one running has ended. */
  readAgain: () => Promise<T>;
}

/** Never two `start`s at once, however often it is asked (CD-421). */
export function oneAtATime<T>(start: () => Promise<T>): Reader<T> {
  let running: Promise<T> | null = null;
  let next: Promise<T> | null = null;
  const begin = () => {
    running = start().finally(() => {
      running = null;
    });
    return running;
  };
  const readAgain = () => {
    if (next !== null) return next;
    if (running === null) return begin();
    const after = () => {
      next = null;
      return begin();
    };
    next = running.then(after, after);
    return next;
  };
  return { read: () => next ?? running ?? begin(), readAgain };
}

type PluginReaders = Record<AgentKind, Reader<PluginStatus>>;
const pluginReaders = new WeakMap<Backend, PluginReaders>();

/**
 * Each agent's plugin status, one lookup at a time per agent. Kept outside
 * the panel: closed and opened again, it waits for the lookup still running.
 */
export function pluginReadersOf(backend: Backend): PluginReaders {
  let readers = pluginReaders.get(backend);
  if (readers === undefined) {
    readers = {
      claude: oneAtATime(() => backend.pluginStatus("claude")),
      codex: oneAtATime(() => backend.pluginStatus("codex")),
    };
    pluginReaders.set(backend, readers);
  }
  return readers;
}
