# Git graph prototype (T200)

A test page for the decision in [docs/git-graph.md](../../docs/git-graph.md): the app's
History list (the same `VirtualList`, 48 px rows, 200 commits a page) with a graph column,
drawn by our own lane layout or, for comparison, by two libraries. It is not part of the
app: nothing in `src/` imports it, and its two libraries are only in this folder's
`package.json`.

## Files

| File | What it is |
| --- | --- |
| `src/lanes.ts`, `src/lanes.test.ts` | Our own lane layout and its 16 tests (they run with `npm test`). |
| `src/GraphCell.tsx`, `src/proto.css` | One row's graph as SVG, and the draft lane colours. |
| `src/Prototype.tsx` | The page: list, controls, first-draw timer, scroll test. |
| `src/LibraryViews.tsx` | `commit-graph` and `@tomplum/react-git-log`, given the same commits. |
| `scripts/make-repo.mjs` | Builds a test repository with a busy history (`git fast-import`). |
| `scripts/dump-log.mjs` | Writes a repository's commits to JSON, in plain, `--topo-order` or `--date-order`. |
| `scripts/bench-layout.mjs` | Times the layout in Node. |
| `scripts/bench-git.mjs` | Times one page of `git log` in the three orders. |
| `vite.size.config.ts` | Measures the bundle size of our own code and of each library. |

## Run it

From the repository's root, after `npm ci` there:

```sh
# The two libraries (only needed for the "Library: …" choices and the size builds).
(cd prototypes/git-graph && npm ci --ignore-scripts)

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
