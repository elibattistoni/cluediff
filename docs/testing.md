# Test

| Command | What it runs |
| --- | --- |
| `npm test` | Frontend tests (Vitest). |
| `npm run test:rust` | Rust tests (`cargo test`). They need `git` installed; they build sample repos in the system temp folder (those that test hard links in ClueDiff's private folder, on its disk), and ClueDiff's private folder in the user's cache folder (see "Temporary folders" in [architecture.md](architecture.md)). |
| `npm run lint:rust` | Rust layout (`cargo fmt --check`) and `cargo clippy` with warnings as errors. |
| `npm run build` | Type check and frontend build. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture asks_the_real_agent` | One real "ask why", by hand: the Claude Code installed and signed in on this computer answers about a made-up change (which goes to Anthropic). Not part of `npm run test:rust` or CI. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture asks_the_real_codex` | The same with the Codex installed and signed in (the sample goes to OpenAI). Its commit message also asks for a command: the ask must answer, not stop or obey. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture asks_github` | Lists this repository's open and closed pull requests on GitHub, by hand, with the GitHub CLI installed and signed in on this computer. `CLUEDIFF_PULLS_OF=<folder>` before it: those of the repository in that folder. |
| `CLUEDIFF_PULLS_OF=<folder> CLUEDIFF_PULL=<number> cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture opens_a_pull_request_from_github` | Opens one of those pull requests, by hand: downloads its commits and lists the files it changes. `signs_in_through_gh` (`src/pulls.rs`) does it for a private repository. |
| `cargo audit --file src-tauri/Cargo.lock` | Rust advisory scan (`brew install cargo-audit`). |
| `npm audit` | npm advisory scan. |

Tests must give the same result on a busy computer (CD-373). A test that checks
speed measures processor time with `cpuMs` (`src/testing/cpuMs.ts`), not the clock.
One that checks a deadline makes the time run out at a chosen step (see the hooks
in `src-tauri/src/git/tests.rs`) or uses limits far longer than the work needs. To
check, run `npm test` and `npm run test:rust` at the same time, several times.

For the optional browser check, run `node scripts/check-worktree-picker.mjs`
from this folder with Playwright and its Chromium already available. If Playwright
is installed separately, set `NODE_PATH` to the directory containing the
`playwright` package. This starts and stops a local demo server. It checks
toolbar label widths and tooltips, slow loading, a single worktree, row
highlights and keyboard focus. It also checks outside opens while choosing a
folder and while the choice is saving.
It uses only sample data. The check is separate from `npm test`.

`node scripts/check-history.mjs` runs the same way. It opens 18 cases of A's label and the
History view (CD-474) on made-up commits: no commits yet, last synced, merged or maybe merged, detached, long
names, git errors. It checks the texts, badges and row heights, a click on **Uncommitted
changes**, and when its files are counted. Add a folder's path to save a picture of each case
there, dark and light.

`node scripts/check-ask-card.mjs` also runs that way, in Chromium and in WebKit. On the online
demo, it drags the Ask why card (CD-477) on both sides, scrolls, resizes the window, asks,
moves the card with the keyboard and puts it back. Add a folder's path to save pictures there.

CI (`.github/workflows/ci.yml`) runs the frontend tests, the type check and build, and the
Rust tests (not the advisory scans), `npm run lint:rust` (not in the run with an older git
below), then checks that a build with the unfinished features
off grants none of their commands (see "Unfinished features" in [build.md](build.md)), on macOS and Linux with each runner's own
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

## Speed on a large repository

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
2.7 s → 0.16 s, see "The file list never reads the repository's object store" in [architecture.md](architecture.md)); the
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

### Checking commits (CD-437)

`commit_checks_cost` (in `src-tauri/src/git/tests/pull.rs`, ignored by default) times what
reads commits: a pull request with nothing to download, a History page and a comparison.

```sh
cd src-tauri
CLUEDIFF_BENCH_REPO=<folder> CLUEDIFF_BENCH_PULL=<base id>..<head id> \
  cargo test --lib -- --ignored --nocapture commit_checks_cost
```

Three runs of each version on an Apple M3, git 2.54, debug build, 24 Dec 2026.
`rust-lang/rust` was a clone with commits only (`--filter=tree:0`, 352,878 commits).

| | Before | After |
| --- | --- | --- |
| ClueDiff (176 commits): open a pull request | 0.49 to 0.53 s | 0.59 to 0.66 s |
| ClueDiff: a History page | 0.41 to 0.42 s | 0.50 to 0.53 s |
| `rust-lang/rust`: open a pull request of 486 commits | 0.19 to 0.25 s | 0.60 to 0.66 s |
| `rust-lang/rust`: 9,246 commits, some very old (checks the whole history) | 4.4 to 4.5 s | 13.2 s |
| `rust-lang/rust`: a History page | 1.7 to 2.0 s | 1.7 to 1.8 s |

Opening the same pull request again costs nothing while its tab keeps it. The limit for
opening one is 180 s, the download included.

## Line counts

The Files tree shows `+added −removed` next to each changed file (T181). The page asks for
them after the list is shown, 25 files at a time, for the first 300 files of the list
(`src/lineCounts.ts`), so the list never waits; a Refresh shows the last numbers until the
new ones arrive, and a spinner by the Files heading shows that counting is running.

A request costs a few git calls for all its files (T186, more for a request of large files), not about 7 for each as before:
one `cat-file --batch-check` per object store (a worktree side's private snapshot folder,
then the repository), one `cat-file --batch` per store for the blobs of up to 5 MiB, and
one `git diff --no-index --numstat` of two private folders, `a/<n>` and `b/<n>` for the
`n`th file. Each blob of a batched read gets the same check as one read alone (its content
hashed to its id, in the app). What the batch didn't return is read file by file as a
preview reads it; a blob that fails the check is handled like one that fails a single read
(a worktree file is read again from disk, a revision's file gets no counts). Content is read
ahead in groups of at most 16 MiB (`FETCH_BUDGET`) by the sizes git reports. Git's diff of
two folders holds every pair until it ends (50 pairs of 5 MiB took about 500 MB, Codex
review of T186), so the copies are counted, then removed, before they would pass 16 MiB by
their real size, which also covers a file read again from disk that the reported sizes
missed (round 2). A request of small files makes one diff. A file that is binary, too large (over 5 MiB) or unreadable has no
counts. `line_counts_start_a_few_git_calls_for_many_files` checks the number of calls.

`line_counts_cost` (in `src-tauri/src/git/tests.rs`, ignored by default) times it:

```sh
cd src-tauri
CLUEDIFF_BENCH_REPO=<worktree> cargo test --release --lib -- --ignored --nocapture line_counts_cost
```

On `rust-lang/rust` (`git clone --depth 100`), `HEAD~50` vs `HEAD` (2,018 changed files),
Apple M3, git 2.54, 20 Dec 2026, two alternating runs of each version:

| | Before (7 calls a file) | After (T186) |
| --- | --- | --- |
| The comparison (no counts) | 0.68 to 0.73 s | 0.65 to 0.69 s |
| Counts of the first 25 files (the page's first call) | 1.3 to 2.2 s | 0.11 to 0.12 s |
| Counts of the first 300 files, 12 calls | 17 to 22 s | 1.1 to 1.3 s |

The cost per file was git processes starting, not counting. The limit of 300 files (in the
tree's order, folders first) and of 50 per call stay: on 6 Dec 2026, before T186, 2,000
files took 228 s. The 60 s request limit is far off.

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
