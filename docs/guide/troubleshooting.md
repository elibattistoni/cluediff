# When something doesn't work

Find the message you see, or what happens, in the list below. Each one has its fix.

## Steps

1. **Find your message.** Each heading is a message as ClueDiff shows it, or what happens, with the
   fix right under it.

## Git and repositories

### "git not found"

Install git (for example `brew install git`), then reopen ClueDiff, or pick one with
**Change git…**. See [Which git ClueDiff uses](git.md).

### "ClueDiff needs git 2.45 or newer"

The git it found is older. Install a newer one (for example `brew install git`), then
reopen ClueDiff, or pick one with **Change git…**. See [Which git ClueDiff uses](git.md).

### "Couldn't read the repository"

The reason comes after it. Check that the folder is a git repository or one of its
worktrees, and that git can read it. The git ClueDiff uses may be the cause: **Change
git…** right there picks another, and the repository is read again.

### "This folder is gone"

The tab's folder no longer exists: for example, a worktree that was removed, or a drive
that isn't connected. **Close tab** closes it. If the folder is back, **Try again** reads
it.

### "This folder now leads somewhere else"

The folder, or one above it, was replaced by a link to another place since you opened it,
so ClueDiff doesn't read it. If you didn't expect this, check what replaced it first. To
see what's there now, press **Open repository…** and pick the folder again.

### "This repository holds other content under the id of…"

History can also say "git leaves commit … out of this repository's history".

Git names every commit and folder by an id made from its content. Here the content doesn't
match, so ClueDiff doesn't show it: the repository is damaged, or someone changed the files in
its `.git` folder. Run `git fsck` in it to see what's wrong. If you can't explain it, clone
the repository again.

### A note says the folders can't be watched

Nothing to fix: ClueDiff checks for changes every 10 seconds instead. Everything else
works.

### "macOS couldn't open the file window"

**Open repository…** and **Change git…** use a window that macOS draws, and macOS didn't
give one. Try again. If it still doesn't open, quit ClueDiff and open it again. This happens,
for example, when the app is deleted while it's open: then install it again first.

## Ask why

### "Ask why needs Claude Code or Codex."

None was found. Install one and sign in, then open the card again.

### "Claude Code isn't signed in."

Run `claude` once in a terminal and sign in, then ask again.

### "Codex isn't signed in."

Run `codex login` in a terminal, then ask again.

### "Ask why isn't available for this diff"

The diff on screen is from an older comparison than the ones ClueDiff keeps. Press
**Reload** in the card, then ask. If a message says "this comparison is out of date; press
Refresh" instead, press **Refresh** and ask again.

### "Someone else on this computer could replace it"

Before it starts a program, ClueDiff checks who owns it and the folders it's in, and who
may change them, so that another user can't swap it for their own. The message names the
file or folder that isn't safe.

- If it gives a `chmod` command, run it in a terminal, then ask again; it stops others from
  changing that file or folder.
- If you share the folder with them on purpose, install the program somewhere only you can
  change instead.

### The Codex found is the npm version

ClueDiff can't start it. Install Codex another way: `brew install --cask codex`. The panel
**ClueDiff → Use with Claude Code / Codex…** says so in the Codex step; the card says so
only when no other agent can be used.

### "This version of Codex doesn't know an option…"

Update Codex (`codex update`, or the way you installed it), then ask again.

### "Codex no longer offers the model ClueDiff asks"

Update ClueDiff.

### The agent says a limit was reached

A question uses your account's usage, as any other question to that agent would. The card
shows the limit as the agent reports it.

## The command and the plugins

### The `cluediff` command won't install

ClueDiff must be in your Applications folder. If the folder the command goes in needs a
password, paste the line the panel shows into Terminal.

If the panel says ClueDiff's command is missing from this app, download ClueDiff again and
replace the app.

### "Another copy" or "Name taken" next to the command

