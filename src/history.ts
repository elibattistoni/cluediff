import type { Branch, Commit, Side, Worktree } from "./backend";
import { type SideOption, sideKey, visibleText } from "./compare";

/**
 * Helpers for the History tab: which commits to list, what a commit
 * compares, and how its dates read. No React and no backend calls, so they
 * are easy to test.
 */

/** Commits asked for at once (Elisa's choice): the next page loads on scroll near the end. */
export const HISTORY_PAGE = 200;

/** One row of the History tab, in px: two lines (Elisa's choice). */
export const COMMIT_ROW_HEIGHT = 48;

/**
 * What a commit compares (Elisa's choice): A = its first parent (also for a
 * merge), B = the commit. A first commit has no parent: A is no files at all.
 */
export function commitSides(commit: Commit): { a: Side; b: Side } {
  const parent = commit.parents[0];
  return {
    a: parent === undefined ? { kind: "empty" } : { kind: "rev", rev: parent },
    b: { kind: "rev", rev: commit.id },
  };
}

/** The A option of a first commit: the empty side. */
export const NOTHING_LABEL = "Nothing (first commit)";

/**
 * The options a clicked commit puts in the A and B dropdowns, in a
 * "Commits" group (Elisa's choice): B is `<short id> <summary>`; A is its
 * first parent, with its summary when the list has it, or "Nothing (first
 * commit)".
 */
export function commitOptions(
  commit: Commit,
  parent: Commit | undefined,
): { a: SideOption; b: SideOption } {
  const { a, b } = commitSides(commit);
  const label = (c: Commit) => visibleText(`${c.shortId} ${c.summary}`);
  const parentId = commit.parents[0];
  return {
    a: {
      key: sideKey(a),
      label:
        parentId === undefined
          ? NOTHING_LABEL
          : parent?.id === parentId
            ? label(parent)
            : visibleText(parentId.slice(0, commit.shortId.length || 7)),
      group: "Commits",
      side: a,
      tags: [],
    },
    b: { key: sideKey(b), label: label(commit), group: "Commits", side: b, tags: [] },
  };
}

/**
 * The option a side's dropdown shows: the one chosen (a clicked commit's
 * option included), else the default. Also what "Back to …" names, so its
 * label is what the click restores, even after a Refresh removed the saved
 * branch (Codex review of PR #50, round 2).
 */
export function shownOption(
  chosen: string | null,
  commit: SideOption | null,
  options: readonly SideOption[],
  defaultKey: string | null,
): SideOption | undefined {
  const offered = commit ? [commit, ...options] : options;
  return offered.find((o) => o.key === chosen) ?? options.find((o) => o.key === defaultKey);
}

/**
 * The text of the button that brings back the A/B pair a History click
 * replaced: "Back to main → agent/fix-login". A side that had no choice
 * yet reads "—".
 */
export function backLabel(a: SideOption | undefined, b: SideOption | undefined): string {
  return `Back to ${a?.label ?? "—"} → ${b?.label ?? "—"}`;
}

/** One entry of the History tab's branch picker. */
export interface HistoryRev {
  /** Unique key; also the `rev` passed to `listCommits`. */
  key: string;
  label: string;
  group: "Worktrees" | "Local branches" | "Remote branches";
  tags: string[];
}

/**
 * What the History tab can list: the opened worktree's HEAD (the default,
 * Elisa's choice), then local and remote branches. A worktree's HEAD is
 * listed by its branch's ref when it has one, else by its commit; a
 * repository with no commits has nothing to list.
 */
export function historyRevs(worktrees: Worktree[], branches: Branch[]): HistoryRev[] {
  const opened = worktrees.find((w) => w.opened) ?? worktrees.find((w) => w.main);
  const revs: HistoryRev[] = [];
  const branchRef = (name: string) => branches.find((b) => !b.remote && b.name === name)?.refname;
  if (opened?.head) {
    const ref = opened.branch === null ? undefined : branchRef(opened.branch);
    revs.push({
      key: ref ?? opened.head,
      label: visibleText(opened.branch ?? `detached at ${opened.head.slice(0, 7)}`),
      group: "Worktrees",
      tags: ["opened"],
    });
  }
  for (const remote of [false, true]) {
    for (const b of branches.filter((x) => x.remote === remote)) {
      if (revs.some((r) => r.key === b.refname)) continue;
      revs.push({
        key: b.refname,
        label: visibleText(b.name),
        group: remote ? "Remote branches" : "Local branches",
        tags: b.current && !remote ? ["current"] : [],
      });
    }
  }
  return revs;
}

