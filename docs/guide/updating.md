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
version it was installed from.

**Claude Code:** remove the plugin, then install it again from the panel:

```sh
claude plugin uninstall open-in-cluediff@cluediff --scope user
claude plugin marketplace remove cluediff
```

Then open **Use with Claude Code / Codex…** in the new ClueDiff and press **Install
plugin** in step **2 · Claude Code**. Start a new Claude Code session.

**Codex:** the same, with Codex's commands:

```sh
codex plugin remove open-in-cluediff@cluediff
codex plugin marketplace remove cluediff
```

Then press **Install plugin** in step **3 · Codex**, and start a new Codex session.

**Open with → ClueDiff** in the ChatGPT app needs nothing: it points into the app.
