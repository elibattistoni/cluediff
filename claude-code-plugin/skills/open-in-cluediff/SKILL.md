---
name: open-in-cluediff
description: Open a git worktree, or the diff of one of its files, in the ClueDiff desktop app (macOS), with the `cluediff` command. Use when the user asks to open or show something "in ClueDiff", e.g. "open this in ClueDiff", "open this worktree in ClueDiff" or "show me the diff of that file in ClueDiff".
---

# Open in ClueDiff

Shows a worktree's changes in the ClueDiff desktop app (macOS). The `cluediff` command does
the work: it opens the worktree in the tab it already has, or in a new one, and starts the
app if it isn't running. This skill finds the path and runs the command. It only opens
things to look at: ClueDiff never changes the repository.

## 1. Check the command

Run `command -v cluediff`. If it's missing, say that the command isn't installed and that
ClueDiff installs it: menu **ClueDiff → Use with Claude Code / Codex…**, then **Install command**
(or the Terminal line the panel shows).
Stop there; never install it yourself.

## 2. Find the path

Always an **absolute path**, in the worktree where the work is: it's often not the folder the
session started in.

- **"This"**, "the worktree", "the changes": the worktree this session works in. If it works
  in several, ask which.
- **A file** (e.g. "the diff of the login page"): the file in that worktree. With only a
  part of its name, look first among the files changed on the branch, committed or not.
- **Another worktree or branch:** find its folder with `git worktree list`. A branch without
  a worktree can't be opened: say so and stop.
- **Several files:** a tab shows one file at a time, so open the worktree and say so.
- **A deleted file:** it can't be opened by its path, so open the worktree and say so.
- **Several matches:** ask the user which one; never guess. No match: say so and stop.

## 3. Run it

Only when the user asked to open something. One command on its own, not chained with
others, with the path in single quotes (write a `'` in the path as `'\''`):

```sh
cluediff '<absolute path>'
```

If a sandbox runs your commands, it may stop the command from opening an app, and the
error can then wrongly say the app's executable is missing. Ask the user to allow this one
command outside the sandbox; if that isn't allowed, say so and stop.

- **Exit 0:** the path was sent to ClueDiff. Say in one line what was opened, with its path.
  The app itself says when a file has no changes or a folder can't be opened; the command
  doesn't know.
- **Exit 1** (not in a git repository, no such file, the app not installed): show the
  command's message and stop; never build or install the app.
- **Exit 2:** wrong use. Show its message and stop.

## Limits

- macOS only: on other systems the command exits 1 and says so.
- The command chooses what the changes are compared with: the commit where the branch split
  off, or its last commit when nothing is committed on it yet. For another comparison, the
  user picks it in the app.
