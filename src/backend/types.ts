/**
 * The UI talks to git only through this interface. Two implementations:
 *
 * - `tauri`: the desktop app. Calls Rust commands that run the `git` command.
 * - `demo`: fake data inside the browser. Powers the static online demo and
 *   lets the UI run with `npm run dev` without Tauri.
 *
 * Every method is read-only: Whylens never writes to a repository.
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
  /** Files that differ between A and B. */
  changedFiles(repo: RepoId, a: Side, b: Side): Promise<ChangedFile[]>;
  /**
   * Old content (in A) and new content (in B) of one file. Pass `oldPath`
   * for a renamed or copied file.
   */
  fileContents(
    repo: RepoId,
    a: Side,
    b: Side,
    path: string,
    oldPath?: string,
  ): Promise<FileContents>;
}

export type BackendKind = "tauri" | "demo";

/** Opaque handle for a picked repository, e.g. "repo-1". */
export type RepoId = string & { readonly __brand: "RepoId" };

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
  /** Path in B (in A for a deleted file). */
  path: string;
  /** Path in A, for renamed and copied files. */
  oldPath: string | null;
  binary: boolean;
}

export type FileContent =
  | { kind: "missing" }
  | { kind: "text"; text: string }
  | { kind: "binary"; size: number }
  | { kind: "tooLarge"; size: number };

export interface FileContents {
  old: FileContent;
  new: FileContent;
}
