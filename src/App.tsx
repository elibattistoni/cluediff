import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { flushSync } from "react-dom";
import { createBackend } from "./backend";
import { DEMO_ASK_EXAMPLES, DEMO_START_FILE } from "./backend/demo";
import type {
  AgentKind,
  Backend,
  ChangedFile,
  Commit,
  ComparisonId,
  FileContent,
  FileId,
  FolderId,
  OpenedPath,
  PickedRepo,
  PullRequest,
  RepoId,
  Side,
  Worktree,
} from "./backend";
import {
  type SideOption,
  defaultSides,
  errorMessage,
  headedBy,
  NO_COMMITS,
  openedFile,
  sideOptions,
  splitPath,
  lastCommitOf,
  reviewStart,
  shortLabel,
  sideKey,
  sideTitle,
  visibleText,
} from "./compare";
import type { Asker } from "./AskWhy";
import { DemoWelcome, PhoneNote } from "./DemoIntro";
import { DiffView, FileView } from "./DiffView";
import { FileList } from "./FileList";
import { OpenedPull, PullSideLabel } from "./OpenedPull";
import { PullOverview, PullsPanel } from "./PullsPanel";
import { type PickedPull, newerPull, promptSide, pullSides, shownPull, sideText } from "./pulls";
import { usePullLists } from "./usePullLists";
import { type PullReview, usePullReview } from "./usePullReview";
import {
  type FolderChanges,
  NO_MERGED,
  UNCOMMITTED_KEY,
  backLabel,
  commitOptions,
  folderOf,
  historyRevs,
  shownOption,
  shownRev,
  sideRow,
} from "./history";
import { Gate } from "./gate";
import { HistoryPanel } from "./HistoryPanel";
import {
  type FolderNode,
  type FolderState,
  type Listed,
  type ListingAnswer,
  type UnchangedNode,
  buildTree,
  filesInOrder,
  findUnchanged,
  finishListing,
  keptToRelist,
  firstFile,
  foldersToList,
  ID_TOO_LONG,
  listingPending,
  nextBatch,
  openedFor,
  outermostFirst,
  retryListing,
  shownListings,
  startListing,
  toggleClosed,
  toggleOpened,
  visibleRows,
} from "./fileTree";
import {
  ArrowIcon,
  BackIcon,
  BranchIcon,
  Button,
  CommitIcon,
  CountPill,
  Dropdown,
  type DropdownOption,
  EyeIcon,
  FilesIcon,
  HistoryIcon,
  IconButton,
  IconTabs,
  PullRequestIcon,
  RefreshIcon,
  RepoIcon,
  PlusIcon,
  Segmented,
  SideBadge,
  Splitter,
  Tag,
  Toolbar,
  ToolbarSpacer,
  WorktreeIcon,
  WrapIcon,
  iconTabId,
} from "./ui";
import { clampShare } from "./ui/splitterState";
import {
  NO_TABS,
  type RepoTabs,
  type WindowKey,
  fromOpen,
  onMac,
  oneAtATime,
  tabKey,
  windowKey,
  withClosed,
  withPicked,
} from "./repoTabs";
import { RepoTabRow } from "./RepoTabRow";
import { FolderGone, type FolderProblem, folderProblem, readOrGone } from "./FolderGone";
import { useLineCounts } from "./lineCounts";
import { GitLine, gitLineStays } from "./GitLine";
import { WorktreePicker } from "./WorktreePicker";
import { WorktreeHint, otherWorktrees } from "./WorktreeHint";
import { PluginNotice } from "./PluginNotice";
import { findPluginUpdates, rememberHeard } from "./pluginUpdates";
import { UseWithAgents } from "./UseWithAgents";
import { type AsyncState, useAsync } from "./useAsync";
import {
  AUTO_IDLE,
  type AutoEvent,
  type Held,
  POLL_MS,
  retries,
  type Unsettled,
  type Viewed,
  nextAuto,
  staleNote,
  staleness,
} from "./autoRefresh";
import "./App.css";

/** What a repo tab gets from the window (see `App`). */
interface RepoViewProps {
  backend: Backend;
  /** The tab's repository: its id for backend calls, its path for display. */
  picked: PickedRepo;
  /**
   * The tab is the one shown. A tab not shown stays in the page, hidden,
   * so it keeps its comparison, file and scroll; it isn't watched (one
   * watch at a time, see `Backend.watch`) and refreshes when shown again.
   */
  active: boolean;
  /** The file to open first (the demo's welcome opens one). */
  startFile?: string;
  /** "Wrap lines", the same in every tab. */
  wrap: boolean;
  onWrap: (on: boolean) => void;
  /** The left panel's width and the History split, the same in every tab. */
  sidebarWidth: Pref<number>;
  historyShare: Pref<number>;
  /** The tab panel's id and its tab's, for screen readers. */
  panelId: string;
  tabId: string;
  onReview: () => void;
  /** Asks for a repository to open: offered when this tab's folder leads elsewhere. */
  onOpen: () => void;
  /** Closes this tab: offered when its folder is gone. */
  onClose: (fromKeyboard: boolean) => void;
  /** A worktree opened from the picker or another program, once per ask. */
  openAsked: OpenAsked | null;
  /** ⌘R pressed (see `windowKey`): the tab it names refreshes like on Refresh, once per ask. */
  refreshAsked: { repo: RepoId } | null;
}

/** A tab's worktree to show as opened from outside the app, and the file asked for, if any. */
interface OpenAsked {
  file: FileId | null;
}

/** A remembered setting shared by the tabs: `null` for the default. */
interface Pref<T> {
  chosen: T | null;
  setChosen: (value: T | null) => void;
}

/**
 * One repo tab: the comparison bar (A and B), the left panel (Files,
 * History) and the diff. Everything here belongs to the tab's repository.
 */
