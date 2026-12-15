/**
 * Whether this build has the features still being built (T291): on in
 * development and tests, off in a release build and in the online demo. Set
 * when the page is built (`vite.config.ts`), as for the Rust side
 * (`src-tauri/build.rs`); see the README, "Unfinished features".
 *
 * On for: the PR tab (T320).
 */
export const UNFINISHED: boolean = import.meta.env.VITE_UNFINISHED;
