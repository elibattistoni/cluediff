import { type KeyboardEvent, useLayoutEffect, useRef, useState } from "react";
import type { Commit, PullCommits } from "./backend";
import { errorMessage, visibleText } from "./compare";
import { FileList } from "./FileList";
import { relativeDate } from "./history";
import { type PullSide, commitPlace, mergeNote, nextCommit } from "./pulls";
import {
  BackIcon,
  BranchIcon,
  Button,
  ChevronIcon,
  CommitIcon,
  CountPill,
  Dropdown,
  type DropdownOption,
  GitHubIcon,
  IconButton,
  PullRequestIcon,
  SideBadge,
  classes,
} from "./ui";
import type { OpenedReview } from "./usePullReview";

/** The commit menu's entry for the whole pull request: never a commit's id. */
const ALL = "all";

/**
 * The PR tab's left panel once a pull request is opened (T320,
 * docs/design.md "The PR tab's design"), in the place of the list: its
 * title, the Overview, its commits and the files they change.
 */
export function OpenedPull({
  review,
  onClose,
  onOpenInGitHub,
}: {
  review: OpenedReview;
  /** Back to the list. */
  onClose: () => void;
  /** Opens it in the browser; rejects with why it couldn't. */
  onOpenInGitHub: () => Promise<void>;
}) {
  const { pull } = review.opened;
  const { commits, files } = review;
  const [problem, setProblem] = useState<string | null>(null);
  const panel = useRef<HTMLDivElement>(null);
  const hasFocus = useRef(false);
  // "Try again" and "All commits" go away when clicked, and the last "Next
  // commit" is disabled: the panel takes the focus, so Esc still goes back.
  useLayoutEffect(() => {
    const active = document.activeElement;
    if (hasFocus.current && (active === null || active === document.body || active.matches(":disabled"))) {
      panel.current?.focus();
    }
  });
  const openInGitHub = () => {
    setProblem(null);
    onOpenInGitHub().catch((error: unknown) => setProblem(errorMessage(error)));
  };
  const onKeyDown = (event: KeyboardEvent) => {
    // An open menu takes Esc for itself.
    if (event.key === "Escape" && !event.defaultPrevented) onClose();
  };
  return (
    <div
      ref={panel}
      className="opened-pull"
      // WebKit gives a clicked button no focus: the panel gets it instead.
      tabIndex={-1}
      onKeyDown={onKeyDown}
      onFocus={() => {
        hasFocus.current = true;
      }}
      onBlur={(event) => {
        // An element that goes away names no other one: the effect above handles it.
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) hasFocus.current = false;
      }}
    >
      <div className="pull-bar">
        <Button icon={<BackIcon />} title="Back to the list (Esc)" onClick={onClose}>
          Pull requests
        </Button>
        <IconButton icon={<GitHubIcon size={18} />} label="Open in GitHub" onClick={openInGitHub} />
      </div>
      <h2 className="pull-name" title={visibleText(pull.title)}>
        {visibleText(pull.title)} <span className="pull-number muted">#{pull.number}</span>
      </h2>
      {problem !== null && <p className="error">{problem}</p>}
      <div className="pull-overview-row">
        <button
          type="button"
          className={classes("list-row", review.showsOverview && "selected")}
          aria-current={review.showsOverview}
          onClick={review.showOverview}
        >
          <span className="pull-overview-icon">
            <PullRequestIcon size={14} />
          </span>
          Overview
        </button>
      </div>
      {commits.status === "error" ? (
        <Failed what="Couldn't get the commits" error={commits.error} onRetry={review.retry} />
      ) : commits.status !== "ok" ? (
        <p className="pull-downloading muted" role="status">
          <span className="counting-lines" aria-hidden="true" />
          Downloading the commits…
        </p>
      ) : (
        <>
          <Commits commits={commits.data} review={review} />
          <h2 className="files-header">
            Files
            {files.status === "ok" && (
              <CountPill
                count={files.data.files.length}
                label={`${files.data.files.length} changed ${files.data.files.length === 1 ? "file" : "files"}`}
              />
            )}
            {review.counting && <span className="counting-lines" title="Counting lines…" aria-hidden="true" />}
          </h2>
          {files.status === "error" ? (
            <Failed what="Couldn't compare" error={files.error} onRetry={review.retry} />
          ) : (
            <div className="pull-files">
              <FileList
                state={files}
                rows={review.rows}
                lineCounts={review.lineCounts}
                selectedKey={review.selected && `f:${review.selected.id}`}
                allFiles={false}
                hasSides
                bothWorktrees={false}
                repoStatus="ok"
                parentMissing={false}
                onSelect={review.selectFile}
                onToggle={review.toggleFolder}
              />
            </div>
          )}
        </>
      )}
    </div>
  );
}

