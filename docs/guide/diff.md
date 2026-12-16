# Read a diff

Pick a file in [the files](files.md): A is on the left, B on the right, with the
changed lines lined up and coloured. Code has syntax colours.

## Steps

1. **Compare the two sides.** Removed lines are coloured on A, added ones on B. When a whole file
   is new or deleted, the side without it is narrow and hatched.
2. **Open the folded lines.** Long runs of unchanged lines are folded into a bar. Click it to show
   them.
3. **Make room for one side.** Drag the line between A and B. Double-click it to put it back where
   it started.
4. **Wrap long lines.** Press **Wrap lines** in the toolbar. ClueDiff remembers the choice.

## Unchanged lines

Long runs of unchanged lines are folded into a bar. Click the bar to show them.

## **Wrap lines**

**Wrap lines** in the toolbar wraps long lines, so you don't scroll each side sideways.
ClueDiff remembers the choice.

## More room for one side

In a text diff, a file opens with A and B at half the width each; an added or deleted
file opens with the empty side narrow (see below). Drag the line between them to give one side more
room. Or focus it with Tab and use the arrow keys (Home and End go as far as they can).
Double-click it, or press Enter, to put it back where it started.

## Special files

- **Added or deleted text file:** the side without the file is narrow and hatched, and
  its header says **no file**. The other side gets the room.
- **Binary file:** not shown, with its size, for example **binary file, 1.2 MiB**.
- **Very large file:** files over 5 MiB aren't shown: **too large to show**, with the
  size.
- If either side is binary or too large, a note on each side takes the place of the
  whole diff, also on the side that is text.
- **Only line endings changed:** a note says so, for example **Only line endings
  changed: A uses CRLF, B uses LF.**
- **Unchanged file:** under **All**, one read-only side with **Unchanged: same in A and
  B**.

## Ask why

Select lines in the diff and an **Ask why** button appears next to the selection. See
[Ask why](ask-why.md).
