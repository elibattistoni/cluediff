# When something doesn't work

ClueDiff's messages say what went wrong and what to do. Here they are with a little more.

## git

**"git not found"** or **"ClueDiff needs git 2.45 or newer"**: install a newer git (for
example `brew install git`), then reopen ClueDiff, or pick one with **Change git…**. See
[Which git ClueDiff uses](git.md).

## A repository that can't be read

**Couldn't read the repository**, with the reason. Check that the folder is a git
repository or one of its worktrees, and that git can read it. The git ClueDiff uses may
be the cause: **Change git…** right there picks another, and the repository is read
again.

## Ask why

- **"Ask why needs Claude Code or Codex."** None was found. Install one and sign in,
  then open the card again.
- **"Claude Code isn't signed in."** Run `claude` once in a terminal and sign in, then
  ask again.
- **"Codex isn't signed in."** Run `codex login` in a terminal, then ask again.
- **"…someone else on this computer could replace it"**: before it starts a program,
  ClueDiff checks who owns it and the folders it's in, and who may change them, so that
  another user can't swap it for their own. The message names the file or folder that
  isn't safe. If it gives a `chmod` command, run it in a terminal, then ask again; it
  stops others from changing that file or folder. If you share the folder with them on
  purpose, install the program somewhere only you can change instead.
- **The npm version of Codex**: ClueDiff can't start it. The panel **ClueDiff → Use with
  Claude Code / Codex…** says so in the Codex step, with another way to install it
  (`brew install --cask codex`); the card says so only when no other agent can be used.
- **"This version of Codex doesn't know an option…"**: update Codex (`codex update`, or
  the way you installed it), then ask again.
- **"Codex no longer offers the model ClueDiff asks"**: update ClueDiff.
- **"this comparison is out of date; press Refresh"**: the diff on screen is from an
  older comparison. Press **Refresh** and ask again.
- An ask also uses your account's usage: a limit reached shows in the card as the agent
  reports it.

## The command and the plugins

- **The `cluediff` command won't install:** ClueDiff must be in your Applications
  folder. If the folder it goes in needs a password, paste the line the panel shows into
  Terminal. **Another copy** or **Name taken** next to the step: see
  [The `cluediff` command](terminal-command.md#install-it).
- **Install plugin is greyed out:** **Needs the terminal command**: install the command
  first.
- **A plugin won't install:** for Claude Code, the panel shows Claude Code's own
  message. For Codex, it shows a short reason (for example a different `cluediff` source
  already set up in Codex, or a problem in Codex's settings file) and a command to run in
  Terminal for the details. Check your connection, and that the agent works in a
  terminal.
- **The plugin is installed but nothing happens:** start a new session (Claude Code:
  or `/reload-plugins`). If the step says **Turned off**, turn it on.
- **Codex asks to run `cluediff` outside its sandbox:** allow that one command.

## Open with → ClueDiff in the ChatGPT app

- **Not in the menu yet:** quit and reopen the ChatGPT app.
- **No Open with box in the panel:** ClueDiff didn't find Codex CLI.
- **The panel says it can't change Codex's settings:** it changes nothing then. The
  message says what to check in `~/.codex/config.toml`: a setting that's in the way, a
  table written in another format, a file it can't read as settings, or the file's or
  folder's permissions.

## Refreshing

**A note under the toolbar says the folders can't be watched:** ClueDiff then checks for
changes every 10 seconds instead. Everything else works.
