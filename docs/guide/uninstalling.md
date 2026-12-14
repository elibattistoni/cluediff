# Uninstalling

Remove the parts you set up, then the app. The panel **Use with Claude Code / Codex…**
(**ClueDiff** menu) shows each command.

1. **The plugins**, in a terminal:

   ```sh
   claude plugin uninstall open-in-cluediff@cluediff --scope user
   codex plugin remove open-in-cluediff@cluediff
   ```

2. **Open with → ClueDiff** in the ChatGPT app: open the box's **Details** in the panel,
   delete the entry it names from Codex's settings file, and reopen the ChatGPT app.
3. **The `cluediff` command:** **Remove command** in step **1 · Terminal command**, or
   the Terminal line the panel shows.
4. **The app:** quit ClueDiff and move it from **Applications** to the Trash.
5. **Its settings** (open tabs, the git chosen, the agent chosen for Ask why): delete
   the folder `~/Library/Application Support/dev.cluediff.desktop`. In the Finder, Go →
   Go to Folder… (⌘⇧G) opens it.

Remove the command before the app: without the app, the panel that removes it is gone.
