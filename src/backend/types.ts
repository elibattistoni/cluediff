import type { GuideSection } from "../guide";

/**
 * The UI talks to git only through this interface. Two implementations:
 *
 * - `tauri`: the desktop app. Calls Rust commands that run the `git` command.
 * - `demo`: fake data inside the browser. Powers the static online demo and
 *   lets the UI run with `npm run dev` without Tauri.
 *
 * Every method is read-only: ClueDiff never writes to a repository. Only
 * the "Use with Claude Code / Codex" methods (`installCommand`, `removeCommand`,
 * `installPlugin`, `enableCodexHandler`) change the user's computer, each from its own button.
 * `pickRepo` only opens a folder picker; `askWhy` sends lines of a file to
 * the user's own Claude Code and returns its answer.
 * `repo` is an open tab id, never a path: the
 * backend only reads folders the user opened (the app's tabs).
 * The types mirror the Rust ones in `src-tauri/src/git.rs` and `repos.rs`.
 */
/**
 * Whether a tab's folder is still there: `gone` when nothing is, `elsewhere`
 * when its path leads to another folder than the one the user opened (it is
 * then read only once opened again).
 */
export type FolderState = "here" | "gone" | "elsewhere";

export interface Backend {
  readonly kind: BackendKind;
  /**
   * Asks the user to pick a repository folder (any of its worktrees), and
   * opens it as the tab shown: a new one goes last, one already open keeps
   * its tab (and id). `null` when they cancel. The desktop app shows the
   * system's folder picker.
   */
  pickRepo(): Promise<PickedRepo | null>;
  /**
   * The open tabs, in order, and the one shown last: at first, those open
   * when the app last quit (the desktop app remembers them; the demo starts
   * with none).
   */
  openRepos(): Promise<OpenRepos>;
  /**
   * Closes the tab `repo`: later calls with its id fail, and the next start
   * doesn't open it. An id that isn't open is ignored.
   */
  closeRepo(repo: RepoId): Promise<void>;
  /** Remembers `repo` as the tab shown, for the next start. */
  showRepo(repo: RepoId): Promise<void>;
  /**
   * Calls `onOpen` with each folder or file another program asks the app to
   * open (the `cluediff` command), from those that came before this call.
   * One listener at a time: a new one replaces the last. Resolves to a
   * function that stops it. The demo never hears of any.
   */
  listenOpens(onOpen: (opened: OpenedPath) => void): Promise<() => void>;
  /**
   * Calls `onItem` with each app menu item the page handles, from one chosen
   * before this call. One listener at a time, as `listenOpens`. The demo has
   * no menu.
   */
  listenMenu(onItem: (item: MenuItem) => void): Promise<() => void>;
  /**
   * Opens the user guide at `section` in the user's browser ("Learn more").
   * The page names a section, never an address. The demo opens a new tab.
   */
  openGuide(section: GuideSection): Promise<void>;
  /** What the "Use with Claude Code / Codex" panel shows. Desktop app only. */
  useWithAgents(): Promise<UseWithAgents>;
  /**
   * Whether `agent`'s plugin is installed. The agent answers it: up to 10 s
   * when it hangs (then `unknown`). Desktop app only.
   */
  pluginStatus(agent: AgentKind): Promise<PluginStatus>;
  /**
   * Installs the `cluediff` command, where the user may write to its folder
   * (else the panel shows `command.terminal`: ClueDiff never asks for the
   * password).
   */
  installCommand(): Promise<void>;
  /** Removes the `cluediff` command, only if it's ClueDiff's. */
  removeCommand(): Promise<void>;
  /**
   * Installs the selected plugin with the corresponding agent, or updates it
   * to the one this app ships.
   */
  installPlugin(agent: AgentKind): Promise<void>;
  /** Adds the fixed ClueDiff entry to Codex's user-level Open with menu. */
  enableCodexHandler(): Promise<void>;
  /**
   * Closes the window (⌘W with no repo tab open). The demo can't: a page
   * in a browser doesn't close the browser's tab.
   */
  closeWindow(): Promise<void>;
  /** The git the backend uses, or why none can be used. */
  gitInfo(): Promise<GitInfo>;
  /**
   * Asks the user to pick the git program, and uses it from now on if it
   * can be used (else it rejects with why). `null` when they cancel.
   */
  chooseGit(): Promise<GitInfo | null>;
  /** Stops using the git the user chose: the backend looks for one again. */
  useAutomaticGit(): Promise<GitInfo>;
  /** Local and remote-tracking branches. */
  listBranches(repo: RepoId): Promise<Branch[]>;
  /**
   * Commits reachable from `rev`, newest first: at most `limit` (default
   * 100, at most 1,000) after leaving out the `skip` newest (default 0, at
   * most `MAX_COMMIT_SKIP`). To page through a branch's history while it may
   * grow, pass the first page's newest commit id as `rev`. That works only
   * for a `rev` naming one commit (a branch, tag or commit), not for a range
   * like `a..b`.
   */
  listCommits(repo: RepoId, rev: string, page?: { skip?: number; limit?: number }): Promise<Commit[]>;
  /**
   * Where the branch `rev` (a branch's full ref, or a commit) split off
   * from its base: from `base` (a branch's full ref) when given, else from
   * the base the backend picks (the branch sharing the newest commit with
   * it; ties to `main`/`master`, then local before remote). `null` when
   * there is none: `rev` is `main`/`master`, `main` already holds all of it
   * (no `base` given), or they share no commit.
   */
  branchBase(repo: RepoId, rev: string, base?: string): Promise<BranchBase | null>;
  /**
   * The branches merged into `main` or `master` (local or remote): all
   * their commits are there, or (a squash merge) the trunk has their version
   * of every file they changed. A branch at a trunk's tip isn't listed (no
   * commits of its own yet), nor are the trunks.
   */
  mergedBranches(repo: RepoId): Promise<MergedBranch[]>;
  /** Worktrees of the repository, main worktree first. */
  listWorktrees(repo: RepoId): Promise<Worktree[]>;
  /** What became of the repository's folder: asked when it can't be read. */
  folderState(repo: RepoId): Promise<FolderState>;
  /** Open a worktree verified against a fresh listing of this open repository. */
  reviewWorktree(repo: RepoId, path: string): Promise<PickedRepo>;
  /** Count without displacing any preview the user may return to. */
  changeCount(repo: RepoId, a: Side, path: string): Promise<number>;
  /**
   * Files that differ between A and B, and the id of this comparison: the
   * backend keeps it, so previews show the same state as the list. With
   * `showIgnored` (off when left out), `ignored` also names each worktree
   * side's ignored files.
   */
  changedFiles(
    repo: RepoId,
    a: Side,
    b: Side,
    options?: { showIgnored?: boolean },
  ): Promise<ChangedFiles>;
  /**
   * Old content (in A) and new content (in B) of one file of the
   * comparison's list, named by its `id`. Any other file is refused, and so
   * is a comparison no longer kept (only the latest few are).
   */
  fileContents(comparison: ComparisonId, file: FileId): Promise<FileContents>;
  /**
   * Lines added and removed by each of the comparison's files `files`
   * (ids from its list; at most 50 per call, the page asks 25 at a time), in the order asked, as
   * `git diff --numstat` counts them. `null` for a binary or too large
   * file, or one that can't be read. Asked after the list is shown: it
   * takes a git call per file.
   */
  lineCounts(comparison: ComparisonId, files: FileId[]): Promise<(LineCounts | null)[]>;
  /**
   * B's folders `folders` as the comparison saw them (the Files tab's
   * "All"): each folder's folders and the files the comparison didn't list
   * as changed, in the order asked. At most 500 folders per call; a folder
   * lists at most 10,000 entries, a call 50,000 (`cutShort` past that).
   * Ignored files are never listed: the comparison never read them.
   */
  folderEntries(comparison: ComparisonId, folders: FolderId[]): Promise<FolderListing[]>;
  /**
   * The content of a file of B the comparison didn't list as changed (so A
   * has the same), named by its `id` from `folderEntries`. A changed file,
   * a folder or any other id is refused.
   */
  unchangedFile(comparison: ComparisonId, file: FileId): Promise<FileContent>;
  /**
   * Whether the comparison is still kept: only the latest few are, and a
   * diff on screen can be older. `askWhy` and the other reads fail then.
   */
  comparisonKept(comparison: ComparisonId): Promise<boolean>;
  /**
   * The agents installed that "ask why" can ask, and the one to ask: the
   * user's choice (see `chooseAskAgent`) when it is installed. Looked up
   * each time, so an agent installed while the app runs counts.
   */
  askAgents(): Promise<AskAgents>;
  /** Keeps `agent` as the one to ask when both are installed. */
  chooseAskAgent(agent: AgentKind): Promise<void>;
  /**
   * Asks the user's own `agent` (Claude Code or Codex) `question` (at most
   * 2,000 characters) about `lines` of the changed file `file` of the
   * comparison, and returns its answer: a reconstruction from what it is
   * sent, not the memory of the agent that wrote the change. The backend
   * sends the question, the file's path (and its old one), the selected lines
   * (at most 400), the file's diff, the file around the lines and B's commit
   * message, or the title and description of a pull request compared as a
   * whole: all but the question read from the kept comparison, never an
   * ignored file. The agent runs with its tools off, outside the
   * repository, for 120 s at most. `ticket` is the caller's number for this
   * ask (see `stopAsk`); an ask still running is stopped. Rejects when the
   * agent isn't installed or signed in, fails, tries to use a tool, takes too
   * long, or the ask was stopped.
   */
  askWhy(
    comparison: ComparisonId,
    file: FileId,
    lines: AskLines,
    question: string,
    ticket: number,
    agent: AgentKind,
  ): Promise<AskAnswer>;
  /** Stops the ask numbered `ticket`, if it is still running: its `askWhy` rejects. */
  stopAsk(ticket: number): Promise<void>;
  /**
   * The open or the closed pull requests of the repository on GitHub, or why
   * there is no list (the PR tab, T320). On the network, through the user's
   * own GitHub CLI: call it only when the user shows that list or refreshes
   * it. Rejects when GitHub can't be reached or doesn't show the repository.
   */
  pullRequests(repo: RepoId, which: PullsWhich): Promise<PullRequests>;
  /**
   * The commits of the pull request `pull` of `github` (as for
   * `openPullRequest`), as the list shown gave it: a Refresh may have found
   * other commits or another description since. Those the repository
   * doesn't have are downloaded from GitHub into a folder of ClueDiff's own,
   * never into the repository: call it only when the user opens the pull
   * request. Rejects when they can't be had, with what to do.
   */
  pullCommits(repo: RepoId, github: string, pull: ListedPull): Promise<PullCommits>;
  /**
   * The files an opened pull request changes, from where it split off to its
   * newest commit; or with `commit` (one of its commits) only that one's,
   * compared with its first parent. The comparison is kept like
   * `changedFiles`', for `fileContents` and `lineCounts`.
   */
  pullFiles(repo: RepoId, pull: PullId, commit: string | null): Promise<ChangedFiles>;
  /**
   * Opens pull request `number` in the user's browser. `github` is the
   * repository its list is from, as the list named it: only one this tab has
   * listed is opened, and the page never gives an address.
   */
  openPullRequest(repo: RepoId, github: string, number: number): Promise<void>;
  /**
   * Watches what the page compares: the worktrees among `sides` (at most
   * two) and the repository's git folder, for moved branches. `onSignal`
   * hears `changed` about 1.5 s after the last change (at least every 10 s
   * while changes go on), and `trouble` once if the system reports an error
   * (some changes may go unseen). Each call replaces the last watch.
   * Resolves to a function that stops `onSignal` from hearing more; rejects
   * when nothing can be watched (the page then refreshes on a timer).
   */
  watch(repo: RepoId, sides: Side[], onSignal: (signal: WatchSignal) => void): Promise<() => void>;
}

