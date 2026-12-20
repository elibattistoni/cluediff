# Developing ClueDiff

How to set up a computer to work on ClueDiff, and run it from source.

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
  from Finder, may use another git than your terminal: see "Which git the app uses" in [build.md](build.md).

Then:

```sh
npm ci
```

npm may warn that it blocked an install script for `fsevents`, an optional macOS-only dev
dependency of Vite. The lockfile marks it with `hasInstallScript`, but the package ships
a prebuilt binary and has no explicit install hook, so nothing is missing.

## Setup (Linux)

For development only: there is no Linux release yet (see [platforms.md](platforms.md)). Tried on Ubuntu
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

Then `npm ci`, and the commands under "Run" and in [testing.md](testing.md). Ubuntu's default umask (002) makes
new folders writable by the user's own group, and ClueDiff starts a program from such a
folder only when it can tell that nobody else is in that group (see [known-limits.md](known-limits.md)). A
test that makes a folder or file for a program sets its mode itself, so that it passes with
any umask: CI's runners use 022 and don't show it.

## Run

| Command | What it does |
| --- | --- |
| `npm run tauri dev` | Desktop app with hot reload, real git. |
| `npm run dev:demo` | UI only, in the browser at http://localhost:1420, with fake data (demo backend), the same as the online demo at cluediff.com/demo/ (see docs/site.md): main against the agent worktree shows every change kind (added, modified, deleted, renamed, copied, type changed); copied only in the demo, since the desktop app lists an exact copy as added. `main` has 5,000 generated older commits, with topic branches merged back, to try the History tab's scrolling and git graph. |
| `npm run tauri build` | Builds the macOS app and disk image (see [build.md](build.md)). |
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
