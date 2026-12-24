import type { OpenRepos, PickedRepo, RepoId } from "./backend";

/**
 * Repo tabs (T170): one tab per open repository, in one window. Each tab
 * keeps its own comparison (see `RepoView` in `App.tsx`); this file holds
 * the list of tabs and the keys that switch between them. No React here:
 * tested.
 */

export interface RepoTabs {
  /** In the tabs' order. */
  tabs: readonly PickedRepo[];
  /** The tab shown; `null` only when there are none. */
  shown: RepoId | null;
}

export const NO_TABS: RepoTabs = { tabs: [], shown: null };

/** The tabs the backend has open (at start: those of the last run). */
export function fromOpen(open: OpenRepos): RepoTabs {
  const shown = open.repos.some((r) => r.id === open.shown) ? open.shown : (open.repos[0]?.id ?? null);
  return { tabs: open.repos, shown };
}

/**
 * After a folder was picked: shown, in a new last tab, or in its own tab if
 * it is already open (the backend gives the same folder the same id). When
 * its path leads to another folder than before, the new tab takes the old
 * one's place.
 */
export function withPicked(state: RepoTabs, picked: PickedRepo): RepoTabs {
  if (state.tabs.some((tab) => tab.id === picked.id)) {
    // The tab it replaces can still be there: another answer about it came first.
    return { tabs: state.tabs.filter((tab) => tab.id !== picked.replaces), shown: picked.id };
  }
  const replaced = state.tabs.some((tab) => tab.id === picked.replaces);
  const tabs = replaced
    ? state.tabs.map((tab) => (tab.id === picked.replaces ? picked : tab))
    : [...state.tabs, picked];
  return { tabs, shown: picked.id };
}

/**
 * After the tab `id` was closed: closing the tab shown shows the one after
 * it, else the one before (as browsers do); the last one closed leaves none.
 */
export function withClosed(state: RepoTabs, id: RepoId): RepoTabs {
  const at = state.tabs.findIndex((tab) => tab.id === id);
  if (at < 0) return state;
  const tabs = state.tabs.filter((tab) => tab.id !== id);
  if (state.shown !== id) return { tabs, shown: state.shown };
  const next = tabs[Math.min(at, tabs.length - 1)];
  return { tabs, shown: next?.id ?? null };
}

/** The keys of a key press that `tabKey` reads. */
export interface TabKeyEvent {
  key: string;
  /** Where the key is on the keyboard, whatever its layout (e.g. `Digit1`). */
  code: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

/**
 * The tab a key press shows, anywhere in the window, or `null` when it
 * isn't a tab key (or there are no tabs). `current` is the shown tab's
 * index. On every system: Ctrl+Tab and Ctrl+Shift+Tab, the next and the
 * one before, wrapping. With the system's command key (⌘ on a Mac, Ctrl
 * elsewhere): 1 to 8, that tab; 9, the last one (as browsers do); and on a
 * Mac ⌘⇧] and ⌘⇧[, the next and the one before.
 */
export function tabKey(event: TabKeyEvent, mac: boolean, count: number, current: number): number | null {
  if (count === 0 || event.altKey) return null;
  const from = current >= 0 && current < count ? current : 0;
  const next = (from + 1) % count;
  const before = (from - 1 + count) % count;
  if (event.key === "Tab" && event.ctrlKey && !event.metaKey) return event.shiftKey ? before : next;
  const command = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!command) return null;
  if (mac && event.shiftKey && event.code === "BracketRight") return next;
  if (mac && event.shiftKey && event.code === "BracketLeft") return before;
  const digit = /^Digit([1-9])$/.exec(event.code);
  if (!digit || event.shiftKey) return null;
  const n = Number(digit[1]);
  if (n === 9) return count - 1;
  return n <= count ? n - 1 : null;
}

/** Whether the app runs on a Mac (⌘ rather than Ctrl for the tab keys). */
export function onMac(platform: string): boolean {
  return /mac/i.test(platform);
}

/** The shortcut a tab shows in its tooltip: ⌘1 to ⌘8 for the first eight. */
export function tabShortcutLabel(index: number, mac: boolean): string | null {
  if (index < 0 || index > 7) return null;
  return mac ? `⌘${index + 1}` : `Ctrl+${index + 1}`;
}

/**
 * Runs the calls it is given one at a time, in the order given, whatever
 * each one's result: changes to the open tabs reach the backend in the
 * order the user made them (a slow close, then a click on another tab).
 */
export function oneAtATime(): <T>(call: () => Promise<T>) => Promise<T> {
  let last: Promise<unknown> = Promise.resolve();
  return (call) => {
    const done = last.then(call, call);
    last = done.catch(() => {});
    return done;
  };
}

/** What ⌘W and ⌘R do in the desktop app (Ctrl+W and Ctrl+R elsewhere). */
export type WindowKey = "close tab" | "refresh";

/**
 * The window key a key press is, or `null`: the system's command key (⌘ on
 * a Mac, Ctrl elsewhere) with W closes the tab shown (the window, with none
 * open), with R refreshes it like the Refresh button. Read by the letter the
 * key types, as menus do, so ⌘W follows the keyboard's layout. Only the
 * desktop app asks: a browser keeps those keys for its own tab.
 */
export function windowKey(event: TabKeyEvent, mac: boolean): WindowKey | null {
  const command = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!command || event.shiftKey || event.altKey) return null;
  switch (event.key.toLowerCase()) {
    case "w":
      return "close tab";
    case "r":
      return "refresh";
    default:
      return null;
  }
}
