/*
 * Times the lane layout (src/lanes.ts) on the dumped histories, without a
 * browser: the whole list at once and in pages of 200, as the History tab
 * loads them. Node 23.6+ runs the TypeScript file as it is.
 *
 *   node --expose-gc scripts/bench-layout.mjs [--cut=40] [--max-lanes=8] public/data/git-topo.json [more.json ...]
 *
 * `--cut=N` cuts lines that passed N rows and `--max-lanes=N` limits the
 * lanes of a row (`cutAfter` and `maxLanes` in src/lanes.ts).
 */
import { readFileSync } from "node:fs";
import { LaneLayout } from "../../../src/graph/lanes.ts";

const PAGE = 200;
const RUNS = 5;
const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];
const ms = (value) => `${value.toFixed(value < 10 ? 2 : 1)} ms`;

const cutArg = process.argv.find((a) => a.startsWith("--cut="));
const maxArg = process.argv.find((a) => a.startsWith("--max-lanes="));
const options = {
  ...(cutArg ? { cutAfter: Number(cutArg.slice(6)) } : {}),
  ...(maxArg ? { maxLanes: Number(maxArg.slice(12)) } : {}),
};

for (const file of process.argv.slice(2).filter((a) => !a.startsWith("--"))) {
  const commits = JSON.parse(readFileSync(file, "utf8"));

  const whole = [];
  let layout;
  for (let run = 0; run < RUNS; run++) {
    const started = performance.now();
    layout = new LaneLayout(options);
    layout.add(commits);
    whole.push(performance.now() - started);
  }

  // In pages: the total, and the slowest single page (what one scroll step costs).
  const totals = [];
  let slowest = 0;
  for (let run = 0; run < RUNS; run++) {
    const paged = new LaneLayout(options);
    let total = 0;
    for (let at = 0; at < commits.length; at += PAGE) {
      const started = performance.now();
      paged.add(commits.slice(at, at + PAGE));
      const took = performance.now() - started;
      total += took;
      if (took > slowest) slowest = took;
    }
    totals.push(total);
  }

  // Memory of the rows alone: the heap with and without them.
  let memory = "not measured (run with --expose-gc)";
  if (globalThis.gc) {
    layout = null;
    globalThis.gc();
    const before = process.memoryUsage().heapUsed;
    layout = new LaneLayout(options);
    layout.add(commits);
    globalThis.gc();
    memory = `${((process.memoryUsage().heapUsed - before) / 1e6).toFixed(1)} MB`;
  }

  const widths = layout.rows.map((row) => row.width).sort((a, b) => a - b);
  const at = (share) => widths[Math.min(widths.length - 1, Math.floor(widths.length * share))];
  const lines = layout.rows.reduce(
    (sum, row) => sum + (row.through.length + row.joins.length + row.forks.length + row.cuts.length) / 2,
    0,
  );
  const cut = layout.rows.reduce((sum, row) => sum + row.cuts.length / 2, 0);
  console.log(
    [
      `${file} (${cutArg ? `lines cut after ${options.cutAfter} rows` : "no cut by rows"}, ${maxArg ? `at most ${options.maxLanes} lanes` : "no lane limit"})`,
      `  commits ${commits.length}`,
      `  layout, whole list: ${ms(median(whole))} (median of ${RUNS})`,
      `  layout, pages of ${PAGE}: ${ms(median(totals))} in all, slowest page ${ms(slowest)}`,
      `  rows in memory: ${memory}`,
      `  lanes per row: median ${at(0.5)}, 90% of rows up to ${at(0.9)}, 99% up to ${at(0.99)}, widest ${layout.maxWidth}`,
      `  lines per row: ${(lines / commits.length).toFixed(1)} on average`,
      `  lines cut: ${cut}`,
      `  commits listed after a parent: ${layout.parentsAbove}`,
    ].join("\n"),
  );
}
