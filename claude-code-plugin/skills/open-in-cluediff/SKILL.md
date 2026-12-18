---
name: open-in-cluediff
description: Open a git worktree, or the diff of one of its files, in the ClueDiff desktop app (macOS), with the `cluediff` command. Use when the user asks to open or show something "in ClueDiff", e.g. "open this in ClueDiff", "open this worktree in ClueDiff" or "show me the diff of that file in ClueDiff".
---

# Open in ClueDiff

Shows a worktree's changes in the ClueDiff desktop app (macOS). The `cluediff` command does
the work: it opens the worktree in the tab it already has, or in a new one, and starts the
app if it isn't running. This skill finds the path and runs the command. It only opens
things to look at: ClueDiff never changes the repository.

## Open a known target

Only launch when the user explicitly asks. If one worktree or existing file is clear
from the session, use its absolute path immediately. Skip command lookups, Git scans
and worktree listings. If the target is unclear, resolve it below first.

Run one command on its own. Use the user's installed launcher if they specified one.
Single-quote the path, escaping each apostrophe as `'\''`.

```sh
cluediff '<absolute path>'
```

Follow the host's approval rules and the user's instructions. In Codex, if launching
an app requires running outside the sandbox, request that permission on the launch
command itself, naming ClueDiff and the target. Avoid a separate chat confirmation
unless required. If permission is denied, stop. Never change approval settings.

## Resolve an unclear target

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

## Report the result

- **Exit 0:** the path was sent to ClueDiff. Say in one line what was opened, with its path.
  The app itself says when a file has no changes or a folder can't be opened; the command
  doesn't know.
- **Command not found:** point to **ClueDiff → Use with Claude Code / Codex… → Install command**
  or the Terminal line in that panel. Never install it yourself.
- **Sandbox blocked the launch:** macOS may report a missing executable. If the host
  permits it and permission was never requested, request it once for the same command.
- **Exit 1** (not in a git repository, no such file, the app not installed): show the
  command's message and stop. Never build or install the app.
- **Exit 2:** wrong use. Show its message and stop.

## Limits

- macOS only: on other systems the command exits 1 and says so.
- The command chooses what the changes are compared with: the commit where the branch split
  off, or its last commit when nothing is committed on it yet. For another comparison, the
  user picks it in the app.
