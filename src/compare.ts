import type { Chunk } from "@codemirror/merge";
import type { Backend, RepoId, Branch, BranchBase, ChangedFile, ChangedFiles, FileContent, FileId, Side, Worktree } from "./backend";
import type { GroupMarks } from "./lineDiff";

/**
 * Helpers for the comparison screen: the A/B choices, their defaults and
 * labels. No React and no backend calls, so they are easy to test.
 */

/** One entry of the A or B dropdown. */
export interface SideOption {
  /** Unique key, used as the `<option>` value. */
  key: string;
  label: string;
  /** The sentence that explains a fixed commit; without one, the tooltip is the label. */
  tooltip?: string;
  /** A fixed commit in words (CD-474): what `label` says, in parts. */
  words?: CommitWords;
  /** The full ref of the branch those words name, if any: History shows it before others. */
  names?: string;
  /** "Commits": a commit clicked in the History tab, or its parent. */
  group: "Commits" | "Worktrees" | "Local branches" | "Remote branches";
  side: Side;
  /**
   * Short words shown next to the label in the menu: "opened" (the worktree
   * of the picked folder), "main worktree", "current" (the branch checked
   * out there), "merged" (merged into `main` or `master`).
   */
  tags: string[];
}

/**
 * A fixed commit in words: "main · start of this branch · 4c1d9e2". The name
 * comes first, so it stays when the label is cut at its end.
 */
export interface CommitWords {
  /** The branch the commit is on, or the short id itself (a detached commit). */
  name: string;
  /** What the commit is to the folder reviewed, e.g. "start of this branch". */
  role: string;
  /** The short id; `null` when `name` is it. */
  id: string | null;
}

/** An option's label without the commit id, for above the diff and "Back to …". */
export function shortLabel(option: SideOption): string {
  return option.words ? `${option.words.name} · ${option.words.role}` : option.label;
}

/** The most characters of a label the comparison bar shows (`.side-picker`, 48ch). */
const BAR_CHARS = 48;

/** The tooltip of a side in the bar: a label too long for it is given in full first. */
export function sideTitle(option: SideOption): string {
  if (option.tooltip === undefined) return option.label;
  return option.label.length > BAR_CHARS ? `${option.label}\n${option.tooltip}` : option.tooltip;
}

/** Branch names other branches are merged into, as the backend's. */
const TRUNKS = ["main", "master"];

/** A branch's name for display, from its full ref: "main", "origin/main". */
export function branchLabel(refname: string): string {
  return visibleBranch(refname.replace(/^refs\/(heads|remotes)\//, ""));
}

/** Whether `refname` is `main` or `master`, local or of a remote. */
export function isTrunk(refname: string): boolean {
  const local = refname.match(/^refs\/heads\/(.*)$/);
  const remote = refname.match(/^refs\/remotes\/[^/]+\/(.*)$/);
  const name = local?.[1] ?? remote?.[1];
  return name !== undefined && TRUNKS.includes(name);
}

/**
 * The trunk whose newest commit is `commit`, local before remote: where a
 * branch with no commits of its own starts. `undefined` when none is there,
 * and for a trunk itself (`own`, a full ref), which starts from nothing.
 */
export function trunkAt(commit: string, own: string | null, refs: readonly BranchTip[]): string | undefined {
  if (own !== null && isTrunk(own)) return undefined;
  const trunks = refs.filter((r) => r.commit === commit && isTrunk(r.refname));
  return (trunks.find((r) => r.refname.startsWith("refs/heads/")) ?? trunks[0])?.refname;
}

/** A branch, by its full ref, and its newest commit. */
export interface BranchTip {
  refname: string;
  commit: string;
}

/**
 * Characters that are invisible or change the reading direction, by Unicode's
 * own categories rather than a hand-made list: control characters (including
 * line breaks), format characters (bidirectional marks, overrides and
 * isolates, zero-width characters, the byte order mark, the soft hyphen, tag
 * characters) and every other "default ignorable" one (variation selectors,
 * Hangul fillers). Plus `⟨` itself, so a name can't fake a marker.
 */
const HIDDEN_CHARS = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}⟨]/gu;

