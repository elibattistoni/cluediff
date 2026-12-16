# The `cluediff` command

`cluediff` is a terminal command that opens ClueDiff on a folder or a file:

- `cluediff .` opens the folder you're in;
- `cluediff src/login.ts` opens that file's diff.

## Steps

1. **Open the panel.** Choose **Use with Claude Code / Codex…** in the **ClueDiff** menu. ClueDiff
   must be in your Applications folder first.
2. **Press Install command.** It's in step **1 · Terminal command**. If the folder it goes in needs
   an administrator password, the panel shows a line to paste into Terminal instead.
3. **Run it.** `cluediff .` opens the folder you're in, and a file's path opens that file's diff.

## What it does

Claude Code and Codex run it for you when you ask them to open something in ClueDiff,
which is why their plugins need it first.

It starts ClueDiff if it isn't running, and opens the worktree that holds the folder or
file, in its tab or a new one. A is chosen differently than when you open a folder in
the app: see [Choose A and B](compare.md#opened-from-a-terminal-or-an-agent). The file
must exist; if it has no changes, ClueDiff says so.

## Install it

ClueDiff must be in your Applications folder first (see [Install](install.md)).

1. Open **Use with Claude Code / Codex…**: from the **ClueDiff** menu, the **Help**
   menu, or the start screen's link **Open ClueDiff from your agent**.

   ![The Use with Claude Code / Codex panel, at step 1, Terminal command: the label says Not installed, and the Install command button is at the bottom right of the step.](images/terminal-command-panel.png)

2. In step **1 · Terminal command**, press **Install command**. Or, if the folder
   the command goes in needs an administrator password, the panel shows a
   line to paste into Terminal instead, with a **Copy** button: ClueDiff never asks for
   your password, Terminal does. The panel checks again when you come back (or press
   **Check again**).

The label next to the step says **Installed** when it's done. **Another copy** means the
command points to another ClueDiff app. **Install command** then points it to this one;
with the Terminal route, paste first the line that removes the link to the other copy,
then the one that installs it here. **Name taken** means something else already uses the name
`cluediff`: the panel says so, and never replaces anything that isn't a ClueDiff link.

The command points into the app, so updating ClueDiff updates the command too.

## Use it

In a terminal on your Mac, in a folder of a git repository:

```sh
cluediff .
cluediff src/login.ts
```

Without a path it opens the folder you're in, like `cluediff .`.

## Remove it

In the same step of the panel, press **Remove command**, or paste the line the panel
shows into Terminal. The plugins for Claude Code and Codex stop working without it.
