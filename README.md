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
  where your agent works: a worktree, with its uncommitted and new files, or a branch. The
  changed files sit in a folder tree, and each diff is side by side.
- **Only reads.** It never edits, stages, commits, checks out or merges, so you can keep it
  open next to a running agent. It refreshes on its own as the agent works.
- **Asks why.** Select lines in a diff and ask a question: a fresh Claude Code or Codex,
  your own, works out the most likely reason from the diff. It isn't the session that made
  the change and doesn't remember it. Nothing is sent until you press the button (a preview:
  how it works may change).
- **Shows the history.** A branch's commits on a git graph, with the commits only on that
  branch and the one it split off from marked; click one to compare it with its parent.
- **Opens from your agent.** The `cluediff` command, a Claude Code plugin with an
  **Open in ClueDiff** button, and a Codex plugin open the worktree your agent is working in.
- **Reviews pull requests** from GitHub, through your own GitHub CLI.

<p align="center">
  <img src="docs/guide/images/ask-why-card.png" width="640" alt="The Ask why card under selected lines in a diff: the question field and the choice between Claude Code and Codex">
</p>

## Get it

ClueDiff runs on macOS with Apple Silicon. Linux is next.

- **Download:** the signed app, from [cluediff.com](https://cluediff.com) or the
  [latest release](https://github.com/elibattistoni/cluediff/releases/latest).
- **Try it now:** the [online demo](https://cluediff.com/demo/) runs in a browser, with a
  sample repository.
- **Build from source:** see [docs/development.md](docs/development.md) and
  [docs/build.md](docs/build.md).

Comparing and History work offline; your code stays on your Mac. These connect only when
you start them:

- **Ask why** sends your question, the selected lines, the file they're in (or the part
  around them) and its diff through your own Claude Code (and so to Anthropic) or Codex (and
  so to OpenAI). [What Ask why sends](https://cluediff.com/guide/#what-ask-why-sends) lists
  every part.
- **Pull requests** asks GitHub for the list through your own GitHub CLI, and downloads the
  commits of the one you open
  ([when ClueDiff asks GitHub](https://cluediff.com/guide/#pull-requests-when-cluediff-asks-github)).
- Installing or updating the Claude Code and Codex plugins downloads them.
- The guide, from **Help** or a **Learn more** link, opens in your browser.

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