/**
 * Text from the repository (file, branch and folder names, git errors) made
 * safe to display: each hidden or direction-changing character becomes a
 * visible `⟨U+202E⟩`, so a name like `invoice<U+202E>fdp.exe` can't pass for
 * `invoiceexe.pdf`. A literal `⟨` becomes `⟨U+27E8⟩`, so the text `⟨U+200B⟩`
 * in a name still looks different from a real zero-width space. For display only: git calls keep the original value.
 */
export function visibleText(text: string): string {
  return text.replace(HIDDEN_CHARS, marker);
}

/**
 * A branch's name made safe to display: `visibleText`, and every other space
 * as a marker too. Git refuses only the plain one, so a branch could
 * else be named like one of A's labels ("main · start of this branch").
 */
export function visibleBranch(name: string): string {
  return visibleText(name).replace(/(?! )\p{Zs}/gu, marker);
}

/** `⟨U+202E⟩` */
function marker(c: string): string {
  const code = c.codePointAt(0) ?? 0;
  return `⟨U+${code.toString(16).toUpperCase().padStart(4, "0")}⟩`;
}

/** Key of a side: `wt:<path>`, `rev:<rev>` or `empty`. */
export function sideKey(side: Side): string {
  switch (side.kind) {
    case "worktree":
      return `wt:${side.path}`;
    case "rev":
      return `rev:${side.rev}`;
    case "empty":
      return "empty";
  }
}

/**
 * Worktrees first (main first), then local, then remote branches. A branch
 * in `merged` (full refs), and a worktree on one, is tagged "merged", unless
 * that is unclear:
 * comparing `main` with it shows `main`'s newer changes undone.
 */
export function sideOptions(
  worktrees: Worktree[],
  branches: Branch[],
  merged: ReadonlyMap<string, { unclear: boolean }> = new Map(),
): SideOption[] {
  const mergedTag = (refname: string) => (merged.get(refname)?.unclear === false ? ["merged"] : []);
  const fromWorktree = (w: Worktree): SideOption => {
    const side: Side = { kind: "worktree", path: w.path };
    const what = w.branch ?? (w.head ? `detached at ${w.head.slice(0, 7)}` : "no commits");
    const label = `${visibleBranch(what)} · ${visibleText(splitPath(w.path).name)}`;
    const tags = [w.opened && "opened", w.main && "main worktree"].filter((t) => t !== false);
    if (w.branch !== null) tags.push(...mergedTag(`refs/heads/${w.branch}`));
    return { key: sideKey(side), label, group: "Worktrees", side, tags };
  };
  const fromBranch = (b: Branch): SideOption => {
    const side: Side = { kind: "rev", rev: b.refname };
    return {
      key: sideKey(side),
      label: visibleBranch(b.name),
      group: b.remote ? "Remote branches" : "Local branches",
      side,
      tags: [...(b.current && !b.remote ? ["current"] : []), ...mergedTag(b.refname)],
    };
  };
  return [
    ...worktrees.map(fromWorktree),
    ...branches.filter((b) => !b.remote).map(fromBranch),
    ...branches.filter((b) => b.remote).map(fromBranch),
  ];
}

/**
 * A for a worktree without commits: no files at all, so everything in the
 * worktree shows as added.
 */
export const NO_COMMITS: SideOption = {
  key: sideKey({ kind: "empty" }),
  label: "Nothing (no commits yet)",
  group: "Commits",
  side: { kind: "empty" },
  tags: [],
};

/**
 * A dropdown's options headed by `first`, if any, which replaces the one
 * with its key: two "Nothing" options would be the same choice twice.
 */
export function headedBy(first: SideOption | null, options: SideOption[]): SideOption[] {
  return first ? [first, ...options.filter((o) => o.key !== first.key)] : options;
}

