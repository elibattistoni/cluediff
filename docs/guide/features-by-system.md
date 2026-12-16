# Features by system

What ClueDiff has on macOS, and what is planned for Linux.

## Steps

1. **The Mac comes first.** ClueDiff runs on Macs with Apple Silicon (M1 or later), with git 2.45
   or newer.
2. **On Linux, not yet.** It comes after the first release for macOS, with the features marked
   "Planned" in the table. Those marked "No" won't be in its first version.

   > **Why not all of it?** What can't be made safe or good on a system is left out there. For
   > example, ClueDiff asks Codex inside a macOS sandbox that keeps it from reading your files'
   > contents, and has nothing like it on Linux yet.

## What each system has

| Feature | macOS | Linux |
| --- | --- | --- |
| [Comparing](compare.md), [Files](files.md) and [History](history.md), [refreshing on its own](refresh.md) | Yes | Planned |
| [Ask why](ask-why.md) with Claude Code, [Copy for agent](ask-why.md#copy-for-agent) | Yes | Planned |
| [Ask why](ask-why.md) with Codex | Yes | No |
| [The `cluediff` command](terminal-command.md), and the setup from ClueDiff's menu | Yes | No |
| [Pull requests](pull-requests.md) | **Coming next** | Not decided yet |

The plugins for [Claude Code](claude-code.md) and [Codex](codex.md) need the `cluediff` command, so
they go with it.

## Linux

The first version is planned for Ubuntu 26.04 on x86-64 computers, as a `.deb` package.

## Windows

Windows may come later: there is no date.
