# What ClueDiff does

ClueDiff shows two versions of a git repository side by side, so you can review what a
coding agent changed. One version is **A** (usually where you started, such as `main`),
the other is **B** (usually the worktree or branch the agent works in).

You can compare any two of these:

- a worktree, with its uncommitted and new files;
- a local or remote branch;
- a commit, picked from [History](history.md).

## It only reads

ClueDiff never changes your repository. It doesn't edit, stage, commit, check out or merge
anything. You can keep it open while an agent works: it [refreshes](refresh.md) on its
own.

## What needs a connection

Comparing and History work offline: your code stays on your Mac.

Two things use the network, and only when you start them:

- [Ask why](ask-why.md) sends the lines you selected, and what they need around them, to
  your own Claude Code or Codex. [What Ask why sends](what-ask-why-sends.md) lists every
  part.
- Installing or updating the plugins for Claude Code and Codex downloads them.

## What it costs

The diff viewer is free.
