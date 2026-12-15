import type { PullRequest, PullRequests } from "./backend";
import { visibleText } from "./compare";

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
