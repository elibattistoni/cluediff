# History

The **History** view lists the commits of one branch, so you can look at an agent's work
commit by commit. Open it with its icon at the top of the left panel, next to **Files**.

## Steps

1. **Open History.** Its icon is at the top of the left panel, next to **Files**. The commits that
   are only on this branch are marked, and **A** and **B** show what you're comparing.
2. **Click a commit.** B becomes that commit and A the one before it, so you see only what it
   changed.
3. **Go back.** The **Back to …** button brings back the A and B you had.

![The History view for the branch agent/fix-login, branched from main with 1 commit only here. The first row is Uncommitted changes, 8 files, marked B, with a dashed ring. Under it are the commits, each with its title, short id and age, on a line of dots. The branch names agent/fix-login and main are on the commits they are at. A dashed line separates the branch's commit from those of main, and main's newest commit is marked A.](images/history-list.png)

## The branch shown

The dropdown at the top picks the branch. It starts at the branch of the folder you
opened (under **Worktrees**), and also lists every local and remote branch. If that
folder has no branch checked out, it starts at its commit, shown as **detached at**
and the commit's short id.

Under it, a line says where the branch split off from its base branch, and how many commits
are only on this branch: **Branched from** `main` **· 3 only here**. Click the base's name to
change it. After the base branch was merged into it, the line says **Last synced
with** instead.

- The base is found on its own (**Automatic**). Pick another branch if the guess is wrong, or
  **Automatic** to go back. ClueDiff remembers your choice. If it finds none, the line says
  **No base found · Choose**.
- If a branch was started from another one, and that one then got new commits, ClueDiff
  can't tell which branch came first. It picks a base the two share, often `main`, and
  takes the other branch only if there is none.
- On `main` or `master` there is no base line, unless you picked a base.
- A branch already merged into `main` or `master` gets a note instead: **Merged into
  main: all its commits are there.** (or **Squash-merged into main: all its changes are
  there.**).
- A new branch without commits of its own says **Branched from** `main` **· no commits
  yet**, or only **Branched from** `main` when there are uncommitted changes. It stays so when
  `main` gets new commits.
- Sometimes git doesn't record whether a branch was merged or never had a commit, for example
  for a branch you got from a remote. Then the note says **No commits that main doesn't
  have.** If you picked a base for that branch before, its base line shows instead.

## The commit list

Each row shows the commit's message, its short id, author and how long ago it was made,
with a git graph on the left: the
lines show how branches split and join, and a merge is a ring. Commits only on this
branch have a bar on the left, and a dashed line shows where the branch split off. Hold the
pointer over a row to see its summary, the full date, the branches there and, for a merge, how
many parents it has.

More commits load as you scroll.

**Branch names** are on the commit each branch is at: first the branch you're looking at,
in colour, then the others. A cloud on a name means its copy on the remote (`origin/main` for
`main`) is at the same commit. A row shows two names, and **+2** stands for two more: hold the
pointer over it to read them.

**A** and **B** mark the rows you're comparing. If one isn't in the list, that side
is something else, such as a commit of another branch.

## Uncommitted changes

If the branch is checked out in a folder with changes that aren't in a commit yet,
**Uncommitted changes** is the first row, with a dashed ring and the number of files. It
goes away once everything is committed.

Click it to see only those changes: A becomes the branch's last commit, and B the folder.

## Look at one commit

Click a commit: B becomes that commit, and A becomes the commit before it (its first
parent, also for a merge). [The files](files.md) and [the diff](diff.md) show what that
commit changed. For the very first commit, A is **Nothing (first commit)**.

A **Back to …** button, such as **Back to main → agent/fix-login**, brings back the A and
B you had before. It's also there after a click on **Uncommitted changes**.

To read a colleague's commits from GitHub, see
[Pull requests](pull-requests.md).

## Sizes

The commit list sits above the files. Drag the line between them to give one more room,
or focus it and use the Up and Down arrow keys. Double-click it, or press Enter, to put
it back.
