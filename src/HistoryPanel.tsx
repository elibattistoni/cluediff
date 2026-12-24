import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Backend, BranchBase, Commit, RepoId } from "./backend";
import { errorMessage, visibleText } from "./compare";
import type { Gate } from "./gate";
import { GraphCell } from "./graph/GraphCell";
import { type GraphRow, type LaneLayout, layoutOf } from "./graph/lanes";
import {
  BASES_KEY,
  COMMIT_ROW_HEIGHT,
  type ChosenBases,
  type CommitPages,
  GRAPH_OPTIONS,
  HISTORY_PAGE,
  type HistoryRev,
  type MergedMap,
  addPage,
  branchLabel,
  branchNote,
  forkWords,
  fullDate,
  graphLanes,
  isBranchRev,
  isTrunk,
  nextPage,
  keepsLaterPages,
  mergeText,
  noteText,
  onlyCount,
  onlyText,
  readBases,
  relativeDate,
  tailMatches,
  tailRequest,
  withBase,
} from "./history";
import {
  BranchIcon,
  Button,
  Dropdown,
  type DropdownOption,
  Tag,
  classes,
  VirtualList,
  WorktreeIcon,
} from "./ui";
import { wantsMore } from "./ui/virtualListState";
import { type AsyncState, useAsync } from "./useAsync";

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
  merged,
  repoKey,
  gate,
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
  /** The branches merged into a trunk (see `Backend.mergedBranches`). */
  merged: MergedMap;
  /** Names the repository for the bases chosen by hand: its main worktree's path. */
  repoKey: string;
  /** Closed while the tab is hidden: no more commits are asked for. */
  gate: Gate;
}) {
  const rev = revs.find((r) => r.key === chosenRev) ?? revs[0];
  const revKey = rev?.key;
  const note = rev ? branchNote(rev, revs, merged) : null;

  // Where the branch split off: from the base chosen by hand (kept across
  // restarts, Elisa's choice), while that branch is still there, else the
  // one the backend picks.
  const [bases, setBases] = useState<ChosenBases>(loadBases);
  const kept = revKey ? bases[repoKey]?.[revKey] : undefined;
  const chosenBase = kept !== undefined && revs.some((r) => r.key === kept && isBranchRev(r)) ? kept : undefined;
  const chooseBase = (key: string) => {
    if (!revKey) return;
    // From what is saved now, not this panel's copy: another repo tab's
    // History may have saved its own choice since this one loaded.
    const next = withBase(loadBases(), repoKey, revKey, key === AUTO_BASE ? null : key);
    setBases(next);
    saveBases(next);
  };
  const lineage = useAsync(
    revKey ? () => backend.branchBase(repo, revKey, chosenBase) : null,
    [backend, repo, revKey, chosenBase],
    refresh,
    gate,
  );
  // Markers only next to a fork point: a merged branch gets its note instead.
  const base = note === null && lineage.status === "ok" ? lineage.data : null;
  const only = useMemo(() => new Set(base?.only), [base]);
  const first = useAsync(
    revKey ? () => backend.listCommits(repo, revKey, { limit: HISTORY_PAGE }) : null,
    [backend, repo, revKey],
    refresh,
    gate,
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
    gate.opened().then(() => backend.listCommits(repo, from, { skip, limit })).then(
      (tail) =>
        setLater((before) =>
          before !== kept ? before : tailMatches(kept.pages, tail) ? { ...kept, base: firstPage } : null,
        ),
      () => setLater((before) => (before === kept ? null : before)),
    );
  }, [backend, repo, current, firstPage, gate]);
  const pages = useMemo(
    () =>
      current?.pages ??
      (firstPage && revKey ? addPage({ rev: revKey, commits: [], more: true }, firstPage) : null),
    [current, firstPage, revKey],
  );
  const commits = pages?.commits ?? NO_COMMITS;
  const byId = useMemo(() => new Map(commits.map((c) => [c.id, c])), [commits]);

  // The git graph (T210): laid out page by page as they load, each row
  // once; another branch, or a first page that changed, starts over
  // (`layoutOf`). Kept in a ref, since a layout only grows.
  const graph = useRef<LaneLayout | null>(null);
  const layout = useMemo(() => (graph.current = layoutOf(graph.current, commits, GRAPH_OPTIONS)), [commits]);
  const lanes = graphLanes(layout.maxWidth);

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
    gate.opened().then(() => backend.listCommits(repo, from, { skip, limit: HISTORY_PAGE })).then(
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
      {rev && (
        <BranchLine
          note={note}
          lineage={lineage}
          base={base}
          chosenBase={chosenBase}
          trunk={isTrunk(rev.key)}
          bases={revs.filter((r) => isBranchRev(r) && r.key !== revKey)}
          onChooseBase={chooseBase}
        />
      )}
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
            rowTitle={(c) =>
              [
                visibleText(c.summary),
                `${c.shortId} · ${visibleText(c.author)} · ${fullDate(c.date)}`,
                mergeText(c),
                only.has(c.id) && "Only on this branch",
                base?.fork === c.id && `${forkWords(base)} ${branchLabel(base.base)} here`,
              ]
                .filter(Boolean)
                .join("\n")
            }
            rowClass={(c) => classes(only.has(c.id) && "commit-own", base?.fork === c.id && "commit-fork")}
            renderRow={(c) => (
              <CommitRow
                commit={c}
                now={now}
                fork={base?.fork === c.id ? base : undefined}
                graph={layout.rowOf(c.id)}
                lanes={lanes}
              />
            )}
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
 * the author and how long ago, the full date in the row's tooltip. The
 * commit where the branch split off (`fork`) names its base after them.
 * Left of them, the commit's row of the git graph, `lanes` wide.
 */
function CommitRow({
  commit,
  now,
  fork,
  graph,
  lanes,
}: {
  commit: Commit;
  now: number;
  fork?: BranchBase;
  graph: GraphRow | undefined;
  lanes: number;
}) {
  return (
    <>
      {graph && <GraphCell row={graph} lanes={lanes} height={COMMIT_ROW_HEIGHT} />}
      <span className="commit-row">
        <span className="commit-summary">{visibleText(commit.summary)}</span>
        <span className="commit-meta">
          <span className="commit-id">{commit.shortId}</span> · {visibleText(commit.author)} ·{" "}
          <time dateTime={commit.date}>{relativeDate(commit.date, now)}</time>
          {fork && (
            <span className="commit-fork-label">
              {" "}
              · {fork.synced ? "synced with" : "branched from"} {branchLabel(fork.base)}
            </span>
          )}
        </span>
      </span>
    </>
  );
}

/** The base option that goes back to the one the backend picks. */
const AUTO_BASE = "auto:";

/**
 * The line under the History header: where the shown branch split off
 * ("Branched from main · 3 commits only on this branch", the base in a
 * dropdown to change it by hand), or why there is no such point (merged,
 * no commits of its own yet). The dropdown stays while the base loads,
 * when none is found and on an error: it's the way to another base or back
 * to "Automatic". Nothing for `main` itself, unless a base was chosen.
 */
function BranchLine({
  note,
  lineage,
  base,
  chosenBase,
  trunk,
  bases,
  onChooseBase,
}: {
  note: ReturnType<typeof branchNote>;
  lineage: AsyncState<BranchBase | null>;
  base: BranchBase | null;
  chosenBase: string | undefined;
  /** The shown branch is `main` or `master`: no base of its own. */
  trunk: boolean;
  /** The branches the base can be. */
  bases: HistoryRev[];
  onChooseBase: (key: string) => void;
}) {
  if (note) return <p className="history-line muted">{noteText(note)}</p>;
  if (trunk && chosenBase === undefined && base === null) return null;
  // The dropdown shows the base's name; "Automatic" goes back to the one the
  // backend picks.
  const options: DropdownOption[] = [
    { key: AUTO_BASE, label: "Automatic" },
    ...bases.map((r) => ({
      key: r.key,
      label: r.label,
      group: r.key.startsWith("refs/remotes/") ? "Remote branches" : "Local branches",
      icon: <BranchIcon size={14} />,
    })),
  ];
  const words =
    lineage.status === "error"
      ? "Base"
      : base
        ? forkWords(base)
        : lineage.status !== "ok"
          ? "Finding the base…"
          : chosenBase === undefined
            ? "No base found"
            : "Shares no commit with";
  return (
    <div className="history-line">
      <span>{words}</span>
      <Dropdown
        className="history-base"
        label="Base branch"
        options={options}
        value={chosenBase ?? base?.base ?? AUTO_BASE}
        onChange={onChooseBase}
      />
      {lineage.status === "error" ? (
        <span className="muted history-only" title={lineage.error}>
          · Couldn't find where this branch split off: {lineage.error}
        </span>
      ) : (
        base && (
          <span className="muted history-only" title={onlyText(base)}>
            · {onlyCount(base)} only here
          </span>
        )
      )}
    </div>
  );
}

/**
 * The bases a save couldn't store, shared by every History panel: what
 * storage holds is older then. `null` once storage holds them all.
 */
let unsavedBases: ChosenBases | null = null;

function loadBases(): ChosenBases {
  if (unsavedBases) return unsavedBases;
  try {
    return readBases(localStorage.getItem(BASES_KEY));
  } catch {
    return {};
  }
}

function saveBases(bases: ChosenBases) {
  try {
    localStorage.setItem(BASES_KEY, JSON.stringify(bases));
    unsavedBases = null;
  } catch {
    // Storage full or off: the choices last until the app closes.
    unsavedBases = bases;
  }
}