function RepoView({
  backend,
  picked,
  active,
  startFile,
  wrap,
  onWrap,
  sidebarWidth,
  historyShare,
  panelId,
  tabId,
  openAsked,
  onReview,
  refreshAsked,
  onOpen,
  onClose,
}: RepoViewProps) {
  const repo = picked.id;
  /**
   * Closed while the tab is hidden, so what it had started asks for nothing
   * more until it is shown again. Closed in a layout effect, before any effect
   * that loads (also a child's, which runs before this component's); opened in
   * the first of this component's, after the replaced loads are cancelled.
   */
  const [gate] = useState(() => new Gate());
  useLayoutEffect(() => {
    if (!active) gate.set(false);
  }, [gate, active]);
  useEffect(() => {
    if (active) gate.set(true);
  }, [gate, active]);
  /**
   * Bumped by "Refresh": every list and the open diff load again. What they
   * show stays on screen meanwhile (`useAsync`'s `reload`), so the tree keeps
   * its focus and an unchanged diff its scroll position.
   */
  const [refresh, setRefresh] = useState(0);
  /**
   * Bumped when the watched folders changed (see `autoRefresh.ts`): the
   * lists load again like on Refresh, but the open file stays on screen
   * (`held`) until the reader asks for the new one.
   */
  const [autoRefresh, setAutoRefresh] = useState(0);
  /** The lists load again on either kind of refresh. */
  const listsReload = refresh + autoRefresh;
  /** Automatic refreshes run one at a time (see `nextAuto`). */
  const auto = useRef(AUTO_IDLE);
  /** The file kept on screen since an automatic refresh, if any. */
  const [held, setHeld] = useState<Held<ChangedFile, UnchangedNode> | null>(null);
  /** Why the folders aren't watched (the page then refreshes every 10 s); `null` while they are. */
  const [watchProblem, setWatchProblem] = useState<string | null>(null);
  /** The user's A/B choice; `null` means the default. */
  const [chosenA, setChosenA] = useState<string | null>(null);
  const [chosenB, setChosenB] = useState<string | null>(null);
  const [chosenFile, setChosenFile] = useState<string | null>(startFile ?? null);
  /** Folders of the Files tab the user closed, by path; every other one is open. */
  const [closed, setClosed] = useState<ReadonlySet<string>>(() => new Set());
  /**
   * The Files tab shows ignored names (the "Ignored" toggle). Elisa's choice:
   * off by default, and off again each time a repository is opened (each
   * tab starts with it off).
   */
  const [showIgnored, setShowIgnored] = useState(false);
  /**
   * The Files tab shows all of B's files ("All"), not only the changed ones
   * ("Changed"). Elisa's choice: like "Ignored", kept across a Refresh and
   * a change of sides, back to "Changed" each time a repository is opened.
   */
  const [allFiles, setAllFiles] = useState(false);
  /** Under "All": folders without changed files the user opened, by path (see `visibleRows`). */
  const [opened, setOpened] = useState<ReadonlySet<string>>(() => new Set());
  /** Under "All": B's folders asked for, for one comparison. */
  const [listed, setListed] = useState<Listed>({ comparison: null, folders: new Map() });
  /** The left panel's view, picked in the icon column (Elisa's choice: Files, History, PRs later). */
  const [view, setView] = useState<View>("files");
  /** The History view was shown once: it stays in the page, hidden, to keep its list and scroll. */
  const [historyShown, setHistoryShown] = useState(false);
  /** The PR tab's lists: asked for when it opens, and on a refresh by hand while it is shown. */
  const pullLists = usePullLists(backend, repo);
  const askPulls = pullLists.ask;
  /** The pull request picked in the PR tab. */
  const [pickedPull, setPickedPull] = useState<PickedPull | null>(null);
  /** The History tab's branch picker; `null` means the default (the opened worktree's HEAD). */
  const [historyRev, setHistoryRev] = useState<string | null>(null);
  /**
   * What a commit clicked in the History tab put in the A and B dropdowns
   * (their "Commits" group), until a branch replaces it; and that commit.
   */
  const [commitA, setCommitA] = useState<SideOption | null>(null);
  const [commitB, setCommitB] = useState<SideOption | null>(null);
  const [pickedCommit, setPickedCommit] = useState<Commit | null>(null);
  /** The folder whose "Uncommitted changes" row was picked there instead, by path. */
  const [pickedFolder, setPickedFolder] = useState<string | null>(null);
  /**
   * The A/B pair the first History click replaced, for the "Back to …"
   * button (Elisa's choice): kept through more clicks, forgotten when a
   * dropdown is used or a repository opened.
   */
  const [back, setBack] = useState<BackTo | null>(null);
  /** The file another program asked for (see `openAsked`). */
  const [askedFile, setAskedFile] = useState<FileId | null>(null);
  /**
   * The ask whose A is found. Until it is this tab's latest, nothing is
   * compared: a new tab would first show the default comparison for a moment.
   */
  const [askDone, setAskDone] = useState<OpenAsked | null>(null);
  const askPending = openAsked !== null && askDone !== openAsked;
  /**
   * Whether the hint (CD-460) may show: set by each outside open; gone with any
   * choice of A or B, a History click or its close button. It shows only while
   * the worktree list says the opened folder is the main one and others exist
   * (`hintOthers`), so a Refresh corrects its count.
   */
  const [hintOn, setHintOn] = useState(false);
  const hintMac = useMemo(() => onMac(navigator.platform), []);
  useEffect(() => {
    if (openAsked === null) return;
    let live = true;
    const show = (start: SideOption | null) => {
      if (!live) return;
      setHintOn(true);
      // As a tab just opened, but with this A: what the user had chosen goes.
      setCommitA(start);
      setChosenA(start?.key ?? null);
      setCommitB(null);
      setChosenB(null);
      setPickedCommit(null);
      setPickedFolder(null);
      setBack(null);
      setHeld(null);
      setView("files");
      setClosed(new Set());
      if (openAsked.file !== null) setChosenFile(openAsked.file);
      setAskedFile(openAsked.file);
      setRefresh((n) => n + 1);
      setAskDone(openAsked);
    };
    const find = async () => {
      const worktree = (await backend.listWorktrees(repo)).find((w) => w.opened);
      return gate.run(() => reviewStart(backend, repo, worktree));
    };
    // Without it (an error, which the comparison shows too): the default A.
    find().then(show, () => show(null));
    return () => {
      live = false;
    };
  }, [backend, repo, openAsked, gate]);

  // Branches and worktrees of the repository: the A/B choices.
  const repoInfo = useAsync(
    repo
      ? () => readOrGone(backend, repo, () => Promise.all([backend.listWorktrees(repo), backend.listBranches(repo)]), gate)
      : null,
    [backend, repo],
    listsReload,
    gate,
  );
  // The folder was deleted (e.g. a removed worktree) or leads elsewhere: the
  // tab says only that (see `FolderGone`), and nothing watches or refreshes
  // it. Adjusted while rendering, so no other message shows for a frame.
  const [gone, setGone] = useState<FolderProblem | null>(null);
  const nowGone = folderProblem(gone, repoInfo);
  if (nowGone !== gone) {
    setGone(nowGone);
    // Or it shows for a frame when the folder is back.
    if (nowGone) setWatchProblem(null);
  }
  // Branches merged into `main` or `master`: tagged in the pickers, noted in
  // History. Without them (an error) the tags just don't show.
  const mergedInfo = useAsync(repo ? () => backend.mergedBranches(repo) : null, [backend, repo], listsReload, gate);
  // The git line under the repository's error stays through retries, and while
  // it holds a change or why it failed (see `gitLineStays`). Adjusted while
  // rendering, so it is never removed for a frame.
  const [gitLineShown, setGitLineShown] = useState(false);
  const [gitLineHolds, setGitLineHolds] = useState(false);
  const showGitLine = gitLineStays(gitLineShown, repoInfo.status, gitLineHolds);
  if (showGitLine !== gitLineShown) setGitLineShown(showGitLine);
  const merged = useMemo(
    () => (mergedInfo.status === "ok" ? new Map(mergedInfo.data.map((m) => [m.refname, m])) : NO_MERGED),
    [mergedInfo],
  );
  const hintOthers = hintOn && repoInfo.status === "ok" ? otherWorktrees(repoInfo.data[0]) : 0;
  const options = useMemo(
    () => (repoInfo.status === "ok" ? sideOptions(...repoInfo.data, merged) : []),
    [repoInfo, merged],
  );
  const revs = useMemo(
    () => (repoInfo.status === "ok" ? historyRevs(...repoInfo.data, merged) : []),
    [repoInfo, merged],
  );
  // The folder of the branch History shows, and how many of its files aren't
  // in a commit yet: a comparison of its own (as in the worktree picker), so
  // the number is what a click on its row lists.
  const showsHistory = view === "history";
  const historyShownRev = shownRev(revs, historyRev);
  const folder = repoInfo.status === "ok" ? folderOf(historyShownRev, repoInfo.data[0]) : null;
  const [historyOpens, setHistoryOpens] = useState(0);
  // What to count: only while History is on screen, and again each time it is
  // opened, since the folder may not have been watched meanwhile. Once the
  // worktrees are listed, so it starts from the same last commit as a click.
  const toCount = useRef<{ path: string; head: string; reload: string } | null>(null);
  if (showsHistory && repoInfo.status === "ok" && !repoInfo.reloading) {
    toCount.current = folder?.head
      ? { path: folder.path, head: folder.head, reload: `${listsReload} ${historyOpens}` }
      : null;
  }
  const count = toCount.current;
  const uncommitted = useAsync(
    count ? () => backend.changeCount(repo, { kind: "rev", rev: count.head }, count.path) : null,
    // A new last commit: the number for the one before it goes at once.
    [backend, repo, count?.path, count?.head],
    count?.reload,
    gate,
  );
  const folderChanges = useMemo<FolderChanges>(() => {
    if (!folder) return { kind: "none" };
    // Another branch was picked while the worktrees are listed again.
    if (count?.path !== folder.path) return { kind: "unknown" };
    if (uncommitted.status === "error") return { kind: "error", error: uncommitted.error };
    if (uncommitted.status !== "ok") return { kind: "unknown" };
    return uncommitted.data > 0 ? { kind: "some", count: uncommitted.data } : { kind: "none" };
  }, [folder?.path, count?.path, uncommitted]);
  // The bases chosen by hand in History belong to the repository, whichever
  // of its worktrees is opened.
  const repoKey =
    (repoInfo.status === "ok" ? repoInfo.data[0].find((w) => w.main)?.path : undefined) ?? picked.path;
  // Whether the worktree had no commits when the tab opened: A then stays
  // "nothing" after the first one (see `defaultSides`). Adjusted while
  // rendering, so another A never shows for a frame.
  const [startedEmpty, setStartedEmpty] = useState(false);
  const defaults =
    repoInfo.status === "ok" ? defaultSides(...repoInfo.data, startedEmpty) : { a: null, b: null };
  if (!startedEmpty && defaults.a === NO_COMMITS.key) setStartedEmpty(true);
  // What A offers on its own, before a clicked commit.
  const ownA = useMemo(() => headedBy(startedEmpty ? NO_COMMITS : null, options), [startedEmpty, options]);
  // A clicked commit (or its parent) heads its side's dropdown, in a "Commits" group.
  const optionsA = headedBy(commitA, ownA);
  const optionsB = headedBy(commitB, options);
  const optionA = shownOption(chosenA, commitA, ownA, defaults.a);
  const optionB = shownOption(chosenB, commitB, options, defaults.b);
  const a = optionA?.side;
  const b = optionB?.side;
  /** What the headers above the diff call the sides. */
  const sideNames = { a: optionA && shortLabel(optionA), b: optionB && shortLabel(optionB) };

  // Ignored names come only from a worktree side: without one, the toggle is off.
  const hasWorktree = a?.kind === "worktree" || b?.kind === "worktree";
  const askIgnored = showIgnored && hasWorktree;
  const files = useAsync(
    repo && a && b && !askPending ? () => backend.changedFiles(repo, a, b, { showIgnored: askIgnored }) : null,
    [backend, repo, optionA?.key, optionB?.key, askIgnored, openAsked, askPending],
    listsReload,
    gate,
  );
  const fileList = files.status === "ok" ? files.data.files : NO_FILES;
  const ignored = files.status === "ok" ? files.data.ignored : undefined;
  // Previews read from this comparison, so they match the list.
  const comparison = files.status === "ok" ? files.data.comparison : null;
  // Added and removed lines per file, filled in after the list is shown, in
  // the tree's order (folders first) so the files at the top get counts first.
  const countOrder = useMemo(() => filesInOrder(buildTree(fileList)), [fileList]);
  // What is compared: a Refresh compares the same again, so the last
  // comparison's line counts, and under "All" its folder listings, show until
  // they are asked for again.
  const sides = [repo, optionA?.key, optionB?.key, askIgnored].join("\0");
  const { counts: lineCounts, counting } = useLineCounts(backend, comparison, sides, countOrder, gate);
  // Under "All", the folders listed so far for this comparison (what to ask
  // for next), and what the tree shows meanwhile.
  const listings =
    allFiles && comparison !== null
      ? listed.comparison === comparison
        ? listed.folders
        : NO_LISTINGS
      : undefined;
  const shown = useMemo(
    () => (allFiles && comparison !== null ? shownListings(listed, comparison, sides, fileList) : undefined),
    [allFiles, comparison, listed, sides, fileList],
  );
  const tree = useMemo(() => buildTree(fileList, ignored, shown), [fileList, ignored, shown]);
  // The chosen file: a changed one, or under "All" an unchanged one once its
  // folder is listed; else the tree's first changed file (also after a
  // refresh removed it).
  const chosenChanged =
    askedFile !== null && chosenFile === askedFile
      ? openedFile(fileList, askedFile)
      : fileList.find((f) => f.id === chosenFile);
  const unchanged = useMemo(
    () => (!chosenChanged && shown && chosenFile !== null ? findUnchanged(tree, chosenFile) : undefined),
    [chosenChanged, shown, chosenFile, tree],
  );
  // A file asked for from outside that didn't change: said, since another one shows.
  const askedUnchanged =
    files.status === "ok" && askedFile !== null && chosenFile === askedFile && !chosenChanged && !unchanged;
  const selected = unchanged ? undefined : (chosenChanged ?? firstFile(tree));
  const rows = useMemo(
    () => visibleRows(tree, closed, allFiles ? openedFor(opened, unchanged?.id) : undefined),
    [tree, closed, allFiles, opened, unchanged?.id],
  );
  // Stable handlers, so the memoized file list doesn't draw again while the
  // panel is dragged wider (only the width changes then).
  const toggleFolder = useCallback((folder: FolderNode, open: boolean) => {
    setClosed((before) => toggleClosed(before, folder, open));
    setOpened((before) => toggleOpened(before, folder, open));
    // Under "All", opening a folder whose listing failed asks for it again.
    const id = folder.id;
    if (open && id !== null) setListed((before) => retryListing(before, id));
  }, []);
  const selectFile = useCallback((id: string) => setChosenFile(id), []);

  // Under "All": lists the top and each open folder not asked for yet, in
  // one call within the backend's limits (see `nextBatch`), one call at a
  // time: the next goes when the answer comes.
  useEffect(() => {
    if (!listings || comparison === null || listingPending(listings)) return;
    // After a Refresh, every folder shown from the last comparison is listed
    // again too (closed ones and a compact row's outer ones included),
    // outermost first; then the open ones not asked for yet.
    const { batch: wanted, tooLong } = nextBatch(
      outermostFirst([
        ...keptToRelist(listed, comparison, sides),
        ...foldersToList(rows).filter((id) => !listings.has(id)),
      ]),
    );
    const finish = (answer: ListingAnswer) => setListed((before) => finishListing(before, comparison, answer));
    if (tooLong.length > 0) {
      setListed((before) =>
        finishListing(startListing(before, comparison, tooLong, sides), comparison, {
          ids: tooLong,
          error: ID_TOO_LONG,
        }),
      );
    }
    if (wanted.length === 0) return;
    setListed((before) => startListing(before, comparison, wanted, sides));
    gate.run(() => backend.folderEntries(comparison, wanted)).then(
      (listings) => finish({ ids: wanted, listings }),
      (error: unknown) => finish({ error: errorMessage(error), ids: wanted }),
    );
  }, [backend, comparison, listings, listed, rows, sides, gate]);

  const sidebar = useSidebarWidth(sidebarWidth);
  const split = useHistorySplit(historyShare);
  const viewIds = useId();
  const filesHeading = useId();

  // A commit of the History tab: A = its first parent, B = the commit
  // (Elisa's choice). Picking a branch in a dropdown replaces its side.
  // What the next History click would replace, for "Back to …": the options
  // shown, not the raw choices, since "the default" can change with a
  // Refresh (Codex review of PR #50). One gone by then falls back to the
  // default, as any choice no longer offered does.
  const current: BackTo = {
    chosenA: optionA?.key ?? null,
    chosenB: optionB?.key ?? null,
    commitA,
    commitB,
    pickedCommit,
    pickedFolder,
  };
  const currentRef = useRef(current);
  currentRef.current = current;
  const pickCommit = useCallback((commit: Commit, parent: Commit | undefined) => {
    const { a, b } = commitOptions(commit, parent);
    setBack((before) => before ?? currentRef.current);
    setHintOn(false);
    setCommitA(a);
    setCommitB(b);
    setChosenA(a.key);
    setChosenB(b.key);
    setPickedCommit(commit);
    setPickedFolder(null);
  }, []);
  // The "Uncommitted changes" row: the branch's last commit against its folder.
  const pickFolder = useCallback((folder: Worktree) => {
    const a = lastCommitOf(folder);
    setBack((before) => before ?? currentRef.current);
    setHintOn(false);
    setCommitA(a);
    setCommitB(null);
    setChosenA(a.key);
    setChosenB(sideKey({ kind: "worktree", path: folder.path }));
    setPickedCommit(null);
    setPickedFolder(folder.path);
  }, []);
  const chooseA = (key: string) => {
    setHintOn(false);
    setChosenA(key);
    if (key !== commitA?.key) setCommitA(null);
    setBack(null);
  };
  const chooseB = (key: string) => {
    setHintOn(false);
    setChosenB(key);
    if (key !== commitB?.key) setCommitB(null);
    setBack(null);
  };
  // Named from the options as they are now: what the click restores.
  const backText =
    back &&
    backLabel(
      shownOption(back.chosenA, back.commitA, ownA, defaults.a),
      shownOption(back.chosenB, back.commitB, options, defaults.b),
    );
  const goBack = () => {
    if (!back) return;
    setChosenA(back.chosenA);
    setChosenB(back.chosenB);
    setCommitA(back.commitA);
    setCommitB(back.commitB);
    setPickedCommit(back.pickedCommit);
    setPickedFolder(back.pickedFolder);
    setBack(null);
  };
  // The list shows the commit B is, while B is still the clicked one.
  const commitShown = pickedCommit && commitB && optionB?.key === commitB.key ? pickedCommit : null;
  const folderPicked = folder !== null && pickedFolder === folder.path && b?.kind === "worktree" && b.path === folder.path;
  const worktrees = repoInfo.status === "ok" ? repoInfo.data[0] : NO_WORKTREES;
  const rowOf = (side: Side | undefined) => sideRow(side, revs, worktrees, folder, folderChanges);
  // A shallow clone may not have the parent: say so, above git's error.
  const parentMissing =
    files.status === "error" && commitShown?.shallow === true && optionA?.key === commitA?.key;
  const chooseView = (id: string) => {
    if (id !== "files" && id !== "history" && id !== "prs") return;
    setView(id);
    if (id === "history") {
      setHistoryShown(true);
      if (view !== "history") setHistoryOpens((n) => n + 1);
    }
    if (id === "prs" && view !== "prs") askPulls();
  };
  const pulls = pullLists.list;
  const pullsListed = pulls.status === "ok" && pulls.data.kind === "listed" ? pulls.data : null;
  const pullShown = shownPull(pullsListed, pickedPull);
  const showsPulls = view === "prs";
  // The one opened from the list: its own commits, files and diff, apart from A and B.
  const review = usePullReview(backend, repo, pullLists.asked, gate);
  const pullsToPick = pullsListed !== null && pullsListed.pulls.length > 0;
  const pullInBar = review.opened?.pull ?? pullShown;
  const pullAB =
    showsPulls && pullInBar
      ? pullSides(pullInBar, review.commits.status === "ok" ? review.commits.data : null, review.commit)
      : null;
  // What was clicked goes away with its panel: the focus moves to the panel that takes its place.
  const pullsPanel = useRef<HTMLElement>(null);
  const focusInPulls = (...selectors: string[]) =>
    selectors
      .map((selector) => pullsPanel.current?.querySelector<HTMLElement>(selector))
      .find((found) => found)
      ?.focus();
  const openPull = (pull: PullRequest) => {
    if (!pullsListed) return;
    const { github } = pullsListed;
    flushSync(() => {
      setPickedPull({ github, number: pull.number });
      review.open(github, pull);
    });
    focusInPulls(".pull-overview-row button");
  };
  // From the overview, which goes away: in the panel, Esc goes back to the list.
  const openPullCommit = (id: string | null) => {
    flushSync(() => review.chooseCommit(id));
    focusInPulls(".opened-pull");
  };
  // What a Refresh found never changes the diff being read: the user asks for it.
  const newer = newerPull(pullsListed, review.opened);
  const showNewer = (pull: PullRequest) => {
    flushSync(() => review.openNewer(pull));
    focusInPulls(".opened-pull");
  };
  const closePull = () => {
    flushSync(review.close);
    // No rows when a Refresh found none: then Open | Closed.
    focusInPulls('[role="option"][tabindex="0"]', '[role="radio"][tabindex="0"]');
  };

  // A new comparison of the same sides (a Refresh) keeps the open diff on
  // screen until the file is read again: unchanged, it isn't rebuilt at all.
  // With the comparison it was read from: "ask why" asks about the diff on
  // screen, which during a Refresh is still the one before.
  const contents = useAsync(
    comparison && selected
      ? () =>
          backend
            .fileContents(comparison, selected.id)
            .then((read) => ({ read, from: comparison }))
      : null,
    [backend, optionA?.key, optionB?.key, selected?.id],
    comparison,
    gate,
  );
  // Like the diff: a Refresh keeps the unchanged file on screen until it is
  // read again, and an unchanged text isn't drawn again.
  const unchangedContent = useAsync(
    comparison && unchanged ? () => backend.unchangedFile(comparison, unchanged.id) : null,
    [backend, optionA?.key, optionB?.key, unchanged?.id],
    comparison,
    gate,
  );
  const reloading = [repoInfo, files, contents, unchangedContent, pulls, review.files, review.contents].some(
    (s) => s.status === "ok" && s.reloading,
  );

  // Refreshing on its own (T160, see `autoRefresh.ts`).
  // What the viewer shows for the current choice: on screen (`settled`
  // false, a reloading file counts with its last content), or loaded for
  // the latest comparison (`settled`).
  const viewedNow = (settled: boolean): Viewed<ChangedFile, UnchangedNode> | Unsettled | null => {
    // The list couldn't be compared again: the held file is all there is.
    if (settled && files.status === "error") return "failed";
    if (settled && (files.status !== "ok" || files.reloading)) return "loading";
    const notReady = (state: AsyncState<unknown>) =>
      state.status === "error" ? "error" : state.status !== "ok" || (settled && state.reloading) ? "loading" : null;
    if (unchanged) {
      if (unchangedContent.status !== "ok" || (settled && unchangedContent.reloading)) {
        return notReady(unchangedContent);
      }
      return { kind: "unchanged", key: unchanged.key, node: unchanged, content: unchangedContent.data };
    }
    if (!selected) return null;
    if (contents.status !== "ok" || (settled && contents.reloading)) return notReady(contents);
    return {
      kind: "diff",
      key: `f:${selected.id}`,
      file: selected,
      contents: contents.data.read,
      from: contents.data.from,
    };
  };
  // A held file belongs to the sides, the file and the files shown when it
  // was held ("All" or "Changed").
  const choice = [sides, chosenFile ?? "", allFiles].join("\0");
  const heldNow = held && held.choice === choice ? held : null;
  // "Ask why" asks about the diff on screen: a held one, or during a Refresh
  // the one before, each with the comparison it was read from.
  const heldDiff = heldNow?.viewed.kind === "diff" ? heldNow.viewed : null;
  const shownFrom = heldNow
    ? (heldDiff?.from ?? null)
    : contents.status === "ok"
      ? contents.data.from
      : null;
  const shownFile = heldNow ? heldDiff?.file.id : selected?.id;
  const shownPath = heldNow ? heldDiff?.file.path : selected?.path;
  const shownOldPath = (heldNow ? heldDiff?.file.oldPath : selected?.oldPath) ?? null;
  /**
   * Reads the repository again, without asking GitHub: for a change of the git
   * in use, and for a diff whose comparison was dropped ("ask why").
   */
  const refreshLocal = useCallback(() => {
    setHeld(null);
    setRefresh((n) => n + 1);
  }, []);
  const viewer = useRef<HTMLElement>(null);
  // The card may go with the diff it was about: the focus stays in the diff.
  const reloadDropped = useCallback(() => {
    refreshLocal();
    viewer.current?.focus();
  }, [refreshLocal]);
  // A held diff has the same sides (see `choice`): B is the one chosen now.
  const bIsCommit = b?.kind === "rev";
  const asker = useMemo<Asker | undefined>(
    () =>
      shownFrom && shownFile && shownPath !== undefined
        ? {
            ...askerFor(backend, shownFrom, shownFile, shownPath, reloadDropped),
            reason: bIsCommit ? "commit" : null,
            // For "Copy for agent" (CD-390).
            place:
              optionA && optionB
                ? {
                    opened: picked.path,
                    path: shownPath,
                    oldPath: shownOldPath,
                    a: { label: optionA.label, side: optionA.side },
                    b: { label: optionB.label, side: optionB.side },
                  }
                : undefined,
          }
        : undefined,
    [backend, shownFrom, shownFile, shownPath, shownOldPath, bIsCommit, picked.path, optionA, optionB],
  );
  // The same in the PR tab, for its own diff (a failed read removes the card).
  const pullViewer = useRef<HTMLElement>(null);
  const reread = review.reread;
  const reloadPull = useCallback(() => {
    reread();
    pullViewer.current?.focus();
  }, [reread]);
  const pullAsker = useMemo<Asker | undefined>(() => {
    const { opened, commits, commit, selected: file, contents: diff } = review;
    if (!opened || !file || commits.status !== "ok" || diff.status !== "ok") return undefined;
    const sides = pullSides(opened.pull, commits.data, commit);
    return {
      ...askerFor(backend, diff.data.from, file.id, file.path, reloadPull),
      reason: commit === null ? "pull" : "commit",
      place: {
        opened: picked.path,
        path: file.path,
        oldPath: file.oldPath,
        a: promptSide(sides.a),
        b: promptSide(sides.b),
        pull: { github: opened.github, number: opened.pull.number },
      },
    };
  }, [backend, picked.path, review.opened, review.commits, review.commit, review.selected, review.contents]);
  const stale = heldNow ? staleness(heldNow.viewed, viewedNow(true)) : null;
  const note = stale ? staleNote(stale) : null;
  useEffect(() => {
    // Another choice, or the same content again: nothing to keep.
    if (held && (held.choice !== choice || stale === "same")) setHeld(null);
  }, [held, choice, stale]);

  const onScreen = useRef<Held<ChangedFile, UnchangedNode> | null>(null);
  const shownNow = viewedNow(false);
  const shownOk = typeof shownNow === "object" && shownNow !== null;
  onScreen.current = heldNow ?? (shownOk ? { viewed: shownNow, choice } : null);
  const autoStep = useCallback((event: AutoEvent) => {
    const next = nextAuto(auto.current, event);
    auto.current = next.state;
    if (!next.start) return;
    // The file on screen stays there until the reader asks for the new one.
    setHeld(onScreen.current);
    setAutoRefresh((n) => n + 1);
  }, []);
  // An automatic refresh is done once the lists have loaded (at once when
  // there is nothing to load). History's first page is a quick `git log`.
  const listsBusy = [repoInfo, mergedInfo, files, uncommitted].some(
    (s) => s.status === "loading" || (s.status === "ok" && s.reloading),
  );
  useEffect(() => {
    if (!listsBusy) autoStep("done");
  }, [listsBusy, autoRefresh, autoStep]);
  // Hidden (the window minimised, or another tab shown), the tab refreshes
  // nothing; shown again, once if something changed meanwhile.
  const windowShown = useWindowShown();
  const onScreenNow = active && windowShown;
  useEffect(() => autoStep(onScreenNow ? "shown" : "hidden"), [onScreenNow, autoStep]);
  // A tab not shown isn't watched: anything may change meanwhile, so it
  // refreshes once when shown again, after its watch is back (below): a
  // change made while the watch starts is then in the comparison or in a
  // signal, never in neither.
  const wasHidden = useRef(false);
  useEffect(() => {
    if (!active) wasHidden.current = true;
  }, [active]);
  // The worktree sides, as one key: only they add folders to watch (the
  // git folder, watched even without sides, covers branches), and a
  // refresh builds new side objects, which mustn't start another watch.
  const compared = new Set([a, b].flatMap((side) => (side?.kind === "worktree" ? [side.path] : [])));
  // History counts its folder's changes: watched too, when there is room for it.
  if (showsHistory && folder && compared.size < 2) compared.add(folder.path);
  const watchKey = JSON.stringify([...compared].sort());
  useEffect(() => {
    // Back from gone, this runs again and watches the folder anew.
    if (!active || gone) return;
    const watched = (JSON.parse(watchKey) as string[]).map((path): Side => ({ kind: "worktree", path }));
    let live = true;
    let stop: (() => void) | undefined;
    // Still owed until this watch is ready: one replaced before (other
    // sides chosen meanwhile) passes it on.
    const catchUp = wasHidden.current;
    setWatchProblem(null);
    backend
      .watch(repo, watched, (signal) => {
        // A watch this page has let go of says nothing.
        if (!live) return;
        if (signal.kind === "trouble") setWatchProblem(signal.error);
        autoStep("signal");
      })
      .then(
        (stopWatch) => {
          if (!live) return stopWatch();
          stop = stopWatch;
          wasHidden.current = false;
          if (catchUp) autoStep("signal");
        },
        (error: unknown) => {
          if (!live) return;
          setWatchProblem(errorMessage(error));
          wasHidden.current = false;
          if (catchUp) autoStep("signal");
        },
      );
    return () => {
      live = false;
      stop?.();
    };
  }, [backend, repo, active, gone, watchKey, autoStep]);
  // Without a (complete) watch: every 10 s, while the tab is shown.
  useEffect(() => {
    if (!active || gone || watchProblem === null) return;
    const timer = setInterval(() => autoStep("signal"), POLL_MS);
    return () => clearInterval(timer);
  }, [active, gone, watchProblem, autoStep]);
  // "Reload" goes away once clicked: the focus goes to the file it shows.
  const reloadHeld = () => {
    setHeld(null);
    // After a failed refresh or read there is nothing new to show: compare again.
    if (retries(stale)) setRefresh((n) => n + 1);
    viewer.current?.focus();
  };
  const refreshByHand = () => {
    refreshLocal();
    if (view === "prs") askPulls();
  };
  const viewNow = useRef(view);
  viewNow.current = view;
  // ⌘R: each ask is a new object, so it refreshes once; one for another tab
  // (or made before this tab was put in the page) does nothing here.
  useEffect(() => {
    if (refreshAsked?.repo !== repo) return;
    setHeld(null);
    setRefresh((n) => n + 1);
    if (viewNow.current === "prs") askPulls();
  }, [refreshAsked, repo, askPulls]);

  if (gone) {
    return (
      <div className="repo-view" id={panelId} role="tabpanel" aria-labelledby={tabId} hidden={!active}>
        <FolderGone
          problem={gone}
          path={picked.path}
          onOpen={onOpen}
          onClose={onClose}
          onRetry={refreshLocal}
        />
      </div>
    );
  }

  // An existing tab can still hold an older diff or even a pull request.
  // Keep the whole old comparison off screen until both new sides are ready.
  if (askPending) {
    return (
      <div className="repo-view" id={panelId} role="tabpanel" aria-labelledby={tabId} hidden={!active}>
        <p className="muted pad" role="status">Finding the starting commit…</p>
      </div>
    );
  }

  return (
    <div className="repo-view" id={panelId} role="tabpanel" aria-labelledby={tabId} hidden={!active}>
      <Toolbar>
        {showsPulls ? (
          pullAB ? (
            <>
              <PullSideLabel label="A" side={pullAB.a} />
              <span className="arrow">
                <ArrowIcon />
              </span>
              <PullSideLabel label="B" side={pullAB.b} />
            </>
          ) : (
            <span className="muted">{pullsToPick && "Pick a pull request to see what it changes."}</span>
          )
        ) : (
          <>
            <SidePicker
              label="A"
              options={optionsA}
              value={optionA}
              other={optionB}
              loading={repoInfo.status === "loading"}
              onChange={chooseA}
            />
            <span className="arrow">
              <ArrowIcon />
            </span>
            <SidePicker
              label="B"
              options={optionsB}
              value={optionB}
              other={optionA}
              loading={repoInfo.status === "loading"}
              onReview={onReview}
              onChange={chooseB}
            />
          </>
        )}
        <ToolbarSpacer />
        <Button icon={<WrapIcon />} pressed={wrap} onClick={() => onWrap(!wrap)}>
          Wrap lines
        </Button>
        <IconButton
          icon={<RefreshIcon />}
          label="Refresh"
          className={reloading ? "refreshing" : undefined}
          onClick={refreshByHand}
        />
      </Toolbar>

      {/* Not while the repository is first read: the folder may turn out to be gone. */}
      {watchProblem !== null && repoInfo.status !== "loading" && (
        <p className="notice watch-problem" role="status">
          Not watching for changes: {watchProblem}. Refreshing every {POLL_MS / 1000} s.
        </p>
      )}
      {askedUnchanged && (
        <p className="notice asked-file" role="status">
          No changes to <code>{visibleText(askedFile)}</code> between A and B.
        </p>
      )}
      {showGitLine && (
        <div className="repo-error">
          {repoInfo.status === "error" && (
            <p className="error">Couldn't read the repository: {repoInfo.error}</p>
          )}
          {/* The git in use may be the cause: it can be changed here, and the repository is read again. */}
          <GitLine
            backend={backend}
            onChanged={refreshLocal}
            readsAgain={repoInfo.status === "ok"}
            onHold={setGitLineHolds}
          />
        </div>
      )}

        <div className="workspace">
          <IconTabs
            label="Views"
            tabs={VIEWS}
            selectedId={view}
            onSelect={chooseView}
            controls={sidebar.id}
            idPrefix={viewIds}
          />
          <div className="body" ref={sidebar.body}>
            <aside
              className="files"
              ref={split.panel}
              id={sidebar.id}
              role="tabpanel"
              aria-labelledby={iconTabId(viewIds, view)}
              aria-busy={reloading || (listings !== undefined && listingPending(listings))}
              style={{ width: sidebar.width }}
            >
              {historyShown && (
                <section
                  className="history"
                  id={split.id}
                  aria-label="History"
                  hidden={view !== "history"}
                  style={split.height === null ? undefined : { flex: `0 0 ${split.height}px` }}
                >
                  <HistoryPanel
                    gate={gate}
                    backend={backend}
                    repo={repo}
                    revs={revs}
                    revsLoading={repoInfo.status === "loading"}
                    chosenRev={historyRev}
                    onChooseRev={setHistoryRev}
                    refresh={listsReload}
                    selectedKey={folderPicked ? UNCOMMITTED_KEY : commitShown?.id}
                    onPick={pickCommit}
                    folder={folder}
                    changes={folderChanges}
                    onPickFolder={pickFolder}
                    sideRows={{ a: rowOf(a), b: rowOf(b) }}
                    namedByA={optionA?.names ?? (a?.kind === "rev" ? a.rev : undefined)}
                    merged={merged}
                    repoKey={repoKey}
                  />
                </section>
              )}
              {view === "history" && split.splitter}
              {showsPulls && (
                <section className="files-section" aria-label="Pull requests" ref={pullsPanel}>
                  {review.opened ? (
                    <OpenedPull
                      review={{ ...review, opened: review.opened }}
                      onClose={closePull}
                      onOpenInGitHub={() =>
                        review.opened
                          ? backend.openPullRequest(repo, review.opened.github, review.opened.pull.number)
                          : Promise.resolve()
                      }
                    />
                  ) : (
                    <PullsPanel
                      state={pulls}
                      which={pullLists.which}
                      onChooseWhich={(which) => {
                        // The list that shows already keeps its picked one.
                        if (which === pullLists.which) return;
                        setPickedPull(null);
                        pullLists.choose(which);
                      }}
                      selected={pullShown?.number ?? null}
                      onSelect={(number) => pullsListed && setPickedPull({ github: pullsListed.github, number })}
                      onOpen={openPull}
                    />
                  )}
                </section>
              )}
              <section className="files-section" aria-labelledby={filesHeading} hidden={showsPulls}>
                <h2 className="files-header" id={filesHeading} tabIndex={-1}>
                  Files
                  {files.status === "ok" && (
                    <CountPill
                      count={fileList.length}
                      label={`${fileList.length} changed ${fileList.length === 1 ? "file" : "files"}`}
                    />
                  )}
                  {counting && (
                    <span className="counting-lines" title="Counting lines…" aria-hidden="true" />
                  )}
                </h2>
                {back && backText && (
                  <div className="back-row">
                    <Button icon={<BackIcon />} title={backText} onClick={goBack}>
                      <span className="back-label">{backText}</span>
                    </Button>
                  </div>
                )}
                {hintOthers > 0 && (
                  <WorktreeHint
                    others={hintOthers}
                    // The demo has no menu to carry the key.
                    shortcut={backend.kind !== "tauri" ? undefined : hintMac ? "⌘⇧O" : "Ctrl+Shift+O"}
                    onReview={onReview}
                    onDismiss={() => {
                      setHintOn(false);
                      document.getElementById(filesHeading)?.focus();
                    }}
                  />
                )}
                {a && b && (
                  <div className="files-controls">
                    <Segmented
                      label="Files shown"
                      options={FILES_SHOWN}
                      value={allFiles ? "all" : "changed"}
                      onChange={(key) => setAllFiles(key === "all")}
                    />
                    <Button
                      icon={<EyeIcon />}
                      pressed={askIgnored}
                      disabled={!hasWorktree}
                      title={
                        hasWorktree
                          ? "Show ignored files"
                          : "Show ignored files: only a worktree side has them"
                      }
                      onClick={() => setShowIgnored(!showIgnored)}
                    >
                      Ignored
                    </Button>
                  </div>
                )}
                <FileList
                  state={files}
                  rows={rows}
                  lineCounts={lineCounts}
                  selectedKey={
                    heldNow ? heldNow.viewed.key : unchanged ? unchanged.key : selected && `f:${selected.id}`
                  }
                  allFiles={allFiles}
                  hasSides={Boolean(a && b)}
                  bothWorktrees={a?.kind === "worktree" && b?.kind === "worktree"}
                  repoStatus={repoInfo.status}
                  parentMissing={parentMissing}
                  onSelect={selectFile}
                  onToggle={toggleFolder}
                />
              </section>
            </aside>
            {sidebar.splitter}
            {showsPulls && (
              <section className="viewer" ref={pullViewer} tabIndex={-1} aria-label="Pull request">
                {newer && (
                  <div className="notice stale-note" role="status">
                    <span>This pull request has new commits.</span>
                    <Button onClick={() => showNewer(newer)}>Show it</Button>
                  </div>
                )}
                {review.opened && !review.showsOverview ? (
                  <PullDiff review={review} sides={pullAB} wrap={wrap} asker={pullAsker} />
                ) : (
                  (review.opened || pullsToPick) && (
                    <PullOverview
                      pull={review.opened?.pull ?? pullShown}
                      commits={review.opened ? review.commits : null}
                      commit={review.commit}
                      onCommit={openPullCommit}
                    />
                  )
                )}
              </section>
            )}
            {/* Hidden, not removed, under the PR tab: the diff keeps its place. */}
            <section
              className="viewer"
              hidden={showsPulls}
              ref={viewer}
              tabIndex={-1}
              aria-label="Diff"
              aria-busy={
                reloading || contents.status === "loading" || unchangedContent.status === "loading"
              }
            >
              {note && (
                <div className="notice stale-note" role="status">
                  <span>{note}</span>
                  <Button onClick={reloadHeld}>Reload</Button>
                </div>
              )}
              {/* A held file is drawn by the same components, so letting it go keeps the view and its scroll. */}
              {heldNow?.viewed.kind === "unchanged" ? (
                <UnchangedViewer
                  node={heldNow.viewed.node}
                  state={{ status: "ok", data: heldNow.viewed.content }}
                  wrap={wrap}
                />
              ) : heldNow?.viewed.kind === "diff" ? (
                <DiffView
                  file={heldNow.viewed.file}
                  contents={heldNow.viewed.contents}
                  sideNames={sideNames}
                  wrap={wrap}
                  asker={asker}
                />
              ) : unchanged ? (
                <UnchangedViewer node={unchanged} state={unchangedContent} wrap={wrap} />
              ) : !selected ? null : contents.status === "loading" ? (
                <p className="muted pad">Loading {visibleText(selected.path)}…</p>
              ) : contents.status === "error" ? (
                <p className="error">
                  Couldn't read {visibleText(selected.path)}: {contents.error}
                </p>
              ) : contents.status === "ok" ? (
                <DiffView
                  file={selected}
                  contents={contents.data.read}
                  sideNames={sideNames}
                  wrap={wrap}
                  asker={asker}
                />
              ) : null}
            </section>
          </div>
        </div>
    </div>
  );
}

