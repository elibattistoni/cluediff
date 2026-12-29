# The ClueDiff user guide

How to use ClueDiff, for the people who use it: what each feature does and how to use it,
in plain words. This folder is the guide's source. The website's guide page,
cluediff.com/guide/ (CD-413), is built from it, and the app links to its sections
(CD-414).

The developer docs are in `docs/` (index: `docs/README.md`): setup, architecture, edge
cases. When a fact is in both, the guide says what the user sees and does, and the developer
docs say how it works.

This file is the outline (CD-411, 14 Dec 2026): the sections, their fixed anchors, and
how the guide is written. The sections themselves are written in CD-412.

## Writing the guide

### Who it's for, and the tone

- **Readers:** people who review what coding agents change. They know git branches and
  worktrees, and use Claude Code or Codex. They don't know how ClueDiff works inside.
- **Plain words:** short sentences; say what the user sees, presses and gets. No
  internals: no file names from the source, Rust, flags or settings keys, unless the user
  types them (e.g. `cluediff .`, a Terminal command).
- **The app's own labels**, exactly as shown, in bold: **Open repository…**,
  **Wrap lines**, **Copy for agent**. Menus with arrows: **ClueDiff → Use with Claude
  Code / Codex…**. Keys as on a Mac: ⌘R, Ctrl+X, Esc.
- **Names:** **Codex** is the agent, **Codex CLI** runs it in a terminal, and the
  desktop app where Codex chats run is **the ChatGPT app**. Never "Codex desktop" or
  "Codex app". **Claude Code** is the agent; its desktop app is "the Claude desktop app".
- **The `cluediff` command, said the same way everywhere:** a terminal command that opens
  ClueDiff on a folder or a file (`cluediff .`, `cluediff src/login.ts`). Claude Code and
  Codex run it for you, which is why their plugins need it first.
- **Steps first:** a section starts with what to press. Special cases (an agent's own settings
  folder, what exactly is counted) come at its end, under headings of their own.
- **One heading per problem** in `troubleshooting.md`: the message as the app shows it, in
  quotes, or what happens. Its fix goes right under it.
- **Facts only:** a feature that doesn't exist for an agent is said as a fact ("Codex has
  no button above the prompt"), with what to use instead.

### Files

- **One Markdown file per section**, named after its anchor: the section `#ask-why` is
  `ask-why.md`. Separate files let each section ship in its own pull request without
  conflicts.
- **Each file starts with one `#` heading**, the section's title, then `##` and lower for
  its parts. On the website the sections are one page, in the order of the table below;
  the build moves every heading one level down.
- **Then its steps:** after a short introduction, the file's first part is `## Steps`, what to do
  in a few words (see "Steps" below). The full text follows, under headings of its own; a
  picture can come before them.
- **Links between sections** point to the file: `[Ask why](ask-why.md)`, or a part of it:
  `[the card](ask-why.md#the-card)`. They work on GitHub as they are; the build turns
  them into links within the page.
- **One page, unique addresses.** On the website every section's address is its anchor
  from the table below, and every part's address starts with its section's anchor
  (`## Install` in `claude-code.md` becomes `#claude-code-install`), so a part never takes
  a section's address, nor another section's part's. The build turns
  `claude-code.md#install` into `#claude-code-install`, and fails on two equal addresses
  or a link to a missing one (CD-413). A part's address after its section's anchor is
  GitHub's for the heading, so a link that works on GitHub works on the page.
- **Links outside the guide** are full `https://` addresses (the README, the demo). A
  relative link to another file of the repo would work on GitHub but not on the
  website: the build stops on it.
- **No HTML** in the files: the build stops on it. Write a tag or a placeholder in
  backticks: `` `<path>` ``.
