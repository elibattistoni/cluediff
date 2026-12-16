# The files

The **Files** view on the left lists what changed between A and B. Click a file to see
its [diff](diff.md).

## Steps

1. **Read the symbols.** They say what happened to each file: added, deleted, modified, renamed or
   type changed. Hold the pointer over one to see its name.
2. **Look at what's gone.** A deleted file is easy to miss in an agent's summary. Here it has a
   symbol of its own, and you can still read it on A's side.
3. **Walk down with the arrow keys.** Up and Down move through the list, and a file opens when you
   reach it.
4. **Turn on All for the rest.** **All** adds B's unchanged files. **Ignored** adds the names git
   ignores.

![The Files view: Changed is selected, next to All and Ignored. The changed files are grouped by folder, each with a symbol for the kind of change and its added and removed line counts, for example login.ts +4 −2.](images/files-view.png)

## **Changed** | **All**

- **Changed** shows only the files that differ.
- **All** adds B's unchanged files. An unchanged file opens read-only, on its own, with
  the note **Unchanged: same in A and B**.

## The folder tree

Files are grouped by folder. The number next to a folder counts the changed files in it,
also under **All**; a folder without changes has none. A chain of folders that each show
only one folder in the list is shown on one row, for example `src-tauri/src`.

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
counts appear shortly after the list, for the first 300 changed files. Binary files and
files over 5 MiB have none.

## Ignored files

The **Ignored** switch shows the names git ignores (from `.gitignore` and git's other
ignore rules), such as `node_modules`. You can turn it on when A or B is a worktree:
branches and commits have no ignored files, so otherwise it is greyed out.

Ignored files and folders are listed by name only: they aren't compared and don't open.

## Not compared

A **Not compared** note above the list names what ClueDiff leaves out, on each side:

- **folders holding a `.git`:** folders git doesn't track that contain a `.git`, such as
  a repository inside the folder;
- **files with more than one name (hard links).**

A **submodule** shows only which commit it points to, on each side, not the changes
inside it.

## The keyboard

- **Up** and **Down** move through the rows; a file opens when you reach it.
- **Right** opens a closed folder, or goes to the first row of an open one.
- **Left** closes an open folder, or goes to the folder the row is in.

## Wider or narrower

Drag the panel's right edge to make it wider, up to half the window. ClueDiff remembers
the width. Double-click the edge, or focus it and press Enter, to go back to the
default.
