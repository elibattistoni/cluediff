/**
 * "Copy for agent" (CD-390): the text the Ask why card copies so the user
 * can go on in a coding agent of their own choice (Claude Code, Codex, in a
 * terminal or an app). ClueDiff opens nothing and picks no agent.
 *
 * The text points to the lines (repository, file, versions, line numbers)
 * instead of pasting them: the agent reads the code itself. Repository text
 * is untrusted, and the agent that gets this prompt can edit files and run
 * commands. The earlier answer is quoted and labelled as a likely reason,
 * since it was worked out from that untrusted text. Nothing is sent: the
 * user sees the text when pasting it.
 */
import { AGENT_WITH_MODEL, linesLabel } from "./ask";
import type { AskLines, Side } from "./backend";
import { visibleText } from "./compare";

/** One side of the comparison, as its dropdown shows it. */
export interface PromptSide {
  label: string;
  side: Side;
}

/** Where the asked lines are: what the card can't know by itself. */
export interface AskPlace {
  /** The folder the user opened (the repository's tab). */
  repo: string;
  /** The file's path, as the diff shows it (in B, in A for a deleted file). */
  path: string;
  a: PromptSide;
  b: PromptSide;
}

/** "main", or "feat/x · wt, the worktree at /p, with its uncommitted changes". */
function sideText({ label: shown, side }: PromptSide): string {
  const label = visibleText(shown);
  if (side.kind === "worktree") {
    return `${label}: the worktree at ${visibleText(side.path)}, with its uncommitted and untracked files`;
  }
  if (side.kind === "empty") return "nothing (no commits yet)";
  return label;
}

/** Each line of `text` as a Markdown quote; an empty line stays a quote. */
function quoted(text: string): string {
  return text
    .trim()
    .split(/\r\n|\r|\n/)
    .map((line) => (line === "" ? ">" : `> ${line}`))
    .join("\n");
}

/**
 * The prompt to paste into an agent: where the lines are, the question, the
 * answer, and a last line for the user's follow-up. Labels and paths go
 * through `visibleText`, so a crafted file or branch name can't add lines of
 * its own; the question and answer are quoted line by line.
 */
export function agentPrompt(place: AskPlace, lines: AskLines, question: string, answer: string): string {
  return [
    "I'm reviewing a change in ClueDiff, a diff viewer, and want to go further than its Ask why answer. Read the code yourself before answering.",
    "",
    `- Repository: ${visibleText(place.repo)}`,
    `- File: ${visibleText(place.path)}`,
    `- A (left): ${sideText(place.a)}`,
    `- B (right): ${sideText(place.b)}`,
    `- Selected: ${linesLabel(lines)}`,
    "",
    "My question was:",
    "",
    quoted(question),
    "",
    `ClueDiff's Ask why answered (${AGENT_WITH_MODEL}, working from the diff only: a likely reason, not a fact):`,
    "",
    quoted(answer),
    "",
    "My follow-up: ",
  ].join("\n");
}
