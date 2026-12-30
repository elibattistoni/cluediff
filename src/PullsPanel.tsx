import { lazy, Suspense } from "react";
import type { PullCommits, PullRequest, PullRequests, PullsWhich } from "./backend";
import { visibleBranch, visibleText } from "./compare";
import { fullDate, relativeDate } from "./history";
import { authorName, descriptionText, stateTag } from "./pulls";
import { CountPill, Segmented, SelectList, Tag, classes } from "./ui";
import type { AsyncState } from "./useAsync";

// Loaded with the first description: its parser stays out of the app's main file.
const MarkdownText = /* @__PURE__ */ lazy(async () => ({ default: (await import("./MarkdownText")).MarkdownText }));

const WHICH = [
  { key: "open", label: "Open", title: "Open pull requests, drafts included" },
  { key: "closed", label: "Closed", title: "Merged, and closed without merging" },
] as const;

/**
 * The PR tab's left panel (T320): the repository's open or closed pull
 * requests on GitHub, newest first, or why there is no list and what to do.
 */
export function PullsPanel({
  state,
  which,
  onChooseWhich,
  selected,
  onSelect,
  onOpen,
}: {
  /** The list that `which` names. */
  state: AsyncState<PullRequests>;
  which: PullsWhich;
  onChooseWhich: (which: PullsWhich) => void;
  /** The pull request shown, by its number. */
  selected: number | null;
  onSelect: (number: number) => void;
  /** A click, Enter or Right on one: what it changes shows (see `OpenedPull`). */
  onOpen: (pull: PullRequest) => void;
}) {
  const listed = state.status === "ok" && state.data.kind === "listed" ? state.data : null;
  const now = Date.now();
  return (
    <>
      <h2 className="files-header">
        Pull requests
        {listed && (
          <CountPill
            count={listed.pulls.length}
            label={
              listed.more
                ? which === "open"
                  ? `The newest ${listed.pulls.length} open pull requests`
                  : `The ${listed.pulls.length} closed pull requests updated last`
                : `${listed.pulls.length} ${which} pull ${listed.pulls.length === 1 ? "request" : "requests"}`
            }
          />
        )}
      </h2>
      {/* There while a list loads or fails too: it has the focus, and leads back to the other one. */}
      {(listed || state.status !== "ok") && (
        <div className="files-controls">
          <Segmented label="Pull requests shown" options={WHICH} value={which} onChange={onChooseWhich} />
        </div>
      )}
      {state.status === "error" ? (
        <p className="error">Couldn't list the pull requests: {state.error}</p>
      ) : state.status !== "ok" ? (
        <p className="muted pad">Asking GitHub…</p>
      ) : state.data.kind !== "listed" ? (
        <NoList answer={state.data} />
      ) : listed && (
        <>
          {/* Which repository: in a fork it isn't the one the folder's name suggests. */}
          <p className="pulls-source muted">{visibleText(listed.github)} on GitHub</p>
          {listed.pulls.length === 0 ? (
            <div className="pulls-help pulls-note">
              <p>No {which} pull requests.</p>
              {which === "open" && <p className="muted">The merged and closed ones are under Closed.</p>}
            </div>
          ) : (
            <SelectList
              label={which === "open" ? "Open pull requests" : "Closed pull requests"}
              items={listed.pulls}
              itemKey={pullKey}
              selectedKey={selected === null ? undefined : String(selected)}
              onSelect={(pull) => onSelect(pull.number)}
              itemTitle={(pull) =>
                `${visibleText(pull.title)}\n#${pull.number} · ${authorName(pull)} · updated ${fullDate(pull.updated)}`
              }
              onOpen={onOpen}
              renderItem={(pull) => <PullRow pull={pull} now={now} />}
            />
          )}
          {listed.more && (
            <p className="pulls-note muted">
              Only the {which === "open" ? `newest ${listed.pulls.length}` : `${listed.pulls.length} updated last`} are
              listed. The others are on GitHub.
            </p>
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
      <StateTag pull={pull} />
    </>
  );
}

function StateTag({ pull }: { pull: PullRequest }) {
  const tag = stateTag(pull);
  return tag && <Tag>{tag}</Tag>;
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

/**
 * The right side of the PR tab: the pull request picked, with its
 * description and, beside it when there is room, its commits.
 */
export function PullOverview({
  pull,
  commits,
  commit,
  onCommit,
}: {
  pull: PullRequest | undefined;
  /** Its commits; `null` until it is opened. */
  commits: AsyncState<PullCommits> | null;
  /** The one picked in the left panel, a full id. */
  commit: string | null;
  /** Shows what a commit changes; `null` for the whole pull request. */
  onCommit: (id: string | null) => void;
}) {
  if (!pull) return <p className="muted pad">Pick a pull request to read its description.</p>;
  const { number } = pull;
  const body = descriptionText(pull.body);
  return (
    // A new element for each one, so it starts at its top.
    <div key={number} className="pull-wide">
      <article className="pull-overview">
        <div className="pull-main">
          <header className="pull-header">
            <h2 className="pull-title">
              {visibleText(pull.title)} <span className="pull-number muted">#{number}</span>
            </h2>
          </header>
          <p className="pull-facts muted">
            <StateTag pull={pull} />
            <PullBranches pull={pull} />
            <span>
              Updated <time dateTime={pull.updated}>{fullDate(pull.updated)}</time>
            </span>
          </p>
          <div className="pull-description markdown">
            {body ? (
              <Suspense fallback={null}>
                <MarkdownText text={body} />
              </Suspense>
            ) : (
              <p className="muted">No description.</p>
            )}
          </div>
        </div>
        <PullCommitList commits={commits} commit={commit} onCommit={onCommit} />
      </article>
    </div>
  );
}

/** Who wants, or wanted, to merge which branch into which. */
function PullBranches({ pull }: { pull: PullRequest }) {
  const author = authorName(pull);
  const head = (
    <>
      <code>{visibleBranch(pull.head)}</code>
      {pull.fromFork && " (from a fork)"}
    </>
  );
  const base = <code>{visibleBranch(pull.base)}</code>;
  switch (pull.state) {
    case "open":
      return <span>{author} wants to merge {head} into {base}</span>;
    case "merged":
      return <span>{author}&apos;s {head} was merged into {base}</span>;
    case "closed":
      return <span>{author} wanted to merge {head} into {base}</span>;
  }
}

function PullCommitList({
  commits,
  commit,
  onCommit,
}: {
  commits: AsyncState<PullCommits> | null;
  commit: string | null;
  onCommit: (id: string | null) => void;
}) {
  const listed = commits?.status === "ok" ? commits.data : null;
  const now = Date.now();
  return (
    <section className="pull-aside" aria-label="Commits">
      <h3 className="pull-aside-title">
        Commits
        {listed && (
          <CountPill count={listed.total} label={`${listed.total} ${listed.total === 1 ? "commit" : "commits"}`} />
        )}
      </h3>
      {listed ? (
        <>
          <ol className="pull-aside-commits">
            {listed.commits.map((c) => (
              <li key={c.id}>
                <button
                  type="button"
                  className={classes("pull-aside-commit", c.id === commit && "selected")}
                  aria-current={c.id === commit}
                  title={`${visibleText(c.summary)}\n${c.shortId} · ${visibleText(c.author)} · ${fullDate(c.date)}`}
                  // The only one is the whole pull request: there is no menu to pick it in.
                  onClick={() => onCommit(listed.total === 1 ? null : c.id)}
                >
                  <span className="commit-summary">{visibleText(c.summary)}</span>
                  <span className="commit-meta">
                    <span className="commit-id">{c.shortId}</span> · {visibleText(c.author)} ·{" "}
                    <time dateTime={c.date}>{relativeDate(c.date, now)}</time>
                  </span>
                </button>
              </li>
            ))}
          </ol>
          {listed.total > listed.commits.length && (
            <p className="muted">Only the newest {listed.commits.length} are listed.</p>
          )}
        </>
      ) : (
        <p className="muted">{commits ? "They show once downloaded." : "They show once you open the pull request."}</p>
      )}
    </section>
  );
}
