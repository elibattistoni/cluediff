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
release it was installed from. To move one to the new release, remove it and its source,
then install it again from the new ClueDiff.

These steps are for the plugins the panel installed, in each agent's default settings
folder. If you use `CLAUDE_CONFIG_DIR` or `CODEX_HOME`, run every command below, and the
install commands from **What it installs**, in a terminal with that same setting.

### Claude Code

```sh
claude plugin uninstall open-in-cluediff@cluediff --scope user
claude plugin marketplace remove cluediff --scope user
```

Keep `--scope user`: that's where the panel installs it, and without it Claude Code
removes the `cluediff` source everywhere you have it.

Then open **ClueDiff → Use with Claude Code / Codex…** in the new ClueDiff, press
**Install plugin** in step **2 · Claude Code**, and start a new Claude Code session.

### Codex

First check where Codex's `cluediff` source points:

```sh
codex plugin marketplace list --json
```

Go on only if `cluediff` points to `https://github.com/elibattistoni/cluediff.git`. If
it points somewhere else (a folder of your own, say), leave it: that isn't the one
ClueDiff installed.

```sh
codex plugin remove open-in-cluediff@cluediff
codex plugin marketplace remove cluediff
```

Then press **Install plugin** in step **3 · Codex**, and start a new Codex session.

### Open with → ClueDiff

**Open with → ClueDiff** in the ChatGPT app needs nothing: it points into the app.
