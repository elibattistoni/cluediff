/*
 * Times `git log` for one page of 200 commits, as the app's `list_commits`
 * asks for it, in the three commit orders and at several depths (`--skip`):
 * what a child-before-parent order costs per page.
 *
 *   node scripts/bench-git.mjs <repo> <rev> [skip ...]
 *
 * Plain `git log` stops as soon as it has the page. `--topo-order` and
 * `--date-order` must know every child of a commit before showing it; with
 * a commit-graph file (`git commit-graph write`, also written by `git gc`)
 * git has generation numbers and can stop early too.
 */
import { spawnSync } from "node:child_process";

const [repo, rev, ...skipArgs] = process.argv.slice(2);
if (!repo || !rev) {
  console.error("usage: node scripts/bench-git.mjs <repo> <rev> [skip ...]");
  process.exit(2);
}
const skips = skipArgs.length > 0 ? skipArgs.map(Number) : [0, 1000, 10000, 50000];
const RUNS = 7;
const ORDERS = [
  ["plain", []],
  ["--topo-order", ["--topo-order"]],
  ["--date-order", ["--date-order"]],
];

const git = (args) => spawnSync("git", ["-C", repo, ...args], { encoding: "utf8", maxBuffer: 1 << 28 });
const graph = git(["rev-parse", "--git-path", "objects/info/commit-graph"]).stdout.trim();
const hasGraph = spawnSync("test", ["-e", graph.startsWith("/") ? graph : `${repo}/${graph}`]).status === 0;
const chain = git(["rev-parse", "--git-path", "objects/info/commit-graphs"]).stdout.trim();
const hasChain = spawnSync("test", ["-e", chain.startsWith("/") ? chain : `${repo}/${chain}`]).status === 0;
console.log(`${repo} @ ${rev}: ${git(["rev-list", "--count", rev]).stdout.trim()} commits, commit-graph file: ${hasGraph || hasChain ? "yes" : "no"}`);

for (const skip of skips) {
  const cells = [];
  for (const [name, flags] of ORDERS) {
    const times = [];
    for (let run = 0; run < RUNS; run++) {
      const started = performance.now();
      const out = git([
        "log",
        "--no-show-signature",
        "-z",
        `--skip=${skip}`,
        "--max-count=200",
        "--format=format:%H%x00%h%x00%an%x00%aI%x00%s%x00%P",
        ...flags,
        "--end-of-options",
        rev,
        "--",
      ]);
      if (out.status !== 0) throw new Error(out.stderr);
      times.push(performance.now() - started);
    }
    times.sort((a, b) => a - b);
    cells.push(`${name} ${times[Math.floor(RUNS / 2)].toFixed(0)} ms`);
  }
  console.log(`  skip ${String(skip).padStart(6)}: ${cells.join(" · ")}  (median of ${RUNS})`);
}
