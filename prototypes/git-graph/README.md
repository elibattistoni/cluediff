# Git graph prototype (T200)

A test page for the decision in [docs/git-graph.md](../../docs/git-graph.md): the app's
History list (the same `VirtualList`, 48 px rows, 200 commits a page) with a graph column,
drawn by our own lane layout. It is not part of the app: nothing in `src/` imports it, and
it needs no package of its own. Since T210 the layout and the cell are the app's own
(`src/graph/`): the page and the scripts import them from there, so they measure the code
the app runs.

The two libraries it was compared with (`commit-graph`, `@tomplum/react-git-log`) were
removed after the decision; the document says in which commits of pull request #51 to
find them.

## Files

| File | What it is |
| --- | --- |
| `../../src/graph/lanes.ts`, `lanes.test.ts`, `GraphCell.tsx` | The app's lane layout, its tests and one row's graph as SVG (moved there in T210). |
| `src/proto.css` | The test page's own styles. |
| `src/Prototype.tsx` | The page: list, controls, first-draw timer, scroll test. |
| `scripts/make-repo.mjs` | Builds a test repository with a busy history (`git fast-import`). |
| `scripts/dump-log.mjs` | Writes a repository's commits to JSON, in plain, `--topo-order` or `--date-order`. |
| `scripts/bench-layout.mjs` | Times the layout in Node. |
| `scripts/bench-git.mjs` | Times one page of `git log` in the three orders. |
| `vite.size.config.ts` | Measures the bundle size of the layout and the cell. |

## Run it

From the repository's root, after `npm ci` there:

```sh
# Test data: the page reads public/data/<name>.json (ignored by git). The names it
# offers are in DATASETS, in src/Prototype.tsx.
node prototypes/git-graph/scripts/make-repo.mjs /tmp/gen-12k 12000 1
node prototypes/git-graph/scripts/dump-log.mjs /tmp/gen-12k prototypes/git-graph/public/data/gen-12k-date.json --order=date main

npx vite prototypes/git-graph                       # development, http://localhost:1422
npx vite build prototypes/git-graph                 # production build …
npx vite preview prototypes/git-graph               # … at http://localhost:1423
PROTO_CSP=1 npx vite build prototypes/git-graph     # the build with the app's content security policy
npx tsc -p prototypes/git-graph                     # type check
```

The page's choices can also be set in the address, e.g.
`?data=git-topo&graph=own&lanes=8&cut=40&width=360`, and a script can run the scroll test
with `await window.proto.scrollTest(600, 10)` (rows a second, seconds).

For git/git: `git clone --filter=tree:0 --no-checkout --single-branch https://github.com/git/git.git`
(commits only, 40 MB), then `dump-log.mjs` with `--order=topo HEAD` to `git-topo.json`.

## Timings

```sh
node --expose-gc prototypes/git-graph/scripts/bench-layout.mjs --cut=40 --max-lanes=8 prototypes/git-graph/public/data/git-topo.json
node prototypes/git-graph/scripts/bench-git.mjs <repo> <rev>
npx vite build prototypes/git-graph --config prototypes/git-graph/vite.size.config.ts
gzip -9 -c prototypes/git-graph/dist-size/graph.js | wc -c
```
