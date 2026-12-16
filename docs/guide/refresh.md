# Refreshing

## Steps

1. **Keep reading while your agent works.** The list of files updates on its own: about 1.5 seconds
   after the changes stop, and at least every 10 seconds while they go on.
2. **Press Reload when you're ready.** When the open file changes, a note above it says so. What
   you're reading stays as it is until you press **Reload**.

   > **Why doesn't the file update too?** The text would move under you while you read it. The list
   > can change without losing your place.

3. **Or refresh everything.** Press the **Refresh** icon in the toolbar, or ⌘R.

## By hand

**Refresh** in the toolbar, or ⌘R, reloads the branches, the file list and the open
diff. What you see stays on screen while it runs, and the Refresh icon turns.

If the open file still has changes, it stays where you were: when it changed, the same
lines come back to the top (or the nearest ones, if those were removed), and folded
unchanged lines fold up again.

## On its own

While an agent works, ClueDiff refreshes by itself:

- about 1.5 seconds after the compared worktrees or the branches stop changing;
- at least every 10 seconds while they keep changing.

The branches and the file list update. **The open file stays as it is**, so what you're
reading doesn't move under you. When it changed, a note above it says **This file changed
since it was shown.**, or **This file is no longer in the changed files.** Press
**Reload** to see the new state.

A tab you aren't looking at isn't refreshed. It refreshes when you show it again.

## When the folders can't be watched

If macOS doesn't let ClueDiff watch the folders, a note under the toolbar says why, and
ClueDiff refreshes every 10 seconds instead.
