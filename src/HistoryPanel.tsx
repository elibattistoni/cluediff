import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Backend, BranchBase, Commit, RepoId, Worktree } from "./backend";
import { branchLabel, errorMessage, isTrunk, visibleText } from "./compare";
import type { Gate } from "./gate";
import { GraphCell, UncommittedCell } from "./graph/GraphCell";
import { type GraphRow, type LaneLayout, layoutOf } from "./graph/lanes";
import {
  BASES_KEY,
  COMMIT_ROW_HEIGHT,
  type ChosenBases,
  type CommitPages,
  type FolderChanges,
  GRAPH_OPTIONS,
  HISTORY_PAGE,
  type HistoryRev,
  type MergedMap,
  type RowNames,
  UNCOMMITTED_KEY,
  addPage,
  badgeText,
  evenBase,
  folderChangesText,
  folderChangesTitle,
  forkWords,
  fullDate,
  graphLanes,
  hasFolderRow,
  isBranchRev,
  nextPage,
  keepsLaterPages,
  mergeText,
  mergedNote,
  namesByCommit,
  onlyCount,
  onlyText,
  readBases,
  relativeDate,
  shownRev,
  tailMatches,
  tailRequest,
  withBase,
} from "./history";
import {
  BranchIcon,
  Button,
  CloudIcon,
  Dropdown,
  type DropdownOption,
  SideBadge,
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
  selectedKey,
  onPick,
  merged,
  repoKey,
  gate,
  folder,
  changes,
  onPickFolder,
  sideRows,
  namedByA,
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
  /** The row picked, while B still shows it: a commit's id or `UNCOMMITTED_KEY`. */
  selectedKey: string | undefined;
  /** A commit is clicked or reached with the keys; `parent` is its first parent, when listed. */
  onPick: (commit: Commit, parent: Commit | undefined) => void;
  /** The branches merged into a trunk (see `Backend.mergedBranches`). */
  merged: MergedMap;
  /** Names the repository for the bases chosen by hand: its main worktree's path. */
  repoKey: string;
  /** Closed while the tab is hidden: no more commits are asked for. */
  gate: Gate;
  /** The folder the shown branch is checked out in, and its uncommitted changes. */
  folder: Worktree | null;
  changes: FolderChanges;
  /** The "Uncommitted changes" row is picked. */
  onPickFolder: (folder: Worktree) => void;
  /** The rows A and B are on (see `sideRow`). */
  sideRows: { a: string | null; b: string | null };
  /** The full ref of the branch A names: its name comes before others on a row. */
  namedByA: string | undefined;
}) {
  const rev = shownRev(revs, chosenRev);
  const revKey = rev?.key;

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
  const based = chosenBase !== undefined || (lineage.status === "ok" && lineage.data !== null);
  const note = rev ? mergedNote(rev, merged, based) : null;
  // At a trunk's tip, with no commits of its own yet: it starts there.
  const even = useMemo(
    () => (rev && note === null && chosenBase === undefined ? evenBase(rev, revs) : null),
    [rev, revs, note, chosenBase],
  );
  // Markers only next to a fork point: a merged branch gets its note instead.
  const base = note !== null ? null : (even ?? (lineage.status === "ok" ? lineage.data : null));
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
    gate.run(() => backend.listCommits(repo, from, { skip, limit })).then(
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

  // The branch names on the rows, from the branches the app has already listed.
  const names = useMemo(() => namesByCommit(revs, revKey, namedByA), [revs, revKey, namedByA]);
  // "Uncommitted changes" comes first, a row like a commit's for the keys and the scroll.
  const folderRow = folder !== null && hasFolderRow(changes);
  const rows = useMemo<Row[]>(() => (folderRow ? [UNCOMMITTED, ...commits] : commits), [folderRow, commits]);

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
    gate.run(() => backend.listCommits(repo, from, { skip, limit: HISTORY_PAGE })).then(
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
  latest.current = { loadMore, count: rows.length, more: pages?.more ?? false, blocked };
  const onRangeEnd = useCallback((end: number) => {
    lastEnd.current = end;
    const { loadMore, count, more, blocked } = latest.current;
    if (wantsMore(end, count, more, blocked)) loadMore();
  }, []);
  useEffect(() => {
    if (pages) onRangeEnd(lastEnd.current);
  }, [pages, onRangeEnd]);

  const pick = useCallback(
    (row: Row) => {
      if (isCommit(row)) onPick(row, row.parents[0] === undefined ? undefined : byId.get(row.parents[0]));
      else if (folder) onPickFolder(folder);
    },
    [onPick, onPickFolder, folder, byId],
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
          // Another branch: a line of its own (see `kept` there).
          key={revKey}
          note={note}
          lineage={lineage}
          base={base}
          noCommits={chosenBase === undefined && base?.only.length === 0}
          changes={changes}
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
            items={rows}
            rowHeight={COMMIT_ROW_HEIGHT}
            itemKey={rowKey}
            selectedKey={selectedKey}
            onSelect={pick}
            more={pages?.more}
            busy={Boolean(current?.loading) || (first.status === "ok" && first.reloading)}
            footer={current?.loading ? "Loading…" : undefined}
            onRangeEnd={onRangeEnd}
            rowTitle={(c) => {
              const badges = badgeText(sideRows.a === c.id, sideRows.b === c.id, isCommit(c));
              const lines = !isCommit(c)
                ? [folder && folderChangesTitle(folder, changes), badges]
                : [
                    visibleText(c.summary),
                    `${c.shortId} · ${visibleText(c.author)} · ${fullDate(c.date)}`,
                    mergeText(c),
                    only.has(c.id) && "Only on this branch",
                    base?.fork === c.id && `${forkWords(base)} ${branchLabel(base.base)} here`,
                    names.has(c.id) && `Branches here: ${names.get(c.id)?.all}`,
                    badges,
                  ];
              return lines.filter(Boolean).join("\n");
            }}
            rowClass={(c) =>
              classes((!isCommit(c) || only.has(c.id)) && "commit-own", base?.fork === c.id && "commit-fork")
            }
            renderRow={(c) => {
              const badges = <RowBadges a={sideRows.a === c.id} b={sideRows.b === c.id} isCommit={isCommit(c)} />;
              return isCommit(c) ? (
                <CommitRow
                  commit={c}
                  now={now}
                  fork={base?.fork === c.id ? base : undefined}
                  graph={layout.rowOf(c.id)}
                  lanes={lanes}
                  names={names.get(c.id)}
                  badges={badges}
                  pending={folderRow && c === commits[0]}
                />
              ) : (
                <>
                  <UncommittedCell
                    lane={layout.rowOf(commits[0].id)?.lane ?? 0}
                    lanes={lanes}
                    height={COMMIT_ROW_HEIGHT}
                  />
                  <span className="commit-row">
                    <span className="commit-title">
                      <span className="commit-summary">Uncommitted changes</span>
                      {badges}
                    </span>
                    <span className={classes("commit-meta", changes.kind === "error" && "commit-failed")}>
                      {folderChangesText(changes)}
                    </span>
                  </span>
                </>
              );
            }}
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

/** The row above the commits: the shown branch's folder has changes that aren't in one yet. */
const UNCOMMITTED = { id: UNCOMMITTED_KEY } as const;

type Row = Commit | typeof UNCOMMITTED;

const isCommit = (row: Row): row is Commit => row !== UNCOMMITTED;

const rowKey = (row: Row) => row.id;

/** No commits listed; keeps its identity, so the list isn't rebuilt for nothing. */
const NO_COMMITS: Commit[] = [];

/**
 * One commit, two lines (Elisa's choice): the summary; then the short id,
 * the author and how long ago, the full date in the row's tooltip. On a
 * commit branches point to, their names come first on the second line, and
 * what doesn't fit goes: the author, the date, then the id (`.commit-named`
 * wraps, and only its first line shows). The commit where the branch split
 * off (`fork`) names its base after the date, unless a name says it. Left of
 * them, the commit's row of the git graph, `lanes` wide.
 */
function CommitRow({
  commit,
  now,
  fork,
  graph,
  lanes,
  names,
  badges,
  pending,
}: {
  commit: Commit;
  now: number;
  fork?: BranchBase;
  graph: GraphRow | undefined;
  lanes: number;
  names: RowNames | undefined;
  badges: ReactNode;
  /** "Uncommitted changes" is the row above. */
  pending: boolean;
}) {
  const id = <span className="commit-id">{commit.shortId}</span>;
  const author = visibleText(commit.author);
  const date = <time dateTime={commit.date}>{relativeDate(commit.date, now)}</time>;
  const baseShown = names?.names.some(
    (n) => n.refname === fork?.base || (fork !== undefined && n.twins.includes(branchLabel(fork.base))),
  );
  const forkLabel = fork && !baseShown && (
    <span className="commit-fork-label">
      · {fork.synced ? "synced with" : "branched from"} {branchLabel(fork.base)}
    </span>
  );
  return (
    <>
      {graph && <GraphCell row={graph} lanes={lanes} height={COMMIT_ROW_HEIGHT} pending={pending} />}
      <span className="commit-row">
        <span className="commit-title">
          <span className="commit-summary">{visibleText(commit.summary)}</span>
          {badges}
        </span>
        {names ? (
          <span className="commit-meta commit-named">
            <Names names={names} />
            {id}
            <span>· {date}</span>
            {forkLabel}
            <span>· {author}</span>
          </span>
        ) : (
          <span className="commit-meta">
            {id} · {author} · {date} {forkLabel}
          </span>
        )}
      </span>
    </>
  );
}

/** The branch names on a row, for the eye; screen readers hear the whole list, cut or not. */
function Names({ names }: { names: RowNames }) {
  return (
    <span className="commit-names">
      <span className="visually-hidden">Branches here: {names.all}. </span>
      {names.names.map((n) => (
        <span key={n.refname} aria-hidden="true" className={classes("branch-name", n.shown && "shown")}>
          <span className="branch-name-text">{n.label}</span>
          {n.twins.length > 0 && <CloudIcon size={11} />}
        </span>
      ))}
      {names.more.length > 0 && (
        <span aria-hidden="true" className="branch-name more" title={`Also here: ${names.more.join(", ")}`}>
          +{names.more.length}
        </span>
      )}
    </span>
  );
}

/** The A and B badges of a row, at the end of its first line. */
function RowBadges({ a, b, isCommit }: { a: boolean; b: boolean; isCommit: boolean }) {
  const text = badgeText(a, b, isCommit);
  if (text === null) return null;
  return (
    <>
      <span className="visually-hidden">, {text}. </span>
      <span className="commit-badges" aria-hidden="true">
        {a && <SideBadge side="A" />}
        {b && <SideBadge side="B" />}
      </span>
    </>
  );
}

/** The base option that goes back to the one the backend picks. */
const AUTO_BASE = "auto:";

/**
 * The line under the History header: where the shown branch split off
 * ("Branched from main · 3 only here"), its base a quiet button that opens
 * the menu to change it by hand; or that the branch is merged. The menu
 * also stays when no base is found and on an error: it's the way to another
 * base or back to "Automatic". Nothing for `main` itself, unless a base was
 * chosen.
 */
function BranchLine({
  note,
  lineage,
  base,
  noCommits,
  changes,
  chosenBase,
  trunk,
  bases,
  onChooseBase,
}: {
  note: string | null;
  lineage: AsyncState<BranchBase | null>;
  base: BranchBase | null;
  /** The branch has no commits of its own yet: `base` is the trunk it started from. */
  noCommits: boolean;
  /** The uncommitted changes of the branch's folder: their row already says there are some. */
  changes: FolderChanges;
  chosenBase: string | undefined;
  /** The shown branch is `main` or `master`: no base of its own. */
  trunk: boolean;
  /** The branches the base can be. */
  bases: HistoryRev[];
  onChooseBase: (key: string) => void;
}) {
  // Once used, the menu stays while the new base loads: it holds the focus.
  const kept = useRef(false);
  if (note !== null) return <p className="history-line">{note}</p>;
  if (trunk && chosenBase === undefined && base === null) return null;
  const failed = base === null && lineage.status === "error";
  // "None found" is said only of a finished answer: during a Refresh the
  // last one may be of a branch that had no commits of its own.
  const finding = base === null && !failed && (lineage.status !== "ok" || lineage.reloading === true);
  const options: DropdownOption[] = [
    { key: AUTO_BASE, label: "Automatic" },
    ...bases.map((r) => ({
      key: r.key,
      label: r.label,
      group: r.key.startsWith("refs/remotes/") ? "Remote branches" : "Local branches",
      icon: <BranchIcon size={14} />,
    })),
  ];
  const words = failed
    ? "Base ·"
    : base
      ? forkWords(base)
      : finding
        ? "Finding the base…"
        : chosenBase === undefined
          ? "No base found ·"
          : "Shares no commit with";
  const value = chosenBase ?? base?.base;
  const end = !base
    ? null
    : base.only.length > 0 || !noCommits
      ? `· ${onlyCount(base)} only here`
      : changes.kind === "none"
        ? "· no commits yet"
        : null;
  return (
    <div className="history-line">
      <span className="muted">{words}</span>
      {(!finding || kept.current) && (
        <Dropdown
          className="history-base"
          label={value === undefined ? "Choose a base branch" : `Base branch: ${branchLabel(value)}. Change`}
          options={options}
          value={value}
          placeholder="Choose"
          onChange={(key) => {
            kept.current = true;
            onChooseBase(key);
          }}
        />
      )}
      {failed ? (
        <span className="history-failed" title={lineage.error}>
          · Couldn't find where this branch split off
        </span>
      ) : (
        end !== null && (
          <span className="history-end muted" title={noCommits ? undefined : base ? onlyText(base) : undefined}>
            <span>{end}</span>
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