/** What a watch tells the page (see `Backend.watch`). */
export type WatchSignal = { kind: "changed" } | { kind: "trouble"; error: string };

export type BackendKind = "tauri" | "demo";

/** Largest `skip` for `listCommits`: git reads it as a signed 32-bit number. */
export const MAX_COMMIT_SKIP = 2 ** 31 - 1;

/** Opaque handle for a picked repository, e.g. "repo-1". */
export type RepoId = string & { readonly __brand: "RepoId" };

/** Opaque handle for a comparison the backend keeps, e.g. "comparison-1". */
export type ComparisonId = string & { readonly __brand: "ComparisonId" };

/**
 * Names one changed file exactly: two files never share an id, even when
 * their labels look the same. It depends only on the file's paths, so it
 * also finds the file again after a Refresh. Don't parse it.
 */
export type FileId = string & { readonly __brand: "FileId" };

/**
 * Names one folder of B exactly, like `FileId` names a file: `""` is the
 * top folder. A path's id writes each byte that isn't UTF-8 as `\xFF` and a
 * `\\` as `\\\\`, and leaves every `/` as it is: so the part of a file's
 * id before a `/` is the id of that folder (see `folderIdsOf`). Otherwise
 * don't parse it.
 */
export type FolderId = string & { readonly __brand: "FolderId" };

