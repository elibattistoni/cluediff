# History

The **History** view lists the commits of one branch, so you can look at an agent's work
commit by commit. Open it with its icon at the top of the left panel, next to **Files**.

## The branch shown

The dropdown at the top picks the branch: a worktree's branch, or any local or remote
branch.

Under it, a line says where the branch split off from its base branch, for example
"Branched from main · 3 commits only on this branch". After the base branch was merged
into it, the line says "Last synced with" instead.

- The base is found on its own (**Automatic**). Pick another branch in the dropdown if
  the guess is wrong, or **Automatic** to go back.
- A branch already merged says so: "Merged into main: all its commits are there." (or
  "Squash-merged into main: all its changes are there.").
- A branch with no commits of its own says "No commits of its own yet".

## The commit list

Each row shows the commit's message, its short id, author and how long ago it was made,
with a git graph on the left: the
lines show how branches split and join, and a merge is a ring. Commits only on this
branch are marked, and so is the commit the branch split off from. Hold the pointer over
a row for the full details.

More commits load as you scroll.

## Look at one commit

Click a commit: B becomes that commit, and A becomes the commit before it (its first
parent, also for a merge). [The files](files.md) and [the diff](diff.md) show what that
commit changed. For the very first commit, A is **Nothing (first commit)**.

A **Back to …** button, such as **Back to main → agent/fix-login**, brings back the A and
B you had before.

## Sizes

The commit list sits above the files. Drag the line between them to give one more room,
or focus it and use the Up and Down arrow keys. Double-click it, or press Enter, to put
it back.
