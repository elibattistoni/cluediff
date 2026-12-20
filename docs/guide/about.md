# What ClueDiff does

ClueDiff shows two versions of a git repository side by side, so you can review what a
coding agent changed. One version is **A** (usually where you started, such as `main`),
the other is **B** (usually the worktree or branch the agent works in).

## Steps

1. **Think of A as before.** Usually your `main` branch, or the point where the work started.
2. **Think of B as after.** Usually the worktree your agent works in, with the files it hasn't
   committed yet.
3. **Leave it open.** ClueDiff only reads: it can't edit, stage, commit, check out or merge. So it
   can sit next to a running agent.

   > **Why can't it edit?** A tool for checking work shouldn't be a way to change it by accident.
   > Your agent or your editor does the changing.

4. **Know what uses the network.** Comparing and History work offline. Ask why, and installing or
   updating the plugins, connect only when you start them. The Pull requests view asks
   GitHub, only when you use it.

## What A and B can be

A and B can each be:

- a worktree, with its uncommitted and new files;
- a local or remote branch.

To look at a single commit, click it in [History](history.md): B becomes that commit and
A the commit before it.

## It only reads

ClueDiff never changes your repository. It doesn't edit, stage, commit, check out or merge
anything. You can keep it open while an agent works: it [refreshes](refresh.md) on its
own.

## What needs a connection

Comparing and History work offline: your code stays on your Mac.

These use the network, and only when you start them:

- [**Ask why**](ask-why.md) sends your question, the lines you selected (with their side and
  line numbers), the file they're in (or the part around them), its path (and its old one if
  it was renamed, or the one it was copied from), what happened to it, its diff and, when B
  is a branch or a commit, B's commit message (for a whole pull request, its title and
  description instead) to your own Claude Code (and so to Anthropic) or Codex (and so to
  OpenAI).
  [What Ask why sends](what-ask-why-sends.md) lists every part.
- Installing or updating the plugins for Claude Code and Codex downloads them.
- [**Pull requests**](pull-requests.md) asks GitHub for the list
  through your own GitHub CLI, and downloads the commits of the one you open with git. Ask why
  about a whole pull request sends its title and description instead of a commit message.

## What it costs

ClueDiff is free, all of it. **Ask why** uses your own Claude Code or Codex plan.

## This guide, from the app

**Help → ClueDiff Guide** opens this guide in your browser. In the app, **Learn more** opens
the part about what you're looking at, for example in the **Use with Claude Code / Codex**
panel, or next to what the Ask why card sends. The guide is a web page, so it needs a
connection.
