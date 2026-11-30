# Whylens

Read-only desktop app to review what coding agents change in git repos, and ask them why.

Whylens never writes to a repository: no edit, stage, commit, checkout or merge. Files come
from `git show <ref>:<path>` or from the worktree on disk.

Status: early development (R0.1). macOS only, run from source.

## Setup (macOS)

Requirements:

- Xcode or the Xcode Command Line Tools.
- Node.js 22.12 or later (Vite 8's minimum), with npm.
- Rust (stable). With Homebrew: `brew install rustup`, then `rustup default stable`.
  Homebrew's rustup is keg-only: add `/opt/homebrew/opt/rustup/bin` to your `PATH`.
- `git` on the `PATH`.

Then:

```sh
npm ci
```

npm may report that the `fsevents` install script was blocked. That is fine: Vite works
without it.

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
| `npm run test:rust` | Rust tests (`cargo test`). They need `git` installed. |
| `npm run build` | Type check and frontend build. |

## Architecture

```
src/                  React + TypeScript UI (Vite)
  backend/            The only way the UI reaches git
    types.ts          Backend interface
    tauri.ts          Tauri adapter: calls Rust commands
    demo.ts           Demo adapter: fake data in the browser
src-tauri/            Tauri 2 app (Rust)
  src/git.rs          Read-only git access through the `git` command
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
- **Minimal Tauri permissions.** Every app command is listed in `build.rs`, and the main
  window may call only what `capabilities/default.json` grants (`core:default` plus the
  app's own commands). No shell, filesystem or opener plugin. To add a command: register it
  in `lib.rs`, list it in `build.rs`, and grant `allow-<command-name>` in the capability.
- **Strict CSP**, set in `tauri.conf.json`.
