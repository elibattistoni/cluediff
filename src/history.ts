import type { Branch, BranchBase, Commit, MergedBranch, Side, Worktree } from "./backend";
import { type SideOption, sideKey, visibleText } from "./compare";
import type { LaneOptions } from "./graph/lanes";

/**
 * Helpers for the History tab: which commits to list, what a commit
 * compares, and how its dates read. No React and no backend calls, so they
 * are easy to test.
 */

/** Commits asked for at once (Elisa's choice): the next page loads on scroll near the end. */
export const HISTORY_PAGE = 200;

/** One row of the History tab, in px: two lines (Elisa's choice). */
export const COMMIT_ROW_HEIGHT = 48;

/** The git graph's most lanes (Elisa's choice, 7 Dec 2026): 6 × 12 px = 72 px at most. */
export const GRAPH_MAX_LANES = 6;

/**
 * The git graph's limits (Elisa's choice, 7 Dec 2026): at most
 * `GRAPH_MAX_LANES` lanes, and a line that passes 40 rows without reaching
 * its commit is cut with an arrow. See docs/git-graph.md.
 */
export const GRAPH_OPTIONS: LaneOptions = { maxLanes: GRAPH_MAX_LANES, cutAfter: 40 };

/**
 * The graph column's width, in lanes: as wide as the widest row laid out
 * so far (a history without branches takes one lane), at most
 * `GRAPH_MAX_LANES`; a merge of more parents than that is cut at the edge.
 */
export function graphLanes(widest: number): number {
  return Math.min(Math.max(widest, 1), GRAPH_MAX_LANES);
}

/** The tooltip's line for a merge, which the graph shows as a ring: "Merge of 2 parents". */
export function mergeText(commit: Commit): string | null {
  return commit.parents.length > 1 ? `Merge of ${commit.parents.length} parents` : null;
}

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
  /** The commit it is at. */
  commit: string;
}

/** The branches merged into a trunk, by full ref (see `Backend.mergedBranches`). */
export type MergedMap = ReadonlyMap<string, MergedBranch>;

/** No branch merged, or not known yet. */
export const NO_MERGED: MergedMap = new Map();

/** The tag a merged branch gets in the History and A/B pickers. */
export const MERGED_TAG = "merged";

/**
 * What the History tab can list: the opened worktree's HEAD (the default,
 * Elisa's choice), then local and remote branches. A worktree's HEAD is
 * listed by its branch's ref when it has one, else by its commit; a
 * repository with no commits has nothing to list. A branch in `merged` is
 * tagged "merged".
 */
export function historyRevs(worktrees: Worktree[], branches: Branch[], merged: MergedMap = NO_MERGED): HistoryRev[] {
  const opened = worktrees.find((w) => w.opened) ?? worktrees.find((w) => w.main);
  const revs: HistoryRev[] = [];
  const branchRef = (name: string) => branches.find((b) => !b.remote && b.name === name)?.refname;
  const mergedTag = (key: string) => (merged.has(key) ? [MERGED_TAG] : []);
  if (opened?.head) {
    const ref = opened.branch === null ? undefined : branchRef(opened.branch);
    const key = ref ?? opened.head;
    revs.push({
      key,
      label: visibleText(opened.branch ?? `detached at ${opened.head.slice(0, 7)}`),
      group: "Worktrees",
      tags: ["opened", ...mergedTag(key)],
      commit: opened.head,
    });
  }
  for (const remote of [false, true]) {
    for (const b of branches.filter((x) => x.remote === remote)) {
      if (revs.some((r) => r.key === b.refname)) continue;
      revs.push({
        key: b.refname,
        label: visibleText(b.name),
        group: remote ? "Remote branches" : "Local branches",
        tags: [...(b.current && !remote ? ["current"] : []), ...mergedTag(b.refname)],
        commit: b.commit,
      });
    }
  }
  return revs;
}

/** Branch names other branches are merged into, as the backend's. */
const TRUNKS = ["main", "master"];