Another ClueDiff app, or something else, already uses the name `cluediff`. See
[The `cluediff` command](terminal-command.md#install-it).

### Install plugin is greyed out

The step says **Needs the terminal command**: install the command first, in step 1 of the
same panel.

### "Unknown" next to an agent's step

ClueDiff couldn't read the agent's list of plugins: the step says why. If the agent didn't
answer within 10 seconds, ClueDiff checks again when you come back to the panel. If it stays
so, check that the agent works in a terminal.

### A plugin won't install

- **Claude Code:** the panel shows Claude Code's own message.
- **Codex:** the panel shows a short reason (for example a different `cluediff` source
  already set up in Codex, or a problem in Codex's settings file) and a command to run in
  Terminal for the details.

Check your connection, and that the agent works in a terminal.

**Coming next:** when an update can't find the new release on GitHub, nothing is changed: check
your connection and try again. If it stops after that, the step says the older version's source is
already removed: press the step's button again.

### The plugin is installed but nothing happens

Start a new session; in Claude Code you can run `/reload-plugins` instead. If the step says
**Turned off**, turn the plugin on.

### Codex asks to run `cluediff` outside its sandbox

Check the path and allow just that launch if it matches your request. Your own
agent instructions can also require a separate confirmation in chat.

To open the chat’s folder directly, set up the [Environment action and keyboard
shortcut](codex.md#open-the-whole-worktree-from-a-chat-in-the-chatgpt-app).
You can keep your existing approval settings.

### "The executable is missing" (`kLSNoExecutableErr`, -10827)

Codex may say that ClueDiff.app is missing its executable. When a program in a sandbox
(a restricted area) tries to open an app, macOS reports the block with this error, so the
app itself is usually fine. Codex runs commands in such a sandbox.

- If the command ran inside Codex's sandbox, ask Codex to run it outside, and allow that
  launch. If your approval settings don't let it ask, type [`!cluediff
  .`](codex.md#run-the-command-yourself-in-codex-cli) in Codex CLI yourself.
- If the same command fails this way in Terminal too, download ClueDiff again and replace
  the app.

### The ChatGPT shortcut for Open in ClueDiff does nothing

Check the **Environment** menu in the chat’s project. If **Open in ClueDiff**
is missing, [check the setup for this project](codex.md#open-the-whole-worktree-from-a-chat-in-the-chatgpt-app).
If several actions are listed, choose **Open in ClueDiff** from the menu.

If you’ve added **Open in ClueDiff** and it still doesn’t appear, or it’s the
only action and the shortcut does nothing, try updating the ChatGPT app.

## Open with → ClueDiff, in the ChatGPT app

### ClueDiff isn't in the menu

Quit and reopen the ChatGPT app.

### The panel has no Open with box

Open Codex in the ChatGPT app once, then come back to the panel. ClueDiff looks
for the default Codex settings folder (`~/.codex`) or Codex CLI. You don't need to
install the CLI. If the ChatGPT app uses another `CODEX_HOME`, ClueDiff's panel
can't change that profile.

### The panel can't change Codex's settings

It changes nothing then. The message says what to check in `~/.codex/config.toml`: a
setting that's in the way, a table written in another format, a file it can't read as
settings, or the file's or folder's permissions.

## Pull requests

These are messages of the [Pull requests](pull-requests.md) view.

### "This repository has no remote on github.com"

The view works only with repositories on GitHub.

### "GitHub CLI not found."

Install it (`brew install gh`), run `gh auth login` in a terminal, then press **Refresh**.

### "GitHub CLI isn't signed in to github.com."

Run `gh auth login` in a terminal, then press **Refresh**.

### "GitHub has no repository…"

The message names the repository. It was removed, or the account `gh` is signed in with
can't see it: `gh auth status` says which account that is.

### "Couldn't reach GitHub."

Check your connection. Then, for the list, press **Refresh**; under **Couldn't get the
commits**, press **Try again**.

### "Couldn't read GitHub CLI's answer."

Your `gh` may be too old. Update it (`brew upgrade gh`), then press **Refresh**.

### "…this repository is a shallow clone"

It was downloaded without its older commits, so ClueDiff can't tell which commits belong to
the pull request. Run `git fetch --unshallow` in the repository, then press **Try again**.

### "GitHub didn't let ClueDiff download the commits."

The account `gh` is signed in with may not be able to read this repository: `gh auth status`
says which account that is. Then press **Try again**.

### "GitHub no longer has these commits."

The pull request probably changed after the list was read. Press **Refresh**, then open it again.
