# Use with Claude Code

The ClueDiff plugin for Claude Code adds two ways to open Claude's work in ClueDiff: a
button above the prompt, and a skill you ask in words. [Ask why](ask-why.md) needs
neither: it only needs Claude Code installed and signed in.

## Install

1. Install the [`cluediff` command](terminal-command.md) first: the plugin uses it.
2. In **Use with Claude Code / Codex…** (**ClueDiff** menu), step **2 · Claude Code**,
   press **Install plugin**.
3. Start a new Claude Code session, or run `/reload-plugins` in an open one.

**What it installs** shows the commands ClueDiff runs with your Claude Code, the skill's
text, and the command that removes the plugin. The plugin comes from this ClueDiff
release, so the plugin and the app match.

Using `CLAUDE_CONFIG_DIR`? Run the commands from **What it installs** in a terminal
yourself, with it set.

The label next to the step says **Installed** when it's done. **Turned off** means the
plugin is installed but off: turn it on in `/plugin`, or with the command the panel
shows. Until the command is installed, **Install plugin** is greyed out, with **Needs the
terminal command**.

## The Open in ClueDiff button

When Claude has changed files, a button shows above the prompt, for example
`Open in ClueDiff: feat/login · 3 files`. It opens that worktree in ClueDiff.

- **To press it:** Ctrl+X, then Tab, then Enter. The down arrow doesn't reach it.
- **With the mouse:** a click works only in Claude Code's fullscreen view
  (`/tui fullscreen`).

**One button per session**, not one per worktree. It follows the worktree of the last
file Claude edited, or the last worktree Claude made with a command. When a session works
in two or three worktrees, the button shows only one of them. To open the others, ask
Claude (below) or run `cluediff <path>`.

**When it hides:** when the worktree it follows has no changes, even if another worktree
of the session has some.

**The number of files** counts those changed since the branch split off from `main` or
`master`, with uncommitted and new files. On `main` itself, those changed since the last
commit.

## Ask Claude

Ask in words, for example "open this in ClueDiff" or "show me the diff of the login page
in ClueDiff". Claude finds the worktree or the file it's working on and opens it.

## In the Claude desktop app and VS Code

Not checked yet: the button and the skill are tried in Claude Code in a terminal.

## Remove it

The command is in **What it installs**:

```sh
claude plugin uninstall open-in-cluediff@cluediff --scope user
```
