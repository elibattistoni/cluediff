<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" height="96" alt="ClueDiff icon">
</p>

<h1 align="center">ClueDiff</h1>

<p align="center">
  <b>Review what your coding agent changed, side by side, and ask it why.</b><br>
  A read-only desktop app for git repositories, made for Claude Code and Codex.
</p>

<p align="center">
  <a href="https://cluediff.com">Website</a> ·
  <a href="https://cluediff.com/demo/">Try the online demo</a> ·
  <a href="https://cluediff.com/guide/">User guide</a>
</p>

![ClueDiff comparing main (A) with an agent's worktree (B): the changed files on the left, the side-by-side diff on the right](docs/guide/images/compare-window.png)

## What it does

- **Compares two versions of a repository.** A is where you started, usually `main`; B is
  the worktree or branch your agent works in, with its uncommitted and new files. The changed
  files sit in a folder tree, and each diff is side by side.
- **Only reads.** It never edits, stages, commits, checks out or merges, so you can keep it
  open next to a running agent. It refreshes on its own as the agent works.
- **Asks why.** Select lines in a diff and ask a question: your own Claude Code or Codex
  explains the change. Nothing is sent until you press the button (a preview in 1.0).
- **Shows the history.** The commits of a branch since it split off, on a git graph, and each
  one against its parent.
- **Opens from your agent.** The `cluediff` command, a Claude Code plugin with an
  **Open in ClueDiff** button, and a Codex plugin open the worktree your agent is working in.
- **Reviews pull requests** from GitHub, through your own GitHub CLI.

<p align="center">
  <img src="docs/guide/images/ask-why-card.png" width="640" alt="The Ask why card: a question about the selected lines, and the answer">
</p>

## Get it

ClueDiff runs on macOS with Apple Silicon. Linux is next.

- **Download:** the signed app opens for download on [cluediff.com](https://cluediff.com) with
  version 1.0.
- **Try it now:** the [online demo](https://cluediff.com/demo/) runs in a browser, with a
  sample repository.
- **Build from source:** see [docs/development.md](docs/development.md) and
  [docs/build.md](docs/build.md).

Comparing and History work offline; your code stays on your Mac. Ask why and Pull requests
use the network only when you start them: the guide's
[What Ask why sends](https://cluediff.com/guide/#what-ask-why-sends) lists every part.

## Documentation

- [User guide](https://cluediff.com/guide/): how to use ClueDiff (source in
  [docs/guide/](docs/guide/)).
- [Developer docs](docs/README.md): setup, architecture, tests, builds and releases, known
  limits.

## Licence

ClueDiff is free and open source, under the [GNU General Public License](LICENSE),
version 3 or any later version (`GPL-3.0-or-later`). You may use, copy, change, share and
sell it, also at work. If you give others a copy, changed or not, or a program that contains
ClueDiff's code, it must be under the same licence and come with its source code. Changes
that you use only yourself, or only inside your company, don't have to be published.
ClueDiff comes without any warranty. The licence's text is what counts, not this summary.

Copyright 2026 Elisa Battistoni.