/**
 * The commits listed so far for one `rev`. Later pages ask for the first
 * page's newest commit with `skip`, so new commits on the branch don't shift
 * the pages (see `Backend.listCommits`).
 */
export interface CommitPages {
  /** The `rev` chosen in the branch picker. */
  rev: string;
  commits: Commit[];
  /** The last page was full: there may be more. */
  more: boolean;
}

/** The `rev` and `skip` of the next page. */
export function nextPage(pages: CommitPages): { rev: string; skip: number } {
  const pinned = pages.commits[0]?.id;
  return { rev: pinned ?? pages.rev, skip: pages.commits.length };
}

/** The pages with one more page added. */
export function addPage(pages: CommitPages, page: Commit[]): CommitPages {
  return { ...pages, commits: [...pages.commits, ...page], more: page.length >= HISTORY_PAGE };
}

/**
 * Whether two first pages list the same commits, in the same order: after a
 * Refresh that found nothing new, the later pages still follow and stay.
 */
export function samePage(a: readonly Commit[], b: readonly Commit[]): boolean {
  return a.length === b.length && a.every((c, i) => c.id === b[i].id);
}

/** Later pages, with what they were listed for. */
export interface KeptPages {
  repo: string;
  rev: string;
  /** The first page they follow, as it was loaded. */
  base: readonly Commit[];
}

/**
 * Whether later pages may still follow `firstPage` of `rev` in `repo`: the
 * same repository and branch, and the same first page (a Refresh that found
 * nothing new). After a Refresh, `tailMatches` then confirms what comes
 * after did not change either.
 */
export function keepsLaterPages(kept: KeptPages, repo: string, rev: string, firstPage: readonly Commit[]): boolean {
  if (kept.repo !== repo || kept.rev !== rev) return false;
  return kept.base === firstPage || samePage(kept.base, firstPage);
}

/**
 * What to ask git for to check the end of the loaded list after a Refresh:
 * the last loaded commit and the one after it, from the same pinned commit.
 */
export function tailRequest(pages: CommitPages): { rev: string; skip: number; limit: number } {
  const { rev, skip } = nextPage(pages);
  return { rev, skip: Math.max(skip - 1, 0), limit: 2 };
}

/**
 * Whether git's answer to `tailRequest` shows the loaded list still ends
 * the same way: the last loaded commit is where it was, and nothing follows
 * a list that had ended. A shallow clone cut shorter or fetched deeper, or a
 * rewritten history, fails it (Codex review of PR #50, rounds 1 and 2).
 */
export function tailMatches(pages: CommitPages, tail: readonly Commit[]): boolean {
  const last = pages.commits[pages.commits.length - 1] as Commit | undefined;
  if (!last) return tail.length === 0;
  return tail[0]?.id === last.id && (pages.more || tail.length === 1);
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/**
 * How long ago `date` (ISO 8601) was, short (Elisa's choice: "3 h ago"):
 * "just now", "5 min ago", "3 h ago", "2 days ago", "3 weeks ago", "4 months
 * ago", "2 years ago". A date in the future (a clock off) reads "just now".
 */
export function relativeDate(date: string, now: number): string {
  const then = Date.parse(date);
  if (Number.isNaN(then)) return "";
  const ago = now - then;
  const n = (unit: number) => Math.floor(ago / unit);
  const plural = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many} ago`;
  if (ago < MINUTE) return "just now";
  if (ago < HOUR) return `${n(MINUTE)} min ago`;
  if (ago < DAY) return `${n(HOUR)} h ago`;
  if (ago < 7 * DAY) return plural(n(DAY), "day", "days");
  if (ago < 30 * DAY) return plural(n(7 * DAY), "week", "weeks");
  if (ago < 365 * DAY) return plural(n(30 * DAY), "month", "months");
  return plural(n(365 * DAY), "year", "years");
}

const FULL_DATE = new Intl.DateTimeFormat("en-GB", {
  day: "numeric",
  month: "short",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

/** The date in full, in this computer's time zone, for the tooltip: "6 Dec 2026, 12:23". */
export function fullDate(date: string): string {
  const then = Date.parse(date);
  return Number.isNaN(then) ? date : FULL_DATE.format(then);
}
