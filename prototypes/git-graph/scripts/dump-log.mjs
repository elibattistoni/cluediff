/*
 * Writes a repository's commits as JSON, with the fields the app's
 * `list_commits` returns (id, shortId, author, date, summary, parents), in
 * the order `git log` gives them: the prototype's data, no backend needed.
 *
 *   node scripts/dump-log.mjs <repo> <out.json> [--order=default|topo|date] [--max=N] <rev>...
 *
 * `--order=default` is what the app asks for today (plain `git log`);
 * `topo` and `date` add `--topo-order` or `--date-order`, which never show
 * a parent before its children. Several revs list the commits of all of them.
 */
import { spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";

const args = process.argv.slice(2);
const flag = (name, fallback) => {
  const found = args.find((a) => a.startsWith(`--${name}=`));
  return found ? found.slice(name.length + 3) : fallback;
};
const [repo, outFile, ...revs] = args.filter((a) => !a.startsWith("--"));
if (!repo || !outFile || revs.length === 0) {
  console.error("usage: node scripts/dump-log.mjs <repo> <out.json> [--order=default|topo|date] [--max=N] <rev>...");
  process.exit(2);
}
const order = flag("order", "default");
const max = flag("max", "");

const gitArgs = ["-C", repo, "log", "--no-show-signature", "-z", "--format=format:%H%x00%h%x00%an%x00%aI%x00%s%x00%P"];
if (order === "topo") gitArgs.push("--topo-order");
if (order === "date") gitArgs.push("--date-order");
if (max) gitArgs.push(`--max-count=${max}`);
gitArgs.push("--end-of-options", ...revs, "--");

const started = performance.now();
const run = spawnSync("git", gitArgs, { maxBuffer: 1 << 30 });
if (run.status !== 0) {
  console.error(run.stderr.toString());
  process.exit(1);
}
const fields = run.stdout.toString("utf8").split("\0");
const commits = [];
for (let i = 0; i + 5 < fields.length; i += 6) {
  commits.push({
    id: fields[i],
    shortId: fields[i + 1],
    author: fields[i + 2],
    date: fields[i + 3],
    summary: fields[i + 4],
    parents: fields[i + 5].split(" ").filter(Boolean),
  });
}
writeFileSync(outFile, JSON.stringify(commits));
console.log(`${outFile}: ${commits.length} commits (${order} order), git log took ${Math.round(performance.now() - started)} ms`);
