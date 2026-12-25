# Known limits

The git core is a prototype:

- The History tab lists commits in `--topo-order` (the git graph needs it), and the app
  never uses git's commit-graph file, so each page of 200 walks the whole history: about
  50 ms at 12,000 commits, 400 ms at 83,000, several seconds at a million (T211 would walk
  once per branch tip).
- Each comparison reads and hashes every file of a worktree side, where `git status`
  trusts the times its index records (which an agent can fake): about 2.7 s for
  `rust-lang/rust` on an M3 (see [Speed on a large repository](testing.md#speed-on-a-large-repository)).
- The PR tab finds only a GitHub sign-in in `gh`'s usual settings folder
  (`~/.config/gh`), not one made with `GH_CONFIG_DIR` or `XDG_CONFIG_HOME` set: an app opened
  from the Finder doesn't get those variables. Run `gh auth login` without them.
- Ignored names in the Files tree are labels only (the app has no id for them), so two
  ignored names with matching labels (`a` followed by the byte FF, shown as `\xFF`, and
  a name really `a\xFF`) share one row, and an ignored name with a `\` in it isn't
  matched with the folder row of a folder the other side tracks. An ignored name whose
  label matches a changed file's isn't shown. Changed files and listed folders are told
  apart by id, so two folders with matching labels get two rows.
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
  Refresh. Should the window's session storage fail, a page loaded again after the clock went
  back numbers its watches by the clock alone: they are refused (the page polls), or, with
  an old page's call still on its way, replaced by it without notice.
  On Windows a watch the system stops
  silently isn't noticed, nor a folder whose permissions alone change.
- A repo tab stands for the real path its folder had when it was opened (see "A tab reads
  only the folder the user opened" in [architecture.md](architecture.md)), not for what is
  at that path. So another real folder moved there (which needs write access to its parent
  folder) is read as the tab's. So is one on another disk that appears at the same path,
  e.g. a second USB disk of the same name in `/Volumes`, and the repository that the
  folder's own `.git` file or link leads to, if that is changed. If the folder no longer
  holds a repository, the one above it that holds it is read, as git does. A folder swapped for a link in the instant between
  the check and the reading of its `.git` can still be followed.
- A tab whose folder, or one above it, was renamed only in letter case (`App` to `app` on
  macOS) counts as leading somewhere else, though it is the same folder: open it again.
- A tab saved by a ClueDiff from before it kept real paths stands for where its folder
  leads at the first request after the update. The same goes after an older ClueDiff has
  saved its tabs in the same settings file.
- A tab not shown finishes the requests already running when it was hidden, and starts
  nothing more until it is shown again. Ask why on
  a diff whose comparison was dropped meanwhile (4 are kept for all tabs) says "press
  Refresh", which works.
- Line counts in the Files tab are shown for the first 300 changed files only (see [Line counts](testing.md#line-counts)); a file past that, a binary or a too large file shows none.
- Content is compared without clean filters: Git LFS files compare as their real
  content, not the pointer.
- Folder paths and branch names must be UTF-8: a picked folder that isn't is refused,
  and a worktree folder or branch whose name isn't is left out of the A/B lists. File
  names inside a worktree can be any bytes (see "File names are bytes" in [architecture.md](architecture.md)).
- On Windows, a file committed on Linux with a name that isn't UTF-8, with `\` or `:`
  in its name, ending in a dot or space, or named like a device (`CON`, `nul.txt`),
  can't exist on disk under that name, so a worktree side shows it as deleted.
- A worktree folder that holds listed files but can't be listed (e.g. execute-only
  permissions) makes the comparison fail with an error.
- A submodule's own changes ("dirty": modified or untracked files inside it) aren't
  shown, only the commit it has checked out: ClueDiff never reads a submodule's files.
- On Windows, an initialized submodule of a worktree side always shows as changed: its
  checked-out commit isn't read there yet (see "A submodule shows the commit it has
  checked out" in [architecture.md](architecture.md)).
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
  comparison listed" in [architecture.md](architecture.md)). A small worktree file under such an object is still read again
  from disk and shown.
- ClueDiff checks that a commit, a folder listing and a file are what their ids say, not
  where the repository's branches point: whoever can write in its `.git` folder can move
  `main` or `origin/main`, and the branch's base, the commits marked as only on it and
  "merged" are worked out from there. A pull request's ids come from GitHub, not from the
  branches (see "A commit is checked against its id too" in
  [architecture.md](architecture.md)).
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
- After a crash or a force quit, ClueDiff's temporary folders stay on disk until it is
  opened again. They can hold plain copies of your files: the two versions of a file Ask
  why was asked about or of the changed files whose lines were being counted, a
  comparison's new files, a pull request's downloaded commits. They are in a folder only
  your account can open (`~/Library/Caches/cluediff-<uid>` on macOS, usually
  `~/.cache/cluediff-<uid>` on Linux; see "Temporary folders" in
  [architecture.md](architecture.md)), and the next start deletes them, whatever their age
  (one that can't be deleted is tried again at each start). Two exceptions: if the system
  has meanwhile given the old ClueDiff's process id to another program, they go at a start
  when they have been unused for over an hour; and with a cache folder shared between
  computers (a home folder on a network disk) or Linux containers, which don't see each
  other's processes, a start in one deletes the folders in use in another: a comparison
  there then asks for a Refresh, and a pull request being downloaded or an ask can fail.
- Quitting while a pull request opens stops its download, not the check of its commits that
  follows: the git command running then ends by itself, a few seconds later (the whole check
  takes about 0.1 s for a repository like ClueDiff's, up to 13 s for `rust-lang/rust`). Its
  temporary folder can stay until the next start.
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
- Git doesn't record which of two stacked branches was started from the other. A branch
  that could take this one as its base is skipped for the next best, often `main`
  (CD-459, see "Which worktree opens (CD-458)" in [codex-opening.md](codex-opening.md));
  only if that one shares no commit with it is the other branch taken
  (`find_base` in `src-tauri/src/git/lineage.rs`). The newer branch then shows the older
  one's commits too, and a change on it that undoes one of the older branch's can
  disappear from its diff. Pick another **A** to see only its own changes.
- A squash merge is found by files, not lines: the branch counts as merged while
  `main` (or `master`, local or remote) has the branch's version of every file the
  branch changed: content, mode (executable or not) and submodule pointers, including
  files changed inside the branch's merges. Once `main` changes one of those files
  again, it no longer does. A branch that merged `main` in counts the files that merge
  brought in too, so it is missed more often. A branch with more than 1,000 commits of
  its own is never checked. `git merge-tree`
  would find more, but git then refreshes the modification time of objects the
  repository already has (whole pack files included): a write, so it isn't used.
- A new branch without commits and a branch `main` was fast-forwarded to look the same once
  `main` moves on: both sit on `main`'s first-parent line. Only the branch's reflog, git's
  local log of where it has been, tells them apart (CD-476, `logged_story` in
  `src-tauri/src/git/lineage.rs`). It can't when it is missing or expired, for remote
  branches, and for a branch that was reset, copied, created from another branch or moved up
  with a plain `git pull` (the log doesn't say what was pulled). History then says
  "No commits that main doesn't have.", and A's label names the branch's last commit. A branch
  joined by a merge commit is always recognised. A new branch looks merged only when `main`'s
  line itself changed sides: `git pull` on `main` with local commits makes a merge that has
  the old `origin/main` as its second parent.
- Only `main` and `master` count as the branches others are merged into.
- The list and the diff show the worktree as it was when the list was made: press
  **Refresh** to see newer changes.

Ask why (a preview):

- An ask is about the diff on screen. When the app refreshes on its own, a file that
  changed stays on screen until Reload, and an ask there reads the comparison that
  diff came from. Only the latest 4 comparisons are kept: for an older diff the card
  offers Reload instead of the question.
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
  "Operation not permitted" until ClueDiff adds it. The same goes for a Codex that starts
  another program or connects to something on this Mac (a local socket, `localhost`),
  which the sandbox refuses (CD-463).
- Codex is offered on macOS only: it runs inside the system sandbox, which ClueDiff
  sets up with `sandbox-exec` (see [architecture.md](architecture.md)). A Codex that keeps its sign-in in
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
- If another program asks ClueDiff to open a worktree in a tab, or the tab's folder is
  deleted, while the file picker of **Change git…** under that tab's error is open, a git
  picked then that can't be used is refused without a message.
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
- After several newer comparisons (4 are kept) an old diff can't be asked about until it
  is read again (the card's **Reload**). A Reload that changes the file rebuilds the
  diff, and the typed question goes with the card.
