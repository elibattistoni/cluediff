# Agent notes for ClueDiff

## The online demo

cluediff.com/demo/ is published with the rest of the site from `main`, only when the Site
workflow is run by hand (see docs/site.md). A merge deploys nothing.

- Before opening a pull request for a feature, check whether the demo needs new fake data
  (`src/backend/demo.ts`) to show it. Tell Elisa whether the PR updates the demo, and add the
  data in the same PR.
- After a PR that changes the app, the site or the guide is merged, ask Elisa whether to deploy
  the public site, which publishes everything on `main`. After a yes, run
  `gh workflow run site.yml --ref main`.

## The user guide

The user guide is written in `docs/guide/`, and cluediff.com/guide/ is built from it. Its
README lists the sections, their anchors and how to write them.

- A pull request that changes what users see or do (a feature, or a button, menu item or
  message added, renamed or removed) updates the guide's sections about it in the same PR,
  and the pictures the change makes out of date. If a section isn't written yet, say so
  instead. Before opening the PR, tell Elisa which sections it changes, or why none.
- A feature that isn't in a released version yet is marked "Coming next" (see
  `docs/guide/README.md`).
- Never rename or remove a section's anchor: installed apps link to it.

## The installed app

After a PR that changes the app is merged, ask Elisa whether to update the installed ClueDiff. After a yes, run `scripts/update-app`.

## Commands

| Step | Command |
|---|---|
| setup | `npm ci` · `cargo install cargo-about --locked --version 0.9.3 --features cli` (once, for `notices:check`) |
| check | `npm run build && npm test && npm run test:rust && npm run lint:rust && npm run notices:check && npm run pages:build` |
| run | `npm run tauri dev` (the desktop app) · `npm run dev:demo` (in the browser with made-up data, http://localhost:1420) |
| clean | `rm -rf dist site/dist && cargo clean --manifest-path src-tauri/Cargo.toml` (the next Rust build starts from zero) |

CI also checks a build with unfinished features off: see `docs/testing.md` and `docs/build.md`.