/**
 * Default comparison: A = the `main` branch (else `master`, else the main
 * worktree's branch, else the first local branch); B = the worktree that
 * holds the opened folder, as git says (else the main worktree). Keys of
 * `options`, or `null` when there is nothing to pick.
 *
 * When B has no commits, A is `NO_COMMITS`: another branch would look like
 * what B started from. `startedEmpty`: B had none when the tab opened. A
 * then stays so after the first commit (Elisa's choice), or the new files
 * would leave the comparison.
 */
export function defaultSides(
  worktrees: Worktree[],
  branches: Branch[],
  startedEmpty = false,
): { a: string | null; b: string | null } {
  const local = branches.filter((b) => !b.remote);
  const mainWorktree = worktrees.find((w) => w.main);
  const branchA =
    local.find((b) => b.name === "main") ??
    local.find((b) => b.name === "master") ??
    local.find((b) => b.name === mainWorktree?.branch) ??
    local[0];
  const worktreeB = worktrees.find((w) => w.opened) ?? mainWorktree;
  const b = worktreeB ? sideKey({ kind: "worktree", path: worktreeB.path }) : null;
  if (startedEmpty || worktreeB?.head === null) return { a: NO_COMMITS.key, b };
  return {
    a: branchA ? sideKey({ kind: "rev", rev: branchA.refname }) : null,
    b,
  };
}

/**
 * A for a worktree opened from outside the app (the `cluediff` command):
 * what the worktree started from, so the comparison shows only its own
 * changes. Not `main`, the usual default: the local one is often behind the
 * one the worktree was created from, and what others merged in between would
 * look like the worktree's changes. An option for A's "Commits" group:
 *
 * - The branch split off from a base: that commit, "main · start of this
 *   branch". Once the base was merged in: "main · last synced".
 * - No commits of its own yet, at the tip of a trunk (`branches`): that
 *   commit too, named after the trunk. The branch's own name would be on
 *   both sides (CD-473).
 * - No base otherwise (see `Backend.branchBase`: `main` itself, or
 *   everything committed is in it already): the worktree's last commit, so
 *   only uncommitted changes are left.
 * - The worktree has no commits: nothing (`NO_COMMITS`).
 *
 * Always the commit, never the branch: once an agent commits its changes,
 * they must not leave the comparison. `null` for the default, when the
 * worktree isn't known.
 */
export function startOf(
  worktree: Worktree | undefined,
  base: BranchBase | null,
  branches: readonly BranchTip[] = [],
): SideOption | null {
  if (!worktree) return null;
  if (worktree.head === null) return NO_COMMITS;
  const branch = worktree.branch === null ? null : visibleBranch(worktree.branch);
  const trunk = base ? undefined : trunkAt(worktree.head, worktreeRev(worktree), branches);
  const from = base?.base ?? trunk;
  if (from === undefined) return lastCommitOf(worktree);
  const name = branchLabel(from);
  const [role, reason] = base?.synced
    ? ["last synced", `The newest commit of ${name} that was merged into ${branch ?? "these commits"}.`]
    : branch === null
      ? ["start of these commits", `Where these commits start: the newest commit of ${name} they have.`]
      : ["start of this branch", `Where ${branch} starts: the newest commit of ${name} it has.`];
  return fixedCommit(base?.fork ?? worktree.head, name, role, reason, from);
}

/**
 * A worktree's last commit, as an option for A: only its uncommitted
 * changes are left to compare. `NO_COMMITS` when it has none.
 */
export function lastCommitOf(worktree: Worktree): SideOption {
  const { head, branch } = worktree;
  if (head === null) return NO_COMMITS;
  if (branch === null) {
    const reason = "The commit checked out in this folder when this review started.";
    return fixedCommit(head, null, "detached commit", reason);
  }
  const name = visibleBranch(branch);
  const reason = `The last commit of ${name} when this review started.`;
  return fixedCommit(head, name, "last commit", reason, `refs/heads/${branch}`);
}