/** Remembered "Wrap lines" choice; off when storage is unavailable. */
const WRAP_KEY = "cluediff.wrapLines";

function loadWrap(): boolean {
  try {
    return localStorage.getItem(WRAP_KEY) === "1";
  } catch {
    return false;
  }
}

function saveWrap(on: boolean) {
  try {
    localStorage.setItem(WRAP_KEY, on ? "1" : "0");
  } catch {
    // Not remembered; the toggle still works for this session.
  }
}

function SidePicker({
  label,
  options,
  value,
  other,
  loading,
  onReview,
  onChange,
}: {
  label: "A" | "B";
  options: SideOption[];
  value: SideOption | undefined;
  /** What the other side picked: its option shows that side's badge. */
  other: SideOption | undefined;
  loading: boolean;
  onReview?: () => void;
  onChange: (key: string) => void;
}) {
  const otherLabel = label === "A" ? "B" : "A";
  const items: DropdownOption[] = options.map((o) => ({
    key: o.key,
    label: o.label,
    rich: o.words && (
      <>
        {o.words.name}
        <span className="side-role">
          {" "}
          · {o.words.role}
          {o.words.id !== null && (
            <>
              {" "}
              · <span className="side-id">{o.words.id}</span>
            </>
          )}
        </span>
      </>
    ),
    group: onReview && o.group === "Worktrees" ? "Worktrees (change B only)" : o.group,
    icon:
      o.group === "Commits" ? (
        <CommitIcon size={14} />
      ) : o.group === "Worktrees" ? (
        <WorktreeIcon size={14} />
      ) : (
        <BranchIcon size={14} />
      ),
    extra:
      o.tags.length > 0 || o.key === other?.key ? (
        <>
          {o.tags.map((tag) => (
            <Tag key={tag}>{tag}</Tag>
          ))}
          {o.key === other?.key && (
            <span title={`Picked for side ${otherLabel}`}>
              <span aria-hidden="true">
                <SideBadge side={otherLabel} />
              </span>
              <span className="visually-hidden">picked for side {otherLabel}</span>
            </span>
          )}
        </>
      ) : undefined,
  }));
  const review = "review-worktree";
  const first = options.findIndex((o) => o.group === "Worktrees");
  if (onReview && first >= 0) {
    items.splice(first, 0, {
      key: review,
      group: "Worktrees",
      icon: <ArrowIcon />,
      label: "Review a worktree…",
      extra: <span className="tag review-effect">Automatically set A and B</span>,
    });
  }
  return (
    <Dropdown
      className="side-picker"
      title={value && sideTitle(value)}
      label={`Side ${label}`}
      leading={<SideBadge side={label} />}
      options={items}
      value={value?.key}
      onChange={(key) => key === review ? onReview?.() : onChange(key)}
      placeholder={loading ? "Loading…" : options.length ? "Choose…" : "—"}
      disabled={options.length === 0}
    />
  );
}

