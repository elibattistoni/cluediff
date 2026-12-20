# ClueDiff

Read-only desktop app to review what coding agents change in git repos, and ask them why.

ClueDiff never writes to a repository: no edit, stage, commit, checkout or merge, and not
even the index. Files come from git objects (`git cat-file`) or from the worktree on disk.

Nothing leaves the computer, with two exceptions the user starts. **Ask why** sends the
user's question and the selected lines of a diff, with that file's path (and its
old path, if it was renamed) and diff, the file (or, if it's large, the part around them)
and, when B is a commit, its commit message (for a whole pull request, its title and
description instead), to the user's own Claude Code (and so to Anthropic) or Codex (and so
to OpenAI), whichever the user chose in the card. ClueDiff asks Claude Code for Sonnet with no tools, and Codex with its tools turned off,
inside a macOS sandbox that keeps it away from the user's files, and stopped at any tool call.
Ask why is a preview in 1.0 (see "Ask why" under "Architecture").
**Pull requests** asks GitHub for a repository's pull requests, through the user's own GitHub
CLI, when the user opens or refreshes that tab, and downloads the commits of the one opened
into a private folder. For that download GitHub hears which commits of the repository's remotes
are already there, never a file or an unpublished commit (see "GitHub through the user's own
`gh`" under "Architecture").

Status: early development (R0.1). macOS only, run from source or as a local, unsigned
build (see "Build the macOS app"); the signed and notarized build is made on GitHub Actions
(see "Signed build"). Linux is next; Windows is paused (see "Platforms").

Licence: [GPL-3.0-or-later](LICENSE), open source (see "Licence").

How to use ClueDiff, for its users: the [user guide](docs/guide/), one file per
section. This README is for developers: setup, architecture and edge cases.

## Setup (macOS)

Requirements:

- Xcode or the Xcode Command Line Tools.
- Node.js 24 LTS (recommended), 22.12+ or 26+, with npm. Node 23 and 25 are not
  supported by the locked Vitest.
- Rust (stable), with Homebrew. Homebrew's rustup is keg-only, so put it on your `PATH`
  before using it:

  ```sh
  brew install rustup
  echo 'export PATH="'"$(brew --prefix rustup)"'/bin:$PATH"' >> ~/.zshrc
  source ~/.zshrc
  rustup default stable
  cargo --version
  ```

- `git` 2.45 or newer (`git --version`): ClueDiff needs its `--no-lazy-fetch` switch
  and passes over older versions, with a clear error when none is left. Recent macOS
  (Xcode Command Line Tools) has a new enough git; some Linux distributions ship an older
  one (e.g. Ubuntu 24.04 has 2.43) and need a newer git first. The built app, started
  from Finder, may use another git than your terminal: see "Which git the app uses".

Then:

```sh
npm ci
```

npm may warn that it blocked an install script for `fsevents`, an optional macOS-only dev
dependency of Vite. The lockfile marks it with `hasInstallScript`, but the package ships
a prebuilt binary and has no explicit install hook, so nothing is missing.

## Setup (Linux)

For development only: there is no Linux release yet (see "Platforms"). Tried on Ubuntu
26.04.1 LTS (GNOME on Wayland) with git 2.53.0, Node 26.13.1 and Rust 1.100.1.

- The system packages Tauri builds with:

  ```sh
  sudo apt install build-essential curl file libwebkit2gtk-4.1-dev libxdo-dev libssl-dev \
    libayatana-appindicator3-dev librsvg2-dev
  ```

- Rust (stable), with [rustup](https://rustup.rs).
- Node.js and `git`: the same versions as on macOS. Ubuntu 26.04 has a new enough git;
  on Ubuntu 24.04 (git 2.43) install a newer one first, e.g. from git's own PPA
  (`ppa:git-core/ppa`).

Then `npm ci`, and the commands under "Run" and "Test". Ubuntu's default umask (002) makes
new folders writable by the user's own group, and ClueDiff starts a program from such a
folder only when it can tell that nobody else is in that group (see "Known limits"). A
test that makes a folder or file for a program sets its mode itself, so that it passes with
any umask: CI's runners use 022 and don't show it.

## Run

| Command | What it does |
| --- | --- |
| `npm run tauri dev` | Desktop app with hot reload, real git. |
| `npm run dev:demo` | UI only, in the browser at http://localhost:1420, with fake data (demo backend), the same as the online demo at cluediff.com/demo/ (see docs/site.md): main against the agent worktree shows every change kind (added, modified, deleted, renamed, copied, type changed); copied only in the demo, since the desktop app lists an exact copy as added. `main` has 5,000 generated older commits, with topic branches merged back, to try the History tab's scrolling and git graph. |
| `npm run tauri build` | Builds the macOS app and disk image (see "Build the macOS app"). |
| `npm run pages:build` | Builds what GitHub Pages publishes: the product page and the online demo, in `site/dist/` (see docs/site.md). |

In the app: **Open repository…** on the start screen, or the **+** after the last tab,
picks a folder (any worktree of the repository) and
opens it in a **tab** of its own, in a row above the comparison bar; opening a folder that
is already open shows its tab. Each tab keeps its own A and B, open file, folders,
History and scroll; Wrap lines and the panels' sizes are the same in every tab. Switch
with a click, the arrow keys on the tab row, Ctrl+Tab and Ctrl+Shift+Tab, ⌘1 to ⌘8 (Ctrl
on Windows and Linux; ⌘9 is the last tab) or ⌘⇧] and ⌘⇧[; close with the tab's ×,
Delete on the focused tab or ⌘W (Ctrl+W), which closes the window once no tab is left
(⌘⇧W closes it at once). ⌘R (Ctrl+R) refreshes the tab shown, like **Refresh**. In the
online demo the browser keeps ⌘W and ⌘R. The app reopens the tabs at the
next start, with the one shown last. A tab not shown isn't watched: it refreshes when
shown again. A
defaults to the `main` branch (else `master`) and B to the worktree you opened, with its
uncommitted and untracked files; both dropdowns also list the other worktrees and the
local and remote branches. In a worktree **without commits yet**, A is nothing, so every
file shows as added; it stays so after the first commit, until you pick another A or open
the folder in a new tab. Pick a file in the **Files** tree on the left to see A and B
side by side: changed files grouped by folder (a folder holding only one folder shares its
row, e.g. `src-tauri/src`), each folder with its file count. Click a folder, or use
Left/Right, to close and open it; Up/Down move through the rows and open each file. Drag
the panel's right edge to widen it (200 px to half the window; remembered); double-click
it or press Enter on it for the default 272 px.
Use **File → Review a worktree…** (⌘⇧O) or **B → Worktrees → Review a worktree…**
to set both sides. Click a folder or use Up, Down and Enter. Even with one
worktree you can check the preview and press Enter or cancel with Esc.
As with the terminal command,
A starts at the split or last sync when available and B is the folder on disk.
Choosing a folder under **Worktrees (change B only)** preserves A in the current tab.

**Refresh** reloads the branches, the file list and the open diff; they stay on screen
while it runs (the Refresh icon turns). An unchanged diff keeps its place; a changed one
shows the same lines at the top again, found by their content, though folded unchanged
lines fold up again. The app also **refreshes on its own** while agents work: about 1.5 s
after the compared worktrees (or the branches) stop changing, and at least every 10 s
while they keep changing. The lists update; the open file stays as it is, with a note
when it changed ("This file changed since it was shown") or left the changed files, and
**Reload** shows the new state. If the folders can't be watched, a note under the
toolbar says why and the app refreshes every 10 s instead. **Wrap lines** wraps
long lines instead of scrolling each side sideways; the app remembers the choice. Drag
the line between A and B to give one side more room (or focus it with Tab and use the
arrow keys); double-click it or press Enter to put it back. Every file opens at 50/50;
an added or deleted file opens with the empty side narrow and hatched ("no file" in its
header) and the most room for the side that has it.

### Open from the terminal

`cluediff [path]` (macOS) opens the worktree that holds `path` (default: the current
folder) in the installed app, starting it if needed: in the tab of that worktree's folder,
or a new one. When `path` is a file, its diff is selected; a file without changes is said
to have none. From outside, A is **where the branch split off** (as History finds it), not
`main`: the local `main` is often behind the one the worktree was created from, and what
others merged in between would look like the worktree's changes. With nothing committed on
the branch, A is its last commit, so only uncommitted changes show; without any commit, A
is nothing. A and B chosen by
hand in that tab are replaced. A stays that commit until the worktree is opened again,
also if the branch is rebased meanwhile.

It needs `ClueDiff.app` in an Applications folder ("Build the macOS app"; `CLUEDIFF_APP`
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

### Open from Claude Code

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
  that tag ("Release"); without it the install fails, with Claude Code's message.
- Over HTTPS (`CLAUDE_CODE_PLUGIN_PREFER_HTTPS=1`), so a missing SSH key doesn't matter;
  in an empty folder, so no project's settings take part; with only `HOME`, `USER`,
  `LOGNAME` and the system's `PATH`. So into Claude Code's default settings folder
  (`~/.claude`): an app opened from the Finder never sees `CLAUDE_CONFIG_DIR` anyway, and
  the panel tells those who use it to run the commands themselves.
- "Installed" means listed by `claude plugin list --json` at user scope and turned on; a
  turned-off one gets the command that turns it on, a project's own install doesn't count.
- **Each agent is asked on its own** (`plugin_status`), so one that hangs doesn't hold up
  the rest of the panel: its step says "Checking…", then that it didn't answer. A lookup
  may take 10 s, an install's command 120 s (it clones the repository). The panel asks
  again whenever the window gets the focus, but never runs two lookups of the same agent
  at once, even when it's closed and opened again (`oneAtATime` in `src/agentSetup.ts`).
- Claude Code doesn't update a third-party plugin on its own: an app update doesn't
  update the plugin. Not handled yet.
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
  otherwise it only updates the number of files. "Made" means: a worktree of the
  session's repository that wasn't there at the last check and whose folder the command
  names (e.g. `git worktree add -b feat/x ../app-x origin/main`); when two new ones match
  (the same folder name in two places), neither. So another session's new
  worktree doesn't take the button, and neither does an existing worktree changed only
  through the shell (an edit there does). The match is by folder name alone, so another
  session's new worktree with the name of one the command uses, made in the same
  seconds, would still take it. The followed worktree is kept with the
  conversation, so a resumed session still has it. Before the first edit or new
  worktree, or when that worktree is removed, it's the session's folder.
- **When it hides:** when the followed worktree has no changes (see below), even if
  another worktree of the session has some: it doesn't switch to that one by itself.
- **How many files:** those changed since the branch split off from `main` or `master`
  (local or `origin`'s), with uncommitted and new ones; on `main` itself, since the last
  commit. The app also looks at the other branches, so for a branch made from another
  branch it can show fewer.
- It only reads, in the background, so Claude doesn't wait for it: git runs without
  optional locks, so it can't make Claude's own git commands fail.

To work on it: `claude --plugin-dir claude-code-plugin` tries it in one session,
`claude plugin test claude-code-plugin` runs its tests and `claude plugin validate .`
checks it (none of them run in CI, which has no Claude Code).

### Open from Codex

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
reopen the ChatGPT app. See [desktop setup details](docs/codex-opening.md#open-with).

**Ask Codex to open a worktree or file.** Install the shared `cluediff` command
first ("Open from the terminal"). Read the skill and the two commands in the panel,
then choose **Install plugin** in the Codex section. This adds the skill to your default
`~/.codex` profile. The button above the prompt belongs to Claude Code only.

For a custom `CODEX_HOME`, run the commands in Terminal with that variable set.
Replace `v1.0.0` with your installed ClueDiff release tag.

```sh
codex plugin marketplace add https://github.com/elibattistoni/cluediff.git --ref v1.0.0
codex plugin add open-in-cluediff@cluediff
```

In a new Codex session, ask "open this in ClueDiff" or "show me the diff of
`path/to/file` in ClueDiff". The skill finds the worktree the session is working on
and passes the absolute worktree or file path to `cluediff`. Codex may ask for
permission to launch the app outside its sandbox.

**Update after a ClueDiff release.** The panel leaves existing marketplaces alone.
Check the source with `codex plugin marketplace list --json`. If `cluediff` points
to this repository and you want to switch tags, run `codex plugin marketplace remove cluediff`,
then repeat the two install commands above with the new release tag. Open a new
Codex session to use the updated skill.

Both marketplaces use the same [skill file](claude-code-plugin/skills/open-in-cluediff/SKILL.md).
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
   If you prefer to set it up in a file, see the [example configuration](docs/codex-opening.md#desktop-action).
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
and the [verification notes](docs/codex-opening.md#desktop-action).

To check the built app's Content Security Policy without bundling, run
`npm run tauri build -- --debug --no-bundle` and start
`src-tauri/target/debug/cluediff`: unlike `tauri dev`, it uses the production `csp`.

**New app icon not showing in `tauri dev`?** Tauri builds the icon into the binary, and
Cargo doesn't rebuild when only the files in `src-tauri/icons/` change (e.g. after a pull
or rebase). Run `touch src-tauri/src/lib.rs` and start `npm run tauri dev` again.

## Build the macOS app

```sh
npm run tauri build
```

It writes two files under `src-tauri/target/release/bundle/` (about 1.5 minutes on an
Apple Silicon Mac):

- `macos/ClueDiff.app` (about 4.3 MB): the app; drag it to Applications.
- `dmg/ClueDiff_<version>_aarch64.dmg` (about 2.1 MB): a disk image with the app
  (`aarch64` = Apple Silicon). `npm run tauri build -- --bundles app` builds only the app.

A local build is **not signed with a Developer ID and not notarized**, even on a Mac whose
keychain has the certificate: only the build of "Signed build" is. It only carries the ad
hoc signature the linker adds. A build made on your own Mac opens normally. A copy
downloaded or sent from another Mac is blocked the first time, and since macOS 15
right-click → **Open** no longer gets past that: try to open the app once, then go to
System Settings → Privacy & Security and click **Open Anyway** (only for a copy you trust).
To give the app to someone else, use the signed build.

**No home folder path in the app.** Rust writes the path of each source file into the
program, for its error messages, and the packages' sources are in your home folder: the app
would show your account name to whoever downloads it. So `npm run tauri` goes through
`scripts/tauri.mjs`, which for `build` has the compiler write `/build` in place of your home
folder (`--remap-path-prefix`). The path is read when you build and is never in the repository.
Running `npx tauri build` or `cargo build` yourself skips this: don't share such a build.
Compiler flags in `RUSTFLAGS` are kept, but those in a Cargo configuration file
(`.cargo/config.toml`) are ignored in these builds: cargo reads flags from one place only.
Cargo's own setting for it, `trim-paths`, isn't stable yet (Cargo 1.100).

**The app's own licence.** `LICENSE` is copied into the app as `LICENSE.txt`, next to the notices
below: whoever gets a copy of a GPL program must get the licence with it.

**Licence notices.** The app ships `THIRD-PARTY-NOTICES.txt` (inside `ClueDiff.app` at
`Contents/Resources/resources/`), because MIT, ISC and OFL ask for their notice to go
with every copy. The file is generated and committed at
`src-tauri/resources/THIRD-PARTY-NOTICES.txt` (about 480 KB). It holds:

- the icons' licences (`src/ui/icons-LICENSE.txt`: Lucide ISC, Feather MIT, Octicons MIT);
- the Geist fonts' SIL OFL (`src/assets/fonts/OFL.txt`);
- the licence files of the npm packages in the production bundle: a Vite build with
  source maps lists every module it bundled (20 packages; dev tools such as Vitest don't
  ship), plus the MIT notices of Vite, Rolldown and esbuild (Rolldown's runtime), whose helpers the build writes into
  the bundle;
- `scripts/extra-notices.txt`, written by hand: notices that no package carries (the
  SHA-1 collision detection MIT licence behind `sha1-checked`, the Unicode data licence
  behind `@marijn/find-cluster-break`, where to get the MPL 2.0 crates' source). Add an
  entry when a dependency embeds code or data under a licence of its own;
- the Rust crates (about 300), from `cargo about`, configured in `src-tauri/about.toml`
  and `src-tauri/about.hbs`. ClueDiff itself is left out (`publish = false`).

To regenerate it after changing dependencies (needs `npm ci` and
`cargo install cargo-about --locked --version 0.9.3 --features cli`):

```sh
npm run notices
```

`npm run notices:check` fails if the committed file is out of date. CI runs it on Linux
for every pull request, with cargo-about 0.9.3 (the script refuses another version). The
script also fails on an npm package without a licence or a licence file, and `cargo about`
fails (`--fail --locked`) on a Rust licence that `about.toml` doesn't list in `accepted`:
add it only after reading the licence. The file is always checked out with LF line endings
(`.gitattributes`). There is no entry in the app to open the file yet.

**Which git the app uses.** The start screen shows it, with its version, small in the
bottom-right corner. ClueDiff takes
the first git that is 2.45 or newer and that nobody else on the Mac could replace, from
the folders of the `PATH` it was started with, then `/opt/homebrew/bin`,
`/usr/local/bin` and `/opt/local/bin` (Homebrew and MacPorts). Started from Finder or
the Dock, an app gets the system's `PATH` (`/usr/bin:/bin:/usr/sbin:/sbin`), not the one
your shell sets up in `~/.zshrc`: so it uses `/usr/bin/git` (from the Xcode Command Line
Tools) when that is new enough, else a Homebrew git. Started from Terminal it uses the
git your shell uses. **Change git…** picks another one: on the start screen, and under
"Couldn't read the repository" (the repository is then read again). It must pass the same
checks; in the file picker, ⌘⇧G opens a folder such as `/opt/homebrew/bin`. The picker
may hand back the file a link leads to, such as Homebrew's versioned
`/opt/homebrew/Cellar/git/<version>/bin/git` for `/opt/homebrew/bin/git`. Only the git
picked is run; then, for a file in Homebrew's layout (`<prefix>/Cellar/git/…`), the link
`<prefix>/bin/git` is saved instead if it is a place ClueDiff searches and still leads to
that file, so the choice survives `brew upgrade`. A link picked, or any other file, is kept
as it is. **Use automatic** goes back. The choice is saved in `settings.json` in
`~/Library/Application Support/dev.cluediff.desktop` (a folder ClueDiff creates is
private to the user), written through a new file with a random name and then renamed. The
start screen checks git again each time it shows it, so its version is the one installed
now. One search for git takes at most 10 s, each `git --version` at most 3 s of it, so a
git that hangs leaves time for the next one; it ends sooner when the request or git call
it is part of has less time left. On Windows the app still runs the
`git` its `PATH` names: there is no **Change git…**, and a saved choice is ignored.

### Tested build (R0.1)

Built and checked by hand on 2 Dec 2026, on macOS 27.2.1 (Apple Silicon, arm64) with
git 2.54.0, from commit `62030f7` plus this build's changes:

- Comparisons of a branch with a worktree, a worktree with a branch and two branches:
  the expected changed and untracked files, and the expected side-by-side diffs.
- Keyboard only (macOS "Keyboard navigation" on): every control and every file of the
  list is reached with Tab and works with Space, Enter and the arrow keys.
- No writes: the size, modification time and content hash of every file of the test
  repository and its worktree were the same before and after.
- Quitting (after the previews had loaded) deletes the snapshot folders of the kept
  comparisons.

### Update the installed app

```sh
scripts/update-app
```

Run it in the clone that is on `main`: it pulls, builds the app while the installed one
stays open, then closes ClueDiff, moves the old app to the Trash, installs the new one
and reopens ClueDiff if it was open. A failed build or copy leaves the old app in place.
It does nothing when the app hasn't changed: the commit an app was built from is in its
`Contents/Resources/commit.txt`. When a package changed it stops before building:
check the new packages, then run `scripts/update-app --packages-checked`.

### Signed build

The build people download is signed with a Developer ID and notarized by Apple, so a
downloaded copy opens with only macOS's "downloaded from the internet" question, without
**Open Anyway**. It is made by `.github/workflows/release.yml` on GitHub's macOS runner
(Apple Silicon), never on a developer's Mac. Two ways to start it:

- **Push a tag `v<version>`** (see "Release"): it builds, then puts the disk image and its
  SHA-256 file in a **draft** GitHub Release for that tag. The draft is published by hand,
  after the release checks and only once the run (and any rerun) has finished: a run that
  finds its tag's release already published fails without changing it.
- **By hand** (Actions → Release → Run workflow, or `gh workflow run release.yml --ref
  <branch>`): the same build, kept only as the run's artifact (30 days), to try a change.

What it does, in order:

1. Checks that `tauri.conf.json` and `package.json` have the same version and, for a tag,
   that the tag is `v` + that version.
2. Compiles the app (`npm run tauri build -- --no-bundle`, through `scripts/tauri.mjs`)
   **before** any secret is in the job, so the packages' install and build scripts run
   without the certificate or the key. They run on the same machine, though, so they could
   still change files the later steps use: the same trust as any local build from the lock
   files. No caches: a release is built from scratch.
3. Loads the certificate into a keychain of this run, with a random password, and writes
   the notarization key to a private file. Both are deleted at the end, even after a failure.
4. `npm run tauri bundle -- --bundles app,dmg`: Tauri signs the app with the hardened
   runtime, has Apple notarize it and staples the ticket to it, then makes the disk image.
5. Signs the disk image too, has it notarized and staples it, so it opens without a warning
   even offline.
6. Checks what a Mac checks when it opens a downloaded copy, on the app and on the copy
   inside the disk image: the signature (`codesign --verify --strict`), the team, the secure
   timestamp, the hardened runtime, Gatekeeper's answer (`spctl`, "Notarized Developer
   ID") and the stapled ticket. It also fails if the runner's home folder path is in the app.

**Secrets**, in the repository's GitHub Actions secrets, never in the repository:
`APPLE_CERTIFICATE` (the Developer ID Application certificate and its private key, a
`.p12` in base64), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY` (the
certificate's name, "Developer ID Application: <name> (<team ID>)"), `APPLE_TEAM_ID`, and the
App Store Connect API key for notarization: `APPLE_API_ISSUER` (issuer ID), `APPLE_API_KEY`
(key ID) and `APPLE_API_KEY_P8` (the `.p8` file's text). Only this workflow uses them, and
it never runs for pull requests. The job that writes the GitHub Release gets none of them.

**When the certificate expires** (the current one is valid until 18 January 2028): make a new Developer ID Application certificate in the Apple
Developer account, export it with its key as `.p12`, and replace `APPLE_CERTIFICATE`,
`APPLE_CERTIFICATE_PASSWORD` and, if the name changed, `APPLE_SIGNING_IDENTITY`. Apps signed
before the expiry keep opening: the secure timestamp shows they were signed in time.

**Entitlements:** none. The hardened runtime is on (Tauri's default), and ClueDiff needs
no exception from it: it runs git, `gh`, the agents and `sandbox-exec` as separate
programs, loads no other library and sends no Apple Events.

### Release

The full list is the release task in Notion (T290). One step is specific to ClueDiff:
**every release pushes the tag `v<version>`** (the `version` in
`src-tauri/tauri.conf.json`, e.g. `v1.0.0`) **before the build is published**. The app's
"Use with Claude Code / Codex" panel installs both plugins from that tag of the
public repository (see `src-tauri/src/plugin.rs`). Both installs require the tag to exist.

1. Bump `version` in `src-tauri/tauri.conf.json` and `package.json`. The plugin has
   one version of its own, shared by its two manifests:
   `claude-code-plugin/.claude-plugin/plugin.json` (Claude Code) and
   `claude-code-plugin/plugin.json` (Codex). When anything in `claude-code-plugin/`
   changes, bump it in both to the same number: Claude Code and Codex give users a new
   copy only when that version changes. `npm test` fails while the two differ
   (`scripts/plugin-version.test.ts`).
2. Tag the commit the release is built from: `git tag v<version>`, then
   `git push origin v<version>`.
3. The tag starts the signed build ("Signed build"), which also checks that no home folder
   path is in the app. When its run is green, download the disk image from the draft
   release in a browser (so macOS marks it as downloaded), on a Mac other than the one that
   pushed the tag if possible, or in another user account. Drag the app to Applications
   and open it: macOS only asks whether to open an app downloaded from the internet, with
   no **Open Anyway**. `spctl -a -vv /Applications/ClueDiff.app` says
   `source=Notarized Developer ID`.
4. Check both installs from the tag using that app's setup panel. With a clean
   Codex profile, ask Codex to open the task worktree and a changed file's diff.
   Turn on Open with, reopen the ChatGPT app and verify the icon and the selected file's
   diff in two local projects ([checklist](docs/codex-opening.md#open-with)). Once an earlier
   tag includes the Codex plugin, also check the update from that tag to the new one.

Never move or delete a pushed tag: users who installed from it must keep getting the
same code.

### Unfinished features

A feature too big for one pull request is merged in parts, behind one switch (T291): **on**
in development (`npm run tauri dev`, `npm run dev:demo`) and in the tests, **off** in a
release build (`npm run tauri build`, `scripts/update-app`) and always in the online demo.
`CLUEDIFF_UNFINISHED=1` or `=0` before a command sets it for that build, e.g.
`CLUEDIFF_UNFINISHED=1 npm run tauri build` to try a feature in a built app. The page and
the Rust side each read it. Set it yourself for the two commands where their defaults
differ: `npm run tauri dev -- --release` (the page has the feature, its calls fail) and
`npm run tauri build -- --debug` (only the Rust side has it).

Off means it can't be opened or called, not only hidden: the page has no screen for it
(`UNFINISHED` in `src/unfinished.ts`, set by `vite.config.ts`), the Rust code isn't compiled
(`#[cfg(unfinished)]`, set by `src-tauri/build.rs`), and its commands are neither registered
nor granted to the window (they go in a capability file of their own,
`src-tauri/capabilities/unfinished.json`, which is left out). What stays
does nothing: the commands' names, in the page's adapter and in the list of permissions
Tauri generates, the feature's styles, a small script file nothing loads (`MarkdownText`) and
the demo's made-up data. CI checks the commands granted
with the switch off, and that a release build has it off by default. A new feature also adds
a check that the release page has none of its texts (as `ci.yml` had for the PR tab until
Dec 2026). A finished feature drops its `UNFINISHED` and `cfg`, and its
permissions move to `capabilities/default.json`.

Behind the switch now: nothing. The PR tab (T320) was, until it was finished.

## Test

| Command | What it runs |
| --- | --- |
| `npm test` | Frontend tests (Vitest). |
| `npm run test:rust` | Rust tests (`cargo test`). They need `git` installed; they build sample repos in the system temp folder (those that test hard links in ClueDiff's private folder, on its disk), and ClueDiff's private folder in the user's cache folder (see "Temporary folders"). |
| `npm run build` | Type check and frontend build. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture asks_the_real_agent` | One real "ask why", by hand: the Claude Code installed and signed in on this computer answers about a made-up change (which goes to Anthropic). Not part of `npm run test:rust` or CI. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture asks_the_real_codex` | The same with the Codex installed and signed in (the sample goes to OpenAI). Its commit message also asks for a command: the ask must answer, not stop or obey. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture asks_github` | Lists this repository's open and closed pull requests on GitHub, by hand, with the GitHub CLI installed and signed in on this computer. `CLUEDIFF_PULLS_OF=<folder>` before it: those of the repository in that folder. |
| `CLUEDIFF_PULLS_OF=<folder> CLUEDIFF_PULL=<number> cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture opens_a_pull_request_from_github` | Opens one of those pull requests, by hand: downloads its commits and lists the files it changes. `signs_in_through_gh` (`src/pulls.rs`) does it for a private repository. |
| `cargo audit --file src-tauri/Cargo.lock` | Rust advisory scan (`brew install cargo-audit`). |
| `npm audit` | npm advisory scan. |

For the optional browser check, run `node scripts/check-worktree-picker.mjs`
from this folder with Playwright and its Chromium already available. If Playwright
is installed separately, set `NODE_PATH` to the directory containing the
`playwright` package. This starts and stops a local demo server. It checks
toolbar label widths and tooltips, slow loading, a single worktree, row
highlights and keyboard focus. It also checks outside opens while choosing a
folder and while the choice is saving.
It uses only sample data. The check is separate from `npm test`.

CI (`.github/workflows/ci.yml`) runs the frontend tests, the type check and build, and the
Rust tests (not the advisory scans), then checks that a build with the unfinished features
off grants none of their commands (see "Unfinished features"), on macOS and Linux with each runner's own
git, plus once on Ubuntu 24.04 with git 2.45.4, the latest patch of 2.45, the oldest
series ClueDiff supports, built from kernel.org's source (checked by sha256, then cached). When
`MIN_GIT_VERSION` in `src-tauri/src/git/runner.rs` changes, change that run's version and
sha256 with it (from kernel.org's `sha256sums.asc`); CI fails until they match. When
GitHub retires the `ubuntu-24.04` image, move that run to a newer fixed Ubuntu version and
update this paragraph.

To run the Rust tests with git 2.45.4 on a Mac, build it from the same tarball (check its
sha256 against the one in `ci.yml`) with
`make prefix=<folder> NO_TCLTK=1 NO_GETTEXT=1 NO_CURL=1 NO_EXPAT=1 NO_PERL=1 NO_PYTHON=1 install`,
then put `<folder>/bin` first on the `PATH`: ClueDiff takes the `PATH`'s git before
Homebrew's (`git/which.rs`), and CI's run with git 2.45.4 relies on that too.

The tests that check that git never opens a file the repository names put a FIFO there
(`Tripwire` in `src-tauri/src/git/tests.rs`): a helper thread records whether at least one
read-open was seen (every blocking open, as git's; a non-blocking open and close between
its 1 ms tries can go unseen). First
plain git must open it (`opened()`), then `rearm()` puts a new FIFO in its place, so only
ClueDiff's opens count; `untouched()` stops the helper and only then reads the record, so
no fixed wait decides. An earlier version trusted a fixed 300 ms wait for late records,
and a test failed once in CI; a plausible cause is one open recorded twice, the second time
after the wait. The reftable test also checks which git commands ran (`GIT_CALLS` in
`src-tauri/src/git/runner.rs`, tests only), which doesn't depend on timing at all.

A test that runs a script it wrote (a fake `git`, `claude`, `codex` or `open`) writes it with
`write_script` (`src-tauri/src/testing.rs`), never with `fs::write` and `set_permissions`.
On Linux, starting a program fails with "Text file busy" (ETXTBSY) while any process holds
it open for writing, and a process another test thread starts at that moment gets a copy of
the test's handle (rust-lang/rust#114554). This failed CI at random (CD-374). `write_script`
has a `sh` of its own write the file, so the test process never holds it open; Pants's
"sandboxer" does the same. A retry or a lock would have to wrap every place the app starts
a program, in app code.

### Speed on a large repository

`large_repo_cost` (in `src-tauri/src/git/tests.rs`, ignored by default) times each step
of a comparison (`step` marks in `git.rs`, recorded in tests only) and the drop that
quitting does for each kept comparison, a second later. Run it on any worktree:

```sh
cd src-tauri
CLUEDIFF_BENCH_REPO=<worktree> cargo test --release --lib -- --ignored --nocapture large_repo_cost
```

The numbers below are from `rust-lang/rust` (`git clone --depth 100`, 65,159 files,
4,905 folders, about 400 MB of files) with one changed and one untracked file, on an
Apple M3 (8 cores) with the files in the file cache, git 2.54, two alternating runs of
each version (5 Dec 2026). The 60 s request limit is far off.

| | Before (T060) | After |
| --- | --- | --- |
| HEAD vs worktree (a Refresh) | 5.5 to 5.6 s | 2.5 to 2.8 s |
| First comparison of a run | 5.7 to 8.5 s | 2.6 to 4.4 s |
| A worktree vs itself | 10.7 s | 2.3 to 2.9 s |
| Dropping a comparison (at quit, each) | 610 to 650 ms | 8 to 29 ms |
| HEAD~50 vs HEAD (no worktree side) | 0.37 s | 0.40 to 0.42 s |

What changed: the snapshot's trees are written as one pack, not one file each (2.1 to
2.7 s → 0.16 s, see "The file list never reads the repository's object store"); the
ignore rules' copy is deleted in the background after the walk; a worktree compared
with itself is snapshotted once; files are hashed on up to 8 threads (1.9 s → 0.65 s).
A Refresh now spends about 0.73 s walking for untracked files, 0.65 s hashing, 0.36 s
finding the tracked files on disk, 0.23 s in the diff, 0.14 s asking which objects the
repository lacks, 0.16 s writing the trees, and about 0.1 s each reading the index and
writing the private index.

Each request holds an open handle for every folder of the path it reads, and its hashing
threads hold more. A macOS app may hold only 256 files open by default, so overlapping
comparisons of a deep worktree could run out (even before the hashing threads: five at
once, 64 folders deep). At start the app raises that limit to 10,240 (macOS's
`OPEN_MAX`, or the system's hard limit if lower). Hashing also uses fewer threads in a
deep worktree, and the extra threads of overlapping comparisons share one budget of 128
folder handles. Check: run three or five comparisons at once of a worktree 64 folders
deep under `ulimit -S -n 256`; without the raise 4 of 12 and 13 of 20 failed, with it
none.

### Line counts

The Files tree shows `+added −removed` next to each changed file (T181). The page asks for
them after the list is shown, 25 files at a time, for the first 300 files of the list
(`src/lineCounts.ts`), so the list never waits; a Refresh shows the last numbers until the
new ones arrive, and a spinner by the Files heading shows that counting is running. Each
file costs about 7 git calls: the preview's reads (size, content, and a hash check of the content against its object id, per
side) and `git diff --no-index --numstat` on two private copies of the content. A file that
is binary, too large (over 5 MiB) or unreadable has no counts.

`line_counts_cost` (in `src-tauri/src/git/tests.rs`, ignored by default) times it:

```sh
cd src-tauri
CLUEDIFF_BENCH_REPO=<worktree> cargo test --release --lib -- --ignored --nocapture line_counts_cost
```

On `rust-lang/rust` (`git clone --depth 100`), `HEAD~50` vs `HEAD` (2,264 changed files),
Apple M3, git 2.54, 6 Dec 2026:

| | Time |
| --- | --- |
| The comparison, as before (no counts) | 0.44 to 0.65 s |
| Counts of the first 25 files (the page's first call) | 3.0 s |
| Counts of the first 300 files, 12 calls | 29 s |
| Per file | 0.1 to 0.13 s |

Counting every file this way would have taken 228 s for 2,000 (a first try: 200 files per
call, 25 s per call), too long for a background job: hence the limit of 300 (in the
tree's order, folders first). Cost per file
is git processes starting, not counting: doing the hash check inside the app instead of
in a git call would save 2 of the 7 (not tried). The 60 s
request limit holds: a call of 25 files took about 3 s, and the backend allows at most 50
per call (about 6 s at this speed).

Counts match `git diff --numstat` (tested, including CRLF, empty files, a missing final
newline and renames), but without `.gitattributes`, filters or textconv, like the rest of
the content (a file the repository marks `-diff` still counts: git is run with no
attributes file, also not the user's, because a `* -diff` there makes it answer `-  -` for
text, and `--text` doesn't undo that) and with neither the user's nor the system's config:
Git for Windows sets `core.autocrlf` there, and git then warns on stderr for every file
(Codex review of PR #52, round 2; the first push without that failed on Windows CI). A text that isn't valid UTF-8 has no counts: the
preview shows it with replacement characters, so two different lines could look the same
(Codex review of PR #52). For the same reason, a valid text that contains the replacement
character U+FFFD itself also has no counts, even if the edit is elsewhere: telling the two
apart would need a "bytes were replaced" flag on the preview's text (accepted limit, round
2). Git's own diagnostics fail the count (an unreadable copy is
never `+0 −0`).

## Architecture

```
src/                  React + TypeScript UI (Vite)
  App.tsx             The window (repo tabs, Open repository…) and one tab's comparison screen (RepoView): A/B pickers, file list, refresh
  WorktreePicker.tsx  Review a worktree, with a starting commit and count for each folder
  RepoTabRow.tsx      The row of repo tabs (tested as HTML)
  repoTabs.ts         Repo tabs: opening, closing, the tab shown, the keys that switch, ⌘W and ⌘R (no React; tested)
  DemoIntro.tsx       The online demo's welcome screen (its story) and its note on phones
  DiffView.tsx        Side-by-side diff (CodeMirror merge view); one pane for an unchanged file
  AskWhy.tsx          "Ask why" on a diff: the button under the selected lines, where the card goes, the ask, the online demo's example dots
  AskCard.tsx         The "ask why" card: the question, the wait, the answer, Copy for agent (tested as HTML)
  agentPrompt.ts      "Copy for agent": the prompt to paste into the user's own agent (tested)
  clipboard.ts        Copies text from a click: the Clipboard API, else the copy command
  GitLine.tsx         The start screen's git line: which git, Change git…, Use automatic (tested as HTML)
  ask.ts              "Ask why": the lines a selection covers, the card's texts, the mark on asked lines (no React; tested)
  scrollAnchor.ts     Same lines in view after a Refresh rebuilds a changed diff (tested)
  lineCounts.ts       "+/−" counts per changed file: asks for them after the list (and the demo's line diff)
  fileTree.ts         Files tab: changed files (ignored names, B's other files under "All") as a folder tree (no React; tested)
  HistoryPanel.tsx    History tab: its branch picker, where the branch split off, the commit list with its git graph, 200 commits a page
  graph/              Git graph of the History tab: the lane layout (no React; tested) and one row's SVG, see docs/git-graph.md
  FileList.tsx        The changed files as a tree, in the Files tab and in an opened pull request
  PullsPanel.tsx      PR tab: the open or closed pull requests, and the description and commits of the one picked (tested as HTML)
  OpenedPull.tsx      PR tab: the pull request opened from the list, with its commits and files (tested as HTML)
  usePullLists.ts     PR tab: the two lists, and when GitHub is asked for each
  usePullReview.ts    PR tab: what is opened and selected there, apart from the Files tab's A, B and file
  pulls.ts            PR tab: a description made ready to show, what A and B are, the commits' order, whether there are new ones (no React; tested)
  FormattedText.tsx   Other people's text with code, bold and italic, never HTML: an agent's answer, a description
  unfinished.ts       Whether this build has the unfinished features (see "Unfinished features")
  history.ts          History tab: what a commit compares, picker options, pages, dates, merged notes (no React; tested)
  syntax.ts           Syntax colours: languages by file extension, loaded when needed
  ui/                 Base components (Button, Dropdown, VirtualList…), see docs/design.md
  styles/             Design tokens, fonts and page defaults
  compare.ts          A/B options, defaults and labels (no React; tested)
  cspNonce.ts         Style nonce for CodeMirror under the strict CSP
  useAsync.ts         Loading/error state of backend calls; keeps the last result during a Refresh
  autoRefresh.ts      Refreshing on its own: one at a time, the open file held until Reload (no React; tested)
  backend/            The only way the UI reaches git
    types.ts          Backend interface
    tauri.ts          Tauri adapter: calls Rust commands
    demo.ts           Demo adapter: fake data in the browser (the online demo's story)
src-tauri/            Tauri 2 app (Rust)
  src/git.rs          Read-only git access: listing, comparison, safe file reads
  src/git/browse.rs   B's folders and unchanged files of a kept comparison (the Files tab's "All")
  src/git/context.rs  What an "ask why" may send: the lines, the file's diff, the file around them, B's commit message or the pull request's text
  src/git/lineage.rs  Where a branch split off from its base, and which branches are merged (History)
  src/git/pull.rs     PR tab: downloads a pull request's commits into a private folder (the only git that may use the network)
  src/git/request.rs  One time limit per request (comparison, preview, listing)
  src/git/runner.rs   The hardened git runner (every git call goes through it, except the download in pull.rs)
  src/git/submodule.rs A worktree submodule's checked-out commit, read without git
  src/git/temp.rs     Private temporary folders and their cleanup
  src/git/which.rs    Which git runs: the user's choice, or the first safe git that is new enough
  src/git/tests.rs    Tests on a sample repo with two worktrees
  src/ask.rs          "Ask why": the prompt, its data blocks, one ask at a time
  src/ask/agent.rs    Finds and starts Claude Code or Codex, outside the repository (the only place that starts them)
  src/ask/codex.rs    Codex's fixed options (tools off), its sandbox rules, the check of its events, its answer
  src/pulls.rs        PR tab: finds the GitHub repository, asks the user's GitHub CLI for its open or closed pull requests
  src/process.rs      Waiting for, killing and reading a child process (git's and the agent's)
  src/program.rs      Whether a program may run: nobody else on the computer could replace it
  src/private_group.rs  Linux: whether a group is the user's own private one, for program.rs
  src/settings.rs     The user's settings (settings.json): the git they chose, the open repo tabs
  src/testing.rs      Tests only: write_script, for scripts a test runs (see "Test")
  src/repos.rs        Open repositories (the repo tabs) behind opaque ids, saved for the next start
  src/open.rs         Folders and files another program asks to open (the cluediff command)
  src/menu.rs         The app's menu: Tauri's default, with Close Window on ⌘⇧W (⌘W closes a repo tab)
  src/comparisons.rs  The latest comparisons behind opaque ids, for the previews
  src/watch.rs        Watches the compared worktrees and the git folder; which changes count, and when to tell
  src/watch/linux.rs  Linux: one inotify watch per folder, added through the folder held open
  src/lib.rs          Tauri commands, including the folder picker
  build.rs            Allow-list of app commands
  capabilities/       What the window may call
site/                 The product page (cluediff.com), see docs/site.md
prototypes/git-graph/ The git graph prototype (T200) and its benchmarks, on the app's src/graph, see docs/git-graph.md
```

Decisions:

- **Backend adapters.** The UI depends only on the `Backend` interface. In the desktop app
  it uses the Tauri adapter; in a plain browser, or with `VITE_BACKEND=demo`, it uses the
  demo adapter. The demo adapter powers the online demo at cluediff.com/demo/, a static
  build with no Rust and no git (`vite.demo.config.ts`, see docs/site.md).
- **Git through the `git` command**, not a library: it matches what users see in their
  terminal, including worktrees.
- **Inspected repositories are untrusted.** An agent or a stranger may have prepared the
  repository's config, hooks, metadata and file names. The code is written and tested
  against that.
- **GitHub through the user's own `gh`** (the PR tab, T320). ClueDiff has no sign-in of its own: the GitHub CLI makes the request with the
  token it keeps, which ClueDiff never reads. Asked only when the user opens the tab, switches
  between open and closed ones or refreshes it there, never by an automatic refresh. From the repository's config comes only
  an owner and a name on github.com (the remote `upstream`, else `origin`, else the first
  one there), both checked; `gh` then runs in an empty private folder with a fixed
  environment, 30 s at most, only from a place nobody else on the computer can write to
  (`program.rs`, as for the agents). The page names a tab, the repository its list is from and
  a number: `pulls.rs` builds the address "Open in GitHub" opens, only for a repository that
  tab has listed. A title or a description is a stranger's text, shown as
  text: no HTML, links or pictures, so reading one contacts nobody.
- **One git command may use the network** (`git/pull.rs`; the PR tab): the
  download of an opened pull request's commits, when the repository doesn't have them. It
  runs apart from the runner below, in a private folder, never in the repository, which
  nothing is written to. Only `https`, only to `https://github.com/<owner>/<name>`, built
  from the two checked names, no redirects, 180 s at most, with an environment and a
  configuration of ClueDiff's own; only full commit ids, the ones GitHub's list gave. `gh`
  hands git its sign-in (as a credential helper); ClueDiff doesn't see it. So as not to
  download what the repository has, it borrows objects from the private view (below), never
  from the repository itself: for borrowed objects git runs `for-each-ref` in the folder they
  are in, which would read the repository's own configuration. Nor does it use the
  repository's multi-pack index, as in the view. Both are tested with a repository prepared
  as a trap. GitHub hears the ids of commits one of the repository's remotes has already
  (`refs/remotes/`), so that it sends only the others, never those of unpublished ones. What comes is kept as one pack
  (`fetch.unpackLimit=1`): unpacking it, git would give the repository's own copy of an
  object a new date, through the hard link. Quitting stops it. In a shallow clone nothing is
  downloaded and the tab says to run `git fetch --unshallow`: where the history is cut decides
  which commits git lists, so the list could be wrong.
- **One hardened git runner.** Every other git call goes through `Git` in `git/runner.rs`;
  never call `Command::new("git")` anywhere else. Each call: avoids index writes on
  reads; turns off the fsmonitor, pager, filters, external diff, textconv and hook
  folders the repository configures; never fetches (`--no-lazy-fetch`: a partial clone's
  missing objects stay missing), and as a second line blocks every network transport and
  remote helper with a protocol allowlist (`GIT_ALLOW_PROTOCOL`) holding one random,
  unguessable name per run, which the repository's config can't override; shows the
  repository's real objects, never replacements (`git replace` could make a commit or a
  file show other content); ignores inherited `GIT_*` variables; starts the git
  `git/which.rs` checked, by its real path (see "Which git the app uses"); caps output at 64 MiB;
  and has one deadline for the whole call, never past the deadline of the request it is
  part of (next point), after which git and every process in its group are killed: on
  Unix its process group, on Windows its job object (git starts suspended, goes into the
  job, then runs, so every process it starts as its child is in the job and can't leave
  it; closing the job when the call returns also ends whatever git left in it). Not
  covered: a process that leaves the group (Unix `setsid`) or that a system service
  starts (Windows), and on Windows a ClueDiff crash in the few system calls between
  git's start and its job, which leaves git suspended. Git itself gets no console window
  on Windows.
  Diffs also override the repository's config: paths always from the
  top (`diff.relative` could make the list and the preview name different files),
  submodule changes always listed, git's default rename limit, git's own order
  (`diff.orderFile` could reorder the list, and a missing order file would break every
  comparison). The module comment lists each setting and why.
- **One time limit per request** (`git/request.rs`). A comparison and the preview of one
  file have 60 seconds each (twice the worktree check's budget, which a comparison with a
  worktree side includes); listing branches, commits or worktrees has 30. Everything a
  request does shares that one deadline: every git call, finding and checking the
  repository and its worktrees, copying its metadata and the worktree's index, walking
  and hashing the worktree (also on the threads that hash it, which are handed the
  request's deadline). A preview's limit starts when the preview starts. Running out
  is an error that says so ("the comparison took longer than 60 s and was stopped"),
  never a partial list. ClueDiff also reads files in its own process, and one system call
  on a drive that stops answering never returns: so each request runs in a helper
  thread, and the app stops waiting at the deadline. A helper given up on stays blocked
  until the call returns, holding one of 32 request permits: repeated Refreshes against
  a hung drive can't pile up request threads, and once all 32 are held a new request
  fails at once with "busy". The path resolutions (next points) have 32 permits of their
  own, so a request never waits for one of its own kind. Not counted: a git process
  killed at the deadline while stuck on the drive, which is reaped in the background
  once the drive answers.
- **Git never reads the repository's own git folder** (`git/view.rs`). A repository's
  config can make git read files it names, with the user's permissions: another config
  (`include.path`, `includeIf`), another object store (`objects/info/alternates`),
  attribute and ignore files (`core.attributesFile`, `core.excludesFile`). No setting
  turns `include.path` off, and git follows it even while it only looks for the
  repository. So ClueDiff finds the git folder itself (the `.git` folder or file, and
  `commondir`), reads the config file itself without its includes (git's parser, fed the
  file's bytes) and keeps only the settings it needs (format version and extensions,
  `core.bare`, `core.worktree`, `core.fileMode`, `core.symlinks`,
  `core.precomposeUnicode`, `core.ignoreCase`). Every git call then runs with a private
  git folder: a config ClueDiff writes from those settings, copies of `HEAD`, the refs
  (loose, packed or reftable), the reflogs (for `HEAD@{1}`), `shallow` and
  `info/exclude`, and on Unix the repository's object folders (`00`…`ff`, `pack`) as
  private folders of hard links to their files, so git never reads its `info/alternates`,
  and a loose object or pack an agent swaps for a link or a FIFO once the view is built no
  longer reaches git: the private name still leads to the file that was checked. Each link
  is made relative to folder handles, opened one path part at a time from `/` without
  following a symlink (a `.git`, a folder above it such as a submodule's `.git/modules`,
  `objects` or an object folder swapped for a link since fails), then checked to be a
  regular file. On the way down the handles need only search permission, as a path does
  (`O_SEARCH` on macOS, `O_PATH` on Linux). An `objects` on another disk than its git
  folder is refused. A folder is
  listed only up to the object-file limit (200,000 per request; past it, `git gc` packs
  them). Hard links stay on one disk: for a repository on another disk than ClueDiff's
  private folder (on Linux, another mount: a bind mount of the same disk refuses them
  too), or on one without hard links (exFAT, FAT), the view links the repository's object
  folders instead, checked just before (see "Still open" below). That choice depends only
  on the disks, never on one file: a file that can't be linked is an error. A repository
  that holds ClueDiff's private folder (e.g. one whose worktree is the home folder), or a
  compared worktree that holds it, is refused: the agent could change the view. Its
  folders include the one holding a git folder named `.git`, so opening `.git` itself
  doesn't skip the worktree, and compared worktrees are checked before git runs. Folders
  are compared by disk and file id, since one folder can have two resolved paths (macOS
  firmlinks), and the private folder's path is looked up without following a symlink: a
  part the agent points elsewhere during the check is refused. Windows has no links
  without admin rights:
  git reads the object folder itself, checked just before. A repository that borrows
  objects through alternates is refused, and so is one with a format version or
  extension ClueDiff doesn't know (or a version-1 extension in a version-0 repository,
  as git does). Nothing copied or linked leads outside the repository: the metadata
  folders (`refs`, `logs`, `reftable`, `info`,
  `objects/info`, `worktrees`) must be real folders, not links. Every metadata file
  ClueDiff reads (`HEAD`, `packed-refs`, `shallow`, refs, reflogs, reftable tables,
  `info/exclude`, `objects/info/alternates`, config, `config.worktree`, `commondir`,
  worktree records, a listed worktree's root `.git`, the index) is opened relative to
  its git folder, which is opened once per step one path part at a time from the top of
  its disk without following a link, each folder on the way down opened relative to the
  one above (`MetaFolder` in `git/view.rs`; Unix: `openat` with `O_NOFOLLOW`; Windows:
  `NtCreateFile` relative to the folder handle, a symlink, junction or mount point
  opened as itself and refused, as for worktree files): a `.git`, a folder above it or a
  metadata folder an agent swaps for a link after it was checked fails instead of
  leading to files outside the repository (a check by path, then an open by path,
  follows a link made in between). Finding the repository looks `HEAD`, `objects` and
  `refs` up the same way, without following them: a link there (e.g. `objects` to a
  network share) is seen, never reached, and the view then refuses it. A reftable manifest
  (`tables.list`) may name only plain table files (git opens each name relative to the
  folder, so `../x` would lead outside), and the view writes its own; every entry of the
  object folders must be a regular file (git would open a linked loose object or pack
  wherever it points), each folder looked up by the exact name git opens (on a volume
  that ignores letter case, `Pack` is `pack`). The private config turns off the object
  store's caches, which the repository controls: the multi-pack index (git opens the
  pack names it lists relative to `pack`, so `../x` leads outside) and the commit-graph
  (it can claim other parents for a commit); git lists the packs and reads each commit
  itself. At most 10,000 worktree records are read. The copies share one budget per request: 200,000 files, 256 MiB
  (the worktree's index and a split index's shared part included) and the request's
  deadline. The runner refuses any call that doesn't name a private git
  folder (`GIT_DIR`), except `git --version` and `git init`. Git still reads the user's
  own global config; its `includeIf "gitdir:…"` rules no longer match, since git sees the
  private folder. Settings are read per worktree: with `extensions.worktreeConfig`, the
  untracked files of a compared worktree are named with that worktree's
  `core.precomposeUnicode` and `core.ignoreCase`. Git never scans a worktree for
  untracked files (see "Untracked files"), so it never looks inside a nested `.git`.
  Hard-linking costs about 0.33 ms per object file on APFS, for each request (5,013
  loose objects: 1.7 s per view, against 52 ms with folder links; `cargo test --release
  -- --ignored --nocapture view_cost`); packs are a few files each. Still open: where the
  view falls back to folder links (another disk, no hard links) or on Windows, a checked
  loose object or pack that an agent swaps for a link while the review runs (git follows
  links in the live object store); an agent that can
  mount a file system (a disk image on macOS, FUSE on Linux) over a folder above the git
  folder can force that fallback; a metadata file that is a hard link to a file outside,
  whose name in the repository an agent removes between ClueDiff's open and its check of
  the link count: the checks don't tie the count to that name still being there. On Unix
  (`unlink`) the open file then has one name, the outside one, and passes; on Windows a
  name marked for deletion is refused, and whether a name removed with POSIX deletion
  still shows as marked on the open file is unverified; on
  Windows, every metadata read needs the file system's file ids, so a repository on a
  share that gives none can't be opened (FAT gives 64-bit ones); and a drive that stops
  answering in the middle of a copy: the request ends at its deadline, but its helper
  thread stays blocked until the system call returns (see "One time limit per request").
- **No index or ref is ever written in the repository's context.** Git also runs hooks
  declared in config (`hook.<name>.command`), which no setting turns off; they fire when
  git writes an index or a ref. The snapshot writes its index in a private, empty git
  folder, where the repository's config is never read.
- **The page names repositories by id, not path.** `pick_repo` keeps the folder the user
  picked in Rust (`repos.rs`) and returns an opaque id (`repo-1`, …) plus the path for
  display. Every repository command takes that id and rejects ids that aren't open, so a
  compromised page can point git only at folders the user opened, not at any folder.
  The open folders are the repo tabs (T170): Rust saves them in `settings.json` and
  approves them again at the next start, so a folder stays approved while its tab is
  open, across restarts. The page can only close a tab (`close_repo`, which withdraws
  the folder) or say which one is shown (`show_repo`); only the folder picker, or a
  program on this computer through macOS (`open.rs`, see "Open from the terminal"), adds
  a new repository. For another tab of the same repository, `review_worktree` requires
  a fresh exact match against the checked worktrees of an open tab. It uses the listed
  path and rechecks the source tab under the lock that adds the new one. There is no `cluediff://` link: any website could use it to open a folder. The list is never kept in the page's own storage, where a compromised page could
  add a path. Closing a tab also drops its kept comparisons (a preview reads files on
  demand, so a kept comparison is a way in too), including one that finishes after the
  close (it is never kept: the check is made under the comparisons' lock), and refuses
  a watch still starting when the last tab closes. Each change to the saved tabs is
  applied to `settings.json` as it is then, under a lock on `settings.json.lock` that a
  second ClueDiff running at the same time takes too, so it can't save a tab back that
  this one closed; when a close can't be saved, the folder is withdrawn all the same,
  every later save takes it out again, and the page says it may open again at the next
  start until a close is saved. A saved tab is a path, resolved again by each request:
  see "Known limits". From there ClueDiff follows the repository's own pointers (the `.git` file of a
  linked worktree, `commondir`) to its git folder, and git sees only a private copy of it
  (previous point). Worktree sides still carry a path: it must be spelled exactly as
  `list_worktrees` returned it, and is matched as text before anything touches the disk,
  then checked (next point).
- **Worktrees are checked, not trusted.** The repository's metadata can list any folder
  as one of its worktrees, or point `core.worktree` elsewhere. ClueDiff lists the
  worktrees itself, as `git worktree list` does (the folder that holds the common `.git`,
  then each record in `.git/worktrees`; on Windows a record naming another computer is
  left out without being touched), and accepts one only if that folder's own `.git`
  leads to that record of the repository, and no `core.worktree` makes git use another
  folder (a main worktree also isn't bare). The `.git` is checked from the record's side,
  never followed: for the main worktree it must be the repository's git folder itself, a
  real folder; for a linked one a plain file (a symlink there, which could lead to a file
  outside the worktree, is refused) whose `gitdir:` path is the record, and the record's
  `commondir` must name the repository. Both paths are walked one part at a time from
  the top of their disk (`/`; on Windows the root folder of the drive or share), without
  following a link (on Windows also a junction or mount point) and only through the
  approved folders (those on the paths to the worktree and to the git folder, and above
  them), compared by disk and file id (on Linux also by mount when the system gives
  mount ids, from Linux 5.8, since a bind mount shares its folder's ids). The approved
  folders are opened first, for lookups only, and held; each part is looked up in the
  approved folder walked so far (on Windows opened as itself for its attributes only)
  and never opened to go on: the walk goes on in the matching approved folder's own
  handle (on Unix, opening a folder can mount a share; only an automount an
  administrator set up right inside an approved folder can still be triggered by the
  lookup, on macOS), and no metadata file
  is read through a rejected path. `..` goes back to the folder walked before (a
  relative pointer is joined to its folder, and on Windows one starting with `\` or `/`
  to its drive or share, without dropping any part): on Unix only if the system's own
  parent (`..` looked up in the held folder) is that folder, else the pointer is
  refused; on Windows by its text, as Windows takes it, once the part before it was
  checked. On Windows the path's drive or share must also be the git folder's by name
  before anything is opened, so another drive letter is never touched, and only the
  approved folders on that drive or share take part (the worktree's too when it is on
  it). So a pointer spelled through another name
  for the same folder that leaves the approved folders is refused and the worktree left
  out, without a reason shown: on macOS, a `gitdir:` through the Data volume
  (`/System/Volumes/Data/Users/…`), which git writes only when it was given such a path
  as an explicit `--git-dir`; on Windows, one through another drive letter for the same
  folder (a `subst` drive, a mapped drive for a share opened by its `\\server\share`
  path). Neither is supported. A `.git` that points to any other git folder is
  never read from. Git never runs in a listed folder: it would read that folder's config.
  Checking all listed worktrees has one 30-second budget: running out is an error, never a
  shorter list. The budget also covers resolving each listed path (`canonicalize`, which
  runs outside git): it runs in a helper thread, so a folder on a network drive that
  doesn't answer can't stall the app. Each helper thread holds a permit until it ends, at
  most 32 at once, so repeated Refreshes against a hung drive can't pile up threads; when
  none is free, the check is an error, never a shorter list.
- **Comparison: A and B are both git trees.** A side is a revision (branch, tag, commit;
  use a branch's full ref, e.g. `refs/heads/main`), a worktree, with its uncommitted
  and untracked files (ignored files are left out, like `git status`; on request only
  their names are listed, see below), or empty: git's empty tree, whose id git knows
  without storing it (in SHA-1 and SHA-256), as A of a first commit, which has no
  parent. A worktree
  becomes a tree without touching the repository. Git never opens a worktree file: git
  would hash a file by its path, following a symlink (or a folder swapped for one) that
  an agent puts there mid-way. ClueDiff computes each file's git id itself (`blob <size>`,
  a NUL, the bytes; SHA-1 or SHA-256 as the repository uses, with RustCrypto's
  `sha1-checked` and `sha2`), from the file it opened through folder handles (see below),
  without clean filters. SHA-1 detects collision attacks, as git's own SHA-1 does: a file
  crafted to share its id with other content fails the comparison instead of looking
  unchanged. Git only says which ids the repository already has. New content is read
  again the same way and copied into private staging files that one git call writes as
  objects, so many new files cost one git process; files over 5 MiB too, streamed, never
  held in memory. Git's id for each copy must be the id ClueDiff computed: a file that
  changes in between, even keeping its size, fails the comparison ("try again").
  New objects go to a temporary object directory, and a temporary index builds the tree
  there.
  Sparse-checkout (skip-worktree) files that aren't on disk come from the index; a
  skip-worktree file on disk anyway is read from disk, as git does in a sparse checkout,
  and one with a folder (or a special file) at its path is deleted, as `git status`
  shows. Submodules: see the next point. The snapshot follows the repository's `core.fileMode` and
  `core.symlinks`, like `git status`: with `core.fileMode=false` a changed executable bit
  is not a change, and with `core.symlinks=false` a symlink checked out as a plain file
  stays a symlink. As in git, only the owner's execute bit counts.
- **A submodule shows the commit it has checked out**, as in `git diff`: one text line
  per side, `Subproject commit <old>` → `Subproject commit <new>`, also when the move
  isn't staged. Git would read that commit by opening the submodule's repository, whose
  config the agent controls (`core.fsmonitor` starts a program), so git never runs in a
  submodule and ClueDiff reads only the commit id itself (`src-tauri/src/git/submodule.rs`),
  never the submodule's files. The submodule's `.git` is a folder (older layout) or a
  file `gitdir: <path>`; the path must lead inside the `modules` folder of the git
  folder of the worktree being read: `<common>/modules/…` for the main worktree,
  `<common>/worktrees/<id>/modules/…` for a linked one (checked with git 2.54; a nested
  submodule's is `modules/a/modules/b`). `..` is accepted only at the start of a relative
  path, as git writes it (`../.git/modules/lib`): git resolves the path on disk, so a
  `..` after a folder name (`a/../`) goes back up from wherever `a` leads, e.g. a
  symlink's target; such a path, and any `.`, is refused. Every folder on the way is
  opened through handles, one part at a time from `/`, never following a symlink; every
  file must be a regular file with one name (never a FIFO) and is read only up to 16 KiB
  (`packed-refs`: 64 MiB, a line at a time). Every byte read from the git files of one
  comparison side's submodules, also one of a file then refused (too large, a bad line),
  counts toward 64 MiB in all; once they are spent, that submodule and every one read
  after it show as changed. `HEAD` must hold a full commit id of the
  repository's object format (detached, the usual case after `git submodule update`) or
  `ref: refs/…`, found as a loose ref file or in `packed-refs` in that git folder, with
  at most 5 refs read, `HEAD` included, as git. `packed-refs` must be exactly in the form
  git writes (`refs/packed-backend.c`): the `# pack-refs with: ` header (with the space)
  only as the first line, every record `<full object id> <ref name>` with a name git
  accepts (`refs.c`'s rules, checked as bytes: a part may end with `.`, as in
  `refs/heads/a./b`, and a name needn't be UTF-8), a peeled `^<id>` line only
  right after a record, refs in ascending order, and a line break at the end; any other
  line makes it unreadable, even after the ref was found. When the commit can't be read
  that way (a symlink, a pointer elsewhere, e.g. a custom `submodule.<name>.gitdir`
  outside `modules`, reftable refs, a branch without a commit, an oversized or
  unexpected file), it is never taken from the index, which would hide a move: the
  submodule shows as changed (under a random id) and its preview says why. A submodule
  folder without `.git` (not initialized) is unchanged, as in `git diff`; a missing
  folder is deleted; a file or symlink in its place is a type change. With
  `core.ignoreCase` (macOS, Windows), a folder renamed only in letter case (`lib` to
  `LIB`) is still the submodule for git but is never read under the other spelling: it
  shows as changed, and its preview names that spelling. That takes a single match:
  exactly one entry of each folder folds to the path, and the last is a folder, not a
  file or a symlink (never followed); otherwise the submodule is deleted. On Windows
  the reader isn't available yet (no `openat` in Rust's standard library): an
  initialized submodule always shows as changed, with that reason.
- **The file list never reads the repository's object store.** Git doesn't check that an
  object's content matches its id when it reads it, an object store can hold two objects
  under one id (e.g. one loose, one in a pack), and git looks in the repository's store
  before the snapshot's. An agent knows the worktree, so it can work out the id the
  snapshot will give a folder, or take a commit's folder id, and plant another tree under
  it for as long as the review lasts: a changed file would drop out of the list. So the
  list comes from `git diff --no-renames` in a private git folder that sees only the
  snapshots and copies of the revision sides' trees (`pack-objects --filter=blob:none`
  in the repository, `index-pack` in the private folder: a copy gets the id of the bytes
  it holds, so a tree the repository serves under another id is missing and the
  comparison fails). The copy is small (5,050 trees: 0.75 MB, about 50 ms). A
  snapshot's own trees all go into its private folder the same way: ClueDiff builds them
  from the ids it computed and hands them to `git index-pack --fsck-objects` as one pack,
  so git gives each the id of its bytes and checks its format (sorting, names, modes),
  and the top tree must come out under the id ClueDiff expects. Git runs that check in a
  git folder of its own with no file content, then the pack moves to the snapshot's:
  git's checks of `.gitattributes` and `.gitmodules` would otherwise read each such file
  whole into memory (`git write-tree` never did), and a `.gitmodules` git refuses still
  has to show in the review. Its only reports there, "missing" and "not a file", are
  ignored. (`write-tree` wrote one file per folder:
  4,900 for `rust-lang/rust`, 2.1 to 2.7 s per comparison, and as many files to delete
  at quit.) Rename
  detection needs file contents, which mostly only the repository has, so a second diff
  in the repository pairs renames, and only a deleted and an added file of the list with
  the same mode and content on each side.
- **The worktree's index is read from a copy, in a private git folder.** Read in the
  repository, git turns the index into the form the repository's config asks for: a
  sparse index (folders outside the sparse-checkout patterns kept as one tree id each) is
  expanded from the repository's object store, and a full index is made sparse, which can
  write trees into that store. So git reads a copy (and a split index's shared part,
  which git would otherwise refresh) in a private git folder with no objects and its own
  config: first as a full index; if it is sparse, git can't expand it, says so on stderr
  and goes on without those folders (exiting with success), so it is read again as a
  sparse index, which the private config (cone mode) keeps as it is. Anything git writes
  to stderr fails the snapshot, except its note that it skipped an optional index
  extension it doesn't know (e.g. written by another tool). Only the shared part in use
  matters: ClueDiff reads its id from the copied index (the `link` extension), scanning
  the copy as it goes rather than holding it in memory, and copies only that one, so
  older ones git keeps for a while never count against the copy budget. The read is
  tried once more from a new copy if it fails (git may replace the index meanwhile); the
  first try's bytes are given back only once its folder is removed. A copy that fails is
  removed too, and if it can't be, its bytes still count. Writing a private
  index fails on stderr output too: git leaves out a path its rules reject (e.g.
  `git~1/x`), says `Ignoring path` and exits with success. Sparse folders' trees are copied and listed in the
  snapshot's private folder, like the revision sides' trees. Untracked files are listed
  without any index (see "Untracked files are found by ClueDiff"). A path the index holds that git never checks out (e.g. `..` or
  `.git`) fails the snapshot, and a file (or symlink) that replaced a folder known only
  from the index wins over it.
- **Previews come from the comparison that listed the files.** `changed_files` keeps the
  comparison (both trees and their snapshot folders) in Rust and returns an id with the
  list (`comparisons.rs`); `file_contents` takes that id and reads both sides from those
  trees. The list and the diff then always show the same state, even if an agent edits a
  file in between: newer changes show after **Refresh**. `file_contents` reads only a file
  of that comparison's list, with its listed old path. The app keeps the 4 comparisons
  started last (not finished last: a slow, outdated comparison can't push out the one on
  screen); an older id gets "out of date; press Refresh", and so does a comparison that
  newer ones already pushed out by the time it finishes.
- **File names are bytes, not text.** Linux allows any bytes but `/` and NUL in a file
  name, and git stores them as they are. ClueDiff keeps every file path as git's bytes,
  from `git ls-files` and `git diff` to the disk and back, so two names never merge
  into one. The page gets, for each changed file, a display label (valid UTF-8 as it
  is, every other byte as `\xFF`) and an `id` that names exactly that file: the same
  escaping, plus `\` written as `\\`, and a rename's two paths joined by a NUL. Two
  files can share a label, never an id. `file_contents` takes the id and reads the
  object ids that `git diff --raw` listed for that file, so no path goes back to git.
  A malformed tree that lists one path twice is an error (both rows would share an id).
  macOS refuses such names on disk, so the tests with real files run on Linux (CI).
- **A preview shows only the object the comparison listed.** Git doesn't check that an
  object's content matches its id when it reads it, and it looks in the repository's
  object store before the snapshot's, so a repository could put other bytes under a
  listed id. A worktree side reads its objects from its private snapshot folder first,
  without the repository's store; only objects the snapshot didn't copy (the repository
  already had them) come from the repository. A preview reads type, size and content in
  one `cat-file --batch` answer (never following a tag) and hashes the content again: if
  it isn't the listed object, the preview says the file changed and asks for a Refresh.
  A preview shows files up to 5 MiB. The size git reports comes from the same store, so
  a larger file is "too large" only once its content hashed to the listed id, with that
  size; to check it, a preview reads at most 64 MiB (git's output limit), and past that
  shows no size. Line counts need no size: they don't read a file over 5 MiB. For a
  worktree file, the repository's copy can be planted too (before the comparison, so
  that the snapshot copies nothing, or after it; the agent can also stage its change
  first): when it is too large or doesn't hash to the listed id, the preview reads the
  file again from disk (with the checks below) and shows it if it hashes to the listed
  id. Copying every worktree file privately instead was measured about 20 times slower
  than hashing (20,000 small files, with git: 0.5 s to 10.7 s).
- **One rule for "binary"**: a NUL byte in the first 8000 bytes, the check git itself
  makes, without the repository's attributes (`binary`, `-diff`): those are the
  repository's to set, and an agent could use them to keep a text change out of the diff.
  The file list has no binary flag of its own.
- **Temporary folders** live in one private folder per user: `cluediff-<uid>` in the
  user's cache folder on Unix (`~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or
  `~/.cache` elsewhere; the system temp folder without a home folder, or when that path
  holds a `:` or a newline, which git can't take in a list of folders or paths),
  `cluediff` in the temp folder on Windows, which must be free of them too (`;` there).
  ClueDiff resolves its path once, checks the resolved path for those characters (a
  cache folder reached through a link to such a path falls back to the temp folder) and
  uses only that path. ClueDiff uses it only if it
  belongs to the user and is closed to
  others. The cache folder is usually on the same disk as the user's repositories, so a
  view can hard-link their object files; the system temp folder is in memory on many
  Linux systems. A snapshot folder lives as long as its comparison is kept (see the
  previews above) and is deleted when it is dropped, also on errors. Each preview marks
  it as used (an `in-use` file's time). Quitting the app drops every kept comparison
  (`RunEvent::Exit` in `lib.rs`, on the main thread). This cleanup is best effort: a
  folder can stay behind after a crash or force quit, for a comparison still being built
  or a preview still reading when the app quits (the process can end first), or when
  deleting fails. So at start the app deletes snapshot folders unused for over an hour;
  a folder left by a quit a moment ago waits for a later start. The OS doesn't
  reliably clean its temp folder (macOS and Windows' Storage Sense only sometimes do).
  If the start-up cleanup removes the folder of a comparison another window still shows,
  its previews ask for a Refresh. Deleting at quit is synchronous: 8 to 29 ms per kept
  comparison of `rust-lang/rust` (see "Speed on a large repository"), as a snapshot
  folder then holds a few files (the trees' pack, the private index, new files' objects).
- **Untracked files are found by ClueDiff, not by git's scan.** While scanning, git
  checks every untracked folder for a nested repository: it follows a `.git` file there
  to any path and opens `HEAD` where it points (a FIFO there blocks git; on Windows a
  `//server/share` path makes the system connect to that server), and no setting turns
  this off. Telling git to skip such folders isn't enough, since an agent can add one
  after ClueDiff looked. So ClueDiff walks the worktree itself, folder by folder through
  handles, and asks `git check-ignore` which of the paths it found are ignored (it never
  looks for nested repositories), once per folder depth, so an ignored folder such as
  `node_modules` is never walked. Paths go to git as `./<path>`, since git reads a path
  starting with `:` as a pattern with options (`:/foo` would ask about `foo`), and with
  `--no-index` and no index file: git otherwise skips the rules for a name that, read as
  a pattern, matches a tracked file (`a*` matches a tracked `ab`). As git
  does, entries named `.git` are skipped and submodules and ignored folders aren't walked;
  FIFOs, sockets and devices are left out. Unlike git, every untracked folder that holds
  an entry named `.git` (any letter case; a real repository or a fake one) is left out
  and named on the page ("Not compared"): git leaves out only real repositories, and
  silently, while a fake `.git` would otherwise hide nothing.
- **Git never reads the worktree's ignore rules itself** (`src-tauri/src/git/ignore.rs`).
  `git check-ignore` opens each folder's `.gitignore` by path: run in the worktree, an
  agent that swaps a parent folder for a symlink in the right moment makes git read a
  `.gitignore` outside it (git's no-follow open covers only the last part of the path),
  and a FIFO named `.gitignore` blocks git. So while ClueDiff walks the worktree, it
  copies each folder's `.gitignore` through its folder handles into a private folder
  tree that mirrors the worktree's folders, and `check-ignore` runs there, with the
  view's copy of `info/exclude` and a copy of the user's own `core.excludesFile` (from
  the global or system config, else git's default `~/.config/git/ignore`; never the
  repository's), named with `-c`. That one is the user's file, so a symlink is followed
  (dotfile managers link it), but it is opened without blocking; a relative path, or
  one inside the compared worktree, is read like a `.gitignore`. Git gets an empty
  object folder of its own: matching rules needs no objects. In a sparse checkout, a
  `.gitignore` that isn't on disk is read from the index, as git does, and hashed again.
  As with git, a `.gitignore` that is a symlink gives no rules (git warns). A
  `.gitignore` (or excludes file) that is a FIFO, device or folder, has more than one
  name (a hard link can lead outside the worktree), or is over 5 MiB fails the
  comparison at once; so do more than 64 MiB of `.gitignore` files and excludes file
  together, or more than 1,000,000 folders in the private copy. The copy is needed only
  during the walk, so a background thread deletes it then (about 360 ms of deleting for
  `rust-lang/rust`, which quitting would otherwise do on the main thread).
- **Ignored files: names only, and only on request.** `changed_files` takes
  `showIgnored` (off when left out); only with it does the walk collect them, and the
  reply's `ignored` names each worktree side's ignored files and folders, as `git status
  --ignored` lists them: an ignored folder is one line (`node_modules/`), and so is an
  untracked folder that holds only ignored entries (`logs/` for a folder of `*.log` files;
  empty folders and FIFOs don't count). A folder an ignore rule matches that holds tracked
  files is listed instead, as git does: its untracked entries are all ignored, so they are
  named without asking git, and an untracked folder there is one line. The names come from
  the same walk that finds untracked files, so git doesn't scan the worktree for them (`git
  ls-files --ignored` would, see above), and an untracked ignored folder is never walked.
  So, unlike git, such a folder is named even when it is empty or holds only a FIFO. On its
  own side an ignored file is never read and never compared, so `file_contents` refuses it
  and nothing ignored reaches an agent's prompt; the only ignored files ever read are
  `.gitignore` files and the user's excludes file, for their rules. The same path can still
  be a change when the other side tracks it (e.g. a deleted file), with that side's
  content. **Size limit** (`IgnoredLimits` in `git.rs`): each worktree side keeps at most
  10,000 names and 1 MiB of labels, the first ones in git's order. The limit applies after
  grouping, so a folder of 100,000 ignored `*.log` files is still one name (`logs/`): the
  main walk visits those entries for the comparison anyway, so it has no limit of its
  own. The extra walk through ignored folders that hold tracked files (done only for
  names) stops after visiting 100,000 entries, tracked ones included, and reads no further
  folder once none is left, so its work is bounded; each folder it reads is still covered
  by the request's deadline, like the main walk's. After such a cut the names kept aren't
  the first ones. The reply's
  `ignoredCutShort` says per side whether and why the list was cut (`limit` or `walk`,
  else `null`). The labels are made inside the comparison's request, under its deadline.
  The Files tab's **Ignored** toggle asks for them (off on every repository opened).
- **Browsing B ("All") reads only the comparison's own trees.** `folder_entries` lists
  B's folders of a kept comparison, a few per call (the Files tab asks for the top and
  each open folder), and `unchanged_file` reads one of B's files that the comparison
  didn't list as changed (so A has the same); both live in `src-tauri/src/git/browse.rs`.
  Nothing new is read from disk or from the repository's tree objects: B's trees come from
  the private git folder the file list came from (`Trees` in `git.rs`: checked copies of
  the revision sides' trees, now kept with the comparison instead of deleted after the
  diff) and from a worktree side's snapshot. A tree the repository plants under a
  folder's id later changes nothing (tested). An ignored file, an untracked folder holding
  a `.git` and an untracked hard-linked file are never in a worktree side's tree, so they
  can't be listed or read; a tracked hard-linked file shows with the content the index
  has, never the linked file's (tested). An id must be exactly what `file_id` makes for one path (so no `..`,
  `//`, a rename's NUL, or a byte written another way); a changed file, a folder, a path
  through a symlink, or a path B doesn't have is refused. The content is read like a
  changed file's: from the object store, hashed again, or again from disk through folder
  handles if the snapshot found it there (also in a worktree compared with itself). An
  unchanged submodule whose checked-out commit couldn't be read safely shows the reason.
  Limits: 500 folders and 1 MiB of folder ids per call (more is an error); 10,000
  entries per folder (then `cutShort`); 50,000 entries and 16 MiB of JSON per call,
  counted as JSON writes it (each listing's echoed id, then each entry's id and label: a
  deep folder's paths are long), past which the remaining folders come back `later`,
  unlisted, and the page asks for them again (a call always lists its first folder, with
  the bytes it would have alone, so the other folders' ids never cut it short: the
  answer can then pass 16 MiB by those ids); 500,000 folders in B. The page builds each
  call within both limits on ids (in UTF-8 bytes); a folder whose id alone passes 1 MiB
  is never asked for. Each entry's least cost (two bytes per byte of its path) is checked
  before its path is built, so a huge name or a deep folder never costs more memory than
  the budget, and changed files are matched by folder and name. Once a call has no
  entries left, the folders after it wait unread. A preview's id may be at most 16 MiB,
  and a refusal repeats only its first 200 characters. Modes are read as git reads
  them: any regular-file mode is a file (older git recorded e.g. `100664`); an unknown
  mode is an error that names only the start of the mode and of the entry's name. B's folders are listed once per
  comparison (`git ls-tree -r -d`). Each call then asks git for the sizes of the trees it
  needs (`git cat-file --batch-check`) and reads them in groups of at most 32 MiB (`git
  cat-file --batch`, whose answer is limited to that much), only while it can still
  return entries; a folder whose tree alone is larger is `cutShort`, unlisted. Records are
  read one at a time, checking the request's deadline as it goes. An error reading the
  kept trees asks for a Refresh. The page makes one call at a time per comparison, so
  open folders never fill the backend's request workers. Measured on a generated repository of
  65,000 files in 5,000 folders plus a folder of 10,000 files (release build, M3,
  `browse_cost`): first call 59 ms, then about 38 ms; the 10,000-file folder 39 ms
  (603 KiB of JSON); 200 folders in one call 39 ms; one unchanged file 77 ms. About
  28 ms of each call is the extra `git cat-file --batch-check` that reads the trees'
  sizes first (about 10 ms per call without it).
- **A worktree file is read only if it is tracked, or untracked and not ignored,**
  only under its own name, never through a symlink (at the end of the path or in a
  parent folder), and never from a FIFO or device. "Its own name": every part of the
  path must be spelled exactly as in its folder's listing, because opening a path also
  finds a file by another name: on a case-insensitive file system (macOS and Windows by
  default) a tracked `SECRET.LOG` opens an ignored `secret.log`, and Windows also opens a
  file by its 8.3 short name, without trailing dots or spaces, or a device (`CON`). On
  macOS, git converts the names it reads from disk (`core.precomposeUnicode`, its
  default there: `iconv` from "UTF-8-MAC" to "UTF-8", which composes decomposed accents
  but keeps e.g. the ohm sign `Ω`), because the disk may keep a decomposed form; then a
  name also matches the one entry that the same conversion, with the same system
  `iconv`, turns into exactly that name, and only if git's spelling opens that very
  file, as git checks a tracked file. Git's own name is never converted. Before any path
  is built, every `/`-separated part of git's path must be a name: not empty, `.` or
  `..` (an index file can hold `a/`, `a//b` or `a/./b`, which a path would turn into
  another file). Every disk access (metadata, listings, reads) then uses the spelling the
  folder lists, never git's, so the file system never resolves a name to another file.
  ClueDiff opens the worktree folder once, one part at a time from the top of its disk
  (a folder above it swapped for a link since fails too), and every folder and file
  below it relative to a folder it already holds open, without following a link
  (`src-tauri/src/git/disk.rs`): a part that is a link at that moment fails instead of
  being followed, even if it was a real folder a moment before. On Unix that is `openat`
  with `O_NOFOLLOW` and `O_NONBLOCK`, so nothing that opens can block. On Windows (no
  such calls in Rust's standard library) it is `NtCreateFile` relative to the folder's
  handle, which opens a symlink, junction or mount point as itself
  (`FILE_OPEN_REPARSE_POINT`, `OBJ_DONT_REPARSE`: Windows 10 1607 or later), and it is
  then refused; other reparse points, such as OneDrive's cloud files, lead nowhere else
  and are read as they are. The handles let others go on reading, writing, renaming and
  deleting, so the agent is never blocked. A folder that can't be listed is an error,
  not a folder of deleted files. On Windows a name ending in a dot or space, or naming a
  device (`CON`, `nul.txt`, `COM1`), is never opened: Windows would open another file or
  the device; nor is a name with `:`, which names a hidden stream of a file. A name
  shaped like a short name Windows makes (8.3 with a `~`, e.g. `ABCDEF~1.TXT`) counts as
  not there when the entry it opens has another long name: an agent can make it another
  file's short name after the listing. Where Windows can't give the long name (e.g. a
  network drive with a folder above the worktree the user can't read), such a name fails
  the comparison. A network or drive error is an error, not a missing file. Every file
  read is checked, on its open handle, to be the one listed before (same disk and file
  id; on Windows the volume serial number and file id), since an agent may be changing
  files while ClueDiff reads. On FAT a file id names a folder entry's place and can come
  back for another file; FAT has no links of any kind, so that only lets an agent's own
  file pass for another. A hard link is no symlink: a worktree file can be another
  name for a file outside the worktree, and no open can tell them apart. So a file or
  symlink with more than one name is never read, even if it gains the second name after it was listed: a
  tracked one keeps the content the index has, an untracked one is left out, and the
  page names both under "Not compared". A symlink is checked again after its target is
  read: still the one listed, with one name; on Windows the target is read from a
  handle checked first to be that link. Git metadata ClueDiff reads (index, `HEAD`,
  refs, config, `info/exclude`, `.git` and `commondir` pointers, worktree records) with
  more than one name fails the comparison (the link count is read from the open handle,
  on Windows too): git never leaves one so, and an agent can write in a main worktree's
  `.git` folder. In a preview, files over 5 MiB come back as "too large", binary
  files as "binary".

- **Minimal Tauri permissions.** Every app command is listed in `build.rs`, and the main
  window may call only what `capabilities/default.json` grants: the app's own commands,
  and one core permission, `core:window:allow-close` (⌘W with no repo tab open closes
  the window; the app's menu leaves ⌘W to the page, see `src-tauri/src/menu.rs`). No
  shell, filesystem or opener plugin. To add a command: register it in `lib.rs`, list it
  in `build.rs`, and grant `allow-<command-name>` in the capability. Grant only commands
  the UI calls. The setup panel uses `listen_menu`, `use_with_agents` and `plugin_status`
  to display the options. Its buttons call `install_command`, `remove_command`,
  `install_plugin` and `enable_codex_handler`. Only `plugin_status` and `install_plugin`
  take an argument: which agent.
  Other commands outside read-only git include the following. `ask_why` and `stop_ask` start and
  stop the user's Claude Code or Codex, `ask_agents` looks for them and
  `choose_ask_agent` saves the user's choice in the settings file (see "Ask why" below); `watch_sides` watches folders (see "Refreshing on its own") and reports
  through a channel the page passes in, so the window needs no event permission;
  `pick_repo`
  opens the system folder picker (the `rfd` crate) and returns only an id and the
  picked path; `listen_opens` hears, through a channel, of folders another program asked to
  open; `review_worktree` opens a checked worktree and `change_count` previews
  its file count without keeping the comparison. `open_repos` lists the repo tabs, and `close_repo` and `show_repo` change
  them and save them in the settings file; `choose_git` opens the same picker for a file, checks the git picked and
  saves the choice, and `use_automatic_git` forgets it (see "Which git the app uses").
  It replaces
  `tauri-plugin-dialog`, which would add `tauri-plugin-fs` and a dialog API whose options
  the page controls. Add individual core permissions (e.g. `core:event:allow-listen`) only when
  the UI needs them, never `core:default`.
- **Refreshing on its own** (T160, `src-tauri/src/watch.rs`, `src/autoRefresh.ts`). The
  app stays open while agents work, so it watches what it compares: the worktrees of the
  worktree sides, checked as a comparison checks them, and the repository's shared git
  folder, for moved branches (the git folder alone while there are no sides yet, e.g. a
  repository with no commit). `watch_sides` starts one watch per call and replaces the
  last (a slow call that finishes after a newer one is dropped). With repo tabs, only the
  tab shown is watched: a tab not shown refreshes once when shown again, after its watch
  is back (or has failed), so a change made while the watch starts isn't missed (its kept
  comparison may also be gone by then, see `comparisons.rs`), and closing the last tab
  stops the watch. Decisions and why:
  - **`notify` 8.2** (FSEvents on macOS, ReadDirectoryChangesW on Windows; on Linux only
    its event types, see below), not 9.0, released two weeks before (21 Nov 2026) and adding one more crate;
    our own debounce, not `notify-debouncer-full`. Checked on 7 Dec 2026: 219 M downloads,
    CC0-1.0, 4 new crates in the lock file, none compiled with a build script on our
    platforms, `cargo audit` with no new finding.
  - **Only a signal.** An event is never read: the page compares again, as Refresh does.
  - **Our own inotify watcher on Linux** (T311, `src-tauri/src/watch/linux.rs`). inotify
    watches one folder, not what is below it, so each folder takes a watch, and `notify`
    adds them by path: a folder an agent swaps for a symlink at that moment would be
    watched wherever the link leads. ClueDiff opens each folder as a comparison does
    (relative to the one above, no link followed) and adds the watch to that open folder,
    named as `/proc/self/fd/<n>`. inotify takes no handle, and this is the system's own
    link to it, so no name is looked up. Without `/proc` the page polls. The watch is
    added before the folder is listed, so a folder made in between isn't missed. On any
    folder made or moved, the watches known at its path are dropped and what is there now
    is gone through again, once for all the events read together, whatever their order. Tested by swapping a folder
    for a link just before and just after it is opened, and reading from the system
    (`/proc/self/fdinfo`) which folders are watched. 15,151 folders holding 120,000 files
    take 0.44 s to start on a Linux laptop (release build, files in the system's cache).
  - **ClueDiff's own reads never count.** Each comparison opens every file it hashes;
    counted, each refresh would start the next. On Linux they aren't even asked for.
    Access events don't count, and in the git folder only what a comparison or a listing
    reads: `HEAD`, `index`, `packed-refs`, `refs/`, `reftable/`, `config`, `shallow`,
    `info/exclude` and `worktrees/<id>` (all but its reflogs); not objects (the view
    hard-links them, changing their link count), reflogs or git's `.lock` files (git
    renames them into place, and the rename counts). On Windows a folder "modified"
    doesn't count either: Windows says so when a file in it is read (its access time).
    Whether the path is a folder is looked up through the watched folder, opened for that
    lookup as a comparison opens a worktree and closed again (a watch holds no handle of
    its own), never by the path the event names (an agent could have swapped a folder on
    it for a link leading elsewhere). The git folder itself created, moved or removed
    counts.
    Tested with real comparisons of watched worktrees: no signal; a commit in one: one.
  - **Symlinks aren't followed**: a link to `/` in a worktree would make inotify add a
    watch for every folder of the disk. **On Linux, at most 20,000 folders** are watched
    at any time, those made later included: each takes one of the inotify watches the
    user's other tools share. Finding them looks at no more than 200,000 entries, in all
    the watched folders together at the start (within the request's time) and for each
    folder made later (within 30 s). Past a limit the page polls. A watched folder moved
    or removed (e.g. the git folder) makes the page poll too.
  - **Debounce in Rust**: 1.5 s after the last change, at least every 10 s while changes
    go on, so a build or an agent writing many files doesn't flood the page (tested:
    50 files every 10 ms for 2 s, with a 1 s maximum wait, give 2 to 4 signals). However
    many events come, the watcher keeps one small state, not a queue.
    **One automatic refresh at a time in the page**: signals while one runs make one
    more after it; while the window is hidden, none
    runs, and one runs when it is shown again.
  - **The open file doesn't change under the reader.** The lists reload; the viewer keeps
    what it shows until the new content has loaded. The same content lets go silently; a
    different one, a file no longer in the list, a refresh that failed, or a file that
    can't be read again, shows a note with **Reload** (which, after a failure, compares
    again). Picking another file or other sides, switching All / Changed, or
    pressing Refresh, lets go too.
  - **A channel, not events**: `watch_sides` takes a Tauri `Channel`, so the window
    needs no event permission (an event listener would need `core:event`).
  - **Polling as the fallback**: if the watch can't start (e.g. Linux's watch limit, a
    network drive, too many folders on Linux), or the system reports an error or dropped
    events later, the page refreshes every 10 s and says why under the toolbar. On Linux
    dropped events don't end in polling: all the watches are added again, at most every
    10 s, and the page refreshes after (if that fails, the watcher ends and the page polls).
- **Commands don't block the main thread.** Tauri runs a command without `async` on the
  main thread, so commands are `async` and run git in `spawn_blocking`.
- **Strict CSP**, set in `tauri.conf.json`: the built app allows only its own files and
  Tauri's IPC origin. `devCsp` adds inline styles and the Vite websocket for
  `tauri dev` only.
- **CodeMirror's styles use a nonce, not `'unsafe-inline'`.** CodeMirror adds `<style>`
  tags at run time, which the strict CSP blocks. Tauri gives every `<style>` tag in
  `index.html` a random nonce on each load and adds it to `style-src`, so `index.html`
  has an empty `<style></style>`; `src/cspNonce.ts` reads its nonce and CodeMirror puts
  it on its own tags. Keep that empty tag. `tauri dev` doesn't show a missing nonce (its
  `devCsp` allows inline styles): check with the debug build above.
- **Diff renderer: CodeMirror 6 merge view** (`@codemirror/merge`), not Monaco: about
  1.5 MB installed instead of about 80 MB, no web workers, and it works under the strict
  CSP. Both sides are read-only editors that keep a real selection: "ask why" reads
  which lines it covers. A long detailed diff gives up after 2 s and falls back to a rougher
  one. CodeMirror packages are pinned to exact versions, with `overrides` in
  `package.json` for their shared dependencies.
- **Syntax colours from the Lezer parsers, not the `@codemirror/lang-*` packages.**
  `src/syntax.ts` wraps the parsers (`@lezer/javascript`, `rust`, `python`, `json`,
  `css`, `markdown`) itself: a read-only diff needs no autocompletion or linting, so this
  adds 6 packages instead of 17. Each parser is its own chunk of the build, loaded
  with `import()` the first time a file needs it; the chunks are the app's own files, so
  the CSP allows them. The colours are the five `--syntax-*` tokens of the design, and
  CodeMirror's style tag carries the nonce like the rest. A diff whose larger side is
  over 512 Ki characters stays plain: a parser reads a file from the start, and for a
  2.5 MB file that took 1.4 s of work in 100 ms steps that delayed clicks and scrolling
  (0.27 s for a 0.48 MB file). To add a language, add its Lezer parser (pinned, after the
  security check) and an entry in `LANGUAGES`. When a side's file changes, it gets the
  new parser at once if loaded, else plain text until it loads, never the earlier file's
  parser; that choice is `switchLanguage` in `src/syntax.ts`, not the component, so it is
  tested on plain `EditorState`s (the tests have no DOM, which `EditorView` needs).

- **Ask why: the user's own Claude Code or Codex, without tools, outside the repository** (T330;
  Codex since CD-403; a preview in 1.0, T292: the card says "Preview"). Selecting lines in a diff offers "Ask why"; the answer is a
  reconstruction from what the agent is sent, not the memory of the agent that wrote the
  change, and the card says so.
  - **What is sent**, read by the backend from the kept comparison (`git/context.rs`),
    never taken from the page: the file's names (the first 2 KiB of each: a git tree
    doesn't limit a name's length), the selected lines (at most 400 lines and 32 KiB), the file's diff (`git diff --no-index -U3` on private copies, as the
    line counts; at most 48 KiB, the hunks nearest to the lines first), the file around
    the lines (the whole file up to 32 KiB, else about 150 lines each way) and B's
    commit message (at most 8 KiB; only when B is a commit and still the one the
    comparison read; for a worktree the agent is told the changes may be uncommitted).
    For a whole pull request (T320), its title (at most 1 KiB) and description (at most
    8 KiB) go instead of that message: its newest commit's would explain only a part.
    `pulls.rs` keeps every version GitHub's lists gave, with a number the page sends back
    to open the pull request; opened, it keeps that version, the one on screen, also when
    the description is edited meanwhile. HTML comments are left out, as on the page: a stranger could hide text for the
    agent there. (A code block's language and a link's title, which the page doesn't show
    either, do go.)
    The page sends only the comparison, the file id, the side and the line numbers, so
    it can't make the backend send another file, and an ignored file is never part of a
    comparison's changed files. The Rust line split mirrors CodeMirror's (`\r\n`, `\r`,
    `\n`), so the page's line numbers mean the same lines; to pick the nearest hunks
    they are converted to git's numbers, which are lower in a file with lone `\r`s (git
    ends a line only at `\n`). Nothing is sent before the
    user presses "Ask Claude Code" (or "Ask Codex") in the card, which says what will be
    sent and to which agent.
  - **The repository can't steer the agent's command line or tools.** The one place that
    starts it is `ask/agent.rs`: `claude -p --tools "" --strict-mcp-config --safe-mode
    --restricted --disable-slash-commands --no-session-persistence --permission-prompts
    none --output-format json --model sonnet --system-prompt <ClueDiff's fixed text>`, the prompt on
    standard input, in a new empty folder (`ask-…`) of ClueDiff's private folder, with
    only `HOME`, `USER`, `LOGNAME` and the system `PATH` in its environment. So: no
    shell, file, web or MCP tool; no hooks, plugins, skills, `CLAUDE.md` or settings of
    the user or of a folder; no file name or content on the command line; no API key
    from the environment (the user's Claude Code sign-in is used; `--bare` would be
    simpler but accepts only an API key). The worst a steered agent can do is answer
    wrongly. Tried with Claude Code 2.1.337 from a Finder-like environment: with
    `--tools ""` alone, a hook in the `.claude/settings.json` of the folder it starts in
    **ran a command** (`claude -p` skips the folder-trust question), and the user's own
    hooks and plugins ran too; with `--safe-mode --restricted` none did, and the prompt
    went from 10,904 to 2,256 input tokens (665 with our own system prompt). When
    changing these options, repeat that trial; the fake agent in `agent.rs`'s tests
    checks only what ClueDiff passes. `--model sonnet` (T292) was tried with Claude Code
    2.1.340 and all the other options: it answered with `claude-sonnet-5-5`.
  - **Codex: tools turned off, the user's files hidden, stopped at any tool call** (CD-403,
    `ask/codex.rs`). Codex has no option to run without tools (codex-cli 0.177.4, 13 Dec
    2026), and its `--sandbox read-only` doesn't stop reading: in a trial from an empty
    folder, its shell read a file outside that folder, and it listed 382 tools, among them
    the account's connectors (GitHub, with write actions), web search and sub-agents, even
    with `--ignore-user-config`. So each run has three safeguards:
    1. **Tools off.** `codex exec --json --color never --sandbox read-only --ephemeral
       --ignore-user-config --ignore-rules --skip-git-repo-check`, then `--disable` for 17
       features (`DISABLED_FEATURES`: the shell, unified exec, code mode, apps, plugins,
       hooks, sub-agents, image tools, browser and computer use, …), `-c
       model="gpt-6.2-sol"`, `-c web_search="disabled"`, `-c
       model_reasoning_effort="low"`, ClueDiff's fixed text as
       `-c developer_instructions=<TOML string>`, and `-` (the prompt on standard input).
       With these, every attempt to read a file, write one or list MCP resources failed
       ("code-mode host is disabled"), also from a sub-agent it could still start. A
       feature this Codex doesn't know is an error ("Unknown feature flag"), so a run never
       goes on with one ignored; the card then says to update Codex. This is a list of what
       to block: a later Codex can add a tool it doesn't name.
    2. **The system hides the user's files** (macOS): Codex is started by
       `/usr/bin/sandbox-exec -p <rules> <codex> …` (`sandbox_profile`). The rules refuse
       every read and write of a file, then allow back only:
       - reading a few system folders (`SYSTEM_READS`: `/System`, `/usr/lib`,
         `/usr/libexec`, `/usr/share`, `/usr/bin`, `/usr/sbin`, `/bin`, `/sbin`,
         `/private/etc`, `/private/var/db/timezone`), four devices (`DEVICE_READS`:
         `/dev/null`, `/dev/zero`, `/dev/random`, `/dev/urandom`) and the program file;
         writing `/dev/null` and `/dev/dtracehelper`. Not `/usr/local`, `/Library` or the
         rest of `/private/var/db`, which can hold the data of programs the user installed
         (e.g. an Intel Homebrew database), nor the rest of `/dev`, which holds the user's
         open terminals (reading one takes what is typed in it). `/System`
         doesn't open the user's files through `/System/Volumes/Data`: the sandbox matches
         the path it resolves (tried with a file in the home folder and one in `/tmp`);
       - reading and writing the ask's empty folder, which is also Codex's `TMPDIR`, and
         where its databases and logs go (`-c sqlite_home=… -c log_dir=…`), so it opens
         none of the user's;
       - reading and writing, in `~/.codex`, only `auth.json`, `auth.json.lock`,
         `auth.lock` and `installation_id` (`CODEX_FILES`, tried one file at a time), and
         the `.auth-<random>` file a sign-in refresh writes before renaming it onto
         `auth.json` (0.177.4's way; a fake Codex does the same in a test, a real refresh
         wasn't tried).

       Everything else in `~/.codex` stays closed: past sessions, `history.jsonl`, its
       databases (also Codex Desktop's `sqlite/`), memories, settings, `.env`,
       `AGENTS.md`, worktrees. A file's details (that it exists, its size) can be read
       anywhere; folders can be listed only in the allowed system folders, the ask's
       folder and the top folder `/`. The home folder, the ask's folder and the program must resolve to real
       paths (the rules match the path the system resolves), and a `~/.codex` that is a
       link is refused, since it could point to anything; a path with a control character
       or a `"`, or that isn't UTF-8, fails the ask instead of being escaped. The rules
       hold for everything Codex starts, sub-agents included. Tried with `head` under the
       same rules: refused for a file in `/tmp`, `/Users/Shared`, `/Volumes`,
       `~/development`, `~/.ssh` and Codex's history, databases and `.env`, also from a
       child shell; through ClueDiff's code, Codex signed in and answered (5.1 s). Still
       readable: Codex's sign-in (`auth.json`), its installation's random id and system
       files. The network stays open, since Codex needs it: if safeguards 1 and 3 both
       failed, a tool could at most send those somewhere. A test with every tool on and
       Codex's own sandbox off wasn't run (the session's safety check refused it).
       `sandbox-exec` is deprecated by Apple but still shipped and used (Codex itself uses
       its rules for its shell); there is no such sandbox on Linux, so ClueDiff offers
       Codex on macOS only.
    3. **Only messages are allowed.** `check_event` reads Codex's events as they arrive,
       and anything but the run's own start, end and errors and the agent's messages and
       reasoning (a command, a file change, an MCP or web call, a sub-agent, a plan, a
       line that isn't an event, and Codex's warning that it dropped events) kills its
       process group, with an error that names it. It also does while the output is
       collected, so a child holding a pipe open can't keep a refused run going, and
       output past the 1 MiB cap stops the run at once. Codex writes these events after
       the fact (a sub-agent is reported once it exists; review of PR #88), so this is a
       quick stop and a clear error, not a wall: a tool may run, under 1 and 2, before it
       is seen.

    Without a sign-in Codex writes "Error: Not logged in" on standard error; the card says
    to run `codex login`. An answer counts only when the turn completed (`turn.completed`)
    and Codex exited with 0, and never a message marked as commentary: an interrupted
    turn has no last event, and what it wrote on the way isn't shown as an answer. When
    updating the tested Codex version, repeat the trial: list its features (`codex
    features list`), turn off any new one that adds a tool, check from an empty folder
    that a file in the home folder can't be read, and if an ask fails with "Operation not
    permitted", find the file the new version needs (in `~/.codex` or a system folder)
    and add it to the sandbox's lists (`CODEX_FILES`, `SYSTEM_READS`). Decided on 13 Dec 2026 (CD-403), instead
    of keeping Codex for 1.1: it can't run without tools, but with these safeguards a
    steered Codex can't open the user's files. What it can still reach is what the
    sandbox allows above: Codex's sign-in (read and write), its installation id and system
    files, with the network open; if safeguards 1 and 3 both failed, a tool could send
    those somewhere. The system sandbox was added after the review of PR #88, and narrowed
    over four review rounds.
  - **Which agent:** `Agent::find` looks for each (`ask_agents`, each time a card opens,
    so one installed while the app runs counts). One found: the card asks it. Both: the
    card shows a "Claude Code | Codex" switch, and the choice is saved in the settings file
    (`askAgent`; an unknown value reads as none, so the other settings still load).
    None: the card says to install one, and shows why one that is there isn't started
    (someone else could replace it). The page sends the agent with each ask.
  - **The prompt marks the repository's text as data** (`ask.rs`): each piece is between
    `BEGIN DATA <nonce>` and `END DATA <nonce>` lines, with a 128-bit random nonce per
    ask that the repository can't guess; the user's question comes last, outside the
    blocks. A pull request's title and description are marked the same way. This lowers the
    chance that text in a file or a commit message is taken as an order (in two trials it was reported, not obeyed); the protection that holds is
    the missing tools.
  - **Finding the program without a shell:** an app started from Finder has only the
    system `PATH`, so `Agent::find` looks in `~/.local/bin`, `~/.claude/local`,
    `/opt/homebrew/bin` and `/usr/local/bin`, then the absolute folders of the `PATH`,
    for an executable file named `claude` (for Codex: `codex` in the same folders but
    `~/.claude/local`). It takes only one whose owners and permission
    bits let nobody else on the computer replace it (`look`, `resolve` and `guarded`
    in `program.rs`). The path is
    walked from `/` one name at a time, following each symlink where it stands, in a
    folder's name as in the file's (installers make `claude` a link): every folder
    really passed through, every link and the file itself must be owned by the user or
    root, and not writable by others or by a group. The program is then started by
    that real path, so nothing in between is read again, and only if the system lets
    the user execute it (a root-only `claude` is passed over for the next place). A folder or file on a
    macOS volume that ignores ownership (usual for external disks: every user sees
    every file as their own) is refused, unless the volume is read-only.
    Three exceptions: a folder with the sticky bit (like `/tmp`, where only a file's
    owner can replace it), a folder or file writable by an administrators' group (root's,
    and `admin` on macOS: Homebrew's `bin` is, and its members can become root), and, on
    Linux, one writable by the user's own private group (next point). A
    `claude` that fails this is passed over; if no other is found, the error names it, the
    first file or folder that isn't safe and, when others may write to it, the `chmod`
    that stops that.
    `git` goes through the same check (`git/which.rs`), the one the user chose too.
    This doesn't cover a `PATH` folder of the user's own inside a checkout (see "Known
    limits").
  - **The user's private group (Linux, CD-425):** Ubuntu gives each user a main group of
    their own and lets it write to every new folder (umask 002), so Claude Code's
    installer leaves `~/.local/share/claude` writable by that group. `private_group.rs`
    trusts a group only when `/etc/passwd` and `/etc/group` show that it is the user's
    main group, has no other member and is nobody else's main group, and
    `/etc/nsswitch.conf` shows that those files hold every account. Ubuntu also lists
    `systemd` and `sss` (SSSD, for network accounts) there from the start, so those two
    are fine while nothing is set up for them; with network accounts in use, or anything
    that can't be read, the group isn't trusted: most such sources can't list all their
    users. A folder with an access control list isn't trusted either: the group's
    permission bits then also stand for the other users the list names. Nor is one on a
    network disk, where the server decides who is in the group: only the usual local file
    systems count (`LOCAL_DISKS` in `program.rs`).
  - **Limits per ask:** 120 s, then the process group is killed (also when the agent
    itself has exited and only a child of it still holds its output open; Stop does
    the same, and a Stop that comes before the agent starts means it never starts).
    After a whole answer, whatever the agent left running in its group is killed too; output read up to
    1 MiB; the answer shown up to 64 KiB (then marked as cut short); the question up to
    2,000 characters. One ask at a time: the page numbers its asks, a new ask stops the
    one before, and `stop_ask` stops only the ask it names. The backend tells its asks
    apart by their stop flag, not the page's number: a page loaded again starts
    numbering from 1 while an older ask may still be ending. A stale `ask-…` folder is
    removed at the next start, with the stale snapshots.
  - **The answer is short, and shown as text.** The fixed instructions ask for the most
    likely reason first, in 80 words at most, with code in backticks and no other
    formatting: the first answers ran to several paragraphs with bold labels. The agent
    doesn't always comply, so the card reads four marks and nothing else
    (`src/askAnswer.ts`): `` `code` ``, a fenced code block, `**bold**` and `*italic*`.
    The answer is only ever split into pieces of text, which React puts on the page
    as text inside `code`, `pre`, `strong` and `em`: never as HTML, and with no links,
    images or headings. A mark without its closing mark on the same line (within 400
    characters, so a long answer made of opening marks reads fast) stays as written.
    So does a `*` that isn't formatting (review round 4): stars open only at the start
    of the text, after a space or after an opening bracket or quote, and close only
    before the end, a space or punctuation, which leaves file patterns (`src/**/*.ts`),
    `x**2` and `a * b` alone. Code is found first, so a star inside it never closes
    the bold or italic around it. No Markdown package:
    one more dependency for four marks, and a full parser would read far more of an
    untrusted answer than the card should show.
  - **The process helpers are shared, the runners are not.** `process.rs` holds the
    wait, kill and capped read moved unchanged out of the git runner; the git runner's
    own loop wasn't touched, so its behaviour is the same.
  - **Copy for agent** (CD-390, `src/agentPrompt.ts`, `src/clipboard.ts`): under an
    answer, a button copies a prompt to paste into the agent and session the user picks
    (Claude Code, Codex, a terminal or an app), to ask more or have the code changed.
    ClueDiff opens nothing and picks no agent: that keeps it one small, agent-neutral
    feature (opening a terminal needs code per terminal; resuming a session means
    reading an agent's private session files). The prompt **points to the lines**
    (the folder opened, the file from the repository's top folder with its old name
    if renamed, A and B as they were when the question was asked, each revision with
    its full name or commit id since two labels can be the same, line numbers)
    instead of pasting them, since repository text is untrusted and the agent that
    gets it can edit files and run commands; the question and answer are quoted line
    by line, and every name shows its invisible characters (`visibleText`, once: the
    dropdown labels already have it), so a crafted file or branch name can't add
    lines of its own. In the PR tab it also names the pull request, gives a commit only by
    its id (never its message, a stranger's sentence), and says that the commits may not be
    in that folder, and that `gh pr diff` shows the whole pull request as it is now, so the
    lines go by the ids of A and B. The
    page's Clipboard API first (no Tauri plugin or permission), then the older copy
    command. The prompt always says the diff was read earlier and the files, branches
    or line numbers may have changed: the agent reads the files as they are, and a flag
    for when the diff is out of date would miss cases (a change after the ask, a
    Refresh in progress; Codex review round 2). Works
    in the demo too, where the prompt says the answer and the files are the demo's.
  - **Left for later slices:** Codex (its `exec` has a read-only sandbox but no visible
    switch to turn its shell off, so it needs its own design), streaming, follow-up
    questions inside ClueDiff (Copy for agent hands them to the user's agent), markers for earlier questions, dragging, resizing or pinning the card,
    asking about an unchanged file, and finding the program on Windows.

## Design

The look of the app (colours, fonts, spacing, corners, icons, light and dark themes) is
specified in [docs/design.md](docs/design.md). New UI follows it.

The product page (cluediff.com) lives in `site/`; the online demo at cluediff.com/demo/ is
the app built with the demo backend. How to run, build and deploy both, and their design
decisions, are in [docs/site.md](docs/site.md).

The git graph of the History tab (R0.5, T210) is drawn by a lane layout of our own, not a
library (`src/graph/`): why, the measurements and the choices made (commit order, lane
limit, colours) are in [docs/git-graph.md](docs/git-graph.md); its look is in
docs/design.md. The prototype and its benchmarks are in `prototypes/git-graph/`.

## Platforms

One codebase and one version number, with a separate package per system (decided on 15 Dec
2026, CD-428). Users of one system must not pay, in quality, speed or reliability, for
support of another, so:

- Each system is released when ClueDiff is good enough there; no release waits for another
  system.
- The feature lists may differ: what can't be made safe or good on a system is left out
  there.
- Code, dependencies and bundled files for one system are built only for it: `cfg` modules,
  target-specific dependencies in `Cargo.toml`, a Tauri configuration file per system.
- A feature is removed, or kept to one system, when that clearly improves the app for the
  users of the others.

The systems:

- **macOS:** the first release (R1.0).
- **Linux:** next (R1.1), after R1.0: one `.deb` for Ubuntu 26.04 (x86-64; Ubuntu 24.04's git
  is too old). It shares the Unix code paths, and their security checks, with macOS. It has
  the whole viewer and Ask why with Claude Code; not Codex (no system sandbox for it yet,
  see "Ask why" under "Architecture"), the `cluediff` command or the "Use with Claude Code /
  Codex" panel. Whether it gets pull requests isn't decided yet (16 Dec 2026).
- **Windows: paused** (10 Dec 2026). Every security check in the git core needs its own
  Windows version, and the remaining Windows work (temp folder owner check, ClueDiff's own
  folder picker, installer, signing, checks by hand on a Windows machine) is waiting for
  demand. A Windows build stops with a compile error (`src-tauri/src/lib.rs`), so no build
  ships without that work. The Windows code already written (`cfg(windows)`, mainly in
  `git/disk.rs` and `process.rs`) stays but is no longer built or tested in CI; the
  Windows notes in this README describe it as it was when CI last tested it: the git tag
  `windows-last-tested` marks that commit. To bring
  Windows back: remove the compile error, add `windows-latest` to the CI matrix, fix what
  fails, then finish the open Windows tasks.

## Known limits

The git core is a prototype:

- The History tab lists commits in `--topo-order` (the git graph needs it), and the app
  never uses git's commit-graph file, so each page of 200 walks the whole history: about
  50 ms at 12,000 commits, 400 ms at 83,000, several seconds at a million (T211 would walk
  once per branch tip).
- Each comparison reads and hashes every file of a worktree side, where `git status`
  trusts the times its index records (which an agent can fake): about 2.7 s for
  `rust-lang/rust` on an M3 (see "Speed on a large repository").
- The PR tab finds only a GitHub sign-in in `gh`'s usual settings folder
  (`~/.config/gh`), not one made with `GH_CONFIG_DIR` or `XDG_CONFIG_HOME` set: an app opened
  from the Finder doesn't get those variables. Run `gh auth login` without them.
- The Files tree groups files by their display label, so two folders whose labels match
  show as one folder row: `a` followed by the byte FF (not UTF-8, shown as `\xFF`; a
  commit made on any system can hold such a name) and a folder really named `a\xFF`.
  The files stay apart (each opens its own diff); only their folder row is shared.
  Ignored names are labels only, so two of them with matching labels share one row too,
  and an ignored name whose label matches a changed file's isn't shown. Under "All" such
  a shared folder row lists only the first folder's contents.
- Refreshing on its own counts changes in ignored folders too (`node_modules`, `target`):
  a build in the worktree refreshes at most every 10 s. Filtering them would need the
  ignore rules (see `git/ignore.rs`) for every change; not done until measured to matter.
  Whether WebKit (the Mac app) reports a hidden window when it is only covered by
  another one, and not minimised, was not checked: then it keeps refreshing.
  On Linux, a folder moved out of the worktree at the moment its watches are added can be
  watched until the event of the move is handled, right after; only refreshes come from it
  (nothing there is read). A folder that can't be listed (no read permission) makes the
  page poll. A folder above a watched worktree that is moved isn't noticed, nor a disk
  mounted over a folder already watched: the next Refresh shows it. A change made while the watch is still starting (on Linux, adding a watch to
  each folder can take a few seconds in a large repository) shows at the next change or
  Refresh. On Windows a watch the system stops
  silently isn't noticed, nor a folder whose permissions alone change.
- A repo tab is remembered by its folder's path, approved again at the next start and
  resolved again by each request, as a folder picked in the same run already was: if
  the folder is replaced by a link to another repository (which needs write access to
  its parent folder), the tab shows that repository without a new pick. Checking the
  folder's identity on each request was left out (Codex review of T170).
- A tab not shown can still finish the requests it had started (the rest of a batch of
  line counts, one comparison); it starts no new ones from its watch or poll. Ask why on
  a diff whose comparison was dropped meanwhile (4 are kept for all tabs) says "press
  Refresh", which works.
- Line counts in the Files tab are shown for the first 300 changed files only (see "Line
  counts"); a file past that, a binary or a too large file shows none.
- Content is compared without clean filters: Git LFS files compare as their real
  content, not the pointer.
- Folder paths and branch names must be UTF-8: a picked folder that isn't is refused,
  and a worktree folder or branch whose name isn't is left out of the A/B lists. File
  names inside a worktree can be any bytes (see "File names are bytes").
- On Windows, a file committed on Linux with a name that isn't UTF-8, with `\` or `:`
  in its name, ending in a dot or space, or named like a device (`CON`, `nul.txt`),
  can't exist on disk under that name, so a worktree side shows it as deleted.
- A worktree folder that holds listed files but can't be listed (e.g. execute-only
  permissions) makes the comparison fail with an error.
- A submodule's own changes ("dirty": modified or untracked files inside it) aren't
  shown, only the commit it has checked out: ClueDiff never reads a submodule's files.
- On Windows, an initialized submodule of a worktree side always shows as changed: its
  checked-out commit isn't read there yet (see "A submodule shows the commit it has
  checked out").
- A submodule whose git folder isn't inside the worktree's `modules` folder (e.g. a
  custom `submodule.<name>.gitdir`), whose `.git` path has a `..` after a folder name,
  that git can read only by following a symlink, or whose folder was renamed only in
  letter case, shows as changed with the reason, even if it didn't move. A file or
  symlink in its place named only in other letter case (`LIB` for `lib`) shows it as
  deleted; on a case-insensitive volume git shows a type change.
- On macOS, with `core.precomposeUnicode=true` left on for a volume that keeps Unicode
  forms apart (e.g. a repository moved there), an untracked file whose name the disk
  keeps decomposed isn't listed.
- A tracked file whose name on disk differs from git's other than by git's own macOS
  conversion (e.g. only in letter case: `README.md` to `Readme.md` on macOS) shows as
  deleted; `git status` shows it as unchanged.
- A file git reports as over 64 MiB shows no size, only that there is no preview:
  ClueDiff can't check a size it doesn't read (see "A preview shows only the object the
  comparison listed"). A small worktree file under such an object is still read again
  from disk and shown.
- A repository can make two unrelated files show as one rename (git scores renames by
  content, which the repository can swap). The preview still shows both real files.
- Comparisons copy the revision sides' trees (and a sparse index's folders) through
  git's 64 MiB output limit: a repository whose trees take more than that can't be
  compared.
- Ignore rules are the repository's own (`.gitignore`, `.git/info/exclude`) and the
  user's (`core.excludesFile`): an agent can hide a new file from the list with them. So is
  `core.ignoreCase`: set on a disk that tells letter case apart, it hides a new file
  named like a tracked one in another case (`Readme.md` next to `README.md`), as git
  does.
- An untracked folder that holds an entry named `.git` (a nested repository, or a fake
  one) isn't compared: the page names it under "Not compared". So isn't a file with more
  than one name (hard links), e.g. one a tool shares between folders to save space.
- The hard-link check is a check, not isolation: an agent that removes and adds a link
  at exactly the right moments, in a race it may win now and then, can still get a file
  outside the worktree read, or (on Unix, swapping a symlink out and back between the two
  checks) the target of a symlink outside it. On Linux the default `fs.protected_hardlinks` already stops
  hard links to files the agent can't read or write itself; macOS has no such guard.
  Strict isolation needs a sandbox that stops the agent from hard-linking files from
  outside its worktree.
- The worktree is checked by its path, then opened again by that path, without following
  a link: an agent that can write in the folder holding the worktree can move another
  real folder into its place in between, and that folder is read as the worktree. Such
  an agent could as well move that folder into the worktree.
- A worktree that changes while it is read gives a mix of moments: a folder ClueDiff
  already opened is read as it is, even if the agent swapped it for another since, and a
  file deleted and written again meanwhile can show as deleted. Refresh reads it again.
- A repository copied with hard links (`cp -al`, `rsync --link-dest`, some backup
  tools) can't be compared: its git metadata has more than one name, which ClueDiff
  refuses. `git clone --local` is fine: it hard-links only object files, which ClueDiff
  never reads itself. For the same reason, an object file that is also a name for a file
  outside the repository is still given to git: an agent can hard-link another
  repository's object file on the same disk into the object store, and git reads it like
  its own (only a valid git object is readable this way; on macOS, even one the agent
  can't read itself).
- A worktree on a disk that tells letter case apart, compared from a private folder on
  one that doesn't (macOS's default), can't be compared if it holds a folder and another
  folder or file whose names differ only in case (`Docs` and `docs`, `BUILD` next to
  `build`): in the private copy of its ignore rules they would be one, so the comparison
  fails.
- A `core.excludesFile` inside a compared worktree is read without following symlinks:
  ClueDiff resolves the folders of its path from the top until one leads to the
  worktree, so any spelling of the worktree's path counts. One gap: a symlink of the
  user's into a worktree subfolder that the agent has swapped for a symlink leads
  outside before the worktree is recognised, and the file there is read.
- Some further hardening is still open and tracked in the project's task list.

The diff viewer is a first version:

- Syntax colours cover TypeScript, JavaScript (with JSX), Rust, Python, JSON, CSS and
  Markdown, chosen by the file extension; other files, code blocks inside Markdown and
  diffs with a side over 512 Ki characters show plain text.
- A defaults to the local `main` branch, which may be behind `origin/main` if it was
  never pulled; pick `origin/main` in A to compare with the remote.

The History tab guesses what git doesn't record:

- A branch's base is the branch sharing the newest commit with it (ties to `main` or
  `master`, then local before remote). An older branch merged into it with a real merge
  (not a squash) can win that way: pick the base by hand in the line under the History
  header.
- A squash merge is found by files, not lines: the branch counts as merged while
  `main` (or `master`, local or remote) has the branch's version of every file the
  branch changed: content, mode (executable or not) and submodule pointers, including
  files changed inside the branch's merges. Once `main` changes one of those files
  again, it no longer does. A branch that merged `main` in counts the files that merge
  brought in too, so it is missed more often. A branch with more than 1,000 commits of
  its own is never checked. `git merge-tree`
  would find more, but git then refreshes the modification time of objects the
  repository already has (whole pack files included): a write, so it isn't used.
- Only `main` and `master` count as the branches others are merged into.
- The list and the diff show the worktree as it was when the list was made: press
  **Refresh** to see newer changes.

Ask why (a preview in 1.0):

- An ask is about the diff on screen. When the app refreshes on its own, a file that
  changed stays on screen until Reload, and an ask there reads the comparison that
  diff came from. Only the latest 4 comparisons are kept: on an older one the ask
  fails with "this comparison is out of date; press Refresh".
- Claude Code or Codex must be installed and signed in (`claude` once in a terminal, or
  `codex login`).
  Without a sign-in, Claude Code answers "Not logged in · Please run /login" with
  `api_error` `no_credential` (2.1.340, tried with an empty `HOME`); the card says to run
  `claude` in a terminal and sign in instead (`NOT_SIGNED_IN` in `ask/agent.rs`). Not
  available on Windows yet; on Linux only tried from a test, not in an installed app. An
  API key or a proxy set in the environment isn't passed on, so an ask behind a proxy that
  Claude Code doesn't know from its own settings fails.
- ClueDiff always asks for Sonnet (`--model sonnet`), whatever the user's Claude Code uses
  by default, and the card names it. The alias follows the newest Sonnet without an app
  update. Sonnet is fast enough for an answer of about 80 words and uses less of the
  user's quota than Opus (decided on 8 Dec 2026, T292). Each ask uses that account's quota.
  An organisation's model allowlist can make Claude Code answer with another model; the
  card still says Sonnet (ClueDiff doesn't read which model answered).
- Codex is always asked for GPT-6.2-Sol (`MODEL` in `ask/codex.rs`), with little
  reasoning (`model_reasoning_effort = "low"`), and the card says "Codex (GPT-6.2-Sol)".
  Codex's default would be its newest and most capable model (GPT-6.3-Astra on 13 Dec
  2026), which uses more of the user's quota; GPT-6.2-Sol is the one Codex calls its
  "fast, go-to model for coding and everyday work", as Sonnet is for Claude Code
  (Elisa's decision, 13 Dec 2026). Codex has no alias that follows a family, as `sonnet`
  does: when OpenAI retires GPT-6.2-Sol, or an account isn't offered it, Codex fails the
  turn ("The '…' model is not supported …") and the card adds that ClueDiff needs an
  update. Then move `MODEL`, `SETTINGS` and `agentWithModel` in `src/ask.ts` to the next
  model of the same kind (`~/.codex/models_cache.json` lists them with a description).
  One real ask through ClueDiff's code took 4.6 s with Codex's default model, and 3 s
  for GPT-6.2-Sol in a trial by hand (codex-cli 0.177.4).
- Codex was tried with codex-cli 0.177.4 only. A later version may add a tool that the
  features turned off don't cover: it still can't open the user's files (the system
  sandbox), and an ask where Codex uses it stops with an error that names it, until
  ClueDiff turns it off too. A version that doesn't know one of the
  features doesn't start an ask at all (the card says to update Codex).
- Codex runs with `--ignore-user-config`: the user's `~/.codex/config.toml` (model,
  provider, proxy, where the sign-in is kept) isn't read, so a Codex that signs in only
  through settings there may fail. Its sign-in in `~/.codex` is used. Codex tries to load
  `~/.codex/.env` and `~/.codex/AGENTS.md` too, but the sandbox refuses both: a proxy or
  other variable set in that `.env` isn't used for asks, and the environment is the four
  variables ClueDiff passes, plus `TMPDIR` (the ask's folder). Skills in
  `~/.agents/skills` aren't read either. A `~/.codex` that is itself a link (e.g. into a
  dotfiles folder) means no Codex asks: the card says why.
- A later Codex may need a file that the sandbox doesn't allow: its asks then fail with
  "Operation not permitted" until ClueDiff adds it.
- Codex is offered on macOS only: it runs inside the system sandbox, which ClueDiff
  sets up with `sandbox-exec` (see "Architecture"). A Codex that keeps its sign-in in
  the macOS keychain rather than in `~/.codex` wasn't tried inside the sandbox.
- A `codex` installed with npm is a Node script (`#!/usr/bin/env node`): with the system
  `PATH`, `node` isn't found. ClueDiff passes it over for a later folder, and if none is
  found, the card says to install Codex with Homebrew, whose cask installs the program
  itself.
- The answer comes whole, not as it is written (up to 120 s; 4.1 s in the one real
  ask through ClueDiff's code that was timed), and one ask runs at a time.
- The card shows `` `code` ``, code blocks, `**bold**` and `*italic*` in an answer; any
  other Markdown (a heading, a list, a link, a table) shows as typed.
- The 80 words asked of the agent are an instruction, not a limit ClueDiff enforces: an
  answer can still come out longer (up to 64 KiB, then it is cut short).
- The agent sees one file: the selected lines, that file's diff and B's commit message (or
  a whole pull request's title and description).
  It doesn't see the other changed files, the earlier commits or the session that made
  the change, so "why" is its best reading of that.
- The card names B's commit message among what is sent only when B is a commit: a
  worktree has none (`Asker.reason`, set in `App.tsx`).
- ClueDiff looks for `git` first, and for `claude` after the usual install folders, in
  the `PATH` it was started with. A `PATH` folder inside a checkout the user owns (an activated
  `.venv/bin`, say) is the user's own, so a program an agent put there would be
  started. From Finder or the Dock the `PATH` is the system's only.
- When a repository that couldn't be read reads fine again (a Refresh, or refreshing on
  its own) while the file picker of **Change git…** under its error is open, the git line
  goes away: a git picked then that can't be used is refused without a message.
- The check of who could replace `claude`, `codex` or `git` reads owners, permission bits and whether
  the volume ignores ownership. It doesn't read macOS access-control lists: an ACL
  entry that gives another account write access to the program or a folder on the way
  to it, set there directly or inherited from a folder above, isn't seen, so such a
  program is still started.
- On Linux, a `claude` or `git` in a folder writable by the user's own group (the default on
  systems with a umask of 002) is refused when ClueDiff can't tell that the group is
  theirs alone: network accounts (LDAP, Active Directory) are set up, say, or the folder
  has an access control list or is on a network disk. The message gives the `chmod` that
  fixes it. ClueDiff reads who is in the group from the account files, so it doesn't see
  someone who has the group in another way an administrator set up: with the group's
  password (`gpasswd`, only root can read it), from a login rule (`pam_group`), from a
  service that gives systemd accounts while it runs (`/run/systemd/userdb`), or in a
  program still running after they were taken out of the group.
- An ask still running when ClueDiff quits isn't stopped: with no tools it only ends
  its answer, which nobody reads. The card closes when another file is opened or the
  diff is rebuilt by a Refresh that changed the file; the ask is then stopped.
- After several newer comparisons (4 are kept) an ask about an old diff is refused with
  "this comparison is out of date; press Refresh".

## Licence

ClueDiff is free and open source, under the [GNU General Public License](LICENSE),
version 3 or any later version (`GPL-3.0-or-later`). You may use, copy, change, share and
sell it, also at work. If you give others a copy, changed or not, or a program that contains
ClueDiff's code, it must be under the same licence and come with its source code. Changes
that you use only yourself, or only inside your company, don't have to be published.
ClueDiff comes without any warranty. The licence's text is what counts, not this summary.

Copyright 2026 Elisa Battistoni.
