import type { Branch, BranchBase, Commit, MergedBranch, Side, Worktree } from "./backend";
import { type SideOption, branchLabel, shortLabel, sideKey, splitPath, trunkAt, visibleBranch, visibleText } from "./compare";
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
  return `Back to ${a ? shortLabel(a) : "—"} → ${b ? shortLabel(b) : "—"}`;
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

/** The branches merged into a trunk, or maybe merged (`unclear`), by full ref (see `Backend.mergedBranches`). */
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
 * tagged "merged", unless that is unclear.
 */
export function historyRevs(worktrees: Worktree[], branches: Branch[], merged: MergedMap = NO_MERGED): HistoryRev[] {
  const opened = worktrees.find((w) => w.opened) ?? worktrees.find((w) => w.main);
  const revs: HistoryRev[] = [];
  const branchRef = (name: string) => branches.find((b) => !b.remote && b.name === name)?.refname;
  const mergedTag = (key: string) => (merged.get(key)?.unclear === false ? [MERGED_TAG] : []);
  if (opened?.head) {
    const ref = opened.branch === null ? undefined : branchRef(opened.branch);
    const key = ref ?? opened.head;
    revs.push({
      key,
      label: visibleBranch(opened.branch ?? `detached at ${opened.head.slice(0, 7)}`),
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
        label: visibleBranch(b.name),
        group: remote ? "Remote branches" : "Local branches",
        tags: [...(b.current && !remote ? ["current"] : []), ...mergedTag(b.refname)],
        commit: b.commit,
      });
    }
  }
  return revs;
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
 * What the History tab says instead of where the branch split off, when it
 * is merged into a trunk: all its commits there, or all its changes for a
 * squash merge. When it may never have had a commit of its own (CD-476),
 * words that are true either way, unless its base is known (`based`: chosen
 * by hand, or found). `null` otherwise.
 */
export function mergedNote(rev: HistoryRev, merged: MergedMap, based = false): string | null {
  const found = merged.get(rev.key);
  if (!found) return null;
  if (found.unclear) return based ? null : `No commits that ${branchLabel(found.into)} doesn't have.`;
  return found.squashed
    ? `Squash-merged into ${branchLabel(found.into)}: all its changes are there.`
    : `Merged into ${branchLabel(found.into)}: all its commits are there.`;
}

/**
 * Where a branch with no commits of its own yet starts: at the tip of a
 * trunk, which the backend gives no base for (once the trunk moves on, it
 * does). `null` when it isn't at one,
 * and for a trunk itself.
 */