/** "Ask why" about the file `id` of the comparison `from`: what the Files and PR tabs share. */
function askerFor(
  backend: Backend,
  from: ComparisonId,
  id: FileId,
  path: string,
  reload: () => void,
): Omit<Asker, "reason" | "place"> {
  return {
    comparison: from,
    kept: () => backend.comparisonKept(from),
    reload,
    ask: (lines, question, ticket, agent) => backend.askWhy(from, id, lines, question, ticket, agent),
    agents: () => backend.askAgents(),
    chooseAgent: (agent) => backend.chooseAskAgent(agent),
    // Nothing to show if the browser can't be started: the guide is also on the website.
    openGuide: () => void backend.openGuide("what-ask-why-sends").catch(() => {}),
    // Nothing to do if it fails: the ask ends at its time limit.
    stop: (ticket) => void backend.stopAsk(ticket).catch(() => {}),
    // The online demo's prepared examples for this file (T220).
    examples: backend.kind === "demo" ? DEMO_ASK_EXAMPLES.filter((example) => example.path === path) : undefined,
  };
}

/** The right side of the PR tab with a file selected: its diff in the pull request, or in one of its commits. */
function PullDiff({
  review,
  sides,
  wrap,
  asker,
}: {
  review: PullReview;
  sides: ReturnType<typeof pullSides> | null;
  wrap: boolean;
  asker: Asker | undefined;
}) {
  const { selected, commits, files, contents } = review;
  // Without a list, the panel says why. New commits are downloaded first ("Show it").
  if (!selected) {
    const loading = commits.status === "loading" || files.status === "loading";
    return loading ? <p className="muted pad">Comparing…</p> : null;
  }
  if (contents.status === "error") {
    return (
      <p className="error">
        Couldn't read {visibleText(selected.path)}: {contents.error}
      </p>
    );
  }
  if (contents.status !== "ok") return <p className="muted pad">Loading {visibleText(selected.path)}…</p>;
  return (
    <DiffView
      file={selected}
      contents={contents.data.read}
      sideNames={{ a: sides ? sideText(sides.a) : undefined, b: sides ? sideText(sides.b) : undefined }}
      wrap={wrap}
      asker={asker}
    />
  );
}

