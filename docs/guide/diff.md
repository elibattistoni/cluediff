# Read a diff

Pick a file in [the files](files.md): A is on the left, B on the right, with the
changed lines lined up and coloured. Code has syntax colours.

## Unchanged lines

Long runs of unchanged lines are folded into a bar. Click the bar to show them.

## Wrap lines

**Wrap lines** in the toolbar wraps long lines, so you don't scroll each side sideways.
ClueDiff remembers the choice.

## More room for one side

Every file opens with A and B at half the width each. Drag the line between them to give
one side more room. Or focus it with Tab and use the arrow keys (Home and End go all the
way). Double-click it, or press Enter, to put it back in the middle.

## Special files

- **Added or deleted file:** the side without the file is narrow and hatched, and its
  header says "no file". The other side gets the room.
- **Binary file:** not shown, with its size: "binary file, 1.2 MB".
- **Very large file:** files over 5 MB aren't shown: "too large to show", with the size.
- **Only line endings changed:** a note says so, for example "Only line endings changed:
  A uses CRLF, B uses LF."
- **Unchanged file:** under **All**, one read-only side with "Unchanged: same in A and
  B".

## Ask why

Select lines in the diff and a **Ask why** button appears under them. See
[Ask why](ask-why.md).
