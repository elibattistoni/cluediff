# Architecture

```
src/                  React + TypeScript UI (Vite)
  App.tsx             The window (repo tabs, Open repository…) and one tab's comparison screen (RepoView): A/B pickers, file list, refresh
  WorktreePicker.tsx  Review a worktree, with a starting commit and count for each folder
  RepoTabRow.tsx      The row of repo tabs (tested as HTML)
  repoTabs.ts         Repo tabs: opening, closing, the tab shown, the keys that switch, ⌘W and ⌘R (no React; tested)
  DemoIntro.tsx       The online demo's welcome screen (its story) and its note on phones
  DiffView.tsx        Side-by-side diff (CodeMirror merge view); one pane for an unchanged file; a Markdown file formatted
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
  MarkdownText.tsx    Formatted text, for a description or a whole Markdown file (tested as HTML)
  markdownFile.ts     A Markdown file made ready to show formatted: its limit, hidden characters, the settings at its top (no React; tested)
  pulls.ts            PR tab: a description made ready to show, what A and B are, the commits' order, whether there are new ones (no React; tested)
  FormattedText.tsx   Other people's text with code, bold and italic, never HTML: an agent's answer, a description
  unfinished.ts       Whether this build has the unfinished features (see build.md, "Unfinished features")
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
  src/testing.rs      Tests only: write_script, for scripts a test runs (see testing.md)
  src/repos.rs        Open repositories (the repo tabs) behind opaque ids, saved for the next start
  src/open.rs         Folders and files another program asks to open (the cluediff command)
  src/panel.rs        macOS: whether the system can create the file window, asked before rfd does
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
  `git/which.rs` checked, by its real path (see "Which git the app uses" in [build.md](build.md)); caps output at 64 MiB;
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
  folder can force that fallback; on Windows, a metadata file that is a hard link to a
  file outside, whose name in the repository an agent removes between ClueDiff's open and
  its check of the link count (a name marked for deletion is refused; whether one removed
  with POSIX deletion still shows as marked on the open file is unverified); on
  Unix, the same if the name also comes back and goes again right around ClueDiff's second
  lookup, where the check there can miss it (see "A metadata file's one name" below); on
  Windows, every metadata read needs the file system's file ids, so a repository on a
  share that gives none can't be opened (FAT gives 64-bit ones); and a drive that stops
  answering in the middle of a copy: the request ends at its deadline, but its helper
  thread stays blocked until the system call returns (see "One time limit per request").
- **A metadata file's one name is the repository's (T363).** A metadata file with a second
  name is refused, since the other name can be outside the repository. But the count alone
  doesn't say whose name it counts: if an agent removes the repository's name after
  ClueDiff opened the file, the outside name is the only one left. So on Unix ClueDiff
  opens the file, reads its count and change time (`ctime`) from the handle, then looks
  the name up again in the same folder handle and accepts only the same file, one name and
  the same change time (`Stat::only_name` in `git/disk.rs`). Adding or removing a name
  always sets the change time, and no program can choose it, so none came or went between
  the two reads, and the lookup in between found the name there: the one name is the
  repository's. A second lookup without the change time would only make the race harder to
  win. The proof needs each read to give the count and the time of one moment, and every
  change to move the time. Linux doesn't promise the first (`stat(2)`), and some file
  systems move the time in steps (HFS+: 1 s; Linux before 6.13: a few ms; some network
  disks): there the check makes the race much harder to win, not impossible. The same
  holds if the clock is set back at that very moment. A file that git replaces meanwhile
  is opened again, up to 10 times and within the request's deadline, then the request
  fails with "changed while being read". Measured on APFS with a small C program that does the same calls
  against a thread adding and removing the name in a loop: the count alone accepted the
  outside file in 4,300 of 8,876 opens, this check in none. A picked folder's own `.git`
  file, read by its path, has only the count.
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
  program on this computer through macOS (`open.rs`, see [Open from the terminal](opening.md#open-from-the-terminal)), adds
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
  start until a close is saved. From there ClueDiff follows the repository's own pointers (the `.git` file of a
  linked worktree, `commondir`) to its git folder, and git sees only a private copy of it
  (previous point). Worktree sides still carry a path: it must be spelled exactly as
  `list_worktrees` returned it, and is matched as text before anything touches the disk,
  then checked (next point).
- **A tab reads only the folder the user opened (CD-377).** A tab is remembered by its
  path, so a link put in place of the folder, or of one above it, would lead the tab to
  another repository without a new pick. `repos.rs` therefore also keeps the folder's real
  path (every link followed) from the moment the user opened it, saved as `realFolders` in
  `settings.json`. Each command that reads a tab's repository goes through `on_folder` or
  `Repos::folder`: under the request's time limit, the tab's path is resolved again and
  must give the same real path. Git's side then gets the real path only, and refuses it if
  it isn't its own real path any more (`locate_by` in `git.rs`), for a swap that comes
  after the first check. The page asks why with `folder_state` and shows one message with
  **Open repository…**: only the system's folder picker (or `open.rs`) approves the new
  place, never `review_worktree`, whose check may be older than a pick. The tab then
  gets a new id in the same place (`replaces`), so a request still running for the folder
  before, and all that was kept for it, ends with the old id. It is the real path and not the folder's disk and file id, because those change
  without anything being swapped: a worktree removed and added again at the same path is
  another folder for the disk, and a disk can get another number at the next start. What
  this leaves open is in [known-limits.md](known-limits.md).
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
  it holds, so a tree the repository serves under another id is missing, and the
  comparison fails with an error that names it). The copy is small (5,050 trees: 0.75 MB,
  about 50 ms, and 26 ms to look for a missing one). A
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
- **A commit is checked against its id too** (CD-437, `src-tauri/src/git/commits.rs`). Git
  checks the commits a command names, not the ones it walks to, so another commit under a
  listed id could show another message, drop the commits below it from History, or move the
  place where a pull request split off.
  - *A comparison* takes a revision's tree from the commit's own bytes, read in one
    `cat-file --batch` answer and hashed by ClueDiff. Same number of git calls as before.
  - *History, and the message an ask sends,* show commits from a private git folder that
    holds copies of them (`pack-objects`, then `index-pack`, which gives each the id of its
    bytes). Only the order comes from the repository, and each commit's parents must be the
    ones the walk followed, also those of the pages before: one changed since would lead
    the walk past commits of this page. Where the list ends, every parent must be in it: a
    commit further down that names a newer one as its parent makes git leave both out (or
    list nothing, when it names the newest), without an error. What a page can't tell: git orders it by the whole history, so a
    commit changed below it can move one to a later page. The list then ends in one of these
    errors, unless the order changed between two pages already shown. Checking the whole
    history for each page would take 8 to 17 s at 352,878 commits. All ids up to the page are
    read at once, 128 MiB at most: about 1.4 million commits, or 7,000 pages down (fewer with
    SHA-256 ids).
  - *A pull request's* ids come from GitHub, so where it split off and which commits it has
    must be right whatever the repository holds: they come from a walk in such a copy. It
    holds only the commits at least as new as the oldest one the answer needs (5,165 of
    352,878 for a pull request of `rust-lang/rust`), cut below them as in a shallow clone.
    That is enough when every commit at the cut is on both sides and older than all the
    others, the copy gives the same commits as the repository, and only one of the shared
    commits can be the split-off point (of two, one may be built on the other through a
    commit with a wrong date below the cut). Otherwise, or past 100,000 commits, the whole
    history is copied. Copying it always took 8 to 17 s there. The copy's size on disk has no
    limit of its own: a crafted repository can make it larger than itself (776 KB became
    131 MB) until it is deleted, right after.
    One gap is left: in a repository someone changed, whose shared history also has wrong
    dates, commits of the base could be listed as the pull request's.
  - *Not checked:* which commit a branch points to, and what is worked out from the branches
    (the base, the commits only on a branch, "merged"). Whoever can swap a commit in `.git`
    can as well move a branch.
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
  newer ones already pushed out by the time it finishes. A diff on screen can be older than that:
  the Ask why card asks `comparison_kept`, and offers Reload when it isn't kept.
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
  deleting fails. So at start the app deletes the folders (snapshots, asks and downloaded
  pull requests) whose ClueDiff has ended, whatever their age, as they can hold copies of
  the user's files (CD-467). A folder's name holds the process id of the ClueDiff that made
  it; it has ended when no process has that id. That needs no lock file, works while another
  ClueDiff is open and spares the folders it used in the last hour, and those of a test
  run. The system can give the id to a new process: then the folder goes at a start when it
  has been unused for over an hour. The OS doesn't reliably clean its temp folder (macOS and Windows' Storage Sense
  only sometimes do).
  If the start-up cleanup removes the folder of a comparison another window still shows,
  its previews ask for a Refresh. Deleting at quit is synchronous: 8 to 29 ms per kept
  comparison of `rust-lang/rust` (see [Speed on a large repository](testing.md#speed-on-a-large-repository)), as a snapshot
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
  to display the options (`plugin_status` also once at start, see `opening.md`, "Updating the
  plugins"). Its buttons call `install_command`, `remove_command`,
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
  saves the choice, and `use_automatic_git` forgets it (see "Which git the app uses" in [build.md](build.md)).
  It replaces
  `tauri-plugin-dialog`, which would add `tauri-plugin-fs` and a dialog API whose options
  the page controls. Add individual core permissions (e.g. `core:event:allow-listen`) only when
  the UI needs them, never `core:default`.
- **macOS is asked for a file window before `rfd` is** (CD-434, `src-tauri/src/panel.rs`).
  When macOS can't create one, `rfd` 0.18.0 panics, which quits the app. So `start_picker`
  first creates one itself, in a way that allows "none", and shows a message instead. To see
  it: delete the app's file while it runs, before its first file window
  ([rfd#361](https://github.com/PolyMeilex/rfd/pull/361)); no try works then until the app is
  opened again, and each one after the first holds the app for about 10 s, inside macOS. The
  cost is a second window created and dropped at each opening, about 0.15 s (0.5 s for the
  first, which `rfd`'s then doesn't pay again). Left out: a patched `rfd`, or a file window of
  our own, which would also cover macOS failing between the two. Remove the check when `rfd`
  handles it and lets us tell it from Cancel.
- **Refreshing on its own** (T160, `src-tauri/src/watch.rs`, `src/autoRefresh.ts`). The
  app stays open while agents work, so it watches what it compares: the worktrees of the
  worktree sides, checked as a comparison checks them, and the repository's shared git
  folder, for moved branches (the git folder alone while there are no sides yet, e.g. a
  repository with no commit). `watch_sides` starts one watch per call and replaces the
  last (a slow call that finishes after a newer one is dropped). The page numbers the calls
  (CD-470), always upwards and across a page reload, since they may not start in Rust in
  the order made (see known-limits.md for the one exception). With repo tabs, only the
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
  `devCsp` allows inline styles): check with the debug build in [opening.md](opening.md) (`--debug --no-bundle`).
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
  Codex since CD-403; a preview, T292: the card says "Preview"). Selecting lines in a diff offers "Ask why"; the answer is a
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
    only `HOME`, `USER`, `LOGNAME`, the system `PATH`, `DISABLE_TELEMETRY=1` and
    `DISABLE_ERROR_REPORTING=1` in its environment. The last two turn off Claude Code's own
    statistics for every ask: a user's opt-out is in the settings left out, so it would be
    ignored (CD-479; tried with Claude Code 2.1.358 and codex-cli 0.180.0). So: no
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
       model_reasoning_effort="low"`, `-c analytics.enabled=false` (Codex's own statistics,
       as above), ClueDiff's fixed text as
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

       Beyond files (CD-463, 20 Dec 2026), the rules also refuse:
       - to start any program but the Codex program itself (`process-exec`; a copy, a hard
         link or a script naming it as interpreter is refused too, a symbolic link to it
         isn't, as it resolves to the same file);
       - to send Apple Events, to open anything through LaunchServices (`lsopen`) and to
         create a launchd job (`job-creation`);
       - to reach the services of LaunchServices and the clipboard (`mach-lookup`,
         `SERVICES`);
       - to connect to a local socket, but the system's DNS service
         (`/private/var/run/mDNSResponder`), or to `localhost`.

       Other system services stay reachable: the rules block the ones
       known to start or open things, not every service (an allow-list of what Codex needs
       wasn't tried). Tried on macOS 27.2 with codex-cli 0.179.0: `/usr/bin/true`,
       `/usr/bin/open` and `pbpaste` refused and only shell built-ins ran
       (`codex_cant_start_another_program`); a local socket and a `localhost` listener
       refused, DNS and HTTPS to the internet fine; Codex signed in and answered
       (`asks_the_real_codex`, 4.4 s). The fake Codex of the tests is a shell script, so
       its tests may start the shell and, except in that one test, the tools in `/bin` and
       `/usr/bin` (`codex_sandbox`, test code only). That test only shows that programs
       can't start; the unit test pins the text of every rule. The clipboard, LaunchServices
       and network rules are checked by hand, the Apple Event and launchd job rules only by
       that text (see "When updating the tested
       Codex version" below).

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
       files. The network beyond this Mac stays open, since Codex needs it: if safeguards
       1 and 3 both failed, a tool could send those somewhere, or use a system service the
       rules don't block (see above). A test with every tool on and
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
    that a file in the home folder can't be read and that `asks_the_real_codex` still
    answers (a new version that starts a helper program would be refused it, CD-463), and
    if an ask fails with "Operation not permitted", find the file the new version needs (in `~/.codex` or a system folder)
    and add it to the sandbox's lists (`CODEX_FILES`, `SYSTEM_READS`). Also check by hand
    the rules no automatic test runs for real (CD-463): take the rules
    `sandbox_profile` writes (the unit test shows them), put `/bin/bash` in place of the
    program (and `/bin/sh`, which starts `/bin/bash`), and under
    `sandbox-exec -p '<rules>' /bin/bash -c '…'` check that `/usr/bin/true` is refused.
    Then allow one tool at a time, with an extra line
    `(allow process-exec (literal "<tool>"))`, so each check tests its own rule rather
    than the one on programs: `/usr/bin/pbpaste >/dev/null` must fail (it works with the
    `mach-lookup` line removed), `/usr/bin/open -g -j -a Calculator` must say it can't
    find the app, `/usr/bin/nc` must reach neither a Unix socket nor a listener on
    `127.0.0.1` you started yourself, and `/usr/bin/curl https://example.com` must still
    answer. Tried on 20 Dec 2026: as expected. `osascript` is no check for Apple Events:
    refused, it waits two minutes for an answer. Decided on 13 Dec 2026 (CD-403), instead
    of keeping Codex for 1.1: it can't run without tools, but with these safeguards a
    steered Codex can't open the user's files. What it can still reach is what the
    sandbox allows above: Codex's sign-in (read and write), its installation id and system
    files, the network beyond this Mac and the system services the rules don't block; if
    safeguards 1 and 3 both failed, a tool could send those somewhere. The system sandbox
    was added after the review of PR #88, narrowed over four review rounds, and tightened
    beyond files before the first release (CD-463).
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
    This doesn't cover a `PATH` folder of the user's own inside a checkout (see
    [known-limits.md](known-limits.md)).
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
    numbering from 1 while an older ask may still be ending. An `ask-…` folder left by a
    crash is removed at the next start, with the leftover snapshots (see "Temporary
    folders").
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