/**
 * What another program asked the app to open (Rust `Opened`, in `open.rs`):
 * the worktree that holds it is now the tab shown, with the file's id when
 * it is a file (changed or not); or why it couldn't be opened.
 */
export type OpenedPath =
  | { kind: "repo"; repo: PickedRepo; file: FileId | null }
  | { kind: "failed"; error: string };

/** An app menu item the page handles (Rust `menu::Item`). */
export type MenuItem = "useWithAgents" | "reviewWorktree";

/** What is where the `cluediff` command goes (Rust `install::CommandState`). */
export type CommandState =
  | { kind: "missing" }
  | { kind: "installed" }
  /** A link to another ClueDiff app's script: installing replaces it. */
  | { kind: "otherApp"; target: string }
  /** Something that isn't ClueDiff's: never touched. */
  | { kind: "taken" };

/** Whether the agent plugin is installed (Rust `PluginStatus`). */
export type PluginStatus =
  | { kind: "installed" }
  /** Installed from ClueDiff's repository, at an older version than this app ships. */
  | { kind: "outdated"; installed: string; shipped: string }
  /** Installed for the user, but turned off in the agent. */
  | { kind: "turnedOff" }
  | { kind: "missing" }
  /** No usable CLI. */
  | { kind: "unavailable"; error: string }
  /** The CLI couldn't list plugins, or didn't answer. */
  | { kind: "unknown"; error: string };