/** The option for one commit in words; `name` is `null` for a commit named by its id. */
function fixedCommit(id: string, name: string | null, role: string, reason: string, names?: string): SideOption {
  const side: Side = { kind: "rev", rev: id };
  const short = id.slice(0, 7);
  const words: CommitWords = name === null ? { name: short, role, id: null } : { name, role, id: short };
  return {
    key: sideKey(side),
    label: [words.name, words.role, words.id].filter((part) => part !== null).join(" · "),
    tooltip: `${reason} A stays at this commit as new commits are made.`,
    words,
    ...(names === undefined ? {} : { names }),
    group: "Commits",
    side,
    tags: [],
  };
}

/** The same starting point for the picker preview and an actual open.
 * Resolve it again on open: the branch may have moved in the meantime. */
export async function reviewStart(backend: Backend, repo: RepoId, worktree: Worktree | undefined) {
  const rev = worktree && worktreeRev(worktree);
  if (!rev) return startOf(worktree, null);
  const base = await backend.branchBase(repo, rev);
  // Only a branch without a base can sit at a trunk's tip.
  return startOf(worktree, base, base ? [] : await backend.listBranches(repo));
}

/** What a worktree has checked out: its branch's full ref, or its commit; `null` with no commits. */
export function worktreeRev(worktree: Worktree): string | null {
  if (worktree.head === null) return null;
  return worktree.branch === null ? worktree.head : `refs/heads/${worktree.branch}`;
}

/**
 * The file of the list a file opened from outside is: the one with its id,
 * or one renamed or copied to its path (whose id holds the old path too).
 * Accents count as the same however they are written: macOS sends a path
 * with `è` as `e` and a combining accent, whatever the file's name has, and
 * git lists it as one character.
 */
export function openedFile(files: readonly ChangedFile[], id: FileId): ChangedFile | undefined {
  const wanted = id.normalize();
  return (
    files.find((f) => f.id === id) ??
    files.find((f) => f.id.normalize() === wanted) ??
    files.find((f) => f.oldPath !== null && f.path.normalize() === wanted)
  );
}

/**
 * A path's last part and the folder before it: `src/a/b.ts` gives
 * `{ name: "b.ts", dir: "src/a" }`. Handles `/` and `\\`.
 */
export function splitPath(path: string): { name: string; dir: string } {
  const trimmed = path.replace(/[\\/]+$/, "");
  const cut = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  if (cut < 0) return { name: trimmed || path, dir: "" };
  return { name: trimmed.slice(cut + 1), dir: trimmed.slice(0, cut) };
}

/** "2.0 KiB", "5.3 MiB". */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KiB", "MiB", "GiB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

/** Why a side can't be shown as text, or `null` when it can. */
export function notShownReason(content: FileContent): string | null {
  switch (content.kind) {
    case "binary":
      return `binary file, ${formatSize(content.size)}`;
    case "tooLarge":
      return `too large to show, ${formatSize(content.size)}`;
    default:
      return null;
  }
}

/**
 * A's share of the diff's width when a file opens, and what the divider
 * resets to: half each, or all of it for the only side that has the file
 * (an added or deleted file), so half the window doesn't stay empty. The
 * divider keeps the empty side at its narrowest (`clampShare`), still shown.
 */
export function startShare(oldMissing: boolean, newMissing: boolean): number {
  if (oldMissing && !newMissing) return 0;
  if (newMissing && !oldMissing) return 1;
  return 0.5;
}

/** Text of a side for the diff: a missing file is empty. */
export function textOf(content: FileContent): string {
  return content.kind === "text" ? content.text : "";
}

export type LineEndings = "LF" | "CRLF" | "CR" | "mixed" | "none";

const LF = 10;
const CR = 13;

/** Which line endings a text uses. */
export function lineEndings(text: string): LineEndings {
  // Most files have no `\r` at all: two fast searches instead of a scan.
  if (!text.includes("\r")) return text.includes("\n") ? "LF" : "none";
  let found: LineEndings = "none";
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    let kind: LineEndings;
    if (c === LF) kind = "LF";
    else if (c !== CR) continue;
    else if (text.charCodeAt(i + 1) === LF) {
      kind = "CRLF";
      i++;
    } else kind = "CR";
    if (found !== "none" && found !== kind) return "mixed";
    found = kind;
  }
  return found;
}

