# Choose A and B

The bar above the diff has two dropdowns: **A** on the left, **B** on the right. The
diff shows what changed from A to B.

## Steps

1. **Read the bar from left to right.** A usually starts at your local `main`. B starts at the
   folder you opened, as it is on disk.
2. **Pick another worktree or branch.** Either side can be any worktree or branch, local or
   remote. To set both sides at once, choose **B → Worktrees → Review a worktree…**.
   Choose a folder under **Worktrees (change B only)** to keep **A** as it is.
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

## Review a worktree

If your agent worked in a different folder, open **File → Review a worktree…** (⌘⇧O)
or choose **Review a worktree…** at the top of **B → Worktrees**. The second way
also works in the [online demo](https://cluediff.com/demo/).

When another program opens a repository's main folder (the
`cluediff` command, an agent, or a Codex action) and the repository has other
worktrees, a line above the file list says so, for example "2 other worktrees ·
**Review a worktree…** (⌘⇧O)". Click it to open the same list. It goes away when you
click **Dismiss**, choose a different A or B, or click a row in History. It doesn't
change the comparison.

Each row starts with the branch name or detached commit. Below it, **A** shows
the [starting commit](#what-as-label-says) and **B** shows the working folder. The changed
file count appears below both sides. You can choose a row while the previews load.

The border and **Current folder** label mark the folder you opened. Press Enter
to review it or Esc to keep your comparison, even if it’s the only worktree.

![Each worktree shows A above B. Main has no changes. The current folder, agent/fix-login, has 13 changed files.](images/compare-worktree.png)

To review another folder, click it or use Up and Down, then Enter.
If a folder has disappeared, choose again from the remaining folders.

ClueDiff reuses the current tab if you choose **Current folder**. If you choose
another worktree, ClueDiff looks for a tab with the path shown in the list.
If you opened that worktree through a subfolder or a symbolic link, you may
get a second tab.

**B** includes the branch's commits, local edits and new files. **A** starts at
the [same commit as when an agent opens the folder](#opened-from-a-terminal-or-an-agent).
To keep your choice of **A** in the current tab, open **B** and pick a folder
under **Worktrees (change B only)**.

## What A's label says

After **Review a worktree…**, or when an agent opens the folder, A is one commit. Its label
says which branch the commit is from, what it is to your branch, and its short id, such as
`main` **· start of this branch ·** `24e4c49`:

- **start of this branch:** the newest commit of `main` that your branch has. You see
  the branch's own commits and its uncommitted changes together. A branch without commits of
  its own yet starts there too, also after `main` got new commits, so you see only its
  uncommitted changes.
- **last synced:** the newest commit of `main` that was merged into your branch.
- **last commit:** the last commit of the folder's own branch, so you see only the uncommitted
  changes. You get this on `main` itself, on a branch already merged into `main`, and when
  ClueDiff finds no base.
- **detached commit:** the folder has a commit checked out directly and ClueDiff found no
  base branch. A is that commit. When there is a base, the label says **start of these
  commits** instead.

Hover over **A** to read it in a full sentence. A stays at that commit as new commits are
made. If you pick the branch `main` for A yourself, A follows its latest commit instead.

## What you can pick

Each dropdown lists:

- **Worktrees** are the folders of the repository, including uncommitted changes
  and new files. On B, these appear under **Worktrees (change B only)**.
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

- The [label on A](#what-as-label-says) says which of these it is.
- A branch without commits of its own yet starts at the commit of `main` it is on.
- If ClueDiff finds no base (for example, the branch is already merged into `main`), A
  is the branch's last commit: you see only the uncommitted changes.
- If a branch was started from another one, and that one then got new commits, ClueDiff
  can't tell which branch came first. It looks for a base the two share, often `main`,
  and A is where they split from it; only if there is none does it take the other
  branch. The newer branch then also shows the older one's commits, and a change on it
  that undoes one of the older branch's can disappear from the diff. Pick another **A**
  to see only its own changes.
- A folder without commits still gets **Nothing (no commits yet)**, as
  [above](compare.md#a-folder-without-commits).
- A and B you had picked by hand in that tab are replaced.
- A stays that commit, unless you pick another A, until the folder is opened that way
  again, also if the branch is rebased meanwhile. After ClueDiff restarts, the tab starts
  again from the usual A.