/** The "Use with Claude Code / Codex" panel's facts (Rust `UseWithAgents`, in `lib.rs`). */
export interface UseWithAgents {
  /** Where the command goes, e.g. `/usr/local/bin/cluediff`. */
  link: string;
  command: {
    state: CommandState;
    /** Why it can't be installed from this copy of the app, else `null`. */
    problem: string | null;
    /** `problem` is only that the app must be moved first: not a failure. */
    mustMove: boolean;
    /**
     * The lines to paste into Terminal (each one command, with `sudo`) when
     * the user may not change the folder without a password, else `null`.
     * Each is `null` where it doesn't apply: over another copy's link, it's
     * removed first, then installed.
     */
    terminal: { install: string | null; remove: string | null } | null;
  };
  claude: PluginSetup;
  codex: PluginSetup;
  handler:
    | { kind: "enabled" }
    | { kind: "available"; launcher: string }
    | { kind: "blocked"; error: string }
    | null;
  /** The plugin's id in Claude Code, e.g. `open-in-cluediff@cluediff`. */
  pluginId: string;
  /** The text of the skill the plugin ships. */
  skill: string;
}

interface PluginSetup {
  commands: string[];
  /** Runs before them when an older release's plugin source is there. */
  removeSource: string;
}

/** The top folder's id. */
export const TOP_FOLDER = "" as FolderId;

/** The git the backend uses (Rust `GitInfo`, in `git/which.rs`). */
export interface GitInfo {
  /** True when the user chose it; false when the backend looked for it. */
  chosen: boolean;
  /** Whether the user may choose a git here (not on Windows yet). */
  canChoose: boolean;
  /** The git in use; `null` when none can be used. */
  git: { path: string; version: string } | null;
  /** Why none can be used, else `null`. */
  error: string | null;
}

export interface PickedRepo {
  /** Pass it as `repo` to the other methods. */
  id: RepoId;
  /** The folder the user picked, for display only. */
  path: string;
  /** The tab whose place it takes, no longer open: the same path, when it led to another folder. */
  replaces?: RepoId;
}

/** The open tabs (`Backend.openRepos`). */
export interface OpenRepos {
  /** In the tabs' order. */
  repos: PickedRepo[];
  /** The tab shown last; `null` for none (then the first one shows). */
  shown: RepoId | null;
}

export interface Branch {
  /** Short name for display, e.g. "main" or "origin/main". */
  name: string;
  /**
   * Full ref, e.g. "refs/remotes/origin/main". Use it as the revision of a
   * side: a local and a remote branch can share a short name.
   */
  refname: string;
  commit: string;
  remote: boolean;
  /** Checked out in the worktree `repo` points to. */
  current: boolean;
}

export interface Commit {
  id: string;
  shortId: string;
  author: string;
  /** Author date, ISO 8601. */
  date: string;
  summary: string;
  /**
   * Full ids of the parents, first parent first: none for a first (root)
   * commit, two or more for a merge.
   */
  parents: string[];
  /**
   * A shallow clone cut the history here: `parents` still holds the
   * parents the commit names, but their trees may not be in the clone, so
   * comparing with the first parent can fail. A first commit has no parents
   * and is never shallow.
   */
  shallow: boolean;
}

