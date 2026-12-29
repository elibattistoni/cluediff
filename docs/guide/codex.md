# Use with Codex

Four ways to open Codex's work in ClueDiff. [**Ask why**](ask-why.md) needs none of them: it
only needs Codex installed and signed in.

## Steps

1. **Ask Codex.** If you use `CODEX_HOME`, [install the plugin this way](#with-codex_home). In **Use
   with Claude Code / Codex…**, install the command in step 1 and the plugin in step 3, and start a
   new session. Then write "open this in ClueDiff", in Codex CLI or the ChatGPT app.

   > **Why is there no button above the prompt?** Codex doesn't offer a way for a plugin to add one.

2. **Run the command in Codex CLI.** With the [`cluediff` command](terminal-command.md) installed,
   type `!cluediff .` and press Enter. The `!` runs it directly, without asking the model, and `.` is
   the folder the session started in.
3. **Open one file, in the ChatGPT app.** First turn it on in the panel's Codex step, and reopen the
   ChatGPT app. Then, in **Review**, right-click a changed file that still exists and choose **Open
   with → ClueDiff**.
4. **Open a chat's whole worktree.** In the ChatGPT app, add an **Environment** action
   that runs `cluediff "$PWD"` with the [terminal command](terminal-command.md).
   Run it from the menu without waiting for Codex. If it’s the only action listed,
   try a [keyboard shortcut](#open-the-whole-worktree-from-a-chat-in-the-chatgpt-app).

## Which way do I need?

| To open | Use | Set up once |
| --- | --- | --- |
| What Codex is working on, by asking | [Ask Codex](#ask-codex), in Codex CLI or the ChatGPT app | The command and the plugin |
| The folder of a Codex CLI session | [`!cluediff .`](#run-the-command-yourself-in-codex-cli) | The command |
| One changed file, in the ChatGPT app | [**Open with → ClueDiff**](#open-with--cluediff-in-the-chatgpt-app) | **Turn on**, in ClueDiff's panel |
| A chat's whole worktree, in the ChatGPT app | [An Environment action](#open-the-whole-worktree-from-a-chat-in-the-chatgpt-app) | The command, and the action in each project |

Codex has no button above the prompt: it doesn't offer a way for a plugin to add one.

## Ask Codex

The ClueDiff plugin for Codex lets you ask Codex to "open this in ClueDiff", or "show me
the diff of `src/login.ts` in ClueDiff", in Codex CLI or in the ChatGPT app.

Do you use `CODEX_HOME`? Don't press **Install plugin**: follow
[With `CODEX_HOME`](#with-codex_home) instead.

1. Install the [`cluediff` command](terminal-command.md) first: the plugin uses it.
2. In **Use with Claude Code / Codex…** (**ClueDiff** menu), step **3 · Codex**, press
   **Install plugin**. The step shows this button only when ClueDiff finds Codex CLI on
   your Mac.
3. Start a new Codex session or chat.

The label next to the step says **Checking…** until Codex answers. If Codex doesn't
answer within 10 seconds, the label says **Unknown** and the step says so: ClueDiff checks
again when you come back to the panel. The rest of the panel works meanwhile.

Codex's sandbox (the restricted area its commands run in) blocks opening apps, so Codex
asks to run the `cluediff` command outside it, when your approval settings let it ask.
Check the path before allowing that launch. If the plugin is **Turned off**, turn on
Open in ClueDiff in Codex's plugin settings.

**Coming next:** **Update available** means this ClueDiff comes with a newer plugin: press
**Update plugin** (see [Updating](updating.md#the-plugins)).

When the target is clear, Codex runs the command directly. Your approval settings
still apply. If several files or worktrees match, Codex asks which one you mean.
For a deleted file, Codex offers to open its worktree. A branch opens only through
its worktree.

## Run the command yourself in Codex CLI

In a Codex CLI session on your Mac, with the [`cluediff` command](terminal-command.md)
installed, type this in the prompt and press Enter:

```text
!cluediff .
```

The `!` runs the command directly, without asking the model. `.` is the folder the
session started in, not the last worktree Codex worked in: for another worktree, give its
path, for example `!cluediff "/Users/you/projects/app-fix-login"`. `!pwd` shows which
folder `.` is.

## Open with → ClueDiff, in the ChatGPT app

Opens one changed file's diff from the ChatGPT app. You need ClueDiff in your
Applications folder. You can skip Codex CLI, the `cluediff` command and the plugin.
If the box is missing, open Codex in the ChatGPT app once, then return to the panel.
You can use **Open with** even when the step says **Plugin not available**.
**Learn more** opens this guide.

ClueDiff adds the entry only to the default Codex folder (`~/.codex`). If the ChatGPT
app uses a different `CODEX_HOME`, the entry won't apply to that profile.

1. In the panel's Codex step, in the box **Open with → ClueDiff, in the ChatGPT app**,
   press **Turn on**. This adds one entry to Codex's settings file in your default
   Codex folder.
2. Quit and reopen the ChatGPT app.
3. In **Review**, right-click a changed file and choose **Open with → ClueDiff**.

![In the ChatGPT app's Review file list, the right-click menu of a changed file is open on Open with. Its list of apps ends with ClueDiff, which is highlighted.](images/codex-open-with.png)

It works in every local project, for files that exist: a deleted file can't be opened
this way. Not in the menu yet? Quit and reopen the ChatGPT app.

To turn it off, see the box's **Details**: it names the entry ClueDiff added. Delete it
and reopen the ChatGPT app.

## Open the whole worktree from a chat, in the ChatGPT app

Add an action once per project. It needs only the `cluediff` command, not the plugin or
Codex CLI.

1. In a Worktree chat, open the sliders menu in the chat header, then
   **Detached worktree → Environment → Add action**.
2. Name it **Open in ClueDiff**, with this command (the panel has a **Copy** button for
   it):

   ```sh
   cluediff "$PWD"
   ```

3. Run it from the same **Environment** menu.

   ![In the ChatGPT app, the chat's menu is open on Environment. Its Actions list shows Open in ClueDiff, with a check mark and a keyboard shortcut, above Add action and Change environment.](images/codex-environment-action.png)

The action opens the chat's own folder: for a Worktree chat its worktree, for a Local
chat the project's folder. To check which folder that is, click in the chat, then press ⌘⇧C
to copy it.

Check the **Environment** menu in each project before using the shortcut.
The same keys can run a different command in another project.

- If **Open in ClueDiff** is the only action, go to **Settings → Keyboard shortcuts**.
  Under **Coding**, assign an unused shortcut to **Environment action 1**.
  Try it in the chat and check that ClueDiff opens the chat’s folder.
- If several actions are listed, choose **Open in ClueDiff** from the menu.

If you’ve added **Open in ClueDiff** to this project and it still doesn’t appear
in **Environment**, or the shortcut does nothing, try updating the ChatGPT app.

If Codex edited a different worktree from the one attached to the chat,
[ask Codex](#ask-codex) to open that worktree by name, or open **File → Review a
worktree…** (⌘⇧O) in ClueDiff and choose it.

When the action opens the project's main folder and the project has other
worktrees, ClueDiff says so above the file list, for example "2 other worktrees ·
**Review a worktree…** (⌘⇧O)". Click it to choose the worktree. Ignore it or click
**Dismiss** and nothing changes.

## Remove the plugin

The command is in **What it installs**:

```sh
codex plugin remove open-in-cluediff@cluediff
```

## What the plugin installs

In the panel, **What it installs** shows the commands ClueDiff runs with your Codex and the
command that removes the plugin; **Read the skill**, inside it, shows the skill's text. When
ClueDiff installs the plugin, it picks its own release; an installed plugin stays as it is
when you update ClueDiff (see [Updating](updating.md)).

## With `CODEX_HOME`

The panel installs into Codex's default settings folder. If you use another one, run the
commands from **What it installs** in a terminal yourself, with `CODEX_HOME` set.
