# Install and first launch

ClueDiff runs on macOS, on Macs with Apple Silicon (M1 or later).

## Download and install

1. Download ClueDiff from [cluediff.com](https://cluediff.com).
2. Open the disk image you downloaded.
3. Drag **ClueDiff** to the **Applications** folder.

**Move the app to Applications before you use it.** macOS runs a downloaded app from a
hidden temporary place until it's moved. From there, the
[`cluediff` command](terminal-command.md) can't be installed, and Claude Code and Codex
can't open ClueDiff for you.

## First launch

Open ClueDiff from Applications or Launchpad. The first time, macOS asks whether you
want to open an app downloaded from the internet: choose **Open**.

The start screen shows **Open repository…**. See
[Open a repository](open-a-repository.md).

## What it needs

- **git 2.45 or newer.** Recent macOS has it with the Xcode Command Line Tools. If you
  don't have it, or yours is older, install a newer git (for example with Homebrew).
  ClueDiff shows the git it uses at the bottom right of the start screen: see
  [Which git ClueDiff uses](git.md).
- **For Ask why:** Claude Code or Codex installed and signed in. Everything else works
  without them.