/** Where a branch split off from its base (`branchBase`). */
export interface BranchBase {
  /** The base branch's full ref, e.g. "refs/heads/main". */
  base: string;
  /** The newest commit the branch shares with its base: where it split off, or the last base commit merged in. */
  fork: string;
  /** The base was merged into the branch since: `fork` is "last synced with", not where it split. */
  synced: boolean;
  /** The commits only on this branch, newest first: at most 10,000. */
  only: string[];
  /** `only` was cut at 10,000. */
  more: boolean;
}

/** A branch merged into a trunk (`mergedBranches`). */
export interface MergedBranch {
  /** The branch's full ref. */
  refname: string;
  /** The trunk's full ref, e.g. "refs/remotes/origin/main". */
  into: string;
  /** Found as a squash merge: the trunk has its changes, not its commits. */
  squashed: boolean;
  /**
   * The trunk has all its commits, but it may never have had any of its own:
   * git can't tell a merged branch from a new one here (CD-476).
   */
  unclear: boolean;
}

export interface Worktree {
  path: string;
  /** null in a repository with no commits yet. */
  head: string | null;
  /** null when the HEAD is detached. */
  branch: string | null;
  /** The main worktree (the one that holds `.git`). */
  main: boolean;
  /** The worktree that holds the picked folder, as git sees it. */
  opened: boolean;
}

/**
 * One side of a comparison: a branch, tag or commit, a worktree with its
 * uncommitted and untracked files, or no files at all (A of a first commit,
 * which has no parent).
 */
export type Side =
  | { kind: "rev"; rev: string }
  | { kind: "worktree"; path: string }
  | { kind: "empty" };

export type ChangeKind =
  | "added"
  | "modified"
  | "deleted"
  | "renamed"
  | "copied"
  | "typeChanged";

export interface ChangedFile {
  kind: ChangeKind;
  /** Pass it to `fileContents`; also the file's key in lists. */
  id: FileId;
  /**
   * Path in B (in A for a deleted file), for display only. A file name
   * need not be UTF-8 (Linux allows any bytes): each byte that isn't shows
   * as `\xFF`, so two files can share a label but never an `id`.
   */
  path: string;
  /** Path in A, for renamed and copied files; for display only, like `path`. */
  oldPath: string | null;
}

export interface ChangedFiles {
  /** Pass it to `fileContents` for the files below. */
  comparison: ComparisonId;
  files: ChangedFile[];
  /**
   * Untracked folders of a worktree side (A or B) that hold an entry named
   * `.git`, e.g. a nested repository: left out of the comparison. Display
   * labels, like `ChangedFile.path`.
   */
  nested: { a: string[]; b: string[] };
  /**
   * Files of a worktree side with more than one name (hard links): never
   * read, since one can be a file outside the worktree. A tracked one keeps
   * the content the index has; an untracked one is left out. Display labels.
   */
  linked: { a: string[]; b: string[] };
  /**
   * Ignored files of a worktree side, names only, as `git status --ignored`
   * lists them: an ignored folder (or an untracked one holding only ignored
   * entries) is one label ending in `/`. On that side they aren't compared
   * and their content is never read, except `.gitignore` files and the
   * user's excludes file, which are read for their rules. The same path can
   * still be in `files` when the other side tracks it (e.g. deleted), with
   * that side's content. Empty unless `showIgnored` was set. Display labels.
   * At most 10,000 names and 1 MiB of labels per side (see
   * `ignoredCutShort`).
   */
  ignored: { a: string[]; b: string[] };
  /** Whether and why a side's `ignored` list was cut short; `null` when it wasn't. */
  ignoredCutShort: { a: IgnoredCut | null; b: IgnoredCut | null };
}

/**
 * Why a side's ignored names were cut short: `limit`, past 10,000 names or
 * 1 MiB (the first names in git's order are kept); `walk`, an ignored folder
 * that holds tracked files had too many entries to list them all (the names
 * kept aren't the first ones).
 */
export type IgnoredCut = "limit" | "walk";

