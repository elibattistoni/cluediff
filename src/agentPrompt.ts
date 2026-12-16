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
import { agentWithModel, linesLabel } from "./ask";
import type { AgentKind, AskLines, Side } from "./backend";
import { visibleText } from "./compare";

/** One side of the comparison, as its dropdown shows it. */
export interface PromptSide {
  /** The dropdown's label: invisible characters already shown (see `sideOptions`). */
  label: string;
  side: Side;
}

/** Where the asked lines are: what the card can't know by itself. */
export interface AskPlace {
  /**
   * The folder the user opened (the repository's tab). It can be a subfolder
   * of the repository: the prompt doesn't join it with `path`.
   */
  opened: string;
  /** The file's path from the repository's top folder (in B, in A for a deleted file). */
  path: string;
  /** Its path in A, for a renamed or copied file. */
  oldPath: string | null;
  a: PromptSide;
  b: PromptSide;
  /** In the PR tab: the pull request, by its repository on GitHub (`owner/name`) and number. */
  pull?: { github: string; number: number };
}

/**
 * Always in the prompt: the agent reads the files as they are when it gets
 * the prompt, and branches and worktrees can move at any time (while the
 * card is open, during a refresh, after it). A fixed caveat rather than a
 * flag that would have to follow every way the diff can go out of date.
 */
const READ_EARLIER =
  "ClueDiff read this diff earlier: the files, branches or line numbers may have changed since, so check them before relying on them.";

/**
 * For a pull request: ClueDiff downloads its commits into a folder of its
 * own, so the agent may not find them in the user's. A command that only
 * reads: fetching them is the user's call. It shows the whole pull request as
 * it is now, which needn't be the diff asked about.
 */
function pullNote({ github, number }: { github: string; number: number }): string {
  return (
    "This is a pull request: its commits may not be in that folder, and the files there may be other versions. " +
    `\`gh pr diff ${number} --repo ${visibleText(github)}\` shows all it changes now, ` +
    "maybe with newer commits: the selected lines are from the diff between A and B above, so go by those two commits."
  );
}

/**
 * "main (refs/heads/main)", or "feat/x · wt: the worktree at /p, with its
 * uncommitted and untracked files". A revision also gets its full name or
 * commit id: two labels can be the same (a local branch named `origin/main`
 * next to the remote one, two commits with the same short id).
 */
function sideText({ label, side }: PromptSide): string {
  if (side.kind === "worktree") {
    return `${label}: the worktree at ${visibleText(side.path)}, with its uncommitted and untracked files`;
  }
  if (side.kind === "empty") return "nothing (no commits yet)";
  return `${label} (${visibleText(side.rev)})`;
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
 * answer, and a last line for the user's follow-up. Paths go through
 * `visibleText` here, labels already did (once only: a second pass would show
 * `⟨` as a mark too), so a crafted file or branch name can't add lines of its
 * own; the question and answer are quoted line by line. `by` is the agent
 * that answered, or `"example"` for an answer written for the online demo,
 * about its made-up files: the prompt says so, as the card does.
 */
export function agentPrompt(
  place: AskPlace,
  lines: AskLines,
  question: string,
  answer: string,
  by: AgentKind | "example",
): string {
  const example = by === "example";
  const notes = [
    READ_EARLIER,
    // The demo's pull requests are made up: there is none to look up.
    ...(place.pull && !example ? [pullNote(place.pull)] : []),
    ...(example ? ["These files are the made-up ones of ClueDiff's online demo: they aren't on this computer."] : []),
  ];
  const answered = example
    ? "ClueDiff's online demo shows this example answer (written for the demo, not by an agent):"
    : `ClueDiff's Ask why answered (${agentWithModel(by)}, working only from what ClueDiff sent it: a likely reason, not a fact):`;
  return [
    "I'm reviewing a change in ClueDiff, a diff viewer, and want to go further than its Ask why answer. Read the code yourself before answering.",
    "",
    `- Opened in ClueDiff: ${visibleText(place.opened)}`,
    ...(place.pull ? [`- Pull request: #${place.pull.number} of ${visibleText(place.pull.github)} on GitHub`] : []),
    `- File (from the repository's top folder): ${visibleText(place.path)}${
      place.oldPath === null ? "" : ` (${visibleText(place.oldPath)} in A)`
    }`,
    `- A (left): ${sideText(place.a)}`,
    `- B (right): ${sideText(place.b)}`,
    `- Selected: ${linesLabel(lines)}`,
    "",
    ...notes.flatMap((note) => [note, ""]),
    "My question was:",
    "",
    quoted(question),
    "",
    answered,
    "",
    quoted(answer),
    "",
    "My follow-up: ",
  ].join("\n");
}
