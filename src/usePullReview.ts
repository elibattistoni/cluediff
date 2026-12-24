import { useCallback, useMemo, useState } from "react";
import type {
  Backend,
  ChangedFile,
  ChangedFiles,
  ComparisonId,
  FileContents,
  PullCommits,
  PullRequest,
  RepoId,
} from "./backend";
import { type FolderNode, type TreeRow, buildTree, filesInOrder, firstFile, toggleClosed, visibleRows } from "./fileTree";
import type { Gate } from "./gate";
import { type CountsById, useLineCounts } from "./lineCounts";
import { type ShownFile, sameFile } from "./pulls";
import { type AsyncState, useAsync } from "./useAsync";

/** The pull request opened in the PR tab, from which repository's list. */
interface OpenedPull {
  github: string;
  pull: PullRequest;
  /** Each opening counts as a new one: opened again, it starts anew. */
  time: number;
}

/** What the right side shows: the description, or a file's diff (`null`: the first one). */
type Shown = { kind: "overview" } | { kind: "file"; file: ShownFile | null };

const OVERVIEW: Shown = { kind: "overview" };
const NO_FILES: ChangedFile[] = [];
const ALL_OPEN: ReadonlySet<string> = new Set();

export interface PullReview {
  opened: OpenedPull | null;
  open: (github: string, pull: PullRequest) => void;
  /** The same one with its new commits: all of it, and the same file when they still change it. */
  openNewer: (pull: PullRequest) => void;
  /** Back to the list. */
  close: () => void;
  /** Its commits, downloaded when the repository doesn't have them. */
  commits: AsyncState<PullCommits>;
  /** Asks for the commits, or the files, again after an error. */
  retry: () => void;
  /**
   * Reads the same files again, from a new comparison, keeping what shows:
   * for a diff whose comparison was dropped ("ask why").
   */
  reread: () => void;
  /** The one commit shown, a full id; `null` for the whole pull request. */
  commit: string | null;
  chooseCommit: (id: string | null) => void;
  files: AsyncState<ChangedFiles>;
  rows: TreeRow[];
  lineCounts: CountsById;
  counting: boolean;
  /** The file whose diff shows; none while the overview does. */
  selected: ChangedFile | undefined;
  showsOverview: boolean;
  showOverview: () => void;
  selectFile: (id: string) => void;
  toggleFolder: (folder: FolderNode, open: boolean) => void;
  /** With the comparison it was read from: "ask why" asks about the diff on screen. */
  contents: AsyncState<{ read: FileContents; from: ComparisonId }>;
}

/** The same, once a pull request is opened. */
export type OpenedReview = PullReview & { opened: OpenedPull };

/**
 * The pull request opened in the PR tab (T320, docs/design.md "The PR tab's
 * design"): its commits, the files of the whole of it or of one commit, and
 * the file shown. Apart from the Files tab's A, B and file, which stay as
 * they are behind it. `reload` changes on a Refresh by hand: the files load
 * again, of the same commits. Nothing loads on its own, and nothing more
 * starts while `gate` is closed (the tab is hidden).
 */
export function usePullReview(backend: Backend, repo: RepoId, reload: number, gate: Gate): PullReview {
  const [opened, setOpened] = useState<OpenedPull | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [commit, setCommit] = useState<string | null>(null);
  const [rereads, setRereads] = useState(0);
  const [shown, setShown] = useState<Shown>(OVERVIEW);
  const [closed, setClosed] = useState<ReadonlySet<string>>(ALL_OPEN);

  const commits = useAsync(
    opened ? () => backend.pullCommits(repo, opened.github, opened.pull) : null,
    [backend, repo, opened],
    attempt,
    gate,
  );
  const pull = commits.status === "ok" ? commits.data.pull : null;
  const files = useAsync(
    pull !== null ? () => backend.pullFiles(repo, pull, commit) : null,
    [backend, repo, pull, commit],
    `${attempt} ${reload} ${rereads}`,
    gate,
  );
  const fileList = files.status === "ok" ? files.data.files : NO_FILES;
  const comparison = files.status === "ok" ? files.data.comparison : null;
  const tree = useMemo(() => buildTree(fileList), [fileList]);
  const rows = useMemo(() => visibleRows(tree, closed), [tree, closed]);
  const countOrder = useMemo(() => filesInOrder(tree), [tree]);
  const { counts: lineCounts, counting } = useLineCounts(backend, comparison, `${pull}\0${commit}`, countOrder, gate);

  const selected =
    shown.kind === "overview" ? undefined : (sameFile(fileList, shown.file) ?? firstFile(tree));
  const contents = useAsync(
    comparison !== null && selected
      ? () => backend.fileContents(comparison, selected.id).then((read) => ({ read, from: comparison }))
      : null,
    [backend, pull, commit, selected?.id],
    comparison,
    gate,
  );

  const start = useCallback((next: Omit<OpenedPull, "time"> | null, show = OVERVIEW) => {
    setOpened((before) => next && { ...next, time: (before?.time ?? 0) + 1 });
    setCommit(null);
    setShown(show);
    setClosed(ALL_OPEN);
  }, []);
  // To find again in another list: also before this one is there.
  const shownFile = selected ?? (shown.kind === "file" ? shown.file : null);
  return {
    opened,
    open: useCallback((github: string, pull: PullRequest) => start({ github, pull }), [start]),
    openNewer: (pull) => {
      if (!opened) return;
      start({ github: opened.github, pull }, shown.kind === "file" ? { kind: "file", file: shownFile } : shown);
    },
    close: useCallback(() => start(null), [start]),
    commits,
    retry: useCallback(() => setAttempt((n) => n + 1), []),
    reread: useCallback(() => setRereads((n) => n + 1), []),
    commit,
    // The same file when the commit changes it too, else its first one: in
    // an open folder, whatever was closed in the list before.
    chooseCommit: (id) => {
      setCommit(id);
      setClosed(ALL_OPEN);
      setShown({ kind: "file", file: shownFile });
    },
    files,
    rows,
    lineCounts,
    counting,
    selected,
    showsOverview: shown.kind === "overview",
    showOverview: useCallback(() => setShown(OVERVIEW), []),
    selectFile: useCallback(
      (id: string) => setShown({ kind: "file", file: fileList.find((f) => f.id === id) ?? null }),
      [fileList],
    ),
    toggleFolder: useCallback(
      (folder: FolderNode, open: boolean) => setClosed((before) => toggleClosed(before, folder, open)),
      [],
    ),
    contents,
  };
}