/** An unchanged file under "All": one read-only pane (Elisa's choice). */
function UnchangedViewer({
  node,
  state,
  wrap,
}: {
  node: UnchangedNode;
  state: AsyncState<FileContent>;
  wrap: boolean;
}) {
  if (state.status === "loading") return <p className="muted pad">Loading {visibleText(node.path)}…</p>;
  if (state.status === "error") {
    return (
      <p className="error">
        Couldn't read {visibleText(node.path)}: {state.error}
      </p>
    );
  }
  return state.status === "ok" ? <FileView path={node.path} content={state.data} wrap={wrap} /> : null;
}

/** An empty list that keeps its identity, so the tree isn't built again for nothing. */
const NO_FILES: ChangedFile[] = [];
/** The worktrees aren't listed yet. */
const NO_WORKTREES: Worktree[] = [];
/** No folder listed yet (a new comparison under "All"); keeps its identity, like `NO_FILES`. */
const NO_LISTINGS: ReadonlyMap<FolderId, FolderState> = new Map();

/** An A/B pair as the dropdowns showed it, to bring back with "Back to …". */
interface BackTo {
  /** The key of the option A showed. */
  chosenA: string | null;
  /** The key of the option B showed. */
  chosenB: string | null;
  commitA: SideOption | null;
  commitB: SideOption | null;
  pickedCommit: Commit | null;
  pickedFolder: string | null;
}

