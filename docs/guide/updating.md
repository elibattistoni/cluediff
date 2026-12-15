# Updating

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

Run every command below in the same settings folder the plugin was installed in. The
panel installs into each agent's default folder; if you installed it with
`CLAUDE_CONFIG_DIR` or `CODEX_HOME` set, set it the same way in the terminal.

### Claude Code

1. Check where Claude Code's `cluediff` source points:

   ```sh
   claude plugin marketplace list --json
   ```

   Go on only if `cluediff` points to ClueDiff's repository on GitHub
   (`elibattistoni/cluediff`). A `ref` such as `v1.0.0` is the release it's pinned to.
   If it points somewhere else (a folder of your own, say), leave it: that isn't the one
   ClueDiff installed.

2. Remove the plugin and its source:

   ```sh
   claude plugin uninstall open-in-cluediff@cluediff --scope user
   claude plugin marketplace remove cluediff --scope user
   ```

   Keep `--scope user`: that's where the panel installs it, and without it Claude Code
   removes the `cluediff` source everywhere you have it.

3. Install it again from the new ClueDiff:
   - **Default settings folder:** open **ClueDiff → Use with Claude Code / Codex…**
     and press **Install plugin** in step **2 · Claude Code**.
   - **Custom folder:** run the two commands from that step's **What it installs** in
     the terminal, with your setting.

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

3. Install it again from the new ClueDiff:
   - **Default settings folder:** press **Install plugin** in step **3 · Codex**.
   - **Custom folder:** run the two commands from that step's **What it installs** in
     the terminal, with your setting.

4. Start a new Codex session.

### Open with → ClueDiff

**Open with → ClueDiff** in the ChatGPT app needs nothing: it points into the app.
