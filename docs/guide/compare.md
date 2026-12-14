# Choose A and B

The bar above the diff has two dropdowns: **A** on the left, **B** on the right. The
diff shows what changed from A to B.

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

A commit you click in [History](history.md) shows up in the dropdowns under
**Commits**.

## A repository without commits

In a repository without commits yet, A is **Nothing (no commits yet)**, and every file
shows as added. A stays so after the first commit, until you pick another A or open the
folder again.

## Opened from a terminal or an agent

When the folder is opened with the [`cluediff` command](terminal-command.md), or by
Claude Code or Codex, A is **where the branch split off**, not your local `main`. Your
`main` is often behind the one the agent started from, and what others merged in between
would look like the agent's changes.

- If nothing is committed on the branch yet, A is the branch's last commit: you see only
  the uncommitted changes.
- A and B you had picked by hand in that tab are replaced.
- A stays that commit until the folder is opened that way again, also if the branch is
  rebased meanwhile.