- **Pictures** go in `docs/guide/images/`, named `<anchor>-<what>.png` (e.g.
  `ask-why-card.png`), in the dark appearance (the website is dark), at 2×. Take them
  from the online demo (fake data, nothing private) where it has the screen. The demo
  has no app menus, start screen or Use with Claude Code / Codex panel, and shows
  prepared Ask why examples: take those from the desktop app, on a throwaway repository,
  with nothing private on screen (names, paths, accounts), or the panel as below. Each picture gets alt text
  that says what it shows. A few per section at most: the words must work without them.
  - **The demo's pictures** (CD-422) were taken from the demo run locally from `main`
    (`npm run dev:demo`), in Chrome with a 1280 × 713 px page at 2× in the dark
    appearance, after **Open the agent's worktree**, with the demo's "demo data" label
    hidden. The panel pictures (Files, History) are the left panel, 312 px wide, cut from
    the same window. Take a new one the same way, so they keep matching.
  - **Worktree picker** (`compare-worktree.png`): use the same demo viewport and
    a solid panel-colour backdrop for the capture. The centred dialog starts at
    a half pixel. Align its top to a whole CSS pixel before capturing its bounds
    so the crop includes the border without a strip of the diff behind it.
  - **The Ask why card** (CD-424) is from the desktop app: a development build with its own app
    data (`npm run tauri dev -- --config '{"identifier":"dev.cluediff.screenshot"}'`), so no saved
    tabs show, on a throwaway repository with one changed file: A is `main`, B the worktree
    `notes-app-agent` on `agent/fix-login`, as in the demo. Lines 1–4 of B selected, **Ask why**
    pressed, **Claude Code** chosen, nothing asked. The window was captured with ⌘⇧4, Space,
    Option-click, then cut to B's side (1261 × 720 px). Cut the saved file: a picture pasted into
    a chat is made smaller.
  - **The Use with Claude Code / Codex panel** (CD-422) is the app's own panel in that
    same Chrome, with made-up facts: a temporary change to `src/backend/demo.ts`, not
    committed, where `listenMenu` calls `onItem("useWithAgents")` and `useWithAgents`
    returns nothing installed. So nobody's own setup is on screen.
  - **Linked as plain Markdown images** (`![…](images/<name>.png)`): they show on
    GitHub as they are, and the website's build copies `docs/guide/images/` with the page.
- **All the text is in the page's HTML:** the Markdown becomes HTML when the site is built,
  with the `marked` package (CD-413), and can be read without JavaScript. With it, the page is
  a ClueDiff window (CD-443): the steps on the left, what they look like on the right. A change
  to `docs/guide/` reaches the website with the next deploy (`docs/site.md`, "Run, build, deploy").
- **See it as on the website:** `npm run site:dev`, then http://localhost:1430/guide/; it
  reloads on every change to a file here. `npx vitest run site` builds the guide and
  stops on the problems above. How the page is built: `docs/site.md`, "The guide page".

### Steps

Every section starts with its steps (CD-443): what you do, short enough to read next to the app.
The full text under them holds the rest.

- **A numbered list** right under `## Steps`, two to six steps for most sections. Each is
  `**Title.** Text`: the title says what to do, the text adds one to three short sentences.
- **A reason**, for a step that needs one: a quote at the end of the step,
  `> **Why …?** The answer.`, with the question in bold. A step can hold nothing else: no list,
  code block or picture. Those go in the full text.
- **The steps and the full text agree:** a change to a feature updates both, in the same pull
  request.
- **They work on paper too:** they name what's in the app, not what's next to them on the page.
- **Each step has a scene**, what side B of the page shows for it: in `site/guide/scenes.ts`, found
  by the step's title. Add, rename or remove a step, and change its scene too. Some scenes take a
  command or a table from the full text by its heading: `npx vitest run site` says which one is
  missing after a heading changed (`docs/site.md`, "The guide page").
- The build stops on a step written another way, on two steps of a section with the same title, and
  on a step without a scene or a scene without its step.
  `npx vitest run site` also fails on a section without steps.

### Anchors never change

Installed apps link to the sections, so a section's anchor stays the same for good.

- **Never rename or remove an anchor** in the table below. If a section is renamed,
  split or merged, keep its anchor on the part that took its place, or add the old one
  to "Old anchors" below, so the build keeps it working.
- **Only section anchors are fixed.** Anchors of the parts inside a section (`##` and
  lower) can change; the app never links to them.
- **A new section** gets a new anchor: lowercase words joined by `-`, saying what it's
  about, not where it sits.

### Features that aren't released yet

The site is deployed from `main`, and `main` can be ahead of the last release, so the guide can
describe a feature that the downloadable app doesn't have yet. The guide always has to
work for the app people can download.

- **Mark it:** put `**Coming next:**` at the start of the paragraph, list item or table
  cell about it, or right under the heading when the whole section is new. The website
  shows the marker as text, like the product page's "Coming next". Never a version
  number.
- **A change to a released feature** (a button renamed or moved, steps that change, a
  feature removed): keep the instructions for the released app as they are, and add the
  new ones next to them, marked `**Coming next:**`.
- **At each release**, search for the markers (`grep -rn "Coming next" docs/guide`): for
  what the release ships, remove the marker, and the old instructions it replaces.
- **From the first release on** (`v0.1.1`, T290), mark every feature merged after the
  latest release, until a release ships it. Before it, nothing was marked: the guide
  described the first release, with the **Pull requests** view (T320).

## The sections

In the order the website shows them. The anchor makes the address:
`cluediff.com/guide/#<anchor>`. "Group" is the heading the section is under in the page's list of
contents: the sections of a group follow each other, or the build stops. A group has no address, so
it can be renamed. "From" says where the facts are today.