/** Length of the line break at `i` (`\r\n` is 2), or 0 when there is none. */
function breakAt(text: string, i: number): number {
  const c = text.charCodeAt(i);
  if (c === LF) return 1;
  if (c !== CR) return 0;
  return text.charCodeAt(i + 1) === LF ? 2 : 1;
}

/** Same text once `\r\n`, `\r` and `\n` count as the same line break. No copies. */
function sameIgnoringLineEndings(a: string, b: string): boolean {
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length) {
    const x = breakAt(a, i);
    const y = breakAt(b, j);
    if (x && y) {
      i += x;
      j += y;
    } else if (x || y || a.charCodeAt(i) !== b.charCodeAt(j)) {
      return false;
    } else {
      i++;
      j++;
    }
  }
  return i === a.length && j === b.length;
}

/**
 * A note about line endings, or `null`. The diff view can't show them:
 * CodeMirror reads `\r\n`, `\r` and `\n` all as line breaks, so a file whose
 * only change is CRLF → LF would show no difference at all. Other changes
 * only get a note when the two sides use different kinds of line endings:
 * moving endings around inside a file that is mixed on both sides isn't
 * detected.
 */
export function lineEndingNote(oldText: string, newText: string): string | null {
  if (oldText === newText) return null;
  // Only `\n` on both sides: nothing to say.
  if (!oldText.includes("\r") && !newText.includes("\r")) return null;
  const a = lineEndings(oldText);
  const b = lineEndings(newText);
  if (sameIgnoringLineEndings(oldText, newText)) {
    return a === b
      ? `Only line endings changed (both ${a}, in different places).`
      : `Only line endings changed: A uses ${a}, B uses ${b}.`;
  }
  if (a !== b && a !== "none" && b !== "none") {
    return `Line endings differ: A uses ${a}, B uses ${b}.`;
  }
  return null;
}

/**
 * Error message from a rejected backend call (Tauri rejects with a string),
 * ready to display: git errors can quote file and branch names.
 */
export function errorMessage(error: unknown): string {
  const message =
    typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
  return visibleText(message);
}

/**
 * Whether a chunk has text on one side only. An empty side can still span one
 * character (the line break CodeMirror adds around an empty document), so it
 * counts as empty when it is at most that long and no change touches it.
 */
function oneSided(chunk: Chunk): boolean {
  const emptyA = chunk.toA - chunk.fromA <= 1 && chunk.changes.every((c) => c.fromA === c.toA);
  const emptyB = chunk.toB - chunk.fromB <= 1 && chunk.changes.every((c) => c.fromB === c.toB);
  return emptyA || emptyB;
}

/**
 * Whether one change covers a chunk's whole text on both sides: every word
 * changed, or the diff skipped the words (a rough or very large block).
 */
function allChanged(chunk: Chunk): boolean {
  if (chunk.changes.length !== 1) return false;
  const [c] = chunk.changes;
  return c.fromA === 0 && c.fromB === 0 && c.toA >= chunk.endA - chunk.fromA && c.toB >= chunk.endB - chunk.fromB;
}

/**
 * The changed-word ranges of one side of a diff, as document offsets: the
 * parts of each chunk that differ. Chunks that are only added or only deleted,
 * or changed as a whole, have none (every word changed there; the line tint
 * says it).
 *
 * `marks` are the diff's own groups (see `GroupMarks`): a change that holds a
 * group whose characters weren't compared marks only the words of the other
 * groups in it, which CodeMirror joined to that one.
 */
