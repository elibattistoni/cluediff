# Use with Codex

Three ways to open Codex's work in ClueDiff: ask Codex, open one changed file from the
ChatGPT app, or add an action that opens the whole worktree. [Ask why](ask-why.md) needs
none of them: it only needs Codex installed and signed in.

Codex has no button above the prompt: it doesn't offer a way for a plugin to add one.

## Ask Codex

The ClueDiff plugin for Codex lets you ask Codex to "open this in ClueDiff", or "show me
the diff of `src/login.ts` in ClueDiff", in Codex CLI or in the ChatGPT app.

1. Install the [`cluediff` command](terminal-command.md) first: the plugin uses it.
2. In **Use with Claude Code / Codex…** (**ClueDiff** menu), step **3 · Codex**, press
   **Install plugin**.
3. Start a new Codex session or chat.

Codex may ask to run the command outside its sandbox: allow it. If the plugin is
**Turned off**, turn on Open in ClueDiff in Codex's plugin settings.

**What it installs** shows the commands ClueDiff runs with your Codex, the skill's text,
and the command that removes the plugin. Using `CODEX_HOME`? Run the commands in a
terminal yourself, with it set.

## Run the command yourself in Codex CLI

Type this in Codex CLI's prompt and press Enter:

```text
!cluediff .
```

The `!` runs the command directly, without asking the model. `.` is the folder the
session started in, not the last worktree Codex worked in: for another worktree, give its
path, for example `!cluediff "/Users/you/projects/app-fix-login"`. `!pwd` shows which
folder `.` is.

## Open with → ClueDiff, in the ChatGPT app

Opens one changed file's diff from the ChatGPT app. It doesn't need the `cluediff`
command or the plugin.

1. In the panel's Codex step, in the box **Open with → ClueDiff, in the ChatGPT app**,
   press **Turn on**.
2. Quit and reopen the ChatGPT app.
3. In Review, right-click a changed file and choose **Open with → ClueDiff**.

It works in every local project. Not in the menu yet? Quit and reopen the ChatGPT app.

To turn it off, see the box's **Details**: it names the one entry ClueDiff added to
Codex's settings file. Delete it and reopen the ChatGPT app.

## Open the whole worktree from a chat, in the ChatGPT app

Add an action once per project. It needs the `cluediff` command.

1. In a Worktree chat, open the sliders menu in the chat header, then
   **Detached worktree → Environment → Add action**.
2. Name it **Open in ClueDiff**, with this command (the panel has a **Copy** button for
   it):

   ```sh
   cluediff "$PWD"
   ```

3. Run it from the same **Environment** menu.

The action opens the chat's own folder: for a Worktree chat its worktree, for a Local
chat the project's folder. To check which folder that is, press ⌘⇧C in the chat to copy
it.

For a keyboard shortcut, assign one to **Run environment action 1** in **Settings →
Keyboard Shortcuts**.

## Remove the plugin

The command is in **What it installs**:

```sh
codex plugin remove open-in-cluediff@cluediff
```