/** The left panel's views (Elisa's choice: icons only, the name in a tooltip). */
type View = "files" | "history" | "prs";

const VIEWS = [
  { id: "files", icon: <FilesIcon size={20} />, name: "Files" },
  { id: "history", icon: <HistoryIcon size={20} />, name: "History" },
  { id: "prs", icon: <PullRequestIcon size={20} />, name: "Pull requests" },
];

/** The Files tab's "Changed | All" switch. */
const FILES_SHOWN = [
  { key: "changed", label: "Changed", title: "Show the changed files only" },
  { key: "all", label: "All", title: "Show all of B's files: an unchanged one opens read-only" },
] as const;

/** The left panel's width when nothing is remembered, in px (`--sidebar-width`). */
const SIDEBAR_WIDTH = 272;
/** The narrowest the left panel can be dragged to, in px. */
const MIN_SIDEBAR = 200;
/** The widest it can be: this share of the window. */
const MAX_SIDEBAR_SHARE = 0.5;
const SIDEBAR_KEY = "cluediff.sidebarWidth";

function loadSidebarWidth(): number | null {
  try {
    const value = Number(localStorage.getItem(SIDEBAR_KEY));
    return Number.isFinite(value) && value > 0 ? value : null;
  } catch {
    return null;
  }
}

function saveSidebarWidth(width: number | null) {
  try {
    if (width === null) localStorage.removeItem(SIDEBAR_KEY);
    else localStorage.setItem(SIDEBAR_KEY, String(Math.round(width)));
  } catch {
    // Not remembered; the width still holds for this session.
  }
}

