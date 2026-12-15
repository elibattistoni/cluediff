import { lazy, Suspense, useState } from "react";
import type { PullRequest, PullRequests } from "./backend";
import { errorMessage, visibleText } from "./compare";
import { fullDate, relativeDate } from "./history";
import { authorName, descriptionText } from "./pulls";
import { CountPill, GitHubIcon, IconButton, SelectList, Tag } from "./ui";
import type { AsyncState } from "./useAsync";

// Loaded with the first description: its parser stays out of the app's main file.
const MarkdownText = /* @__PURE__ */ lazy(async () => ({ default: (await import("./MarkdownText")).MarkdownText }));

/**
 * The PR tab's left panel (T320): the repository's open pull requests on
 * GitHub, newest first, or why there is no list and what to do.
 */
export function PullsPanel({
  state,
  selected,
  onSelect,
}: {
  state: AsyncState<PullRequests>;
  /** The pull request shown, by its number. */
  selected: number | null;
  onSelect: (number: number) => void;
}) {
  const listed = state.status === "ok" && state.data.kind === "listed" ? state.data : null;
  const now = Date.now();
  return (
    <>
      <h2 className="files-header">
        Pull requests
        {listed && !listed.more && (
          <CountPill
            count={listed.pulls.length}
            label={`${listed.pulls.length} open pull ${listed.pulls.length === 1 ? "request" : "requests"}`}
          />
        )}
      </h2>
      {state.status === "error" ? (
        <p className="error">Couldn't list the pull requests: {state.error}</p>
      ) : state.status !== "ok" ? (
        <p className="muted pad">Asking GitHub…</p>
      ) : state.data.kind !== "listed" ? (
        <NoList answer={state.data} />
      ) : listed && (
        <>
          {/* Which repository: in a fork it isn't the one the folder's name suggests. */}
          <p className="pulls-source muted">
            {listed.pulls.length === 0 && "No open pull requests in "}
            {visibleText(listed.github)}
            {listed.pulls.length > 0 && " on GitHub"}
          </p>
          <SelectList
            label="Open pull requests"
            items={listed.pulls}
            itemKey={pullKey}
            selectedKey={selected === null ? undefined : String(selected)}
            onSelect={(pull) => onSelect(pull.number)}
            itemTitle={(pull) =>
              `${visibleText(pull.title)}\n#${pull.number} · ${authorName(pull)} · updated ${fullDate(pull.updated)}`
            }
            renderItem={(pull) => <PullRow pull={pull} now={now} />}
          />
          {listed.more && (
            <p className="muted pad">Only the newest {listed.pulls.length} are listed. The others are on GitHub.</p>
          )}
        </>
      )}
    </>
  );
}

const pullKey = (pull: PullRequest) => String(pull.number);

function PullRow({ pull, now }: { pull: PullRequest; now: number }) {
  return (
    <>
      <span className="commit-row pull-row">
        <span className="commit-summary">{visibleText(pull.title)}</span>
        <span className="commit-meta">
          #{pull.number} · {authorName(pull)} ·{" "}
          <time dateTime={pull.updated}>{relativeDate(pull.updated, now)}</time>
        </span>
      </span>
      {pull.draft && <Tag>draft</Tag>}
    </>
  );
}

/** Why there is no list, and what to do about it. */
function NoList({ answer }: { answer: Exclude<PullRequests, { kind: "listed" }> }) {
  switch (answer.kind) {
    case "notOnGithub":
      return <p className="muted pad">This repository has no remote on github.com, so there are no pull requests to list.</p>;
    case "noCli":
      return (
        <div className="pulls-help pad">
          <p>{visibleText(answer.error)}</p>
          <p className="muted">
            ClueDiff lists pull requests through the GitHub CLI, with your own sign-in. Install it (with Homebrew:{" "}
            <code>brew install gh</code>), run <code>gh auth login</code> in a terminal, then press Refresh.
          </p>
        </div>
      );
    case "signedOut":
      return (
        <div className="pulls-help pad">
          <p>GitHub CLI isn't signed in to github.com.</p>
          <p className="muted">
            Run <code>gh auth login</code> in a terminal, then press Refresh. ClueDiff never sees your sign-in.
          </p>
        </div>
      );
  }
}

/** The right side of the PR tab: the pull request picked, with its description. */
export function PullOverview({
  pull,
  onOpen,
}: {
  pull: PullRequest | undefined;
  /** Opens it in the browser; rejects with why it couldn't. */
  onOpen: (number: number) => Promise<void>;
}) {
  const [problem, setProblem] = useState<{ number: number; error: string } | null>(null);
  if (!pull) return <p className="muted pad">Pick a pull request to read its description.</p>;
  const { number } = pull;
  const open = () => {
    setProblem(null);
    onOpen(number).catch((error: unknown) => setProblem({ number, error: errorMessage(error) }));
  };
  const body = descriptionText(pull.body);
  return (
    // A new element for each one, so it starts at its top.
    <article key={number} className="pull-overview">
      <header className="pull-header">
        <h2 className="pull-title">
          {visibleText(pull.title)} <span className="pull-number muted">#{number}</span>
        </h2>
        <IconButton icon={<GitHubIcon size={18} />} label="Open in GitHub" onClick={open} />
      </header>
      <p className="pull-facts muted">
        {pull.draft && <Tag>draft</Tag>}
        <span>
          {authorName(pull)} wants to merge <code>{visibleText(pull.head)}</code>
          {pull.fromFork && " (from a fork)"} into <code>{visibleText(pull.base)}</code>
        </span>
        <span>
          Updated <time dateTime={pull.updated}>{fullDate(pull.updated)}</time>
        </span>
      </p>
      {problem?.number === number && <p className="error">{problem.error}</p>}
      <div className="pull-description">
        {body ? (
          <Suspense fallback={<p>{body}</p>}>
            <MarkdownText text={body} />
          </Suspense>
        ) : (
          <p className="muted">No description.</p>
        )}
      </div>
    </article>
  );
}