/** A branch's name for display, from its full ref: "main", "origin/main". */
export function branchLabel(refname: string): string {
  return visibleText(refname.replace(/^refs\/(heads|remotes)\//, ""));
}

/** Whether `refname` is `main` or `master`, local or of a remote. */
export function isTrunk(refname: string): boolean {
  const local = refname.match(/^refs\/heads\/(.*)$/);
  const remote = refname.match(/^refs\/remotes\/[^/]+\/(.*)$/);
  const name = local?.[1] ?? remote?.[1];
  return name !== undefined && TRUNKS.includes(name);
}

/**
 * Whether a History entry is a branch: its key is a full branch ref. The
 * opened worktree's branch is one too, though the picker lists it under
 * "Worktrees"; a detached worktree's key is a commit id.
 */
export function isBranchRev(rev: HistoryRev): boolean {
  return /^refs\/(heads|remotes)\//.test(rev.key);
}

/**
 * What the History tab says instead of where the branch split off: it is
 * merged into a trunk (all its commits there, or all its changes for a
 * squash merge), or it sits at a trunk's tip with no commits of its own yet
 * (Elisa's choice, 6 Dec 2026). `null` otherwise.
 */
export type BranchNote =
  | { kind: "merged"; into: string; squashed: boolean }
  | { kind: "even"; trunk: string };

export function branchNote(rev: HistoryRev, revs: readonly HistoryRev[], merged: MergedMap): BranchNote | null {
  const found = merged.get(rev.key);
  if (found) return { kind: "merged", into: found.into, squashed: found.squashed };
  if (isTrunk(rev.key)) return null;
  // The opened worktree's branch sits under "Worktrees" but is a trunk too.
  const trunk = revs.find((r) => isTrunk(r.key) && r.commit === rev.commit);
  return trunk ? { kind: "even", trunk: trunk.key } : null;
}

/** The sentence of a `BranchNote`, e.g. "Merged into main: all its commits are there." */
export function noteText(note: BranchNote): string {
  switch (note.kind) {
    case "merged":
      return note.squashed
        ? `Squash-merged into ${branchLabel(note.into)}: all its changes are there.`
        : `Merged into ${branchLabel(note.into)}: all its commits are there.`;
    case "even":
      return `No commits of its own yet: at the tip of ${branchLabel(note.trunk)}.`;
  }
}

/** "Branched from" or, after the base was merged in, "Last synced with". */
export function forkWords(base: BranchBase): string {
  return base.synced ? "Last synced with" : "Branched from";
}

/** How many commits are only on the branch: "3", "10,000+" when cut. */
export function onlyCount(base: BranchBase): string {
  return `${base.only.length.toLocaleString("en-US")}${base.more ? "+" : ""}`;
}

/** "3 commits only on this branch", "10,000+ commits …" when cut. */
export function onlyText(base: BranchBase): string {
  return `${onlyCount(base)} ${base.only.length === 1 && !base.more ? "commit" : "commits"} only on this branch`;
}

/** Where the bases chosen by hand are kept (Elisa's choice: across restarts). */
export const BASES_KEY = "cluediff.historyBases";

/** Bases chosen by hand: per repository (its main worktree's path), per branch. */
export type ChosenBases = Readonly<Record<string, Readonly<Record<string, string>>>>;

/** The kept bases; nothing when there are none or they don't read as such. */
export function readBases(text: string | null): ChosenBases {
  if (text === null) return {};
  try {
    const parsed: unknown = JSON.parse(text);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return {};
    const bases: Record<string, Record<string, string>> = {};
    for (const [repo, chosen] of Object.entries(parsed)) {
      if (typeof chosen !== "object" || chosen === null || Array.isArray(chosen)) continue;
      const kept = Object.entries(chosen).filter((e): e is [string, string] => typeof e[1] === "string");
      if (kept.length > 0) bases[repo] = Object.fromEntries(kept);
    }
    return bases;
  } catch {
    return {};
  }
}

/** `bases` with `rev`'s base in `repo` set to `base`, or back to automatic with `null`. */
export function withBase(bases: ChosenBases, repo: string, rev: string, base: string | null): ChosenBases {
  const { [rev]: _, ...others } = bases[repo] ?? {};
  const chosen = base === null ? others : { ...others, [rev]: base };
  const { [repo]: __, ...rest } = bases;
  return Object.keys(chosen).length > 0 ? { ...rest, [repo]: chosen } : rest;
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
 * Refresh that found nothing new, the later pages still follow and stay. A
 * commit whose `shallow` mark changed (a shallow clone fetched deeper) makes
 * it another page (Codex review of PR #54).
 */
export function samePage(a: readonly Commit[], b: readonly Commit[]): boolean {
  return a.length === b.length && a.every((c, i) => c.id === b[i].id && c.shallow === b[i].shallow);
}

/** Later pages, with what they were listed for. */
export interface KeptPages {
  repo: string;
  rev: string;
  /** The first page they follow, as it was loaded. */
  base: readonly Commit[];
  /** The whole list, the first page included. */
  pages: { commits: readonly Commit[] };
}

/**
 * Whether later pages may still follow `firstPage` of `rev` in `repo`: the
 * same repository and branch, and the same first page (a Refresh that found
 * nothing new). After a Refresh, `tailMatches` then confirms what comes
 * after did not change either.
 *
 * A Refresh drops them when the list holds a commit where a shallow clone
 * cut the history: fetching deeper can add lines anywhere below such a cut,
 * which neither check sees (Codex review of PR #54, round 2). Only there can
 * the cut move, so other lists keep their pages.
 */
export function keepsLaterPages(kept: KeptPages, repo: string, rev: string, firstPage: readonly Commit[]): boolean {
  if (kept.repo !== repo || kept.rev !== rev) return false;
  if (kept.base === firstPage) return true;
  return samePage(kept.base, firstPage) && !kept.pages.commits.some((c) => c.shallow);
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
 * the same way: the last loaded commit is where it was, with the same
 * `shallow` mark, and nothing follows a list that had ended. A shallow
 * clone cut shorter or fetched deeper, or a rewritten history, fails it
 * (Codex review of PR #50, rounds 1 and 2; the mark: PR #54).
 */
export function tailMatches(pages: CommitPages, tail: readonly Commit[]): boolean {
  const last = pages.commits[pages.commits.length - 1] as Commit | undefined;
  if (!last) return tail.length === 0;
  return tail[0]?.id === last.id && tail[0].shallow === last.shallow && (pages.more || tail.length === 1);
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
