# Choose A and B

The bar above the diff has two dropdowns: **A** on the left, **B** on the right. The
diff shows what changed from A to B.

## Steps

1. **Read the bar from left to right.** A usually starts at your local `main`. B starts at the
   folder you opened, as it is on disk.
2. **Pick another worktree or branch.** Either side can be any worktree or branch, local or
   remote. A worktree comes with its uncommitted and new files.
3. **Opened by an agent? A is the split.** When the `cluediff` command, Claude Code or Codex
   opens the folder, A is usually the commit where the branch split off from its base, or last synced
   with it. [The other cases](#opened-from-a-terminal-or-an-agent) are in the full text.

   > **Why not `main`?** Your `main` is often behind the one the agent started from. What others
   > merged in between would look like the agent's changes.

![The ClueDiff window comparing two versions of a sample app: A is the main branch, B the agent/fix-login worktree. The Files list is on the left, and src/login.ts is shown side by side, with A's removed lines in red and B's added lines in green.](images/compare-window.png)

## What they start with

- **A** starts at your local `main` branch. Without one: `master`, then the branch of the
  repository's main folder, then the first local branch.
- **B** starts at the folder you opened, as it is on disk: with its uncommitted changes
  and its new files.

## What you can pick

Each dropdown lists:

- **Worktrees:** the folders of the repository, with their uncommitted changes and new
  files;
- **Local branches** and **Remote branches:** their last commit.

To look at one commit, click it in [History](history.md): B becomes that commit and A the
commit before it, both under **Commits** at the top of their dropdown. Picking a branch
or worktree on one side replaces the commit there, and clicking another commit replaces
both.

## A folder without commits

When the folder you opened has no commits yet, A is **Nothing (no commits yet)**, and
every file in it shows as added (except the files git ignores).

A stays so after the first commit, so the new files don't drop out of the comparison.
You can pick another A by hand. To get the usual start back, close the tab and open the
folder again.

## Opened from a terminal or an agent

When the folder is opened with the [`cluediff` command](terminal-command.md), or by
Claude Code or Codex, A is **where the branch split off** from its base branch (or where
it **last synced** with it, if the base was merged in since), not your local `main`.
Your `main` is often behind the one the agent started from, and what others merged in
between would look like the agent's changes.

- If ClueDiff finds no base (for example, the branch is already merged into `main`), A
  is the branch's last commit: you see only the uncommitted changes.
- A folder without commits still gets **Nothing (no commits yet)**, as
  [above](compare.md#a-folder-without-commits).
- A and B you had picked by hand in that tab are replaced.
- A stays that commit, unless you pick another A, until the folder is opened that way
  again, also if the branch is rebased meanwhile. After ClueDiff restarts, the tab starts
  again from the usual A.
