# Open a repository

Press **Open repository…** on the start screen, or **+** after the last tab, and pick a
folder: the repository's main folder or any of its worktrees.

## Steps

1. **Pick a folder.** Press **Open repository…**, or **+** after the last tab, and choose the
   repository's main folder or one of its worktrees.
2. **Keep a tab for each worktree.** While ClueDiff is open, each tab keeps its own A and B, open
   file and scroll position.

   > **Why a tab for each?** Agents often work in several worktrees at once. This way every
   > comparison stays where you left it.

3. **Move between tabs.** ⌘1 to ⌘8 show the tab at that position, and ⌘9 the last one. ⌘W closes
   the one you're on.

## What opens

The folder opens in a **tab** of its own, in the row at the top of the window. If it is
already open, ClueDiff shows its tab.

You can also open a folder or a file from a terminal, or have Claude Code or Codex open
it for you: see [The `cluediff` command](terminal-command.md).

## Tabs

Each tab is one folder. While ClueDiff is open, each tab keeps its own A and B, the open
file, the folders you opened in the file list, History and the scroll position.
**Wrap lines**, the width of the Files panel and the line between History and the files
are the same in every tab.

- **Switch:** click a tab, or press ⌘1 to ⌘8 (⌘9 is the last tab), Ctrl+Tab and
  Ctrl+Shift+Tab, or ⌘⇧] and ⌘⇧[. On the focused tab row, the Left and Right arrow keys
  move between tabs.
- **Close a tab** by clicking its **×**. Every tab shows this button, so you can close a
  folder without switching to it. Delete closes the focused tab and ⌘W closes the current
  tab. With no tabs left, ⌘W closes the window. ⌘⇧W closes the window at once.
- **Next time:** ClueDiff reopens your tabs at the next start, with the one you saw last.
  Each starts fresh: A and B at their [usual start](compare.md), and the first changed
  file open.

A tab you aren't looking at doesn't refresh. It refreshes when you show it again.

All shortcuts are listed in [Keyboard shortcuts](keyboard-shortcuts.md).
