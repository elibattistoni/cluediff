# History

The **History** view lists the commits of one branch, so you can look at an agent's work
commit by commit. Open it with its icon at the top of the left panel, next to **Files**.

## Steps

1. **Open History.** Its icon is at the top of the left panel, next to **Files**. The commits that
   are only on this branch are marked.
2. **Click a commit.** B becomes that commit and A the one before it, so you see only what it
   changed.
3. **Go back.** The **Back to …** button brings back the A and B you had.

![The History view for the branch agent/fix-login, branched from main with 1 commit only here. The commit list shows each commit's title, short id, author and age, on a line of dots. A short bar marks the commit that is only on this branch, and a dashed line separates it from the commits of main below.](images/history-list.png)

## The branch shown

The dropdown at the top picks the branch. It starts at the branch of the folder you
opened (under **Worktrees**), and also lists every local and remote branch. If that
folder has no branch checked out, it starts at its commit, shown as **detached at**
and the commit's short id.

Under it, a line says where the branch split off from its base branch, with the base in
a dropdown and how many commits are only on this branch: **Branched from** `main`
**· 3 only here**. After the base branch was merged into it, the line says **Last synced
with** instead.

- The base is found on its own (**Automatic**). Pick another branch in the base dropdown
  if the guess is wrong, or **Automatic** to go back. ClueDiff remembers your choice.
- If a branch was started from another one, and that one then got new commits, ClueDiff
  can't tell which branch came first. It picks a base the two share, often `main`, and
  takes the other branch only if there is none.
- On `main` or `master` there is no base line, unless you picked a base.
- A branch already merged into `main` or `master` gets a note instead: **Merged into
  main: all its commits are there.** (or **Squash-merged into main: all its changes are
  there.**).
- A branch at the same commit as `main` or `master` gets **No commits of its own yet: at
  the tip of main.**

## The commit list

Each row shows the commit's message, its short id, author and how long ago it was made,
with a git graph on the left: the
lines show how branches split and join, and a merge is a ring. Commits only on this
branch are marked, and so is the commit the branch split off from. Hold the pointer over
a row to see its summary, the full date and, for a merge, how many parents
it has.

More commits load as you scroll.

## Look at one commit

Click a commit: B becomes that commit, and A becomes the commit before it (its first
parent, also for a merge). [The files](files.md) and [the diff](diff.md) show what that
commit changed. For the very first commit, A is **Nothing (first commit)**.

A **Back to …** button, such as **Back to main → agent/fix-login**, brings back the A and
B you had before.

To read a colleague's commits from GitHub, see
[Pull requests](pull-requests.md).

## Sizes

The commit list sits above the files. Drag the line between them to give one more room,
or focus it and use the Up and Down arrow keys. Double-click it, or press Enter, to put
it back.
