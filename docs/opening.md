# Opening ClueDiff from the terminal and from agents

The `cluediff` command, the Claude Code plugin and the Codex plugin: how they work, and how to install and update them.

## Open from the terminal

`cluediff [path]` (macOS) opens the worktree that holds `path` (default: the current
folder) in the installed app, starting it if needed: in the tab of that worktree's folder,
or a new one. When `path` is a file, its diff is selected; a file without changes is said
to have none. From outside, A is **where the branch split off** (as History finds it), not
`main`: the local `main` is often behind the one the worktree was created from, and what
others merged in between would look like the worktree's changes. With nothing committed on
the branch, A is the commit it started from, so only uncommitted changes show; without any
commit, A is nothing. A and B chosen by
hand in that tab are replaced. A stays that commit until the worktree is opened again,
also if the branch is rebased meanwhile.

It needs `ClueDiff.app` in an Applications folder ([build.md](build.md); `CLUEDIFF_APP`
names another copy). **To install the command:** menu **ClueDiff → Use with Claude
Code / Codex…** (also in the Help menu, and linked from the start screen), then **Install
command**, or the Terminal line the panel shows. The app ships
the script (`Contents/Resources/cluediff`) and links it at `/usr/local/bin/cluediff`
(`src-tauri/src/install.rs`):

- `/usr/local/bin` is in `/etc/paths` on every Mac, so every shell and Claude Code's
  button find it (`~/.local/bin` isn't on macOS's default `PATH`).
