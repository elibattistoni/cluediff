# Use with Claude Code

The ClueDiff plugin for Claude Code adds two ways to open Claude Code's work in ClueDiff:
a button above the prompt, and a skill you ask in words. [**Ask why**](ask-why.md) needs
neither: it only needs Claude Code installed and signed in.

## Steps

1. **Install the plugin.** If you use `CLAUDE_CONFIG_DIR`, [do this instead](#with-claude_config_dir).
   In **Use with Claude Code / Codex…**, install the command in step 1, then press **Install plugin**
   in step 2. Then start a new session, or run `/reload-plugins`.

   > **Why does it need the command first?** The button and the skill both run `cluediff` to open
   > the app.

2. **Press the button, in a terminal.** Ctrl+X, then Tab, then Enter. It shows above the prompt when
   there are changes, with the branch and the number of files.
3. **Click it, in the Claude desktop app.** It's the same button, in the Code tab.
4. **Or just ask.** Write "open this in ClueDiff". Claude Code finds the worktree or the file it's
   working on, and opens it.

## Install

Do you use `CLAUDE_CONFIG_DIR`? Don't press **Install plugin**: follow
[With `CLAUDE_CONFIG_DIR`](#with-claude_config_dir) instead.

1. Install the [`cluediff` command](terminal-command.md) first: the plugin uses it.
2. In **Use with Claude Code / Codex…** (**ClueDiff** menu), step **2 · Claude Code**,
   press **Install plugin**. The step shows this button when ClueDiff finds Claude Code
   on your Mac and the plugin isn't installed yet. Before the command is installed, the
   button is greyed out, with **Needs the terminal command**.
3. Start a new Claude Code session, or run `/reload-plugins` in an open one.

The label next to the step says **Checking…** until Claude Code answers, or **Unknown** if it
doesn't answer within 10 seconds: ClueDiff checks again when you come back to the panel. It
says **Installed** when it's done. **Turned off** means the plugin is installed but off: turn
it on in `/plugin`, or with the command the panel shows.

**Coming next:** **Update available** means this ClueDiff comes with a newer plugin: press
**Update plugin** (see [Updating](updating.md#the-plugins)).

## The **Open in ClueDiff** button

When there are changes, a button shows above the prompt, for example
`Open in ClueDiff: feat/login · 3 files`. It opens that worktree in ClueDiff.

![In a terminal, Claude Code shows the button Open in ClueDiff: feat/login · 3 files on its own line above the prompt box.](images/claude-code-button-terminal.png)

- **To press it in a terminal:** Ctrl+X, then Tab, then Enter. The down arrow doesn't
  reach it.
- **With the mouse:** a click works in the Claude desktop app; in a terminal, only in
  Claude Code's fullscreen view (`/tui fullscreen`).

There is one button per session, for the worktree Claude Code last worked in. When it isn't
the one you expect, see [Which worktree the button shows](#which-worktree-the-button-shows).

## Ask Claude Code

Ask in words, for example "open this in ClueDiff" or "show me the diff of the login page
in ClueDiff". Claude Code finds the worktree or the file it's working on and opens it.
When it isn't clear which one you mean, it asks. For a deleted file, Claude Code offers
to open its worktree. A branch opens only through its worktree.

## In the Claude desktop app and VS Code

**In the Claude desktop app** (Code tab), the button and the skill work as in a
terminal, with the same plugin. Click the button, or press Tab until it's selected (it
comes after the app's own controls), then Enter.

![In the Claude desktop app's Code tab, a box above the message field holds the button Open in ClueDiff: feat/login · 3 files. Below the field are the folder notes-app, Local and the branch feat/login.](images/claude-code-button-app.png)

**In VS Code:** not checked yet.

## Remove it

The command is in **What it installs**:

```sh
claude plugin uninstall open-in-cluediff@cluediff --scope user
```

## What the plugin installs

In the panel, **What it installs** shows the commands ClueDiff runs with your Claude Code
and the command that removes the plugin; **Read the skill**, inside it, shows the skill's
text. When ClueDiff installs the plugin, it picks its own release; an installed plugin
stays as it is when you update ClueDiff (see [Updating](updating.md)).

## Which worktree the button shows

There is one button per session, not one per worktree. It shows:

- **At first,** the session's own folder, so the button can show as soon as a session
  starts in a folder with changes.
- **Then,** the worktree of the last file Claude Code edited, or a new worktree in the
  session's repository that a command of Claude Code just made and names (for example
  `git worktree add ../app-fix origin/main`). A command that only changes files in another
  worktree doesn't move it: it only updates the number.
- **Coming next:** when there would be no button, the folder with changes that a command of
  Claude Code names, also in another repository (for example `cd ../website && npm run format`
  or `git -C ../website commit`). A button that already shows changes stays where it is.
- **If that worktree is removed,** it goes back to the session's folder.
- **A resumed session** keeps the worktree it was showing.

When a session works in two or three worktrees, the button shows only one of them. To
open the others, [ask Claude Code](#ask-claude-code) or run `cluediff <path>`.

## When the button hides

When the worktree it shows has no changes, even if another worktree of the session has
some.

**Coming next:** it shows again when a command of Claude Code that can change files names a
folder with changes, or when the session's own folder has some after such a command.

## The number on the button

It counts the files changed since the branch split off from `main` or `master` (yours or
`origin`'s), with uncommitted and new files; on `main` or `master` itself, or when no split
is found, those changed since the last commit. ClueDiff may compare against another branch,
so its count can differ.

## With `CLAUDE_CONFIG_DIR`

The panel installs into Claude Code's default settings folder. If you use another one, run
the commands from **What it installs** in a terminal yourself, with `CLAUDE_CONFIG_DIR` set.