| # | Anchor | Title | Group | What it covers | From |
| --- | --- | --- | --- | --- | --- |
| 1 | `quick-start` | Quick start | Start | The first review in six steps: install, open the folder the agent works in, check A and B, go through the files, ask why, set up the agent. Each step links to its section. | The sections it links to |
| 2 | `about` | What ClueDiff does | Start | Compare two versions of a repository (A and B) side by side, to review what an agent changed. It only reads: it never edits, stages, commits or checks out. Comparing and History work offline; Ask why, and installing or updating the plugins, need a connection. ClueDiff is free, all of it. | `docs/README.md`, product page |
| 3 | `install` | Install and first launch | Start | Download (macOS, Apple Silicon). **Move the app to Applications first**: until then the `cluediff` command can't be installed. Opening it the first time. What it needs: git 2.45 or newer (see `git`). | `docs/build.md`, `docs/site.md` "Download button" |
| 4 | `open-a-repository` | Open a repository | Start | **Open repository…** on the start screen, or **+** after the last tab; any worktree folder of the repository. One tab per folder, each with its own A and B, file and scroll. Switching and closing tabs. Tabs come back at the next start. | `docs/development.md` "Run" |
| 5 | `compare` | Choose A and B | Review changes | A starts at the local `main` (else `master`, else the main worktree's branch, else the first local branch), B at the folder opened, with its uncommitted and new files. The lists: worktrees, local and remote branches. A repository without commits yet (A is **Nothing (no commits yet)**). **Review a worktree…** (⌘⇧O or B → Worktrees) sets both sides. A starts at the split, last sync or fallback, as with the `cluediff` command. Picking B directly keeps A. | `docs/development.md` "Run", `docs/opening.md` "Open from the terminal" |
| 6 | `files` | The files | Review changes | The Files view: **Changed \| All** (**All** adds B's unchanged files), the folder tree with file counts, the symbols for modified, added, deleted, renamed and type-changed files, the line counts, the **Ignored** switch (only when a side is a worktree; names only, the files don't open). What isn't compared ("Not compared": repositories inside the folder, hard-linked files) and submodules (their commit, not the changes inside). Moving with the arrow keys. Widening the panel. | `docs/development.md` "Run", the app |
| 7 | `diff` | Read a diff | Review changes | A and B side by side, folded unchanged lines, syntax colours. **Wrap lines**. Dragging the line between A and B. Added and deleted files, binary files, very large files. An unchanged file under **All** opens read-only. | `docs/development.md` "Run", the app |
| 8 | `refresh` | Refreshing | Review changes | **Refresh** (⌘R). Refreshing on its own while agents work: when, what updates, what stays. "This file changed since it was shown" and **Reload**. When the folders can't be watched. | `docs/development.md` "Run" |
| 9 | `history` | History | Review changes | The History view: the branch shown, where it split off from its base branch (**Automatic** or one chosen), the commit list with its git graph and branch names, the **Uncommitted changes** row, comparing a commit with its parent, **Back to …** to get the earlier A and B back, merged branches. Dragging the line between History and Files. | `docs/architecture.md`, the app |
| 10 | `pull-requests` | Pull requests | Review changes | A GitHub repository's pull requests, read-only. What it needs (GitHub CLI, signed in), the list (**Open \| Closed**), the overview, the whole pull request or one commit, Ask why on both, new commits, **Open in GitHub**, when ClueDiff asks GitHub. Checked against the finished tab (CD-445). | `docs/design.md` "The PR tab's design (CD-436)" |
| 11 | `ask-why` | Ask why | Ask why | Select lines in a diff, press **Ask why**, ask a question. **Claude Code \| Codex** when both are installed. What the answer is: a reconstruction from the diff, not the memory of the agent that made the change. **Ask again**, **Stop**, **Copy for agent**. Why it says "Preview". The examples in the online demo. | `docs/architecture.md` "Ask why", the card |
| 12 | `what-ask-why-sends` | What Ask why sends, and to whom | Ask why | Nothing leaves before you press **Ask Claude Code** or **Ask Codex** (or Enter in the question). Then: your question, the file's path (and its old path if renamed, or its source if copied) and what happened to it, the selected lines with their side and line numbers, the file's diff (shortened if long), the file on the side you selected (or the part around the lines) and, only when B is a commit, its commit message (for a whole pull request, its title and description instead). It goes through your own Claude Code (to Anthropic) or Codex (to OpenAI), with your own sign-in. The agent gets no tools and can't open your files. Limits per ask. Says more than the card's one-line note, never less, and never contradicts it or the product page (T292). | `docs/architecture.md` "Ask why", product page |
| 13 | `terminal-command` | The `cluediff` command | Work with your agent | What it is (see the wording above). Installing it: **Use with Claude Code / Codex…** (ClueDiff menu, Help menu, or the start screen's link), step 1, **Install command**, or the Terminal line the panel shows. `cluediff .` and `cluediff <file>`. Removing it. | `docs/opening.md` "Open from the terminal", the panel (CD-418) |
| 14 | `claude-code` | Use with Claude Code | Work with your agent | The plugin (panel step 2): what it installs and how. The **Open in ClueDiff** button above the prompt: in a terminal Ctrl+X, Tab, Enter, and a click only in `/tui fullscreen`; in the Claude desktop app a click, or Tab and Enter; one button per session and which worktree it follows. The skill: "open this in ClueDiff". The Claude desktop app works as a terminal does (CD-395); VS Code: not checked yet. | `docs/opening.md` "Open from Claude Code", the panel |
| 15 | `codex` | Use with Codex | Work with your agent | The plugin's skill (panel step 3): "open this in ClueDiff". Codex CLI: `!cluediff .`. The ChatGPT app: **Open with → ClueDiff** on a changed file, and the **Open in ClueDiff** Environment action for the whole worktree. No button above the prompt: Codex doesn't offer one. | `docs/opening.md` "Open from Codex", `docs/codex-opening.md`, the panel |
| 16 | `works-with` | Works with Claude Code and Codex | Work with your agent | One table: each feature (Ask why, refreshing, the command, the button, the skill, Open with, the Environment action, setup from the menu, Copy for agent) for Claude Code and for Codex, and where it works (terminal, desktop app, IDE). From now on, the source of truth for these facts: the product page shows a short version and links here (CD-410). | Notion "ClueDiff · What works with Claude Code and Codex" |
| 17 | `keyboard-shortcuts` | Keyboard shortcuts | Look things up | One table of every shortcut: tabs (⌘1 to ⌘8 by position, ⌘9 the last one, Ctrl+Tab and Ctrl+Shift+Tab, ⌘⇧] and ⌘⇧[, the arrow keys and Delete on the tab row, ⌘W, ⌘⇧W), ⌘R, the files tree, the History list, the three dividers (arrow keys, Home and End, Enter to reset), the Ask why card (Enter, Shift+Enter, Esc), Claude Code's button, the ChatGPT app's **Environment action 1**. In the online demo the browser keeps ⌘W and ⌘R. | `docs/development.md` "Run", the app |
| 18 | `git` | Which git ClueDiff uses | Look things up | Shown small on the start screen. Why the app can use another git than your terminal. **Change git…** and **Use automatic**. | `docs/build.md` "Which git the app uses" |
| 19 | `updating` | Updating | Look things up | Updating the app. The plugins don't update with the app: how to update each by hand, and from the panel (CD-408). | `docs/opening.md` "Open from Claude Code", "Open from Codex" |
| 20 | `uninstalling` | Uninstalling | Look things up | Removing the command (**Remove command**), each plugin (the commands the panel shows), the Open with entry, the app, and its settings folder. | the panel (CD-418), `docs/opening.md` |
| 21 | `troubleshooting` | When something doesn't work | Look things up | From the app's own messages: git not found or too old, a repository that can't be read, an agent not found or not signed in (`codex login`), the command or a plugin that won't install, Open with not in the ChatGPT app's menu yet, folders that can't be watched. | the panel, the card, the start screen |
| 22 | `features-by-system` | Features by system | Look things up | Which features macOS has and which are planned for Linux, in one table; Windows has no date. Linux is "planned", never "available". The same facts as `docs/platforms.md`. | `docs/platforms.md` |
| 23 | `limits` | Limits | Look things up | macOS only (Linux is next). Ask why is a preview. Pull requests: GitHub only, and how many are listed. Very large repositories and long histories are slower. | `docs/platforms.md`, `docs/known-limits.md` |

### Links from the app

The app's "Learn more" links and Help menu (CD-414) point here:

| Where in the app | Link |
| --- | --- |
| Help → ClueDiff Guide | `cluediff.com/guide/` |
| Use with Claude Code / Codex, step 1 (Terminal command) | `#terminal-command` |
| Use with Claude Code / Codex, step 2 (Claude Code) | `#claude-code` |
| Use with Claude Code / Codex, step 3 (Codex) | `#codex` |
| The Ask why card | `#what-ask-why-sends` |

The app's copies of these links are in `src/guide.ts` and `src-tauri/src/guide.rs`; a test
on each side fails if one of their anchors leaves this table or the sections above, and
the site's build fails if one of them isn't on the page (`site/check-pages.mjs`).

### Old anchors

Anchors that moved, and the section that now holds them. None yet.

| Old anchor | Now in |
| --- | --- |