function Failed({ what, error, onRetry }: { what: string; error: string; onRetry: () => void }) {
  return (
    <div className="pull-failed">
      <p className="error-text">
        {what}: {visibleText(error)}
      </p>
      <Button onClick={onRetry}>Try again</Button>
    </div>
  );
}

/** The commits: a menu to pick one, or the whole pull request, and where the picked one is. */
function Commits({ commits, review }: { commits: PullCommits; review: OpenedReview }) {
  const now = Date.now();
  const picked = commits.commits.find((c) => c.id === review.commit);
  if (commits.total === 1) {
    return (
      <p className="pull-commit-facts muted">
        1 commit · <CommitFacts commit={commits.commits[0]} now={now} />
      </p>
    );
  }
  const all = `All ${commits.total} commits`;
  const options: DropdownOption[] = [
    { key: ALL, label: all, icon: <CommitIcon size={14} /> },
    ...commits.commits.map((c) => ({
      key: c.id,
      label: visibleText(c.summary),
      icon: <CommitIcon size={14} />,
      extra: (
        <span className="commit-meta">
          <CommitFacts commit={c} now={now} />
        </span>
      ),
    })),
  ];
  const before = nextCommit(commits.commits, review.commit, -1);
  const after = nextCommit(commits.commits, review.commit, 1);
  const note = picked && mergeNote(review.opened.pull, commits, picked);
  return (
    <div className="pull-commits">
      <div className="pull-commit-menu">
        <Dropdown
          label="Commits"
          options={options}
          value={review.commit ?? ALL}
          onChange={(key) => review.chooseCommit(key === ALL ? null : key)}
        />
        <IconButton
          className="pull-step"
          icon={<span className="pull-step-before"><ChevronIcon size={14} /></span>}
          label={before === null ? all : "Previous commit"}
          disabled={before === undefined}
          onClick={() => before !== undefined && review.chooseCommit(before)}
        />
        <IconButton
          className="pull-step"
          icon={<ChevronIcon size={14} />}
          label="Next commit"
          disabled={after === undefined}
          onClick={() => after !== undefined && review.chooseCommit(after)}
        />
      </div>
      {picked && (
        <div className="pull-commit-place">
          <span className="muted">
            {commitPlace(commits, picked.id)} of {commits.total} · <CommitFacts commit={picked} now={now} />
          </span>
          <button type="button" className="text-button" onClick={() => review.chooseCommit(null)}>
            All commits
          </button>
        </div>
      )}
      {note && <p className="pull-merge-note muted">{note}</p>}
      {commits.total > commits.commits.length && (
        <p className="pull-merge-note muted">Only the newest {commits.commits.length} are in the menu.</p>
      )}
    </div>
  );
}

function CommitFacts({ commit, now }: { commit: Commit; now: number }) {
  return (
    <>
      <span className="commit-id">{commit.shortId}</span> ·{" "}
      <time dateTime={commit.date}>{relativeDate(commit.date, now)}</time>
    </>
  );
}

/** A side in the bar while the PR tab shows: what it is, not a menu. */
export function PullSideLabel({ label, side }: { label: "A" | "B"; side: PullSide }) {
  return (
    <span className="pull-side" title={side.name}>
      <SideBadge side={label} />
      {side.icon === "branch" ? <BranchIcon size={14} /> : <CommitIcon size={14} />}
      <span className="pull-side-name">{side.name}</span>
      {side.shortId !== null && <span className="commit-id muted">{side.shortId}</span>}
    </span>
  );
}
