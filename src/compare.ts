import type { Branch, ChangeKind, ChangedFile, FileContent, Side, Worktree } from "./backend";

/**
 * Helpers for the comparison screen: the A/B choices, their defaults and
 * labels. No React and no backend calls, so they are easy to test.
 */

/** One entry of the A or B dropdown. */
export interface SideOption {
  /** Unique key, used as the `<option>` value. */
  key: string;
  label: string;
  group: "Worktrees" | "Local branches" | "Remote branches";
  side: Side;
}

/**
 * Characters that are invisible or change the reading direction: control
 * characters (including line breaks), bidirectional marks, embeddings,
 * overrides and isolates, zero-width characters and the byte order mark.
 */
const HIDDEN_CHARS = /[\u0000-\u001f\u007f-\u009f\u061c\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/g;

/**
 * Text from the repository (file, branch and folder names, git errors) made
 * safe to display: each hidden or direction-changing character becomes a
 * visible `⟨U+202E⟩`, so a name like `invoice<U+202E>fdp.exe` can't pass for
 * `invoiceexe.pdf`. For display only: git calls keep the original value.
 */
export function visibleText(text: string): string {
  return text.replace(HIDDEN_CHARS, (c) => {
    const code = c.codePointAt(0) ?? 0;
    return `⟨U+${code.toString(16).toUpperCase().padStart(4, "0")}⟩`;
  });
}

/** Key of a side: `wt:<path>` or `rev:<rev>`. */
export function sideKey(side: Side): string {
  return side.kind === "worktree" ? `wt:${side.path}` : `rev:${side.rev}`;
}

/** Worktrees first (main first), then local, then remote branches. */
export function sideOptions(worktrees: Worktree[], branches: Branch[]): SideOption[] {
  const fromWorktree = (w: Worktree): SideOption => {
    const side: Side = { kind: "worktree", path: w.path };
    const what = w.branch ?? (w.head ? `detached at ${w.head.slice(0, 7)}` : "no commits");
    const label = visibleText(`${what} · ${splitPath(w.path).name}`);
    return { key: sideKey(side), label, group: "Worktrees", side };
  };
  const fromBranch = (b: Branch): SideOption => {
    const side: Side = { kind: "rev", rev: b.refname };
    return {
      key: sideKey(side),
      label: visibleText(b.name),
      group: b.remote ? "Remote branches" : "Local branches",
      side,
    };
  };
  return [
    ...worktrees.map(fromWorktree),
    ...branches.filter((b) => !b.remote).map(fromBranch),
    ...branches.filter((b) => b.remote).map(fromBranch),
  ];
}

/**
 * Path for comparisons: `/` as the only separator, none at the end. On
 * Windows the folder picker gives `C:\\src\\app` while git lists `C:/src/app`.
 */
function comparablePath(path: string): string {
  return path.replace(/\\/g, "/").replace(/\/+$/, "");
}

/**
 * The worktree that contains `folder`: the one with the longest path that is
 * `folder` itself or one of its parents. `undefined` when none does.
 *
 * The comparison is by text. `pick_repo` resolves symlinks on macOS and Linux
 * so the picked path matches git's; a folder picked with a different letter
 * case than on disk (case-insensitive volumes) still doesn't match, and B
 * then falls back to the main worktree.
 */
export function worktreeOf(folder: string, worktrees: Worktree[]): Worktree | undefined {
  const target = comparablePath(folder);
  const contains = (w: Worktree) => {
    const root = comparablePath(w.path);
    return target === root || target.startsWith(`${root}/`);
  };
  return worktrees
    .filter(contains)
    .sort((x, y) => y.path.length - x.path.length)[0];
}

/**
 * Default comparison: A = the `main` branch (else `master`, else the main
 * worktree's branch, else the first local branch); B = the worktree that was
 * opened (else the main worktree). Keys of `options`, or `null` when there
 * is nothing to pick.
 */
export function defaultSides(
  folder: string,
  worktrees: Worktree[],
  branches: Branch[],
): { a: string | null; b: string | null } {
  const local = branches.filter((b) => !b.remote);
  const mainWorktree = worktrees.find((w) => w.main);
  const branchA =
    local.find((b) => b.name === "main") ??
    local.find((b) => b.name === "master") ??
    local.find((b) => b.name === mainWorktree?.branch) ??
    local[0];
  const worktreeB = worktreeOf(folder, worktrees) ?? mainWorktree;
  return {
    a: branchA ? sideKey({ kind: "rev", rev: branchA.refname }) : null,
    b: worktreeB ? sideKey({ kind: "worktree", path: worktreeB.path }) : null,
  };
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

/** One-letter badge, as in `git status --short`. */
export const KIND_BADGE: Record<ChangeKind, string> = {
  added: "A",
  modified: "M",
  deleted: "D",
  renamed: "R",
  copied: "C",
  typeChanged: "T",
};

/** Stable key of a changed file (a rename is keyed by both paths). */
export function fileKey(file: ChangedFile): string {
  return `${file.oldPath ?? ""}\u0000${file.path}`;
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

/** Text of a side for the diff: a missing file is empty. */
export function textOf(content: FileContent): string {
  return content.kind === "text" ? content.text : "";
}

export type LineEndings = "LF" | "CRLF" | "CR" | "mixed" | "none";

/** Which line endings a text uses. */
export function lineEndings(text: string): LineEndings {
  const found = new Set<string>();
  for (const match of text.matchAll(/\r\n|\r|\n/g)) {
    found.add(match[0] === "\r\n" ? "CRLF" : match[0] === "\r" ? "CR" : "LF");
    if (found.size > 1) return "mixed";
  }
  const [only] = found;
  return (only as LineEndings | undefined) ?? "none";
}

/**
 * A note about line endings, or `null`. The diff view can't show them:
 * CodeMirror reads `\r\n`, `\r` and `\n` all as line breaks, so a file whose
 * only change is CRLF → LF would show no difference at all.
 */
export function lineEndingNote(oldText: string, newText: string): string | null {
  if (oldText === newText) return null;
  const a = lineEndings(oldText);
  const b = lineEndings(newText);
  const unify = (text: string) => text.replace(/\r\n?/g, "\n");
  if (unify(oldText) === unify(newText)) {
    return a === b
      ? `Only line endings changed (both ${a}, in different places).`
      : `Only line endings changed: A uses ${a}, B uses ${b}.`;
  }
  if (a !== b && a !== "none" && b !== "none") {
    return `Line endings also changed: A uses ${a}, B uses ${b}.`;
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