/**
 * A setting remembered across restarts in the page's storage, the same in
 * every tab: `null` for the default.
 */
function usePref<T>(load: () => T | null, save: (value: T | null) => void): Pref<T> {
  const [chosen, setChosen] = useState<T | null>(load);
  useEffect(() => save(chosen), [save, chosen]);
  return { chosen, setChosen };
}

/** Whether the window is shown (not minimised or hidden). */
function useWindowShown(): boolean {
  const [shown, setShown] = useState(() => !document.hidden);
  useEffect(() => {
    const onVisibility = () => setShown(!document.hidden);
    onVisibility();
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, []);
  return shown;
}

/**
 * The left panel's width (Elisa's choice: resizable, remembered across
 * restarts, the same in every tab): dragged or moved with the keys on the splitter at its right
 * edge, from 200 px to half the window. Enter or a double-click puts it back
 * to 272 px. `body` goes on the element holding the panel and the diff: the
 * splitter is placed over it.
 */
function useSidebarWidth({ chosen, setChosen }: Pref<number>) {
  const [bodyWidth, setBodyWidth] = useState(0);
  // A callback ref: the element comes and goes with the open repository.
  const [element, body] = useState<HTMLDivElement | null>(null);
  const id = useId();

  useLayoutEffect(() => {
    if (!element) {
      setBodyWidth(0);
      return;
    }
    setBodyWidth(element.clientWidth);
    const observer = new ResizeObserver(() => setBodyWidth(element.clientWidth));
    observer.observe(element);
    return () => observer.disconnect();
  }, [element]);

  const limits = { width: bodyWidth, minPane: MIN_SIDEBAR, maxShare: MAX_SIDEBAR_SHARE };
  const wanted = chosen ?? SIDEBAR_WIDTH;
  const share = bodyWidth > 0 ? clampShare(wanted / bodyWidth, limits) : 0;
  const width = bodyWidth > 0 ? Math.round(share * bodyWidth) : wanted;

  const splitter =
    bodyWidth > 0 ? (
      <Splitter
        share={share}
        limits={limits}
        onChange={(next) => setChosen(Math.round(next * bodyWidth))}
        onReset={() => setChosen(null)}
        label="Width of the files panel"
        controls={id}
        valueText={() => `${width} pixels`}
      />
    ) : null;
  return { body, id, width, splitter };
}

/** The History half's share of the panel when nothing is remembered. */
const HISTORY_SHARE = 0.5;
/** The lowest either half can be dragged to, in px: a header and about two rows. */
const MIN_HISTORY_HALF = 120;
const HISTORY_SPLIT_KEY = "cluediff.historyShare";

function loadHistoryShare(): number | null {
  try {
    const value = Number(localStorage.getItem(HISTORY_SPLIT_KEY));
    return Number.isFinite(value) && value > 0 && value < 1 ? value : null;
  } catch {
    return null;
  }
}

function saveHistoryShare(share: number | null) {
  try {
    if (share === null) localStorage.removeItem(HISTORY_SPLIT_KEY);
    else localStorage.setItem(HISTORY_SPLIT_KEY, share.toFixed(4));
  } catch {
    // Not remembered; the split still holds for this session.
  }
}

/**
 * The History view's split between the commits and the Files part (Elisa's
 * choice, after trying half and half: draggable, like the panel's width;
 * the same in every tab).
 * Dragged or moved with Up and Down on the line between them, each half at
 * least 120 px; Enter or a double-click puts it back to half each. A share
 * of the panel's height, remembered across restarts. `panel` goes on the
 * left panel: the splitter is placed over it.
 */
function useHistorySplit({ chosen, setChosen }: Pref<number>) {
  const [panelHeight, setPanelHeight] = useState(0);
  // A callback ref: the panel comes and goes with the open repository.
  const [element, panel] = useState<HTMLElement | null>(null);
  const id = useId();

  useLayoutEffect(() => {
    if (!element) {
      setPanelHeight(0);
      return;
    }
    setPanelHeight(element.clientHeight);
    const observer = new ResizeObserver(() => setPanelHeight(element.clientHeight));
    observer.observe(element);
    return () => observer.disconnect();
  }, [element]);

  const limits = { width: panelHeight, minPane: MIN_HISTORY_HALF };
  const share = clampShare(chosen ?? HISTORY_SHARE, limits);
  const height = panelHeight > 0 ? Math.round(share * panelHeight) : null;

  const splitter =
    height !== null ? (
      <Splitter
        share={share}
        limits={limits}
        onChange={setChosen}
        onReset={() => setChosen(null)}
        label="Height of the commit list"
        controls={id}
        valueText={() => `${height} pixels`}
        orientation="horizontal"
      />
    ) : null;
  return { panel, id, height, splitter };
}

/**
 * The window: a row of repo tabs (T170), one per open repository, and the
 * tab shown (see `RepoView`). The backend keeps the open tabs, so the next
 * start opens them again; without any, the start screen.
 */
function App() {
  const backend = useMemo(() => createBackend(), []);
  const mac = useMemo(() => onMac(navigator.platform), []);
  const [state, setState] = useState<RepoTabs>(NO_TABS);
  /** The tabs are known (asked from the backend once, at start). */
  const [ready, setReady] = useState(false);
  /** Tabs shown once: they stay in the page. A tab of the last run waits to be shown. */
  const [mounted, setMounted] = useState<ReadonlySet<RepoId>>(() => new Set());
  /** The file a new tab opens first (the demo's welcome opens one). */
  const [startFile, setStartFile] = useState<{ repo: RepoId; file: string } | null>(null);
  const [pickError, setPickError] = useState<string | null>(null);
  /** Each tab's last ask by another program to open its worktree; and why one couldn't be opened. */
  const [openAsks, setOpenAsks] = useState<ReadonlyMap<RepoId, OpenAsked>>(() => new Map());
  const [openError, setOpenError] = useState<string | null>(null);
  const [review, setReview] = useState<RepoId | null>(null);
  /** The "Use with Claude Code / Codex" panel is open (ClueDiff menu, CD-399). */
  const [useWithAgents, setUseWithAgents] = useState(false);
  /** The agents whose plugin is older than this app's, until the user has seen it (CD-408). */
  const [outdated, setOutdated] = useState<readonly AgentKind[]>([]);
  // The folder dialog is open: a second click does nothing. Not a disabled
  // button: that would drop the keyboard focus to the page while the dialog
  // is open, and it wouldn't come back when the dialog closes.
  const picking = useRef(false);
  const [wrap, setWrap] = useState(loadWrap);
  const onWrap = useCallback((on: boolean) => {
    setWrap(on);
    saveWrap(on);
  }, []);
  const sidebarWidth = usePref(loadSidebarWidth, saveSidebarWidth);
  const historyShare = usePref(loadHistoryShare, saveHistoryShare);
  const ids = useId();
  const openId = useId();
  const tabRow = useRef<HTMLDivElement>(null);
  /** Why the open tabs couldn't be saved, after a close. */
  const [saveError, setSaveError] = useState<string | null>(null);
  // Changes to the tabs reach the backend one at a time, in the order they
  // were made: a close's "show the next tab" can't land after a later click.
  const inOrder = useMemo(() => oneAtATime(), []);

  useEffect(() => {
    let live = true;
    backend.openRepos().then(
      (open) => live && setState(fromOpen(open)),
      // Not remembered: the app starts with no tab.
      () => {},
    ).finally(() => live && setReady(true));
    return () => {
      live = false;
    };
  }, [backend]);
  // A tab is put in the page the first time it is shown.
  const shown = state.shown;
  if (shown !== null && !mounted.has(shown)) setMounted(new Set([...mounted, shown]));

  const openRepo = async (file?: string) => {
    if (picking.current) return;
    picking.current = true;
    setPickError(null);
    try {
      const chosen = await backend.pickRepo();
      if (chosen === null) return;
      setOpenError(null);
      // Its tab is open: read again, since its folder may be back.
      if (keysRef.current.state.tabs.some((tab) => tab.id === chosen.id)) setRefreshAsked({ repo: chosen.id });
      if (file !== undefined) setStartFile({ repo: chosen.id, file });
      // The first tab removes the start screen and its button: a focus on it
      // goes to the "+" that takes its place.
      const onOpenButton = document.activeElement?.id === openId;
      // Drawn at once: a frame's wait could come before the "+" is in the page.
      flushSync(() => setState((before) => withPicked(before, chosen)));
      if (onOpenButton) document.getElementById(openId)?.focus();
      // The tab replaced goes with the button in it that asked.
      else if (chosen.replaces) tabRow.current?.querySelector<HTMLElement>('[role=tab][aria-selected="true"]')?.focus();
      // The pick saved it as shown, maybe before a slow close's "show the
      // next tab" still waiting in line: said again, after it.
      inOrder(() => backend.showRepo(chosen.id)).catch(() => {});
    } catch (error) {
      setPickError(errorMessage(error));
    } finally {
      picking.current = false;
    }
  };
  // Once a pick starts, Rust may already have saved its tab. Apply later
  // outside opens after it settles so no saved tab is lost and the last
  // request wins, even when both requests name the same tab.
  const reviewOrder = useMemo(() => oneAtATime(), []);
  // Closing the dialog restores its opener. On a successful review (including
  // an outside file open) focus the destination instead. Escape makes no ask.
  const asksBeforePick = useRef<typeof openAsks | null>(null);
  useLayoutEffect(() => {
    if (asksBeforePick.current && asksBeforePick.current !== openAsks && !review) {
      tabRow.current?.querySelector<HTMLElement>('[role=tab][aria-selected="true"]')?.focus();
    }
    asksBeforePick.current = review ? openAsks : null;
  }, [review, openAsks]);

  // Both entry points reset the comparison, including for an existing tab.
  const openForReview = useCallback((repo: PickedRepo, file: FileId | null) => {
    setReview(null);
    setOpenError(null);
    setState((before) => withPicked(before, repo));
    setOpenAsks((before) => new Map(before).set(repo.id, { file }));
    // Said again, as after a pick (see `openRepo`).
    inOrder(() => backend.showRepo(repo.id)).catch(() => {});
  }, [backend, inOrder]);

  // What another program asks to open (the `cluediff` command), once the tabs
  // of the last run are known: they would replace the one it opens.
  useEffect(() => {
    if (!ready) return;
    let live = true;
    const onOpen = (opened: OpenedPath) => {
      void reviewOrder(async () => {
        if (!live) return;
        if (opened.kind === "failed") setOpenError(opened.error);
        else openForReview(opened.repo, opened.file);
      });
    };
    const stop = backend.listenOpens(onOpen);
    stop.catch(() => {});
    return () => {
      live = false;
      stop.then((off) => off(), () => {});
    };
  }, [backend, openForReview, ready, reviewOrder]);
  useEffect(() => {
    // macOS only, like the panel that updates them.
    if (!ready || !mac || backend.kind === "demo") return;
    let live = true;
    void findPluginUpdates(backend, (agent) => {
      if (live) setOutdated((all) => (all.includes(agent) ? all : [...all, agent].sort()));
    });
    return () => {
      live = false;
    };
  }, [backend, mac, ready]);
  const heardOfUpdates = useCallback(() => {
    outdated.forEach(rememberHeard);
    // Only those shown: another agent may answer just now.
    setOutdated((all) => all.filter((agent) => !outdated.includes(agent)));
  }, [outdated]);
  // The panel, however it was opened, shows the updates itself.
  useEffect(() => {
    if (useWithAgents && outdated.length > 0) heardOfUpdates();
  }, [heardOfUpdates, outdated, useWithAgents]);
  const menuRepo = useRef(shown);
  menuRepo.current = shown;
  useEffect(() => {
    if (!ready) return;
    let live = true;
    const stop = backend.listenMenu((item) => {
      if (!live || document.querySelector("dialog[open]")) return;
      if (item === "useWithAgents") setUseWithAgents(true);
      else if (menuRepo.current) setReview(menuRepo.current);
      else setOpenError("a worktree. Open a repository first.");
    });
    stop.catch(() => {});
    return () => {
      live = false;
      stop.then((off) => off(), () => {});
    };
  }, [backend, ready]);
  const showTab = useCallback(
    (id: RepoId) => {
      setState((before) => (before.tabs.some((tab) => tab.id === id) ? { ...before, shown: id } : before));
      // Only for the next start: nothing to do if it fails.
      inOrder(() => backend.showRepo(id)).catch(() => {});
    },
    [backend, inOrder],
  );
  /**
   * Closes a tab. From the keyboard, the focus goes to the tab shown next,
   * or to "Open repository…" after the last one.
   */
  const closeTab = (id: RepoId, fromKeyboard: boolean) => {
    const closed = state.tabs.find((tab) => tab.id === id);
    const after = withClosed(state, id);
    setState(after);
    setMounted((before) => new Set([...before].filter((m) => m !== id)));
    // The backend withdraws the folder, then hears which tab is shown now.
    // A close saved means every close before it is saved too (the backend
    // tries those again): only then does the notice go.
    inOrder(() => backend.closeRepo(id)).then(
      () => setSaveError(null),
      (error: unknown) => {
        const name = closed ? visibleText(splitPath(closed.path).name) : "The tab";
        setSaveError(`${name} is closed, but the open tabs couldn't be saved (${errorMessage(error)}): it may open again at the next start.`);
      },
    );
    const next = after.shown;
    if (next !== null) inOrder(() => backend.showRepo(next)).catch(() => {});
    if (fromKeyboard) {
      requestAnimationFrame(() => {
        const tab = tabRow.current?.querySelector<HTMLElement>('[role=tab][aria-selected="true"]');
        (tab ?? document.getElementById(openId))?.focus();
      });
    }
  };
  // The tab keys work anywhere in the window (see `tabKey`); the focus goes
  // to the tab, since what had it may be hidden with the tab before.
  // ⌘W and ⌘R, in the desktop app only (see `windowKey`; the menu leaves
  // ⌘W to the page, see `menu.rs`).
  const [refreshAsked, setRefreshAsked] = useState<{ repo: RepoId } | null>(null);
  const onWindowKey = (key: WindowKey) => {
    if (key === "refresh") {
      if (state.shown !== null) setRefreshAsked({ repo: state.shown });
    } else if (state.shown !== null) {
      closeTab(state.shown, true);
    } else {
      backend.closeWindow().catch(() => {});
    }
  };
  const keysRef = useRef({ state, showTab, onWindowKey });
  keysRef.current = { state, showTab, onWindowKey };
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const { state, showTab, onWindowKey } = keysRef.current;
      const asked = backend.kind === "tauri" ? windowKey(event, mac) : null;
      if (asked !== null) {
        event.preventDefault();
        onWindowKey(asked);
        return;
      }
      const current = state.tabs.findIndex((tab) => tab.id === state.shown);
      const to = tabKey(event, mac, state.tabs.length, current);
      if (to === null) return;
      event.preventDefault();
      showTab(state.tabs[to].id);
      tabRow.current?.querySelectorAll<HTMLElement>("[role=tab]")[to]?.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [mac, backend]);

  const tabId = (id: RepoId) => `${ids}-tab-${id}`;
  const panelId = (id: RepoId) => `${ids}-panel-${id}`;

  return (
    <div className="app">
      {/* Without a tab the desktop app has no row: the start screen holds the button. */}
      {(state.tabs.length > 0 || backend.kind === "demo") && (
        <div className="repo-tabs-row">
          <RepoTabRow
            tabs={state.tabs}
            shown={shown}
            mac={mac}
            tabId={tabId}
            panelId={panelId}
            onShow={showTab}
            onClose={closeTab}
            rowRef={tabRow}
          />
          {state.tabs.length > 0 && (
            <IconButton
              id={openId}
              icon={<PlusIcon />}
              label="Open repository…"
              onClick={() => void openRepo()}
            />
          )}
          {backend.kind === "demo" && <span className="demo-badge">demo data</span>}
        </div>
      )}
      {backend.kind === "demo" && <PhoneNote />}
      {pickError && <p className="error">Couldn't open the folder picker: {pickError}</p>}
      {openError && <p className="error">Couldn't open {visibleText(openError)}</p>}
      {saveError && <p className="error">{saveError}</p>}
      <PluginNotice
        agents={outdated}
        onOpen={() => setUseWithAgents(true)}
        onDismiss={heardOfUpdates}
      />

      {state.tabs.map(
        (tab) =>
          mounted.has(tab.id) && (
            <RepoView
              key={tab.id}
              backend={backend}
              picked={tab}
              active={tab.id === shown}
              startFile={startFile?.repo === tab.id ? startFile.file : undefined}
              wrap={wrap}
              onWrap={onWrap}
              sidebarWidth={sidebarWidth}
              historyShare={historyShare}
              panelId={panelId(tab.id)}
              tabId={tabId(tab.id)}
              onReview={() => setReview(tab.id)}
              openAsked={openAsks.get(tab.id) ?? null}
              refreshAsked={refreshAsked}
              onOpen={() => void openRepo()}
              onClose={(fromKeyboard) => closeTab(tab.id, fromKeyboard)}
            />
          ),
      )}
      {!ready ? null : state.tabs.length > 0 ? null : backend.kind === "demo" ? (
        <DemoWelcome id={openId} onOpen={() => void openRepo(DEMO_START_FILE)} />
      ) : (
        <div className="start">
          <div className="empty">
            <h1 className="empty-title">Compare two versions of a repository</h1>
            <p>Open a git repository to see two of its versions side by side.</p>
            <p>
              <Button id={openId} variant="primary" icon={<RepoIcon />} onClick={() => void openRepo()}>
                Open repository…
              </Button>
            </p>
            <p className="muted">
              By default, A is the <code>main</code> branch and B is the worktree you open, with
              its uncommitted and untracked files. Each repository opens in its own tab.
            </p>
            {/* The panel's way in for users who never open the menus (CD-418); macOS only, like the panel. */}
            {mac && (
              <p className="start-agents">
                Using Claude Code or Codex?{" "}
                <button type="button" className="link-button" onClick={() => setUseWithAgents(true)}>
                  Open ClueDiff from your agent
                </button>
              </p>
            )}
          </div>
          <GitLine backend={backend} corner />
        </div>
      )}
      {review && (
        <WorktreePicker
          backend={backend}
          repo={review}
          onChoose={(path) => reviewOrder(async () => {
            const picked = await backend.reviewWorktree(review, path);
            openForReview(picked, null);
          })}
          onCancel={() => setReview(null)}
        />
      )}
      {useWithAgents && <UseWithAgents backend={backend} onClose={() => setUseWithAgents(false)} />}
    </div>
  );
}

export default App;
