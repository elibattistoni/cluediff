# Which git ClueDiff uses

ClueDiff reads your repositories with git, and needs **git 2.45 or newer**. The start
screen shows the git it uses, with its version, small in the bottom-right corner.

## Steps

1. **Look at the bottom right of the start screen.** It shows the git ClueDiff uses, with its
   version.

   > **Why can it differ from my terminal's?** ClueDiff takes the first git it finds that is 2.45 or
   > newer and that no other user of the Mac could replace.

2. **Pick another one.** Press **Change git…** there. In the file picker, ⌘⇧G lets you type a folder,
   such as `/opt/homebrew/bin`. **Use automatic** goes back.

## How it finds one

If you chose a git (below), ClueDiff uses that one. Otherwise it takes the first usable
git, 2.45 or newer, in this order:

1. the folders ClueDiff was started with. Opened from the Finder or the Dock, that's the
   system's folders, so the system's git (from the Xcode Command Line Tools). Opened from
   a terminal, for example with the [`cluediff` command](terminal-command.md), it's your
   terminal's folders;
2. then Homebrew's and MacPorts' usual folders.

An older git is passed over, and so is one that another user of the Mac could replace.
That's why ClueDiff's git can differ from your terminal's.

## Choose another git

Press **Change git…** on the start screen and pick a git program. In the file picker,
⌘⇧G lets you type a folder, such as `/opt/homebrew/bin`.

**Change git…** also shows under **Couldn't read the repository**, and the repository
is read again with the git you pick. If the git you pick can't be used, a message says why.
When the repository has started reading fine again in the meantime, press **Dismiss** to
close the message.

When you pick the git that Homebrew's usual link (`/opt/homebrew/bin/git`) leads to,
ClueDiff remembers the link, so your choice survives `brew upgrade`. Another git is kept
as you picked it: an older Homebrew version can disappear when Homebrew upgrades.

**Use automatic** goes back to letting ClueDiff find git.

## When it can't find one

If no git is found, or only older ones, the start screen says so and what it looked at.
Install a newer git (for example with Homebrew), or choose one with **Change git…**. See
[When something doesn't work](troubleshooting.md).
