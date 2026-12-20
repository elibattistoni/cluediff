# ClueDiff developer docs

How ClueDiff is built, run, tested and released, and why it works the way it does. For how
to use ClueDiff, read the [user guide](guide/) (also at
[cluediff.com/guide/](https://cluediff.com/guide/)).

| File | What it covers |
| --- | --- |
| [development.md](development.md) | Setup on macOS and Linux, and running the app from source |
| [opening.md](opening.md) | The `cluediff` command, the Claude Code plugin and the Codex plugin |
| [codex-opening.md](codex-opening.md) | How each way of opening ClueDiff from Codex picks its worktree, and the checks after updates |
| [build.md](build.md) | Building the macOS app, updating the installed app, the signed build, releases, unfinished features, which git the app uses |
| [testing.md](testing.md) | The tests and checks, speed on a large repository, line counts |
| [architecture.md](architecture.md) | The code's layout and the decisions that shape it: git, security, the diff, Ask why, pull requests |
| [platforms.md](platforms.md) | macOS, Linux and Windows |
| [known-limits.md](known-limits.md) | Edge cases ClueDiff doesn't handle, or handles only in part |
| [design.md](design.md) | The look of the app |
| [site.md](site.md) | The product page, the online demo and the user guide's site |
| [git-graph.md](git-graph.md) | The History tab's git graph |
| [guide/README.md](guide/README.md) | How the user guide is written |

## What ClueDiff is

Read-only desktop app to review what coding agents change in git repos, and ask them why.

ClueDiff never writes to a repository: no edit, stage, commit, checkout or merge, and not
even the index. Files come from git objects (`git cat-file`) or from the worktree on disk.

Nothing leaves the computer, with two exceptions the user starts. **Ask why** sends the
user's question and the selected lines of a diff, with that file's path (and its
old path, if it was renamed, or its source, if it was copied) and diff, the file (or, if it's large, the part around them)
and, when B is a commit, its commit message (for a whole pull request, its title and
description instead), to the user's own Claude Code (and so to Anthropic) or Codex (and so
to OpenAI), whichever the user chose in the card. ClueDiff asks Claude Code for Sonnet with no tools, and Codex with its tools turned off,
inside a macOS sandbox that keeps it away from the user's files; if Codex reports a tool call
anyway, ClueDiff stops the run (Codex reports it after the fact).
Ask why is a preview (see "Ask why" in [architecture.md](architecture.md)).
**Pull requests** asks GitHub for a repository's pull requests, through the user's own GitHub
CLI, when the user opens or refreshes that tab, and downloads the commits of the one opened
into a private folder. For that download GitHub hears which commits of the repository's remotes
are already there, never a file or an unpublished commit (see "GitHub through the user's own
`gh`" in [architecture.md](architecture.md)).

Status: the first public release, 0.1.0, is for macOS (Apple Silicon): a signed and
notarized build made on GitHub Actions (see "Signed build" in [build.md](build.md)). It
can also run from source or as a local, unsigned build (see [build.md](build.md)). Linux is next; Windows is paused (see
[platforms.md](platforms.md)).

Licence: [GPL-3.0-or-later](../LICENSE), open source (see "Licence" in the
[README](../README.md#licence)).

## Design

The look of the app (colours, fonts, spacing, corners, icons, light and dark themes) is
specified in [design.md](design.md). New UI follows it.

The product page (cluediff.com) lives in `site/`; the online demo at cluediff.com/demo/ is
the app built with the demo backend. How to run, build and deploy both, and their design
decisions, are in [site.md](site.md).

The git graph of the History tab (R0.5, T210) is drawn by a lane layout of our own, not a
library (`src/graph/`): why, the measurements and the choices made (commit order, lane
limit, colours) are in [git-graph.md](git-graph.md); its look is in
design.md. The prototype and its benchmarks are in `prototypes/git-graph/`.
