# Whylens

Read-only desktop app to review what coding agents change in git repos, and ask them why.

Whylens never writes to a repository: no edit, stage, commit, checkout or merge, and not
even the index. Files come from git objects (`git cat-file`) or from the worktree on disk.

Status: early development (R0.1). macOS only, run from source.

## Setup (macOS)

Requirements:

- Xcode or the Xcode Command Line Tools.
- Node.js 24 LTS (recommended), 22.12+ or 26+, with npm. Node 23 and 25 are not
  supported by the locked Vitest.
- Rust (stable), with Homebrew. Homebrew's rustup is keg-only, so put it on your `PATH`
  before using it:

  ```sh
  brew install rustup
  echo 'export PATH="'"$(brew --prefix rustup)"'/bin:$PATH"' >> ~/.zshrc
  source ~/.zshrc
  rustup default stable
  cargo --version
  ```

- `git` on the `PATH`.

Then:

```sh
npm ci
```

npm may warn that it blocked an install script for `fsevents`, an optional macOS-only dev
dependency of Vite. The lockfile marks it with `hasInstallScript`, but the package ships
a prebuilt binary and has no explicit install hook, so nothing is missing.

## Run

| Command | What it does |
| --- | --- |
| `npm run tauri dev` | Desktop app with hot reload, real git. |
| `npm run dev:demo` | UI only, in the browser at http://localhost:1420, with fake data (demo backend). |
| `npm run tauri build -- --bundles app` | Builds `src-tauri/target/release/bundle/macos/Whylens.app`. |

## Test

| Command | What it runs |
| --- | --- |
| `npm test` | Frontend tests (Vitest). |
| `npm run test:rust` | Rust tests (`cargo test`). They need `git` installed; they build sample repos in the system temp folder. |
| `npm run build` | Type check and frontend build. |
| `cargo audit --file src-tauri/Cargo.lock` | Rust advisory scan (`brew install cargo-audit`). |
| `npm audit` | npm advisory scan. |

## Architecture

```
src/                  React + TypeScript UI (Vite)
  backend/            The only way the UI reaches git
    types.ts          Backend interface
    tauri.ts          Tauri adapter: calls Rust commands
    demo.ts           Demo adapter: fake data in the browser
src-tauri/            Tauri 2 app (Rust)
  src/git.rs          Read-only git access: hardened runner, listing, comparison
  src/git/tests.rs    Tests on a sample repo with two worktrees
  src/lib.rs          Tauri commands
  build.rs            Allow-list of app commands
  capabilities/       What the window may call
```

Decisions:

- **Backend adapters.** The UI depends only on the `Backend` interface. In the desktop app
  it uses the Tauri adapter; in a plain browser, or with `VITE_BACKEND=demo`, it uses the
  demo adapter. The demo adapter will power a static online demo with no Rust and no git.
- **Git through the `git` command**, not a library: it matches what users see in their
  terminal, including worktrees.
- **One hardened git runner.** Every git call goes through `Git` in `git.rs`. It stops
  read commands from rewriting the index, stops the repository's config from running
  programs, never fetches, ignores inherited `GIT_*` variables, and kills git after a
  timeout. Never call `Command::new("git")` anywhere else; the module comment lists each
  setting and why. Two tests guard this: the repository's files (index included) stay
  byte-for-byte unchanged, and planted config programs never run.
- **Comparison: A and B are both git trees.** A side is a revision (branch, tag, commit)
  or a worktree, with its uncommitted and untracked files (ignored files are left out).
  A worktree becomes a tree without touching the repository: its files are hashed with
  `--no-filters`, objects git doesn't have yet go to a temporary object directory, and a
  temporary index builds the tree there. Diffs read the repository plus that directory
  as an alternate, so every A/B combination gets git's own rename detection.
  The temporary folder (`whylens-snapshot-*` in the system temp folder) lives only for
  one comparison and is deleted when it ends, also on errors. After a crash or force
  quit it can stay behind, so at start the app deletes those older than one hour (not
  every OS cleans its temp folder; Windows doesn't).
  Limits of the prototype: each comparison hashes the whole worktree; content is
  compared without clean filters (e.g. Git LFS files compare as their real content, not
  the pointer); non-UTF-8 paths are shown lossily.
- **Worktree files are read only if git lists them** (tracked or untracked, not ignored),
  never through a symlinked directory and never outside the worktree. Files over 5 MiB
  come back as "too large", binary files (a NUL byte in the first 8000 bytes, as git
  checks) as "binary".
- **Minimal Tauri permissions.** Every app command is listed in `build.rs`, and the main
  window may call only what `capabilities/default.json` grants: the app's own commands,
  no core permissions. No shell, filesystem or opener plugin. To add a command: register
  it in `lib.rs`, list it in `build.rs`, and grant `allow-<command-name>` in the
  capability. Add individual core permissions (e.g. `core:event:allow-listen`) only when
  the UI needs them, never `core:default`.
- **Commands don't block the main thread.** Tauri runs a command without `async` on the
  main thread, so commands are `async` and run git in `spawn_blocking`.
- **Strict CSP**, set in `tauri.conf.json`: the built app allows only its own files and
  Tauri's IPC origin. `devCsp` adds inline styles and the Vite websocket for
  `tauri dev` only.
