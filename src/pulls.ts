import type { PromptSide } from "./agentPrompt";
import type { ChangedFile, Commit, PullCommits, PullRequest, PullRequests } from "./backend";
import { visibleBranch, visibleText } from "./compare";
import { NOTHING_LABEL } from "./history";

/**
 * Helpers for the PR tab (T320): no React and no backend calls, so they are
 * easy to test. Everything a pull request holds is other people's text.
 */

/**
 * A description ready to show: each hidden character made visible (see
 * `visibleText`), line breaks and tabs kept; empty when it holds nothing but
 * HTML comments. Other comments stay, for `MarkdownText` to leave out: only
 * its parser can tell them from code.
 */
export function descriptionText(body: string): string {
  if (!withoutComments(body).trim()) return "";
  return body
    .replace(/\r\n?/g, "\n")
    .replace(/[^\n\t]+/g, visibleText)
    .replace(/^(?:[ \t]*\n)+/, "")
    .trimEnd();
}

/** `body` without its HTML comments: the hints of a pull request template, which GitHub hides too. */
export function withoutComments(body: string): string {
  let text = "";
  let from = 0;
  for (;;) {
    const open = body.indexOf("<!--", from);
    const close = open < 0 ? -1 : body.indexOf("-->", open + 4);
    // A comment that never closes stays as written.
    if (close < 0) break;
    text += body.slice(from, open);
    from = close + 3;
  }
  return text + body.slice(from);
}

/** The pull request picked: its number means nothing without its repository. */
export interface PickedPull {
  github: string;
  number: number;
}

/** The pull request picked, if it is in `answer`: a list of another repository holds another one. */
export function shownPull(answer: PullRequests | null, picked: PickedPull | null): PullRequest | undefined {
  if (answer?.kind !== "listed" || picked === null || answer.github !== picked.github) return undefined;
  return answer.pulls.find((pull) => pull.number === picked.number);
}

/** Who opened it, for display; GitHub shows a deleted account as "ghost". */
export function authorName(pull: PullRequest): string {
  return visibleText(pull.author ?? "ghost");
}

/** The word next to a pull request's title, if its state needs one: an open one has none. */
export function stateTag(pull: PullRequest): "merged" | "closed" | "draft" | null {
  if (pull.state !== "open") return pull.state;
  return pull.draft ? "draft" : null;
}

/** One side of the PR tab's bar: what it is called, and its commit's short id. */
export interface PullSide {
  icon: "branch" | "commit";
  name: string;
  /** `null` while it isn't known: where a pull request split off is found when it is opened. */
  shortId: string | null;
  /** The full id; `null` while it isn't known, and for nothing (before a first commit). */
  id: string | null;
}

/** As short as git writes an id in a small repository, for a commit known only by its full one. */
const short = (id: string) => id.slice(0, 7);

/**
 * What the PR tab compares, for its bar (docs/design.md, "The PR tab's
 * design"): the whole pull request, from where it split off to its newest
 * commit, or `commit` and the one before it.
 */
export function pullSides(
  pull: PullRequest,
  commits: PullCommits | null,
  commit: string | null,
): { a: PullSide; b: PullSide } {
  const one = commits?.commits.find((c) => c.id === commit);
  const head = commits?.head ?? pull.ends.head;
  if (!commits || !one) {
    return {
      a: { icon: "branch", name: visibleBranch(pull.base), shortId: commits && short(commits.splitOff), id: commits && commits.splitOff },
      b: { icon: "branch", name: visibleBranch(pull.head), shortId: short(head), id: head },
    };
  }
  const parentId = one.parents[0];
  const parent = commits.commits.find((c) => c.id === parentId);
  const before: PullSide =
    parentId === undefined
      ? { icon: "commit", name: NOTHING_LABEL, shortId: null, id: null }
      : parent
        ? { icon: "commit", name: visibleText(parent.summary), shortId: parent.shortId, id: parentId }
        : parentId === commits.splitOff
          ? { icon: "branch", name: visibleBranch(pull.base), shortId: short(parentId), id: parentId }
          : { icon: "commit", name: "Commit", shortId: short(parentId), id: parentId };
  return { a: before, b: { icon: "commit", name: visibleText(one.summary), shortId: one.shortId, id: one.id } };
}

/**
 * A side as "Copy for agent" names it: its branch, or just "commit", with
 * the full id. Not the commit's message, a stranger's sentence that the
 * prompt would hold among its own words.
 */
export function promptSide({ icon, name, id }: PullSide): PromptSide {
  if (id === null) return { label: name, side: { kind: "empty" } };
  return { label: icon === "branch" ? name : "commit", side: { kind: "rev", rev: id } };
}

/**
 * The opened pull request as the list now has it, when that has other
 * commits than the one opened: a Refresh found new ones. `null` when there
 * is nothing new to show, or the list doesn't have it.
 */
export function newerPull(answer: PullRequests | null, opened: { github: string; pull: PullRequest } | null) {
  if (!opened) return null;
  const now = shownPull(answer, { github: opened.github, number: opened.pull.number });
  return now && now.ends.head !== opened.pull.ends.head ? now : null;
}

/** What finds a file again in another list of the same pull request. */
export type ShownFile = Pick<ChangedFile, "id" | "path">;

/**
 * `file` in `files`, the files of another commit or of newer ones. By its
 * path when the id isn't there: a renamed file's also has its old path, so
 * the file is another id where it is only changed.
 */
export function sameFile(files: ChangedFile[], file: ShownFile | null): ChangedFile | undefined {
  if (!file) return undefined;
  return files.find((f) => f.id === file.id) ?? files.find((f) => f.path === file.path);
}

/** A side in one line, e.g. "main 1f3a9c0": the diff's column titles. */
export function sideText({ name, shortId }: PullSide): string {
  return shortId === null ? name : `${name} ${shortId}`;
}

/** Where `commit` is among a pull request's commits, from 1; all of them count, listed or not. */
export function commitPlace(commits: PullCommits, commit: string): number {
  const at = commits.commits.findIndex((c) => c.id === commit);
  return commits.total - commits.commits.length + at + 1;
}

/**
 * The commit the buttons next to the menu go to: `step` -1 for the one
 * before, 1 for the next. The whole pull request (`null`) comes before the
 * first commit. `undefined` at either end.
 */
export function nextCommit(commits: readonly Commit[], commit: string | null, step: -1 | 1): string | null | undefined {
  const at = commit === null ? -1 : commits.findIndex((c) => c.id === commit);
  const to = at + step;
  return to === -1 ? null : commits[to]?.id;
}

/**
 * What to say about a commit that merges: it is compared with its first
 * parent, so it shows what it brought in. From the base branch when what it
 * merged isn't one of the pull request's own commits.
 */
export function mergeNote(pull: PullRequest, commits: PullCommits, commit: Commit): string | null {
  if (commit.parents.length < 2) return null;
  const own = new Set(commits.commits.map((c) => c.id));
  const whole = commits.commits.length === commits.total;
  if (!whole || commit.parents.slice(1).some((id) => own.has(id))) {
    return "A merge: compared with the commit before it, it shows what it brought in.";
  }
  const base = visibleBranch(pull.base);
  return `Brings ${base} into the branch: these changes come from ${base}.`;
}
