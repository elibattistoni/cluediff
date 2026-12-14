# The files

The **Files** view on the left lists what changed between A and B. Click a file to see
its [diff](diff.md).

## Changed | All

- **Changed** shows only the files that differ.
- **All** adds B's unchanged files. An unchanged file opens read-only, on its own, with
  the note "Unchanged: same in A and B".

## The folder tree

Files are grouped by folder, and each folder shows how many files it holds. A folder
that holds only one folder shares its row with it, for example `src-tauri/src`.

Click a folder to close or open it.

## What each symbol means

Each changed file has a symbol for what happened to it:

| Symbol | Meaning |
| --- | --- |
| + | added |
| − | deleted |
| ● | modified |
| → | renamed |
| ⇄ | type changed, for example a file that became a link |

Hold the pointer over a symbol to see its name.

## Line counts

Next to each changed file, `+12 −3` says how many lines were added and removed. The
counts appear shortly after the list, and only for the first 300 files. Binary files and
files over 5 MB have none.

## Ignored files

The **Ignored** switch shows the files git ignores (from `.gitignore`), such as
`node_modules`. It is there only when A or B is a worktree: branches and commits have no
ignored files.

Ignored files are listed by name only: they aren't compared and don't open.

## What isn't compared

A note above the list names what ClueDiff leaves out, on each side:

- **Folders holding a `.git`:** repositories inside the folder.
- **Files with more than one name (hard links).**

A **submodule** shows only which commit it points to, on each side, not the changes
inside it.

## The keyboard

- **Up** and **Down** move through the rows, and open each file.
- **Left** and **Right** close and open a folder.

## Wider or narrower

Drag the panel's right edge to make it wider, up to half the window. ClueDiff remembers
the width. Double-click the edge, or focus it and press Enter, to go back to the
default.
