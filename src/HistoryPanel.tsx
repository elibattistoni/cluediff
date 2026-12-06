import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Backend, Commit, RepoId } from "./backend";
import { errorMessage, visibleText } from "./compare";
import {
  COMMIT_ROW_HEIGHT,
  type CommitPages,
  HISTORY_PAGE,
  type HistoryRev,
  addPage,
  fullDate,
  nextPage,
  keepsLaterPages,
  relativeDate,
  tailMatches,
  tailRequest,
} from "./history";
import {
  BranchIcon,
  Button,
  Dropdown,
  type DropdownOption,
  Tag,
  VirtualList,
  WorktreeIcon,
} from "./ui";
import { wantsMore } from "./ui/virtualListState";
import { useAsync } from "./useAsync";

/** Later pages of one first page of one branch: they go when the first page loads again. */
interface LaterPages {
  repo: RepoId;
  rev: string;
  /** The first page they follow. */
  base: Commit[];
  pages: CommitPages;
  loading: boolean;
  error: string | null;
}

/**
 * The top half of the History tab: its own branch picker (Elisa's choice:
 * clicking a commit changes A and B, never the list) and the commits of
 * that branch, newest first, 200 at a time: the next 200 load when the
 * list is scrolled near its end.
 */
export function HistoryPanel({
  backend,
  repo,
  revs,
  revsLoading,
  chosenRev,
  onChooseRev,
  refresh,
  selectedId,
  onPick,
}: {
  backend: Backend;
  repo: RepoId;
  /** What the branch picker offers (see `historyRevs`); the first is the default. */
  revs: HistoryRev[];
  /** The branches and worktrees are loading. */
  revsLoading: boolean;
  /** The branch picker's choice; `null` or one no longer offered: the default. */
  chosenRev: string | null;
  onChooseRev: (rev: string) => void;
  /** Bumped by Refresh: the first page loads again. */
  refresh: number;
  /** The commit B shows, if it came from this list. */
  selectedId: string | undefined;
  /** A commit is clicked or reached with the keys; `parent` is its first parent, when listed. */
  onPick: (commit: Commit, parent: Commit | undefined) => void;
}) {
  const rev = revs.find((r) => r.key === chosenRev) ?? revs[0];
  const revKey = rev?.key;
  const first = useAsync(
    revKey ? () => backend.listCommits(repo, revKey, { limit: HISTORY_PAGE }) : null,
    [backend, repo, revKey],
    refresh,
  );
  const firstPage = first.status === "ok" ? first.data : null;
  const [later, setLater] = useState<LaterPages | null>(null);
  // A Refresh that finds the same first page keeps the later ones, so the
  // list doesn't jump back to 200 rows (see `keepsLaterPages`), while one
  // small request checks the end of the list (below).
  const current = later && firstPage && revKey && keepsLaterPages(later, repo, revKey, firstPage) ? later : null;

  // After a Refresh, the later pages stay only if git still ends the list
  // the same way (`tailMatches`): else back to the first page.
  useEffect(() => {
    if (!current || !firstPage || current.base === firstPage) return;
    const kept = current;
    const { rev: from, skip, limit } = tailRequest(kept.pages);
    backend.listCommits(repo, from, { skip, limit }).then(
      (tail) =>
        setLater((before) =>
          before !== kept ? before : tailMatches(kept.pages, tail) ? { ...kept, base: firstPage } : null,
        ),
      () => setLater((before) => (before === kept ? null : before)),
    );
  }, [backend, repo, current, firstPage]);
  const pages = useMemo(
    () =>
      current?.pages ??
      (firstPage && revKey ? addPage({ rev: revKey, commits: [], more: true }, firstPage) : null),
    [current, firstPage, revKey],
  );
  const commits = pages?.commits ?? NO_COMMITS;
  const byId = useMemo(() => new Map(commits.map((c) => [c.id, c])), [commits]);

  /** Asks for the next page; after an error, only when `retry` (the "Try again" button). */
  const loadMore = (retry = false) => {
    if (!pages || !firstPage || !revKey || !pages.more || current?.loading) return;
    if (current?.error && !retry) return;
    const base = current?.base ?? firstPage;
    const { rev: from, skip } = nextPage(pages);
    // Only the answer to this very request, for this repository and branch, is kept.
    const same = (before: LaterPages | null) =>
      before?.repo === repo && before.rev === revKey && before.base === base && before.pages === pages;
    setLater({ repo, rev: revKey, base, pages, loading: true, error: null });
    backend.listCommits(repo, from, { skip, limit: HISTORY_PAGE }).then(
      (page) =>
        setLater((before) =>
          same(before) && before ? { ...before, pages: addPage(pages, page), loading: false, error: null } : before,
        ),
      (error: unknown) =>
        setLater((before) =>
          same(before) && before ? { ...before, loading: false, error: errorMessage(error) } : before,
        ),
    );
  };

  // The list reports the end of the rows it draws; near the end of what is
  // loaded, the next page goes. Checked again when a page arrives: in a
  // tall panel the end may not move.
  const lastEnd = useRef(0);
  const blocked = Boolean(current?.loading || current?.error);
  const latest = useRef({ loadMore, count: 0, more: false, blocked });
  latest.current = { loadMore, count: commits.length, more: pages?.more ?? false, blocked };
  const onRangeEnd = useCallback((end: number) => {
    lastEnd.current = end;
    const { loadMore, count, more, blocked } = latest.current;
    if (wantsMore(end, count, more, blocked)) loadMore();
  }, []);
  useEffect(() => {
    if (pages) onRangeEnd(lastEnd.current);
  }, [pages, onRangeEnd]);

  const pick = useCallback(
    (commit: Commit) => onPick(commit, commit.parents[0] === undefined ? undefined : byId.get(commit.parents[0])),
    [onPick, byId],
  );

  const options: DropdownOption[] = revs.map((r) => ({
    key: r.key,
    label: r.label,
    group: r.group,
    icon: r.group === "Worktrees" ? <WorktreeIcon size={14} /> : <BranchIcon size={14} />,
    extra: r.tags.length > 0 ? r.tags.map((tag) => <Tag key={tag}>{tag}</Tag>) : undefined,
  }));
  const now = Date.now();

  return (
    <>
      <div className="history-header">
        <h2 className="history-title">History</h2>
        <Dropdown
          className="history-rev"
          label="Branch shown in History"
          options={options}
          value={revKey}
          onChange={onChooseRev}
          placeholder={revsLoading ? "Loading…" : "—"}
          disabled={revs.length === 0}
        />
      </div>
      {revsLoading ? null : revs.length === 0 ? (
        <p className="muted pad">No commits yet.</p>
      ) : first.status === "loading" || first.status === "idle" ? (
        <p className="muted pad">Loading commits…</p>
      ) : first.status === "error" ? (
        <p className="error">Couldn't list the commits: {first.error}</p>
      ) : commits.length === 0 ? (
        <p className="muted pad">No commits.</p>
      ) : (
        <>
          <VirtualList
            // Another branch starts at the top.
            key={revKey}
            label={`Commits of ${rev?.label ?? ""}`}
            items={commits}
            rowHeight={COMMIT_ROW_HEIGHT}
            itemKey={commitKey}
            selectedKey={selectedId}
            onSelect={pick}
            more={pages?.more}
            busy={Boolean(current?.loading) || (first.status === "ok" && first.reloading)}
            footer={current?.loading ? "Loading…" : undefined}
            onRangeEnd={onRangeEnd}
            rowTitle={(c) => `${visibleText(c.summary)}\n${c.shortId} · ${visibleText(c.author)} · ${fullDate(c.date)}`}
            renderRow={(c) => <CommitRow commit={c} now={now} />}
          />
          {current?.error && (
            <p className="error history-more-error">
              Couldn't load more commits: {current.error}{" "}
              <Button onClick={() => loadMore(true)}>Try again</Button>
            </p>
          )}
        </>
      )}
    </>
  );
}

const commitKey = (c: Commit) => c.id;

/** No commits listed; keeps its identity, so the list isn't rebuilt for nothing. */
const NO_COMMITS: Commit[] = [];

/**
 * One commit, two lines (Elisa's choice): the summary; then the short id,
 * the author and how long ago, the full date in the row's tooltip.
 */
function CommitRow({ commit, now }: { commit: Commit; now: number }) {
  return (
    <span className="commit-row">
      <span className="commit-summary">{visibleText(commit.summary)}</span>
      <span className="commit-meta">
        <span className="commit-id">{commit.shortId}</span> · {visibleText(commit.author)} ·{" "}
        <time dateTime={commit.date}>{relativeDate(commit.date, now)}</time>
      </span>
    </span>
  );
}
