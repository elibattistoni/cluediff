import type { ComparisonId, FileContent, FileContents } from "./backend";

/**
 * Refreshing on its own (T160): the backend watches the compared worktrees
 * and the git folder and says when something changed (`Backend.watch`).
 * The page then reloads the lists as a Refresh does, but the open file stays
 * on screen until the reader asks for the new one. No React here: tested.
 */

/** How often the page refreshes when nothing can be watched. */
export const POLL_MS = 10_000;

/**
 * Automatic refreshes, one at a time: a signal while one runs, or while
 * the window is hidden, waits, and several waiting signals make one refresh.
 */
export interface AutoState {
  /** An automatic refresh is loading. */
  running: boolean;
  /** A signal came while one ran or the window was hidden. */
  pending: boolean;
  hidden: boolean;
}

export const AUTO_IDLE: AutoState = { running: false, pending: false, hidden: false };

/**
 * - `signal`: the watch (or the poll timer) says something changed.
 * - `done`: the lists finished loading.
 * - `hidden`, `shown`: the window was hidden (e.g. minimised) or shown again.
 */
export type AutoEvent = "signal" | "done" | "hidden" | "shown";

/** The state after `event`, and whether to start an automatic refresh now. */
export function nextAuto(state: AutoState, event: AutoEvent): { state: AutoState; start: boolean } {
  const startNow = (s: AutoState) => ({ state: { ...s, running: true, pending: false }, start: true });
  const wait = (s: AutoState) => ({ state: s, start: false });
  switch (event) {
    case "signal":
      return state.running || state.hidden ? wait({ ...state, pending: true }) : startNow(state);
    case "done": {
      const after = { ...state, running: false };
      return after.pending && !after.hidden ? startNow(after) : wait(after);
    }
    case "hidden":
      return wait({ ...state, hidden: true });
    case "shown": {
      const after = { ...state, hidden: false };
      return after.pending && !after.running ? startNow(after) : wait(after);
    }
  }
}

/**
 * What the viewer shows: a changed file's diff, or an unchanged file under
 * "All". `key` is the file list's row key (`f:` or `u:` and the file's id).
 * A diff comes with the comparison it was read `from`: "ask why" asks about
 * the diff on screen, which may be older than the latest comparison.
 */
export type Viewed<D, U> =
  | { kind: "diff"; key: string; file: D; contents: FileContents; from: ComparisonId }
  | { kind: "unchanged"; key: string; node: U; content: FileContent };

/**
 * What the viewer keeps on screen after an automatic refresh, for the
 * choice it was made for (`choice`: the sides and the chosen file). A new
 * choice (another file, other sides) lets it go.
 */
export interface Held<D, U> {
  viewed: Viewed<D, U>;
  choice: string;
}

/**
 * What the viewer can't show yet: still `loading`; the file can't be read
 * (`error`); the list couldn't be compared again (`failed`).
 */
export type Unsettled = "loading" | "error" | "failed";

/**
 * How what the viewer would show now compares with what it holds:
 * - `waiting`: still loading; keep holding, without a note yet.
 * - `same`: the same file with the same content: let go, nothing to see.
 * - `changed`: the same file with other content ("File changed").
 * - `gone`: the file is no longer the one shown (e.g. no longer changed,
 *   or deleted: the list moved on to another file).
 * - `failed`: the refresh itself failed; the held file is the last known.
 * - `unreadable`: the file can't be read again; the held one is the last known.
 * After `failed` or `unreadable`, Reload compares again.
 */
export type Staleness = "waiting" | "same" | "changed" | "gone" | "failed" | "unreadable";

/** Whether Reload must compare again: there is nothing newer to show. */
export function retries(stale: Staleness | null): boolean {
  return stale === "failed" || stale === "unreadable";
}

/**
 * Compares the held view with `latest`, what the viewer would show now
 * (see `Unsettled`; `null` when no file would be shown).
 */
export function staleness<D, U>(held: Viewed<D, U>, latest: Viewed<D, U> | Unsettled | null): Staleness {
  if (latest === "loading") return "waiting";
  if (latest === "failed") return "failed";
  if (latest === null) return "gone";
  if (latest === "error") return "unreadable";
  if (latest.key !== held.key) return "gone";
  if (latest.kind === "diff" && held.kind === "diff") {
    return sameContent(latest.contents.old, held.contents.old) && sameContent(latest.contents.new, held.contents.new)
      ? "same"
      : "changed";
  }
  if (latest.kind === "unchanged" && held.kind === "unchanged") {
    return sameContent(latest.content, held.content) ? "same" : "changed";
  }
  return "changed";
}

/** Whether two contents are the same, as the viewer would show them. */
export function sameContent(a: FileContent, b: FileContent): boolean {
  switch (a.kind) {
    case "missing":
      return b.kind === "missing";
    case "text":
      return b.kind === "text" && a.text === b.text;
    case "binary":
    case "tooLarge":
      return b.kind === a.kind && a.size === b.size;
  }
}

/** What the note over a held file says. */
export function staleNote(stale: Staleness): string | null {
  if (stale === "changed") return "This file changed since it was shown.";
  if (stale === "gone") return "This file is no longer in the changed files.";
  if (stale === "failed") return "Couldn't compare again (see the file list): this file is as it was shown.";
  if (stale === "unreadable") return "Couldn't read this file again: it is as it was shown.";
  return null;
}