export function evenBase(rev: HistoryRev, revs: readonly HistoryRev[]): BranchBase | null {
  const tips = revs.map((r) => ({ refname: r.key, commit: r.commit }));
  const trunk = trunkAt(rev.commit, rev.key, tips);
  return trunk === undefined ? null : { base: trunk, fork: rev.commit, synced: false, only: [], more: false };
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

/** The branch names on one commit's row (CD-474). */
export interface RowNames {
  /** At most two, in order: the shown branch, the one A names, other local ones, remote ones. */
  names: RowName[];
  /** The labels of the others, behind "+N". */
  more: string[];
  /** Every label, for the row's tooltip and screen readers: "main (shown), origin/main". */
  all: string;
}

/** One name on a row: a branch, with its copies on remotes when they are at the same commit. */
export interface RowName {
  refname: string;
  label: string;
  /** The branch the list shows. */
  shown: boolean;
  /** The labels of its copies on remotes ("origin/main"): one name with a cloud stands for all. */
  twins: string[];
}

/** The most names a row shows; the others are behind "+N". */
const ROW_NAMES = 2;

/**
 * The branch names on each commit that has some, by commit id: from the
 * branches already listed, no git call. `shown` is the branch the list
 * shows, `named` the one A names (full refs).
 *
 * A local branch and its copy on a remote (`main`, `origin/main`) at the
 * same commit are one name; not when the copy is the branch shown, which
 * keeps its own.
 */
export function namesByCommit(
  revs: readonly HistoryRev[],
  shown: string | undefined,
  named: string | undefined,
): ReadonlyMap<string, RowNames> {
  const byCommit = new Map<string, HistoryRev[]>();
  for (const rev of revs) {
    if (!isBranchRev(rev)) continue;
    const at = byCommit.get(rev.commit);
    if (at) at.push(rev);
    else byCommit.set(rev.commit, [rev]);
  }
  const rows = new Map<string, RowNames>();
  for (const [commit, here] of byCommit) {
    const local = (r: HistoryRev) => r.key.startsWith("refs/heads/");
    const copyOf = (r: HistoryRev) => `refs/heads/${r.key.replace(/^refs\/remotes\/[^/]+\//, "")}`;
    const locals = new Set(here.filter(local).map((r) => r.key));
    const copies = new Map<string, HistoryRev[]>();
    const alone: HistoryRev[] = [];
    for (const r of here) {
      const of = local(r) ? undefined : copyOf(r);
      if (of === undefined || r.key === shown || !locals.has(of)) alone.push(r);
      else copies.set(of, [...(copies.get(of) ?? []), r]);
    }
    const names = alone
      .map((r) => {
        const twins = copies.get(r.key) ?? [];
        const isNamed = named !== undefined && (r.key === named || twins.some((t) => t.key === named));
        return {
          rank: r.key === shown ? 0 : isNamed ? 1 : local(r) ? 2 : 3,
          name: {
            refname: r.key,
            label: branchLabel(r.key),
            shown: r.key === shown,
            twins: twins.map((t) => branchLabel(t.key)),
          },
        };
      })
      // Stable: the branches' own order within a rank.
      .sort((x, y) => x.rank - y.rank)
      .map((x) => x.name);
    const labels = (list: RowName[]) => list.flatMap((n) => [n.shown ? `${n.label} (shown)` : n.label, ...n.twins]);
    rows.set(commit, {
      names: names.slice(0, ROW_NAMES),
      more: labels(names.slice(ROW_NAMES)),
      all: labels(names).join(", "),
    });
  }
  return rows;
}

/** The entry the list shows: the one picked, else (none, or no longer offered) the first. */
export function shownRev(revs: readonly HistoryRev[], chosen: string | null): HistoryRev | undefined {
  return revs.find((r) => r.key === chosen) ?? revs[0];
}

/** The folder a History entry is checked out in, if any: the one with its uncommitted changes. */
export function folderOf(rev: HistoryRev | undefined, worktrees: readonly Worktree[]): Worktree | null {
  if (!rev) return null;
  const at = worktrees.find((w) =>
    w.branch === null ? w.opened && w.head === rev.key : w.head !== null && `refs/heads/${w.branch}` === rev.key,
  );
  return at ?? null;
}

/**
 * What is known of a folder's uncommitted changes: `none` also for a branch
 * without a folder; `unknown` until git answers.
 */
export type FolderChanges =
  | { kind: "none" }
  | { kind: "unknown" }
  | { kind: "some"; count: number }
  | { kind: "error"; error: string };

/** The key of the "Uncommitted changes" row; no commit id looks like it. */
export const UNCOMMITTED_KEY = "uncommitted";

/** Whether the list starts with an "Uncommitted changes" row: never for 0 files, but kept when git fails. */
export function hasFolderRow(changes: FolderChanges): boolean {
  return changes.kind === "some" || changes.kind === "error";
}

/** The second line of that row. */
export function folderChangesText(changes: FolderChanges): string {
  if (changes.kind !== "some") return "Couldn't check for changes";
  return `${changes.count.toLocaleString("en-US")} ${changes.count === 1 ? "file" : "files"} · not committed yet`;
}

/** Its tooltip, with git's message when it failed. */
export function folderChangesTitle(folder: Worktree, changes: FolderChanges): string {
  const name = visibleText(splitPath(folder.path).name);
  const what = `Changes in ${name} that aren't in a commit yet. Click to compare them with the last commit.`;
  return changes.kind === "error" ? `${what}\nCouldn't check for changes: ${changes.error}` : what;
}

/**
 * The row a side of the comparison is on: a commit's id, or
 * `UNCOMMITTED_KEY` for the shown branch's `folder` when that row is there
 * (else the folder's last commit). `null` when it is nowhere, or not known
 * yet. The id may be of a commit the list doesn't hold.
 */
export function sideRow(
  side: Side | undefined,
  revs: readonly HistoryRev[],
  worktrees: readonly Worktree[],
  folder: Worktree | null,
  changes: FolderChanges,
): string | null {
  switch (side?.kind) {
    case "rev":
      return revs.find((r) => r.key === side.rev)?.commit ?? side.rev;
    case "worktree":
      if (side.path === folder?.path) {
        if (changes.kind === "unknown") return null;
        if (hasFolderRow(changes)) return UNCOMMITTED_KEY;
      }
      return worktrees.find((w) => w.path === side.path)?.head ?? null;
    default:
      return null;
  }
}

/** What a row's badges say, for screen readers and its tooltip; `null` without one. */
export function badgeText(a: boolean, b: boolean, isCommit: boolean): string | null {
  if (a && b) return isCommit ? "A and B are both this commit" : "A and B are both here";
  if (a) return isCommit ? "A is this commit" : "A is here";
  return b ? "B is here" : null;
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
