# Uninstalling

Remove the parts you set up, then the app. The panel **ClueDiff → Use with Claude Code /
Codex…** shows each command. Run the commands in the settings folder each plugin was
installed in: if you installed it with `CLAUDE_CONFIG_DIR` or `CODEX_HOME` set, set it
the same way in the terminal.

## Steps

1. **Remove the plugins.** If you installed one with `CLAUDE_CONFIG_DIR` or `CODEX_HOME` set, first
   set it the same way in the terminal. For each agent, check where its plugin comes from, then
   remove it and its source: steps 1 and 2 for [Claude Code](updating.md#claude-code) and for
   [Codex](updating.md#codex).
2. **Undo the ChatGPT app's setup.** If you turned on **Open with → ClueDiff** or added the
   Environment action, the full list says where to remove each.
3. **Remove the command.** Press **Remove command** in step 1 of the panel, or paste the line it
   shows into Terminal.

   > **Why before the app?** Without the app, the panel that removes the command is gone.

4. **Move the app to the Trash.** Quit ClueDiff first. To leave nothing behind, delete its settings
   folder too: `~/Library/Application Support/dev.cluediff.desktop`.

## The full list

1. **The plugins:** for each agent you set up, follow steps 1 and 2 in Updating, which
   check where the plugin comes from, then remove it and its source:
   [Claude Code](updating.md#claude-code), [Codex](updating.md#codex). Skip an agent you
   didn't set up.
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
