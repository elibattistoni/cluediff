# Uninstalling

Remove the parts you set up, then the app. The panel **ClueDiff → Use with Claude Code /
Codex…** shows each command. Run the commands in the settings folder each plugin was
installed in: if you installed it with `CLAUDE_CONFIG_DIR` or `CODEX_HOME` set, set it
the same way in the terminal.

1. **The plugins**, in a terminal:

   ```sh
   claude plugin uninstall open-in-cluediff@cluediff --scope user
   codex plugin remove open-in-cluediff@cluediff
   ```

   This leaves each agent's `cluediff` source in place, pinned to the release it was
   installed from, which can get in the way of installing a later one. To remove the
   sources too, follow the checked steps in [Updating](updating.md#the-plugins).

2. **Open with → ClueDiff** in the ChatGPT app: in `~/.codex/config.toml`, remove the
   whole `[desktop.custom_file_handlers.cluediff]` table, the line with that name and
   the values under it. Then quit and reopen the ChatGPT app.
3. **The Open in ClueDiff action**, if you added one in the ChatGPT app: remove it from
   each project's **Environment** settings.
4. **The `cluediff` command:** **Remove command** in step **1 · Terminal command**, or
   the Terminal line the panel shows.
5. **The app:** quit ClueDiff and move it from **Applications** to the Trash.
6. **Its settings** (open tabs, the git chosen, the agent chosen for Ask why): delete
   the folder `~/Library/Application Support/dev.cluediff.desktop`. In the Finder, Go →
   Go to Folder… (⌘⇧G) opens it.

Remove the command before the app: without the app, the panel that removes it is gone.