- ClueDiff never runs anything as an administrator. Where the user may write to
  `/usr/local/bin` (Homebrew on Intel Macs), the button makes the link. Otherwise the
  panel shows the exact `sudo mkdir -p … && sudo ln -s …` line with a Copy button, to
  paste into Terminal, which asks for the password; the panel checks again when the
  window gets the focus back. macOS's password prompt for apps (`osascript … with
  administrator privileges`) was tried and dropped: it warns "Apple could not verify this
  script is free of malware", which would put users off.
- A link, so an app update also updates the command. **Remove command** in the same panel
  takes it away.
- Only a link to a ClueDiff app's script is ever replaced or removed; anything else at
  that path is left alone, and the panel says so. The Terminal lines check again when they
  run, since something may take the name between copy and paste: installing names the
  folder (`ln -s <script> /usr/local/bin/`), so `ln` fails on anything already there, a
  folder included; removing checks `readlink` gives the exact link the panel saw. Neither
  overwrites (no `-f`): over another copy's link, the panel shows the removal first.
- Run through that link, the script opens the app the link points into, also when another
  copy is in the other Applications folder.
- On a Mac with several users, everyone's `cluediff` runs the script inside the copy that
  installed it, a bundle its owner can change. VS Code's `code` and Zed's `zed` links work
  the same way; a per-user folder isn't on macOS's default `PATH`.
- Only from the app in `/Applications` or `~/Applications`, the copies the script opens:
  not from a test build, nor from a downloaded app macOS runs from a random folder
  until it's moved (App Translocation).

To try the script from this clone instead, link it by hand:
`ln -s "$PWD/scripts/cluediff" ~/.local/bin/cluediff` (with `~/.local/bin` on your `PATH`).

The script only runs `open -a ClueDiff.app <path>`: macOS passes the path to the app.
`npm run tauri dev` isn't an app macOS knows, so it can't be tried there; a test build is
`npm run tauri build -- --debug --bundles app`.

## Open from Claude Code

A Claude Code plugin (`claude-code-plugin/`) adds two things:

- **A button** above the prompt when there are changes, e.g.
  `[ Open in ClueDiff: feat/repo-tabs · 12 files ]`. Press Ctrl+X, then Tab, then Enter:
  it runs `cluediff` ("Open from the terminal", needed first) on the worktree Claude last
  changed. The down arrow doesn't reach it, and in a terminal a click works only in
  Claude Code's fullscreen view (`/tui fullscreen`). In the Claude desktop app's Code
  tab, a click works, and so do Tab (after the app's own controls) and Enter.
- **A skill**, `open-in-cluediff` (`claude-code-plugin/skills/open-in-cluediff/SKILL.md`):
  asked to "open this in ClueDiff", Claude finds the worktree or file and runs `cluediff`.

**Where both are tried:** Claude Code in a terminal, and the Claude desktop app's Code tab
(15 Dec 2026: app 18.35363.2, Claude Code 2.1.347, plugin 0.2.0), where the same plugin
works unchanged: the button (the `AbovePrompt` render site) showed the branch and file
count, a click and Tab + Enter opened the right worktree, and the skill did too. VS Code
isn't tried yet.

**To install it from the app:** menu **ClueDiff → Use with Claude Code / Codex…**, then
**Install plugin** in the Claude Code section (after the command). The panel's **What it
installs** box shows the two parts above, the skill's text, the command that removes the
plugin and the commands it runs with the user's own Claude Code
(found as for Ask why), for their user (`src-tauri/src/plugin.rs`):

```sh
claude plugin marketplace add elibattistoni/cluediff#v<app version> --scope user
claude plugin install open-in-cluediff@cluediff --scope user
```

- **From the tag of the app's version**, not `main`: plugin and app match, and nothing
  merged to `main` reaches users before a release is tagged. So every release must push
  that tag ("Release" in [build.md](build.md)); without it the install fails, with Claude Code's message.
- Over HTTPS (`CLAUDE_CODE_PLUGIN_PREFER_HTTPS=1`), so a missing SSH key doesn't matter;
  in an empty folder, so no project's settings take part; with only `HOME`, `USER`,
  `LOGNAME`, the system's `PATH` and the variables below. So into Claude Code's default
  settings folder (`~/.claude`): an app opened from the Finder never sees
  `CLAUDE_CONFIG_DIR` anyway, and the panel tells those who use it to run the commands
  themselves.
- **No statistics about Claude Code** (CD-483): its commands, the lookup too, also get
  `DISABLE_TELEMETRY=1` and `DISABLE_ERROR_REPORTING=1`, as for Ask why, so an opt-out set
  only in the shell's startup file isn't lost. Tried on 27 Dec 2026 with Claude Code 2.1.358
  and codex-cli 0.180.0. Signed out, the install: without the variables each Claude Code
  command contacted `api.anthropic.com`, with them only `github.com`; Codex contacted only
  `github.com`. Signed in, the lookup alone: no connection, with either. Codex needs
  nothing: its source sets up no statistics for installing from a marketplace like ours.
- "Installed" means listed by `claude plugin list --json` at user scope and turned on; a
  turned-off one gets the command that turns it on, a project's own install doesn't count.
- **Each agent is asked on its own** (`plugin_status`), so one that hangs doesn't hold up
  the rest of the panel: its step says "Checking…", then that it didn't answer. A lookup
  may take 10 s, an install's command 120 s (it clones the repository). The panel asks
  again whenever the window gets the focus, but never runs two lookups of the same agent
  at once, even when it's closed and opened again (`oneAtATime` in `src/agentSetup.ts`).
- An app update doesn't update the plugin: see "Updating the plugins" below.
- The page selects the agent. Rust chooses the program, arguments and release tag.

To install it from this folder instead (then start a new session):

```sh
claude plugin marketplace add "$PWD"
claude plugin install open-in-cluediff@cluediff
```

Claude Code reads an added folder in place: after a `git pull` here, `/reload-plugins`
loads the new version.

- **One button per session, not one per worktree:** when a session works in two or three
  worktrees, the button shows only the one below, and moves when Claude edits a file in
  another. To open the others, ask Claude to "open <branch> in ClueDiff" (the skill), or
  run `cluediff <path>`.
- **Which worktree:** that of the last file Claude changed with its edit tools, or the
  last worktree a shell command made. A shell command doesn't say what it changed, so
  otherwise it only updates the number of files, unless there would be no button (next
  point). "Made" means: a worktree of the
  session's repository that wasn't there at the last check and whose folder the command
  names (e.g. `git worktree add -b feat/x ../app-x origin/main`); when two new ones match
  (the same folder name in two places), neither. So another session's new
  worktree doesn't take the button. The match is by folder name alone, so another
  session's new worktree with the name of one the command uses, made in the same
  seconds, would still take it. The followed worktree is kept with the
  conversation, so a resumed session still has it. Before the first edit or new
  worktree, or when that worktree is removed, it's the session's folder.
- **When there would be no button** (CD-490): after a shell command that isn't read-only,
  it follows a folder the command names with `cd <folder>` or `git -C <folder>`, in any
  repository, if that has changes: the last such folder, or else the session's own. So work
  done only through the shell in another repository, or in an existing worktree, shows too.
  A button that already shows changes never moves for this: the command may only pass
  through the folder. Relative paths, `~`, `$HOME`, quotes and escaped spaces are
  understood; a folder that needs the shell to know it (another variable, `$(…)`) is
  skipped, and so is a repository whose own git config sets filters or hooks (e.g.
  git-crypt; the user's own, such as Git LFS, are fine): there an edit still moves the
  button. The last five folders a command names are looked at. The plugin reads the
  command's text, not the shell's syntax, so a `cd <folder>` inside a quoted message counts
  too. Known limit: such a command run in another session's worktree (e.g. its tests)
  can show that one; ruling it out would need a git check before every command, so commands
  would wait.
- **When it hides:** when the followed worktree has no changes (see below), and no such
  command names a folder with some.
- **How many files:** those changed since the branch split off from `main` or `master`
  (local or `origin`'s), with uncommitted and new ones; on `main` itself, since the last
  commit. A submodule counts when its commit changed, not for changes inside it. The app
  also looks at the other branches, so for a branch made from another
  branch it can show fewer.
- It only reads, in the background, so Claude doesn't wait for it: git runs without
  optional locks, so it can't make Claude's own git commands fail.

To work on it: `claude --plugin-dir claude-code-plugin` tries it in one session,
`claude plugin test claude-code-plugin` runs its tests and `claude plugin validate .`
checks it (none of them run in CI, which has no Claude Code).

## Open from Codex

Open **ClueDiff → Use with Claude Code / Codex…** (or **Help → Use with Claude Code /
Codex…**) on macOS. The panel looks for both
command-line tools using the same checks as Ask why. It shows setup instructions
for missing tools. Only the plugin needs Codex CLI. The **Open with** box also
appears when the default Codex folder (`~/.codex`) exists without the CLI.
ClueDiff edits only the default profile, even if the ChatGPT app uses another
`CODEX_HOME`.

**Open a changed file in the ChatGPT app.** Choose **Turn on** in the Codex section's
**Open with → ClueDiff** box, then quit and reopen the ChatGPT app. In Review, right-click a changed file and choose
**Open with → ClueDiff**. This works across local projects. It uses the launcher
inside the app in Applications, so it works without the plugin or a command on
your shell's path. To undo, remove only the
`[desktop.custom_file_handlers.cluediff]` table from `~/.codex/config.toml` and
reopen the ChatGPT app. See [desktop setup details](codex-opening.md#open-with).

**Ask Codex to open a worktree or file.** Install the shared `cluediff` command
first ("Open from the terminal"). Read the skill and the two commands in the panel,
then choose **Install plugin** in the Codex section. This adds the skill to your default
`~/.codex` profile. The button above the prompt belongs to Claude Code only.

For a custom `CODEX_HOME`, run the commands in Terminal with that variable set.
Replace `v0.1.2` with your installed ClueDiff release tag.

```sh
codex plugin marketplace add https://github.com/elibattistoni/cluediff.git --ref v0.1.2
codex plugin add open-in-cluediff@cluediff
```

In a new Codex session, ask "open this in ClueDiff" or "show me the diff of
`path/to/file` in ClueDiff". The skill finds the worktree the session is working on
and passes the absolute worktree or file path to `cluediff`. Codex's sandbox blocks
opening apps, so it asks for permission to run that command outside it, when your approval
settings let it ask ([why](codex-opening.md#the-sandbox-blocks-the-launch-cd-481)). If they
don't, [run the command yourself](guide/codex.md#run-the-command-yourself-in-codex-cli).

**Update after a ClueDiff release:** see "Updating the plugins" below. With a custom
`CODEX_HOME`, check the source with `codex plugin marketplace list --json`. If `cluediff`
points to this repository, run `codex plugin marketplace remove cluediff`, then repeat the
two install commands above with the new release tag.

Both marketplaces use the same [skill file](../claude-code-plugin/skills/open-in-cluediff/SKILL.md).
The Codex catalog is `.agents/plugins/marketplace.json`, and the portable manifest
at `claude-code-plugin/plugin.json` exposes the skill to Codex. The button hooks
belong to Claude Code's plugin format. The marketplace fields are documented in the
[Codex plugin packaging guide](https://developers.openai.com/plugins/build/plugins).

**Test a local install.** Run these commands from the repository root in a temporary
Codex profile so your regular profile keeps its configured marketplace.

```sh
cluediff_codex_profile=$(mktemp -d)
CODEX_HOME="$cluediff_codex_profile" codex plugin marketplace add "$PWD"
CODEX_HOME="$cluediff_codex_profile" codex plugin add open-in-cluediff@cluediff
```

Start `CODEX_HOME="$cluediff_codex_profile" codex` to try the skill, and sign in
if prompted. After editing the skill, rerun the `plugin add` command above and
start a new test session. Delete the temporary profile directory when you're done.

**Run the command yourself.** In a local Codex CLI session, type this in the prompt and press Enter:

```text
!cluediff .
```

The leading `!` runs a shell command directly, without asking the model, outside
Codex's agent sandbox. It opens the session's current folder. If Codex has been editing
another worktree, pass that worktree's path explicitly; a `cd` in an earlier tool call
doesn't change the session's folder:

```text
!cluediff "/absolute/path/to/worktree"
```

Use `!pwd` to check which folder `.` means. It doesn't automatically follow the
last worktree or file Codex edited. A real CLI check confirmed that a session started
in the original repository still opens that repository after a command targets another
worktree.

There is no equivalent of the Claude Code plugin button in Codex CLI 0.177.3 (checked
12 Dec 2026): Codex doesn't expose a plugin API for a button above the prompt. Its
experimental custom status line can show text and web links, but cannot run `cluediff`
on a click. This is a limit of Codex's current extension API.

**Codex in the ChatGPT app (macOS).** Add an **Open in ClueDiff** action
for each project where you want it:

1. Open a [Codex Worktree chat](https://learn.chatgpt.com/docs/environments/git-worktrees)
   attached to the worktree you want to review.
2. In the chat header, open the sliders menu, then **Detached worktree → Environment
   → Add action**. Name it **Open in ClueDiff** and use `cluediff "$PWD"` as its command.
   If you prefer to set it up in a file, see the [example configuration](codex-opening.md#desktop-action).
3. Run **Open in ClueDiff** from the **Environment** submenu.

The action opens the chat’s working directory. A Local chat opens its project checkout.
If you created another worktree with `git worktree add` or ran commands in one, make
sure the chat itself is attached to that worktree. On macOS, press **⌘⇧C** with the
chat focused to copy its working directory and check which folder it will open.

Check the **Environment** menu in each project before using the shortcut.
The same keys can run a different command in another project.
If **Open in ClueDiff** is the only action, assign an unused shortcut to
**Environment action 1** in **Settings → Keyboard shortcuts → Coding**.
The documented default, **⌘⇧D**, can conflict with another shortcut.
If several actions are listed, choose **Open in ClueDiff** from the menu.

If you’ve added **Open in ClueDiff** to this project and it still doesn’t appear
in **Environment**, or the shortcut does nothing, try updating the ChatGPT app.
See [OpenAI’s action guide](https://learn.chatgpt.com/docs/environments/local-environment#actions)
and the [verification notes](codex-opening.md#desktop-action).

## Updating the plugins

Neither agent updates a plugin installed from a release tag on its own (CD-408). What each
part needs after an app update:

| Part | Update |
| --- | --- |
| `cluediff` command | None: a link into the app |
| Claude Code plugin, Codex plugin (and the skill in both) | **Update plugin** in the panel |
| **Open with → ClueDiff** | None: it points into the app |
| **Open in ClueDiff** project action | None: `cluediff "$PWD"` runs the command. So that text must keep working in every later release |

- **When an update is due:** the agent lists the plugin at an older version than
  `claude-code-plugin/.claude-plugin/plugin.json` has in this app. Versions, not tags:
  `v0.1.1` and `v0.1.2` ship the same plugin, 0.2.2. A version not written `1.2.3` gets no update.
- **Only ClueDiff's own source:** `plugin marketplace list --json` must name this repository on
  GitHub. Any other source (e.g. this folder) counts as installed and is never removed; with one,
  installing stops with a message.
- **What the button runs:** `git ls-remote` for the new tag, `plugin marketplace remove cluediff`
  (with `--scope user` for Claude Code), then the two install commands. Tried on 29 Dec 2026 with
  Claude Code 2.1.358 and codex-cli 0.180.0: with an older tag configured, both refuse to add
  another, and `claude plugin update` or `codex plugin marketplace upgrade` stay on the old tag.
- **Why the tag is checked first:** `claude plugin marketplace remove` also uninstalls the plugin,
  so an update started offline would lose it. If the removal or a later step fails, the message
  says so, and the panel's button installs from the start.
- **A plugin also installed for one project** (`--scope project`) is uninstalled with the source and
  not installed again there. The updated one is the user's, so it works in that project too.
- **Install plugin does the same** with an older source left behind, e.g. when the plugin was
  removed with the panel's command, which keeps the source.
- **If the download fails after the removal,** ClueDiff doesn't put the old release back: that would
  be the same download again. The button tries again.
- **At start** (`src/pluginUpdates.ts`): when the app ships another plugin version than the one the
  user last heard about for an agent, it asks that agent in the background, and says under the tabs
  which plugins have an update. One that doesn't answer is asked again at the next start. The lookup was seen to make no connection (see "No statistics about
  Claude Code"); the list of sources, asked only when a plugin is older, wasn't checked for that.

To check the built app's Content Security Policy without bundling, run
`npm run tauri build -- --debug --no-bundle` and start
`src-tauri/target/debug/cluediff`: unlike `tauri dev`, it uses the production `csp`.

**New app icon not showing in `tauri dev`?** Tauri builds the icon into the binary, and
Cargo doesn't rebuild when only the files in `src-tauri/icons/` change (e.g. after a pull
or rebase). Run `touch src-tauri/src/lib.rs` and start `npm run tauri dev` again.
