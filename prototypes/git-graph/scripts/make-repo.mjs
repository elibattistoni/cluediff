/*
 * Builds a test repository with a busy history, for the git graph prototype
 * (T200): a main line, topic branches merged back with merge commits, topics
 * stacked on topics, main merged into topics, a `maint` branch merged into
 * main again and again, one merge with 4 parents, a second root, a few
 * commits dated before their parent, and some branches left unmerged.
 *
 *   node scripts/make-repo.mjs <new folder> [commits = 12000] [seed = 1]
 *
 * The commits have no files (the graph needs only ids and parents), so
 * `git fast-import` writes 100,000 of them in a few seconds. The same seed
 * gives the same history.
 */
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync } from "node:fs";

const [dir, countArg = "12000", seedArg = "1"] = process.argv.slice(2);
if (!dir) {
  console.error("usage: node scripts/make-repo.mjs <new folder> [commits] [seed]");
  process.exit(2);
}
if (existsSync(dir)) {
  console.error(`${dir} exists already: choose a new folder`);
  process.exit(2);
}
const total = Number(countArg);

// A small seeded random generator (mulberry32), so a run can be repeated.
let state = Number(seedArg) >>> 0;
function random() {
  state = (state + 0x6d2b79f5) >>> 0;
  let t = state;
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
const between = (min, max) => min + Math.floor(random() * (max - min + 1));
const pick = (list) => list[Math.floor(random() * list.length)];

const AUTHORS = ["Ada Rossi", "Ben Okafor", "Chiara Lund", "Dmitri Vale", "Emi Tanaka", "agent-claude", "agent-codex"];
const out = [];
let marks = 0;
let clock = 1_600_000_000;
let skewed = 0;

/** Writes one commit and returns its mark. `parents`: marks, first parent first; none for a root. */
function commit(summary, parents, ref = "refs/heads/work") {
  const mark = ++marks;
  clock += between(60, 7200);
  // About 1 commit in 300 is dated two days before its parent: a wrong clock.
  let date = clock;
  if (parents.length > 0 && random() < 1 / 300) {
    date = clock - 2 * 86_400;
    skewed++;
  }
  const who = pick(AUTHORS);
  const ident = `${who} <${who.toLowerCase().replace(/\W+/g, ".")}@example.com> ${date} +0000`;
  out.push(`commit ${ref}`, `mark :${mark}`, `author ${ident}`, `committer ${ident}`);
  out.push(`data ${Buffer.byteLength(summary)}`, summary);
  parents.forEach((p, i) => out.push(`${i === 0 ? "from" : "merge"} :${p}`));
  out.push("");
  return mark;
}

let main = commit("Initial commit", []);
let maint = commit("Start maint", [main]);
main = commit("Start the next cycle", [main]);
/** Open topic branches: their tip and how many commits they still get. */
let topics = [];
let topicCount = 0;
let octopus = false;
let secondRoot = false;

while (marks < total) {
  const roll = random();
  const done = topics.findIndex((t) => t.left <= 0);
  if (done >= 0) {
    const [topic] = topics.splice(done, 1);
    main = commit(`Merge branch '${topic.name}'`, [main, topic.tip]);
  } else if (!octopus && marks > total * 0.3 && topics.length >= 3) {
    // One merge of three topics at once: 4 parents.
    const three = topics.splice(0, 3);
    main = commit(`Merge branches ${three.map((t) => `'${t.name}'`).join(", ")}`, [main, ...three.map((t) => t.tip)]);
    octopus = true;
  } else if (!secondRoot && marks > total * 0.6) {
    // A history with its own first commit, merged in (as git/git did with gitk).
    let other = commit("Initial commit of the imported tool", [], "refs/heads/work-root2");
    for (let i = 0; i < 40; i++) other = commit(`Imported tool: change ${i + 1}`, [other]);
    main = commit("Merge the imported tool's history", [main, other]);
    secondRoot = true;
  } else if (roll < 0.1 && topics.length < 9) {
    // A new topic, from main or (1 in 5) stacked on another topic.
    const base = topics.length > 0 && random() < 0.2 ? pick(topics).tip : main;
    const name = `topic/${++topicCount}`;
    topics.push({ name, tip: commit(`${name}: first change`, [base]), left: between(0, 25) });
  } else if (roll < 0.7 && topics.length > 0) {
    const topic = pick(topics);
    if (random() < 0.04) {
      // The base merged into the branch.
      topic.tip = commit(`Merge branch 'main' into ${topic.name}`, [topic.tip, main]);
    } else {
      topic.tip = commit(`${topic.name}: change ${between(1, 999)}`, [topic.tip]);
    }
    topic.left--;
  } else if (roll < 0.74) {
    maint = commit(`Fix ${between(1000, 9999)} on maint`, [maint]);
    if (random() < 0.3) main = commit("Merge branch 'maint'", [main, maint]);
  } else {
    main = commit(`Change ${between(1, 9999)} on main`, [main]);
  }
}

// The branches that stay: main, maint and the topics still open.
const refs = [["main", main], ["maint", maint], ...topics.map((t) => [t.name, t.tip])];
for (const [name, mark] of refs) out.push(`reset refs/heads/${name}`, `from :${mark}`, "");

mkdirSync(dir, { recursive: true });
const git = (args, input) => {
  const run = spawnSync("git", ["-C", dir, ...args], { input, encoding: "utf8", maxBuffer: 1 << 30 });
  if (run.status !== 0) {
    console.error(run.stderr);
    process.exit(1);
  }
  return run.stdout;
};
git(["init", "--quiet", "--initial-branch=main"]);
git(["fast-import", "--quiet"], out.join("\n") + "\n");
git(["update-ref", "-d", "refs/heads/work"]);
if (secondRoot) git(["update-ref", "-d", "refs/heads/work-root2"]);
console.log(`${dir}: ${marks} commits, ${refs.length} branches, ${skewed} dated before their parent`);
