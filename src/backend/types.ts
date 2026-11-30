/**
 * The UI talks to git only through this interface. Two implementations:
 *
 * - `tauri`: the desktop app. Calls Rust commands that run the `git` command.
 * - `demo`: fake data inside the browser. Powers the static online demo and
 *   lets the UI run with `npm run dev` without Tauri.
 *
 * Every method is read-only: Whylens never writes to a repository.
 * The comparison methods (refs, changed files, file contents) are added with
 * the git core in R0.1.
 */
export interface Backend {
  readonly kind: BackendKind;
  /** Output of `git --version`, e.g. "git version 2.50.1". */
  gitVersion(): Promise<string>;
}

export type BackendKind = "tauri" | "demo";
