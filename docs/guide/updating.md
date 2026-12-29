# Updating

## Steps

1. **Replace the app.** Download the new version, quit ClueDiff, and drag the new one to
   Applications over the old one. Your tabs and settings stay.
2. **Check where each plugin comes from.** The plugins don't update with the app. Before you remove
   one, make sure it's the one ClueDiff installed: step 1 for [Claude Code](#claude-code) and for
   [Codex](#codex) says how. If you use `CLAUDE_CONFIG_DIR` or `CODEX_HOME`,
   [read this first](#with-your-own-settings-folder).
3. **Remove it, then install it again.** Remove the plugin and its source, press **Install plugin**
   in the new ClueDiff, and start a new session. With a settings folder of your own, run the
   commands from **What it installs** instead of pressing the button.

## The app

ClueDiff doesn't update itself yet. To update it:

1. Download the new version from [cluediff.com](https://cluediff.com).
2. Quit ClueDiff.
3. Drag the new **ClueDiff** to the **Applications** folder, and replace the old one.

Your tabs and settings stay. The [`cluediff` command](terminal-command.md) points into
the app, so it's updated with it.

## The plugins

The plugins for Claude Code and Codex don't update with the app: each stays at the
release it was installed from. To move one to the new release, check where it comes
from, remove it and its source, then install it again from the new ClueDiff.

**Coming next:** update them from ClueDiff. After an app update that brings a newer plugin, a line
under the tabs says so. **Show update…** opens **Use with Claude Code / Codex…**, where the step
says **Update available**. Press **Update plugin**, then start a new session. ClueDiff first checks
that the new release is on GitHub, then replaces the old one. A plugin you installed from somewhere
else, such as a folder of your own, is left alone: update it there. In Claude Code, a copy you
installed for one project only is removed too; the updated one works in every project. With a settings folder of your
own, use the steps below.

Run every command below in the settings folder the plugin was installed in. The panel installs
into each agent's default one: for that, run them with `CLAUDE_CONFIG_DIR` and `CODEX_HOME`
not set. Did you install a plugin with one of them set? Read
[With your own settings folder](#with-your-own-settings-folder) first.

### Claude Code

1. Check where Claude Code's `cluediff` source points:

   ```sh
   claude plugin marketplace list --json
   ```

   Go on only if `cluediff` points to ClueDiff's repository on GitHub
   (`elibattistoni/cluediff`). A `ref` such as `v0.1.1` is the release it's pinned to.
   If it points somewhere else (a folder of your own, say), leave it: that isn't the one
   ClueDiff installed.

2. Remove the plugin and its source:

   ```sh
   claude plugin uninstall open-in-cluediff@cluediff --scope user
   claude plugin marketplace remove cluediff --scope user
   ```

   Keep `--scope user`: that's where the panel installs it, and without it Claude Code
   removes the `cluediff` source everywhere you have it.

3. Install it again from the new ClueDiff: open **ClueDiff → Use with Claude Code /
   Codex…** and press **Install plugin** in step **2 · Claude Code**.

4. Start a new Claude Code session.

### Codex

1. Check where Codex's `cluediff` source points:

   ```sh
   codex plugin marketplace list --json
   ```

   Go on only if `cluediff` points to `https://github.com/elibattistoni/cluediff.git`.
   If it points somewhere else, leave it.

2. Remove the plugin and its source:

   ```sh
   codex plugin remove open-in-cluediff@cluediff
   codex plugin marketplace remove cluediff
   ```

3. Install it again from the new ClueDiff: open **ClueDiff → Use with Claude Code /
   Codex…** and press **Install plugin** in step **3 · Codex**.

4. Start a new Codex session.

### Open with → ClueDiff

**Open with → ClueDiff** in the ChatGPT app needs nothing: it points into the app. Neither does
the **Open in ClueDiff** action you added to a project: it runs the `cluediff` command, which is
updated with the app.

### With your own settings folder

The panel installs into each agent's default settings folder. If you installed a plugin with
`CLAUDE_CONFIG_DIR` or `CODEX_HOME` set:

- set it the same way in the terminal before you run the commands above;
- in step 3, instead of pressing **Install plugin**, run the two commands from that step's
  **What it installs** in the same terminal.
