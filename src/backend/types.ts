/**
 * The UI talks to git only through this interface. Two implementations:
 *
 * - `tauri`: the desktop app. Calls Rust commands that run the `git` command.
 * - `demo`: fake data inside the browser. Powers the static online demo and
 *   lets the UI run with `npm run dev` without Tauri.
 *
 * Every method is read-only: ClueDiff never writes to a repository.
 * `pickRepo` only opens a folder picker.
 * `repo` is the id `pickRepo` returned, never a path: the backend only reads
 * folders the user picked.
 * The types mirror the Rust ones in `src-tauri/src/git.rs` and `repos.rs`.
 */
export interface Backend {
  readonly kind: BackendKind;
  /**
   * Asks the user to pick a repository folder (any of its worktrees).
   * `null` when they cancel. The desktop app shows the system's folder
   * picker.
   */
  pickRepo(): Promise<PickedRepo | null>;
  /** Output of `git --version`, e.g. "git version 2.50.1". */
  gitVersion(): Promise<string>;
  /** Local and remote-tracking branches. */
  listBranches(repo: RepoId): Promise<Branch[]>;
  /** Recent commits reachable from `rev`, newest first (default 100). */
  listCommits(repo: RepoId, rev: string, limit?: number): Promise<Commit[]>;
  /** Worktrees of the repository, main worktree first. */
  listWorktrees(repo: RepoId): Promise<Worktree[]>;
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
}

export type BackendKind = "tauri" | "demo";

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

export interface PickedRepo {
  /** Pass it as `repo` to the other methods. */
  id: RepoId;
  /** The folder the user picked, for display only. */
  path: string;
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
 * One side of a comparison: a branch, tag or commit, or a worktree with its
 * uncommitted and untracked files.
 */
export type Side = { kind: "rev"; rev: string } | { kind: "worktree"; path: string };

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

export type FileContent =
  | { kind: "missing" }
  | { kind: "text"; text: string }
  | { kind: "binary"; size: number }
  | { kind: "tooLarge"; size: number };

export interface FileContents {
  old: FileContent;
  new: FileContent;
}