export function changedWordRanges(
  chunks: readonly Chunk[],
  isA: boolean,
  marks: GroupMarks = { whole: [], words: [] },
): [number, number][] {
  const { whole, words } = marks;
  // Changes, groups and words are all in order: one pass over each.
  let nextWhole = 0;
  let nextWord = 0;
  const ranges: [number, number][] = [];
  for (const chunk of chunks) {
    if (oneSided(chunk)) continue;
    const all = allChanged(chunk);
    const start = isA ? chunk.fromA : chunk.fromB;
    for (const change of chunk.changes) {
      const [fromA, toA] = [chunk.fromA + change.fromA, chunk.fromA + change.toA];
      const [fromB, toB] = [chunk.fromB + change.fromB, chunk.fromB + change.toB];
      while (nextWhole < whole.length && whole[nextWhole].toA <= fromA && whole[nextWhole].toB <= fromB) nextWhole++;
      const group = whole[nextWhole];
      // On either side: a group of added lines has no text in A.
      if (group && ((group.fromA < toA && group.toA > fromA) || (group.fromB < toB && group.toB > fromB))) {
        while (nextWord < words.length && words[nextWord].toA <= fromA && words[nextWord].toB <= fromB) nextWord++;
        for (let i = nextWord; i < words.length && (words[i].fromA < toA || words[i].fromB < toB); i++) {
          // Clipped: CodeMirror can move a change's ends a little.
          const from = isA ? Math.max(words[i].fromA, fromA) : Math.max(words[i].fromB, fromB);
          const to = isA ? Math.min(words[i].toA, toA) : Math.min(words[i].toB, toB);
          if (from < to) ranges.push([from, to]);
        }
        continue;
      }
      if (all) continue;
      const from = start + (isA ? change.fromA : change.fromB);
      const to = start + (isA ? change.toA : change.toB);
      if (from < to) ranges.push([from, to]);
    }
  }
  return ranges;
}

/**
 * The Files tab's note when a side's ignored names were cut short (Elisa's
 * choice: a notice above the tree). At the size limit: "Ignored names cut
 * short in B: showing the first 10,000." When an ignored folder with
 * tracked files had too many entries to list: "Ignored names cut short in
 * B: a folder with tracked files had too many entries to list them all."
 * `null` when nothing was cut.
 */
export function ignoredCutShortNote(
  ignored: ChangedFiles["ignored"],
  cutShort: ChangedFiles["ignoredCutShort"],
): string | null {
  const count = (side: "a" | "b") => ignored[side].length.toLocaleString("en-US");
  const tooMany = "a folder with tracked files had too many entries to list them all";
  if (cutShort.a === "limit" && cutShort.b === "limit") {
    return `Ignored names cut short in A and B: showing the first ${count("a")} in A and the first ${count("b")} in B.`;
  }
  if (cutShort.a === "walk" && cutShort.b === "walk") {
    return `Ignored names cut short in A and B: ${tooMany}.`;
  }
  const notes = (["a", "b"] as const).flatMap((side) => {
    const cut = cutShort[side];
    if (cut === null) return [];
    const why = cut === "walk" ? tooMany : `showing the first ${count(side)}`;
    return [`Ignored names cut short in ${side.toUpperCase()}: ${why}.`];
  });
  return notes.length > 0 ? notes.join(" ") : null;
}

/**
 * The side an ignored name is ignored on only, for its badge (Elisa's
 * choice): only when both sides are worktrees, so both could ignore it.
 * With one worktree side the name is always that side's: no badge.
 */
export function ignoredOnlyIn(
  sides: readonly ("a" | "b")[],
  bothWorktrees: boolean,
): "A" | "B" | null {
  if (!bothWorktrees || sides.length !== 1) return null;
  return sides[0] === "a" ? "A" : "B";
}

/**
 * The tooltip of an ignored row, on its circle, name and side badge: which
 * side ignores the name, and why the row doesn't open (Elisa found the
 * badge alone unclear, 5 Dec 2026).
 */
export function ignoredTooltip(sides: readonly ("a" | "b")[], bothWorktrees: boolean): string {
  const only = ignoredOnlyIn(sides, bothWorktrees);
  const which = only
    ? `Ignored in ${only} only, not in ${only === "A" ? "B" : "A"}`
    : `Ignored in ${sides.map((side) => side.toUpperCase()).join(" and ")}`;
  return `${which}. Listed by name only: never opened or compared.`;
}