/** One entry of a folder of B (see `Backend.folderEntries`). */
export type FolderEntry =
  | { kind: "folder"; id: FolderId; path: string }
  | {
      /** A file the comparison didn't list as changed (a symlink: its target is its content). */
      kind: "file" | "symlink" | "submodule";
      /** Pass it to `unchangedFile`. */
      id: FileId;
      /** Path in B, for display only, like `ChangedFile.path`. */
      path: string;
    };

export interface FolderListing {
  /** The folder, as asked for. */
  folder: FolderId;
  /** Its folders and unchanged files, in git's order; changed files are left out. */
  entries: FolderEntry[];
  /** Only the first entries are here: past 10,000, or past the call's 16 MiB of ids and labels on its own. */
  cutShort: boolean;
  /** B has no such folder (e.g. one asked for after a Refresh). */
  missing: boolean;
  /**
   * Not listed: the folders before it in the call used up the call's limits
   * (50,000 entries, 16 MiB). Ask again; a call always lists its first folder.
   */
  later: boolean;
}

export type FileContent =
  | { kind: "missing" }
  | { kind: "text"; text: string }
  | { kind: "binary"; size: number }
  | { kind: "tooLarge"; size: number };

export interface LineCounts {
  added: number;
  removed: number;
}

/**
 * Selected lines of one side of a file: `firstLine` to `lastLine`, counted
 * from 1, both included, as the diff view numbers them.
 */
export interface AskLines {
  side: "a" | "b";
  firstLine: number;
  lastLine: number;
}

/** The agents "ask why" can ask (Rust `AgentKind`, in `ask/agent.rs`). */
export type AgentKind = "claude" | "codex";

/** Which agents can answer (Rust `Agents`, in `ask.rs`). */
export interface AskAgents {
  /** The agents installed, in the order they are offered. */
  available: AgentKind[];
  /** The one to ask: the user's choice if installed, else the first; `null` when none is. */
  chosen: AgentKind | null;
  /**
   * Why an agent that is installed isn't started (someone else on the
   * computer could replace it). Shown when no agent is available.
   */
  refused: string[];
}

export interface AskAnswer {
  text: string;
  /** The answer was longer than 64 KiB: `text` is its start. */
  cutShort: boolean;
}

/** Which pull requests to list: "closed" holds the merged ones and those closed without merging. */
export type PullsWhich = "open" | "closed";

/** What the PR tab shows (Rust `PullRequests`, in `pulls.rs`). */
export type PullRequests =
  /** No remote of the repository is on github.com. */
  | { kind: "notOnGithub" }
  /** No GitHub CLI to ask, and why. */
  | { kind: "noCli"; error: string }
  /** The GitHub CLI isn't signed in, or its sign-in has expired. */
  | { kind: "signedOut" }
  | {
      kind: "listed";
      /** `owner/name` on github.com. */
      github: string;
      /** Newest first: at most 100 open ones, or 30 closed ones. */
      pulls: PullRequest[];
      /** There are more than those listed. */
      more: boolean;
    };

/** Opaque handle for a pull request opened with `pullCommits`. */
export type PullId = string & { readonly __brand: "PullId" };

/** An opened pull request's commits (Rust `PullCommits`): they stay these, also when GitHub gets new ones. */
export interface PullCommits {
  pull: PullId;
  /** Its newest commit, a full id. */
  head: string;
  /** The commit where it split off from its base branch, a full id. */
  splitOff: string;
  /** Oldest first: the newest 250. */
  commits: Commit[];
  /** How many it has. */
  total: number;
}

/** The two commits a pull request's changes are read from, full ids. */
export interface PullEnds {
  /** A commit of the branch it is to be merged into. */
  base: string;
  /** Its newest commit. */
  head: string;
}

/** One pull request. Every text in it is other people's: show it as text only. */
export interface PullRequest {
  number: number;
  title: string;
  /** The author's GitHub name; `null` for a deleted account. */
  author: string | null;
  /** "closed": without merging. */
  state: "open" | "merged" | "closed";
  draft: boolean;
  /** The branch it is to be merged into, e.g. "main". */
  base: string;
  /** The branch it comes from. */
  head: string;
  ends: PullEnds;
  /** Which of the titles and descriptions listed with these commits this one has: "ask why" sends it. */
  version: number;
  fromFork: boolean;
  /** When it last changed, ISO 8601. */
  updated: string;
  /** The description, in Markdown. */
  body: string;
}

/** What names a pull request of a list (Rust `ListedPull`): never its text. */
export type ListedPull = Pick<PullRequest, "number" | "ends" | "version">;

export interface FileContents {
  old: FileContent;
  new: FileContent;
}
