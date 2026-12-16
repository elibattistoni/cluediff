# Install and first launch

ClueDiff runs on macOS, on Macs with Apple Silicon (M1 or later).

## Steps

1. **Download it, and open the disk image.** Get ClueDiff from [cluediff.com](https://cluediff.com).
2. **Drag it to Applications.** Do this before you use it.

   > **Why does the folder matter?** The `cluediff` command can only be installed from the app in
   > Applications. Claude Code and Codex use that command to open ClueDiff for you.

3. **Open it, and choose Open.** The first time, macOS asks whether you want to open an app
   downloaded from the internet.
4. **Check git, at the bottom right.** The start screen shows the git it uses. ClueDiff needs 2.45
   or newer: if yours is older, install a newer one, for example with Homebrew.

## Download and install

1. Download ClueDiff from [cluediff.com](https://cluediff.com).
2. Open the disk image you downloaded.
3. Drag **ClueDiff** to the **Applications** folder.

**Move the app to Applications before you use it.** The
[`cluediff` command](terminal-command.md), which Claude Code and Codex use to open
ClueDiff for you, can only be installed from the app in Applications.

## First launch

Open ClueDiff from Finder → **Applications**. The first time, macOS asks whether you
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
- **Coming next:** for [Pull requests](pull-requests.md), the GitHub CLI (`gh`), signed in.
