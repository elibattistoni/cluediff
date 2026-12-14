# Which git ClueDiff uses

ClueDiff reads your repositories with git, and needs **git 2.45 or newer**. The start
screen shows the git it uses, with its version, small in the bottom-right corner.

## Why it can differ from your terminal's

An app opened from the Finder or the Dock doesn't see the settings your terminal loads,
so it may not find the same git. ClueDiff looks in the usual places itself: the system's
git (from the Xcode Command Line Tools), then Homebrew's and MacPorts' folders. It takes
the first one that is new enough.

Opened from a terminal, for example with the [`cluediff` command](terminal-command.md),
it uses the git your terminal uses.

## Choose another git

Press **Change git…** on the start screen and pick a git program. In the file picker,
⌘⇧G lets you type a folder, such as `/opt/homebrew/bin`.

**Change git…** also shows under **Couldn't read the repository**, and the repository
is read again with the git you pick.

For a Homebrew git, ClueDiff remembers the link Homebrew keeps up to date, so your choice
survives `brew upgrade`.

**Use automatic** goes back to letting ClueDiff find git.

## When it can't find one

If no git is found, or only older ones, the start screen says so and what it looked at.
Install a newer git (for example with Homebrew), or choose one with **Change git…**. See
[When something doesn't work](troubleshooting.md).
