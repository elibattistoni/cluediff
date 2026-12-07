# Git graph: a library or our own lane layout (T200)

How ClueDiff will draw the git graph next to the History list (T210, R0.5). This page
compares two existing libraries with a lane layout of our own, with measurements from a
prototype (`prototypes/git-graph/`).

**Decided on 6 Dec 2026 (Elisa): our own lane layout.** T210 built the graph into the
History tab: the layout and the cell are now `src/graph/lanes.ts` and `GraphCell.tsx`
(the prototype imports them from there). What T210 decided is under "Decided in T210".

**Why:** both libraries are whole components that draw
every commit they are given, so neither fits the History list (only the rows in view, 200
commits a page), neither can keep the graph narrow on a busy history, and one is blocked
by the app's content security policy. Our own layout is 1.9 kB (gzip), lays out 83,187
commits in 40 ms and scrolls without a missed frame.

## What the graph has to do

From T210, the Project brief and the code as it is on `main`:

- It sits **next to the commit list, never full-width**: the History panel is 272 px wide
  by default and resizable.
- It works with the **History list as built** (T190): `VirtualList` draws only the rows in
  view (48 px each) and the commits load 200 at a time (`src/HistoryPanel.tsx`).
- It is **smooth on a repository with 10,000+ commits** (T210's check).
- It passes the app's **content security policy**, `default-src 'self'`
  (`src-tauri/tauri.conf.json`): a `<style>` tag added by a script is blocked unless it
  carries the page's nonce (CodeMirror gets it through `src/cspNonce.ts`).
- It takes the **design tokens** (colours, light and dark).
- A new package needs a clean registry check and a licence that fits FSL-1.1-ALv2 (MIT,
  Apache-2.0 and BSD do).

## Candidates

Registry facts of 6 Dec 2026 (`npm view`, the download counts API, the GitHub API).

| | `commit-graph` 2.4.0 | `@tomplum/react-git-log` 3.5.1 | Our own layout |
| --- | --- | --- | --- |
| Licence | MIT in `package.json`; Apache-2.0 in its LICENSE file and repository | Apache-2.0 | ours (FSL-1.1-ALv2) |
| First published | 28 Jun 2023 | 20 Mar 2025 | – |
| Registry entry last changed | 29 Mar 2026 | 7 Feb 2026 | – |
| Downloads, last week | 4,128 | 556 | – |
| Source | `liuliu-dev/CommitGraph`, 29 stars, last push 26 Oct 2026; DoltHub uses it | `TomPlum/react-git-log`, 27 stars, last push 4 Dec 2026 | `prototypes/git-graph/src/lanes.ts`, `GraphCell.tsx` |
| Packages it brings, besides React | 14, among them a second copy of React (18.3.1), `react-tooltip`, `react-icons`, `reactjs-popup` | 5: `dayjs`, `classnames`, `fastpriorityqueue`, `react-tiny-popover`, `@uidotdev/usehooks` | none |
| What it is | The graph and its own commit rows, one component. "Infinite scroll" adds each page to the page's elements | Tags, graph (HTML grid or canvas) and its own table, one component. Takes the whole log | A function from commits to rows, and an SVG cell per row |

Both libraries together install 23 packages, all from `registry.npmjs.org`, MIT or
Apache-2.0, none with an install script; `npm audit` finds nothing.

They were installed only in the prototype's folder, for these measurements, and removed
again once the decision was made (Elisa, 6 Dec 2026: no third-party package on `main` for
a comparison that is over). To repeat the library measurements, take the prototype as it
was in [pull request #51](https://github.com/elibattistoni/cluediff/pull/51), commits
`0bd787d` (the prototype's own `package.json`), `dc424b8` (`src/LibraryViews.tsx`) and
`a5710b7` (the size builds).

**Neither library offers its lane layout as a function.** Each exports only React
components, so the graph can't be drawn as a column of the app's own list: the library
would replace the list, with its own rows, selection and keyboard handling.

Rejected without installing:

- `@gitgraph/react` 1.6.0 (5,366 downloads a week, 3,064 stars): the repository is
  archived and the last release is of April 2022. The graph is built by calling `branch()`
  and `commit()`, as a drawing tool, not from a repository's commits.
- `git-graph-svg` 2.0.5: first published 23 Feb 2026, 46 downloads a week, a repository
  with no stars and no licence file. Too young to trust.
- The forks `@dolthub/gitgraph-react` (30 downloads a week), `mihai-graph` (35) and
  `@dreamcatcher-tech/commit-graph` (18.6 MB unpacked, last changed Sep 2024).

## Measurements

**Setup:** Apple M3, macOS 27.2.1, Chrome 158.0.8127.89 on a 60 Hz screen (16.7 ms a
frame), Node 26.13.1, git 2.54.0. The prototype's production build, in a 480 px panel
unless said otherwise. WebKit (the engine of the Mac app) was measured once, in Safari,
for T210's limits: see the end of "Decided in T210".

**Histories:**

- **Generated, 12,000 commits** (`scripts/make-repo.mjs`, seed 1): 11,944 on `main`, 1,028
  merges, topic branches (up to 9 open at once, some stacked), `main` merged into topics,
  a `maint` branch, one merge with 4 parents, a second first commit, 34 commits dated
  before their parent, 11 branches left.
- **Generated, 100,000 commits** (seed 2): 99,965 on `main`, 342 dated before their parent.
- **git/git** at `566b6997` (30 Nov 2026): 83,187 commits, 21,550 merges, 37 with 3 or more
  parents. A hard case: topic branches split off hundreds to 17,000 commits before they
  are merged.

### First draw

From the commits being ready to the second frame after the update, and the elements the
panel then holds. Generated history, `--date-order`.

| Commits given | Our own (8 lanes) | `commit-graph` | `react-git-log`, grid | `react-git-log`, canvas |
| --- | --- | --- | --- | --- |
| 200 | 18 ms, 336 elements | 35 ms, 4,353 | 63 ms, 4,954 | 30 ms, 813 |
| 2,000 | 27 ms, 336 | 159 ms, 42,297 | 522 ms, 56,852 | 100 ms, 8,013 |
| 11,944 | 33 ms, 336 | 1,513 ms, 253,325 | 3,427 ms, 341,178 | 595 ms, 47,789 |
| 83,187 (git/git) | 65 ms, 372 | not run | not run | not run |

Our own draws the same 30 or so rows whatever the list's length; the libraries draw every
commit.

### Scrolling

The list scrolled at 600 rows a second for 10 seconds (6,000 rows), 200 more commits
loaded as it nears the end. A frame over 25 ms counts as missed.

| | Frames drawn | Missed | Longest frame | Elements at the end |
| --- | --- | --- | --- | --- |
| The list today, no graph (git/git) | 600 | 0 | 17.7 ms | 232 |
| Our own, 8 lanes (generated) | 600 | 0 | 17.8 ms | 527 |
| Our own, 8 lanes, cut after 40 rows (git/git) | 600 | 0 | 17.7 ms | 528 |
| Our own, no limit (git/git, 100+ lines a row) | 600 | 0 | 17.7 ms | 596 |
| `commit-graph` (generated) | 264 | 103 | 583 ms | 126,686 |
| `react-git-log`, canvas (generated) | 472 | 51 | 268 ms | 29,613 |
| `react-git-log`, grid (generated) | 91 | 46 | 1,317 ms | 120,027; it fell behind, reaching row 3,481 |

At 3,000 rows a second on git/git (30,000 rows in 10 s) our own still misses no frame
(longest 17.8 ms), like the list without a graph (17.6 ms). The time from a scroll step to
the changed rows is the same with and without the graph: a median of 3.3 ms with it (8
lanes), 3.9 ms without, 4.3 ms with no lane limit.

### Graph width on a busy history

git/git, the first 2,000 commits in `--topo-order`, in a 480 px panel:

| | Width of the graph |
| --- | --- |
| `commit-graph` | 3,323 px: the commit text is pushed out of the panel |
| `react-git-log`, canvas | 3,960 px, and the canvas stays blank |
| Our own, every line drawn | 742 px (53 lanes) |
| Our own, at most 8 lanes | 112 px |

Neither library has a setting to limit the lanes or to cut long lines.

### Size added to the app

Minified, without React (`vite.size.config.ts`; the libraries with the size builds of
commit `a5710b7`):

| | Minified | gzip |
| --- | --- | --- |
| Our own (layout and cell) | 4.5 kB | 1.9 kB |
| `commit-graph` | 113.4 kB | 33.0 kB |
| `react-git-log` | 135.6 kB + 6.7 kB of CSS | 36.8 kB + 1.9 kB |

### Content security policy

The prototype built with the app's policy (`PROTO_CSP=1`):

- **Our own:** nothing blocked. The cell is SVG with classes from a stylesheet.
- **`commit-graph`:** its 4 `<style>` tags are blocked (8 violations reported), and its
  commit text doesn't show. It has no way to pass a nonce.
- **`react-git-log`:** nothing blocked; it ships a CSS file.

### Our own layout alone

In Node (`scripts/bench-layout.mjs`), median of 5 runs. "Rows in memory" is the layout's
data for every commit.

| History | Limits | Whole list | Rows in memory | Lanes a row: median, 99%, widest | Lines cut |
| --- | --- | --- | --- | --- | --- |
| Generated 12,000, `--date-order` | none | 5.4 ms | 5.6 MB | 11, 12, 14 | 0 |
| Generated 12,000, `--date-order` | 8 lanes, cut after 40 rows | 5.6 ms | 5.1 MB | 8, 8, 8 | 1,832 |
| Generated 100,000, plain `git log` | none | 51.8 ms | 46.4 MB | 42, 80, 81 | 0 |
| git/git, `--topo-order` | none | 121.6 ms | 126.9 MB | 130, 164, 166 | 0 |
| git/git, `--topo-order` | cut after 40 rows | 43.7 ms | 39.0 MB | 10, 36, 49 | 13,158 |
| git/git, `--topo-order` | 8 lanes | 42.6 ms | 36.9 MB | 8, 8, 11 | 14,119 |
| git/git, `--topo-order` | 8 lanes, cut after 40 rows | 39.5 ms | 35.8 MB | 8, 8, 11 | 14,614 |
| git/git, `--date-order` | none | 197.0 ms | 145.2 MB | 144, 188, 197 | 0 |
| git/git, `--date-order` | 8 lanes, cut after 40 rows | 41.1 ms | 36.3 MB | 8, 8, 11 | 28,417 |

A page of 200 commits takes 0.1 to 0.3 ms on average; the slowest single page of all runs
took 37.7 ms (a one-off pause, most likely the engine tidying memory).

On git/git a row needs a median of 130 lanes with every line drawn: at any commit, that
many branches are merged above it and split off below it. No layout that draws every line
can be narrower. Cutting long lines is what makes the graph fit, and only our own layout
can do it.

### Commit order, and what it costs in git

The app lists commits with plain `git log`, by date. With wrong clocks a parent can then
come before its child, which no lane layout can draw:

| History, plain `git log` | Commits listed after one of their parents |
| --- | --- |
| Generated 12,000 | 27 |
| Generated 100,000 | 219 |
| git/git | 172 |

When that happens on the branch shown, its line jumps to another lane (in the generated
100,000 commits it drifts from lane 0 to lane 30). `--topo-order` and `--date-order` never
list a parent first. One page of 200 commits, median of 7 runs (`scripts/bench-git.mjs`):

| git/git, 83,187 commits | Plain | `--topo-order` | `--date-order` |
| --- | --- | --- | --- |
| No commit-graph file, first page | 13 ms | 433 ms | 397 ms |
| No commit-graph file, after 50,000 commits | 237 ms | 393 ms | 394 ms |
| With a commit-graph file, first page | 12 ms | 14 ms | 13 ms |
| With a commit-graph file, after 50,000 commits | 21 ms | 36 ms | 38 ms |

Without git's commit-graph file (a cache that `git gc` writes), the two orders walk the
whole history for every page: 3 to 5 ms per 1,000 commits (295 ms at 100,000 generated
commits, 400 ms at git/git's 83,187), so 30 to 50 ms a page at 10,000 commits. ClueDiff is
read-only and must not write that file itself.

**In the app the file is never used** (found in T210): the private view ClueDiff runs git
in sets `commitGraph = false` (`src-tauri/src/git/view.rs`), since the repository controls
that file and it can claim other parents for a commit. So the "without" rows above are what
the app gets in every repository, and the "with" rows don't apply.

## Why not a library

1. **They don't fit the list.** Both draw every commit they hold. The History list draws
   about 30 rows and loads 200 commits at a time; a library would replace it, with its own
   rows, selection, keyboard handling and look, in place of what T190 built.
2. **They are slow where it counts.** With 12,000 commits the first draw takes 0.6 to 3.4
   seconds against 33 ms, and scrolling misses 46 to 103 frames against none.
3. **They can't keep the graph narrow.** On git/git the graph is 3,300 to 4,000 px wide in
   a 480 px panel. T210 asks for a graph that is never full-width.
4. **`commit-graph` is blocked by the content security policy**, and brings a second copy
   of React.
5. **They cost 18 to 21 times the size** (33 to 39 kB gzip against 1.9 kB), and 14 or 5
   more packages to watch for supply-chain changes.

What a library would save: writing and keeping about 360 lines (the layout and the cell)
and their tests. The prototype already has them, with 16 tests.

## How our own layout works

`src/graph/lanes.ts`, in short:

- It reads the commits in list order and keeps one fact between rows: **which commit each
  lane is waiting for**. So it lays out page after page as they load, each row once, and a
  row never changes after it is drawn.
- **Lanes are fixed columns.** A line bends only where it starts (at a merge) and where it
  ends (at the commit it leads to). The branch shown stays in lane 0.
- A commit takes the leftmost lane that waits for it; the other lanes waiting for it end
  there. Its first parent goes on in the same lane; a merged branch gets the nearest free
  lane on the right, in a new colour.
- **Long lines can be cut** (`cutAfter`): a line that has passed that many rows ends with
  a small arrowhead and frees its lane; the commit it led to shows an arrowhead when it
  comes. gitk cuts long lines with arrowheads too.
- **A row can be limited to N lanes** (`maxLanes`): when a new line finds them all taken,
  the line that has waited longest is cut. A merge with more parents than lanes gives the
  rest no line: like cut lines, their commits show the arrowhead when they come, so every
  dot stays within the limit (Codex review of PR #54; before, such a merge went over it).
- Each row is a few numbers (`lane, colour` pairs), so `GraphCell.tsx` draws it as one
  SVG, with one path per colour and no inline styles.

## Decided in T210

Elisa's choices of 7 Dec 2026 (Notion T210):

- **Commit order:** `list_commits` asks git for `--topo-order`: a branch's commits stay
  together, and git/git needs half the cuts of `--date-order` (14,614 against 28,417). A
  Rust test builds a history with a wrong clock and checks that no commit comes after its
  parent, on one page or many.
- **Cost on large repositories:** accepted for now. Since the app never uses the
  commit-graph file (see "Commit order, and what it costs in git"), each page walks the
  whole history: about 50 ms at 12,000 commits, 400 ms at 83,000, about 6 s (estimated) at
  1.3 million. Walking once per branch tip and serving pages from memory is the follow-up
  task T211.
- **Limits:** at most 6 lanes of 12 px (72 px), lines longer than 40 rows cut with arrows
  (`GRAPH_OPTIONS` in `src/history.ts`). The column is as wide as the widest row laid out
  so far, so a history without branches takes one lane; it only grows as pages load.
- **One branch:** the branch picked in History; the layout can take several tips, but
  listing all branches together is left for later.
- **Colours:** the branch shown in accent; the other lines in turn in four soft hues of
  the graph's own (`--graph-1` to `--graph-4`: teal, violet, amber, rose), so no line
  takes a colour that means something else in ClueDiff (added, deleted, side A or B). See
  docs/design.md, "In code (T210, git graph)".

Measured on 7 Dec 2026 (T210's check), the prototype's production build on the app's
`src/graph`, with T210's limits (6 lanes, cut after 40 rows), in a 272 px panel (the app's
default), 200 commits a page, Chrome, the same Mac as above. The machine was busy with
other work (load average about 12), so the list without the graph missed frames too; the
graph adds none beyond that noise. The pages come from JSON here: git's own time per page
is in "Commit order, and what it costs in git".

| Generated history, `--topo-order`, 10 s | Rows a second | Frames | Missed | Longest frame | Scroll step to rows changed, median |
| --- | --- | --- | --- | --- | --- |
| 12,000 commits, no graph | 600 | 578 | 9 | 166.5 ms | 4.2 ms |
| 12,000 commits, graph | 600 | 599 | 1 | 33.3 ms | 5.5 ms |
| 12,000 commits, no graph | 3,000 | 598 | 2 | 33.2 ms | 8.1 ms |
| 12,000 commits, graph | 3,000 | 600 | 0 | 17.8 ms | 10.3 ms |
| 100,000 commits, graph | 600 | 599 | 2 | 33.6 ms | 5.4 ms |
| 100,000 commits, graph (30,000 rows) | 3,000 | 585 | 10 | 67.5 ms | 10.3 ms |

The same check in **Safari** (WebKit, the Mac app's engine), on 7 Dec 2026, after the
Codex review fixes; Safari rounds times to whole milliseconds:

| Generated history, `--topo-order`, 10 s, graph | Rows a second | Frames | Missed | Longest frame | Scroll step to rows changed, median |
| --- | --- | --- | --- | --- | --- |
| 12,000 commits (6,000 rows) | 600 | 600 | 0 | 23 ms | 3 ms |
| 12,000 commits (11,922 rows) | 3,000 | 600 | 1 | 35 ms | 2 ms |

The layout alone, in Node, under the same load: 13.3 ms for the 12,000 commits, 188 ms
for the 100,000 (slowest page of 200: 63.8 ms); 5 lanes a row at the median, 757 and
6,227 lines cut.

Still open:

- **Memory:** 0.4 kB a commit (36 MB at 83,000 commits). Enough for now; the pairs could
  go into one typed array if it ever matters.
- **Shallow clones:** a commit where the clone cut the history ends its lane (tested); it
  has no mark of its own yet.
- **WebKit:** measured in Safari, not inside the Mac app's own window (see "Decided in
  T210"). The two use the same engine.
- **Branch labels** on the graph (tips, tags): not part of T210.

## Running the prototype

See `prototypes/git-graph/README.md`. In short:

```sh
node prototypes/git-graph/scripts/make-repo.mjs /tmp/gen-12k 12000 1      # a test repository
node prototypes/git-graph/scripts/dump-log.mjs /tmp/gen-12k prototypes/git-graph/public/data/gen-12k-date.json --order=date main
npx vite prototypes/git-graph                                             # http://localhost:1422
```
