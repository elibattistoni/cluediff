import type {
  Backend,
  Branch,
  BranchBase,
  ChangeKind,
  ChangedFile,
  Commit,
  ComparisonId,
  FileContent,
  FileId,
  FolderEntry,
  FolderId,
  FolderListing,
  MergedBranch,
  PickedRepo,
  RepoId,
  Side,
  Worktree,
} from "./types";
import { countChangedLines } from "../lineCounts";
import { MAX_COMMIT_SKIP } from "./types";

/** Path of the fake repository's main worktree. */
export const DEMO_REPO = "/demo/cluediff";
/** The agent's worktree: what "Open repository" picks in the demo. */
export const AGENT_WORKTREE = "/demo/cluediff-agent";

/** The demo's repository ids, like the ones `pick_repo` issues. */
export const DEMO_REPO_ID = "repo-1" as RepoId;
export const AGENT_REPO_ID = "repo-2" as RepoId;

const PICKED: Record<RepoId, string> = {
  [DEMO_REPO_ID]: DEMO_REPO,
  [AGENT_REPO_ID]: AGENT_WORKTREE,
};

/** The folder behind `repo`; like the desktop app, unknown ids are rejected. */
function pickedPath(repo: RepoId): string {
  if (!Object.prototype.hasOwnProperty.call(PICKED, repo)) {
    throw new Error("unknown repository: open it again");
  }
  return PICKED[repo];
}

/**
 * File contents of one side: text, the size of a binary file, or the target
 * of a symlink.
 */
type Snapshot = Record<string, string | { binary: number } | { link: string }>;

/**
 * A generated TypeScript file of about 2 MB (30,000 lines), to see that syntax
 * colours don't slow a large diff down. The new version changes one line in
 * the middle and adds one at the end.
 */
function largeFile(changed: boolean): string {
  const lines: string[] = [];
  for (let i = 0; i < 30_000; i++) {
    const body = changed && i === 15_000 ? `"route " + (id + 1)` : `"route " + id`;
    lines.push(`export function route${i}(id: number): string { return ${body}; } // ${i}`);
  }
  if (changed) lines.push("export const ROUTES = 30_000;");
  return `${lines.join("\n")}\n`;
}

/** One small file per coloured language, before the agent's uncommitted edits. */
const SAMPLES: Snapshot = {
  "package.json": '{\n  "name": "demo-app",\n  "private": true,\n  "version": "0.1.0"\n}\n',
  "src/app.css": "/* Layout */\n.app {\n  display: grid;\n  color: #222;\n}\n",
  "src-tauri/src/main.rs":
    'fn main() {\n    let name = String::from("demo");\n    println!("hello {}", name);\n}\n',
  "tools/stats.py":
    '# Counts the lines of a file.\ndef count(path):\n    with open(path) as f:\n        return len(f.readlines())\n',
  "src/routes.ts": largeFile(false),
};

/**
 * Files no side changes, so the Files tab's "All" has unchanged files to
 * show: one in a changed folder, and a folder with none changed.
 */
const UNCHANGED: Snapshot = {
  ".editorconfig": "root = true\n\n[*]\nindent_style = space\nindent_size = 2\n",
  "src/config.ts": 'export const API_URL = "https://example.com/api";\n',
  "src/components/Button.tsx":
    'export function Button({ label }: { label: string }) {\n  return <button type="button">{label}</button>;\n}\n',
  "src/components/Card.tsx":
    "export function Card({ children }: { children: React.ReactNode }) {\n  return <div className=\"card\">{children}</div>;\n}\n",
};

/**
 * A long generated history before "Add login", so the History tab has
 * thousands of commits to scroll through. Commit 1 is the first (root)
 * commit. The demo app's files (`APP`, all but `src/login.ts`) come one by
 * one in older commits; every other commit makes 1 to 3 small changes: an
 * edit of one or two lines of a `src/parts/` file, a note added, an old one
 * deleted or moved to `notes/archive/` (a rename), a changelog line. Some
 * commits are on topic branches merged back (see `historyShape`), so the
 * History tab's git graph has lanes to draw (A is the first parent).
 */
export const DEMO_HISTORY_LENGTH = 5_000;
/** The `src/parts/part-<k>.ts` files the commits edit, and their lines. */
const HISTORY_PARTS = 8;
const PART_LINES = 12;
const HISTORY_AUTHORS = ["Elisa", "Coding agent", "Sam Rivera", "Robin Chen"];
const PART_VERBS = ["Tune", "Fix", "Adjust", "Simplify"];
/** Hours between two generated commits; the newest is a day before "Add login". */
const HISTORY_STEP_HOURS = 7;
/** The file "Add login" adds; every other file of the app comes in the generated history. */
const LOGIN_FILE = "src/login.ts";

/** A 40-digit hex id for generated commit `n`, like a git object id: stable, unique. */
function historyId(n: number): string {
  let out = "";
  let h = (n * 2654435761) >>> 0;
  while (out.length < 40) {
    h ^= h << 13;
    h ^= h >>> 17;
    h ^= h << 5;
    h >>>= 0;
    out += h.toString(16).padStart(8, "0");
  }
  // The number at the end keeps the ids unique whatever the mixing does.
  return out.slice(0, 32) + n.toString(16).padStart(8, "0");
}

/** A number from 0 to 1 that depends only on `n` and `salt`: the same on every run. */
function historyRandom(n: number, salt: number): number {
  let h = (Math.imul(n, 2654435761) ^ Math.imul(salt + 1, 40503)) >>> 0;
  h ^= h >>> 16;
  h = Math.imul(h, 2246822507) >>> 0;
  h ^= h >>> 13;
  h = Math.imul(h, 3266489909) >>> 0;
  h ^= h >>> 16;
  return (h >>> 0) / 2 ** 32;
}

/** The files of the generated history at one commit, as numbers and lists (cheap to replay). */
interface HistoryState {
  /** The app's files added so far, in `APP_ORDER`. */
  app: number;
  /** `parts[k][line]`: the step that last set that line. */
  parts: number[][];
  /** Notes in `notes/`, oldest first (their step numbers). */
  notes: number[];
  /** Notes moved to `notes/archive/`. */
  archived: number[];
  /** The changelog's steps. */
  changelog: number[];
}

/** The order the app's files come in: README and package.json first, the login file never. */
function appOrder(app: Snapshot): string[] {
  const first = ["README.md", "package.json"];
  return [...first, ...Object.keys(app).filter((p) => !first.includes(p) && p !== LOGIN_FILE)];
}

/** The commit that adds the app's file `i` (0 and 1 come with the first commit). */
function appCommit(i: number): number {
  return i < 2 ? 1 : 40 + (i - 2) * 230;
}

/**
 * Plays the generated history up to commit `upTo` and returns its files'
 * state; `onCommit` gets each commit's summary.
 */
function replayHistory(upTo: number, appFiles: number, onCommit?: (n: number, summary: string) => void): HistoryState {
  const state: HistoryState = {
    app: 2,
    parts: Array.from({ length: HISTORY_PARTS }, () => Array<number>(PART_LINES).fill(1)),
    notes: [],
    archived: [],
    changelog: [1],
  };
  onCommit?.(1, "Start the demo app");
  for (let n = 2; n <= upTo; n++) {
    if (state.app < appFiles && appCommit(state.app) === n) {
      onCommit?.(n, `Add ${APP_ORDER[state.app]}`);
      state.app += 1;
      continue;
    }
    const changes = 1 + Math.floor(historyRandom(n, 0) * 3);
    let summary = "";
    for (let c = 0; c < changes; c++) {
      const pick = historyRandom(n, 10 + c);
      let said: string;
      if (pick < 0.45) {
        const part = Math.floor(historyRandom(n, 20 + c) * HISTORY_PARTS);
        const line = Math.floor(historyRandom(n, 30 + c) * PART_LINES);
        state.parts[part][line] = n;
        if (historyRandom(n, 40 + c) < 0.3) state.parts[part][(line + 5) % PART_LINES] = n;
        said = `${PART_VERBS[n % PART_VERBS.length]} part ${part}`;
      } else if (pick < 0.65 || state.notes.length < 2) {
        state.notes.push(n);
        said = `Add note ${n}`;
      } else if (pick < 0.75 && state.notes.length >= 4) {
        const gone = state.notes.shift();
        said = `Remove note ${gone}`;
      } else if (pick < 0.85) {
        const moved = state.notes.shift() as number;
        state.archived.push(moved);
        said = `Archive note ${moved}`;
      } else {
        state.changelog.push(n);
        said = "Update the changelog";
      }
      if (c === 0) summary = said;
    }
    onCommit?.(n, changes > 1 ? `${summary} (+${changes - 1} more)` : summary);
  }
  return state;
}

/** A note's text: different for every note, so a moved one shows as renamed. */
const noteText = (step: number) => `# Note ${step}\n\nWritten in step ${step}.\n`;

/** The files of generated commit `n` (1 to `DEMO_HISTORY_LENGTH`). */
function historySnapshot(n: number): Snapshot {
  const state = replayHistory(n, APP_ORDER.length);
  const snapshot: Snapshot = {};
  for (const path of APP_ORDER.slice(0, state.app)) snapshot[path] = APP[path];
  state.parts.forEach((lines, part) => {
    const body = lines.map((step, line) => `export const value${line} = ${step};`).join("\n");
    snapshot[`src/parts/part-${part}.ts`] = `// Part ${part} of the demo.\n${body}\n`;
  });
  for (const step of state.notes) snapshot[`notes/note-${step}.md`] = noteText(step);
  for (const step of state.archived) snapshot[`notes/archive/note-${step}.md`] = noteText(step);
  snapshot["CHANGELOG.md"] = `# Changelog\n\n${state.changelog.map((step) => `- Step ${step}`).join("\n")}\n`;
  return snapshot;
}

/**
 * Topic branches of the generated history, as offsets in a block of
 * commits: the commits on the topic, then the main-line commit that merges
 * it. Every 60 commits a short topic, and two that overlap (three lanes);
 * every 600 a long one, over 40 rows, which the graph cuts with arrows
 * (four lanes where it passes the two).
 * The files don't follow the branches: each commit still holds the
 * history's changes up to its number, so a commit whose first parent is
 * further back compares with more changes.
 */
const TOPICS: { every: number; on: number[]; merge: number }[] = [
  { every: 60, on: [10, 12, 14, 16], merge: 17 },
  { every: 60, on: [21, 24, 27, 30, 33], merge: 36 },
  { every: 60, on: [22, 26, 31], merge: 38 },
  { every: 600, on: [41, 47, 53, 59, 101, 107, 113, 119, 161, 167, 173, 179], merge: 222 },
];

/**
 * The parents of generated commits 1 to `length` (`parents[n]`, numbers),
 * and the merges, with the first commit of the topic they merge. A topic
 * splits off the main line's newest commit before its first commit; one
 * merged after `length` is left on the main line, so every commit is
 * reachable from the last one.
 */
function historyShape(length: number): { parents: number[][]; merges: Map<number, number> } {
  const topicOf = new Map<number, number>();
  const merges = new Map<number, number>();
  TOPICS.forEach((topic, t) => {
    for (let start = 1; start + topic.merge <= length; start += topic.every) {
      for (const at of topic.on) {
        if (topicOf.has(start + at)) throw new Error(`demo topics overlap at ${start + at}`);
        topicOf.set(start + at, t + 1);
      }
      merges.set(start + topic.merge, start + topic.on[0]);
    }
  });
  const parents: number[][] = [[], []];
  // The newest commit of the main line (0) and of each topic (0: none yet).
  const last: number[] = [1];
  for (let n = 2; n <= length; n++) {
    const topic = topicOf.get(n);
    if (topic === undefined) {
      const from = merges.get(n);
      parents[n] = from === undefined ? [last[0]] : [last[0], last[topicOf.get(from)!]];
      last[0] = n;
    } else {
      parents[n] = [last[topic] || last[0]];
      last[topic] = n;
    }
    if (merges.has(n)) last[topicOf.get(merges.get(n)!)!] = 0;
  }
  return { parents, merges };
}

/** The commit for generated commit `n`, with its summary and its parents' numbers. */
function historyCommit(n: number, summary: string, newestDate: number, parents: number[], merges: Map<number, number>): Commit {
  const id = historyId(n);
  const topic = merges.get(n);
  const date = new Date(newestDate - (DEMO_HISTORY_LENGTH - n) * HISTORY_STEP_HOURS * 3_600_000);
  return {
    id,
    shortId: id.slice(0, 7),
    author: HISTORY_AUTHORS[n % HISTORY_AUTHORS.length],
    date: date.toISOString().replace(/\.\d{3}Z$/, "+00:00"),
    summary: topic === undefined ? summary : `Merge branch 'steps-${topic}': ${summary}`,
    parents: parents.map(historyId),
    shallow: false,
  };
}

/** The demo app as "Add login" leaves it, without the generated history's files. */
const APP: Snapshot = {
  "README.md": "# Demo app\n\nA small app to try ClueDiff.\n",
  "src/login.ts":
    'export function login(user: string) {\n  return fetch("/login", { body: user });\n}\n',
  "src/utils.ts": "export const add = (a: number, b: number) => a + b;\n",
  "logo.png": { binary: 2048 },
  "src/legacy.ts": "// Old login, replaced by login.ts.\nexport const legacyLogin = () => null;\n",
  "docs/latest.md": "# Latest\n\nThe newest notes are in v2.md.\n",
  ...SAMPLES,
  ...UNCHANGED,
};

const APP_ORDER = appOrder(APP);

/** Branch `main`: the generated history's files and the whole app, login included. */
const MAIN: Snapshot = { ...historySnapshot(DEMO_HISTORY_LENGTH), ...APP };

/**
 * Branch `agent/fix-login`: one commit from a coding agent. With the
 * worktree's added file, comparing to `main` shows every change kind.
 */
const AGENT_COMMIT: Snapshot = {
  ...withoutKeys(MAIN, ["src/utils.ts", "src/legacy.ts"]),
  "src/login.ts":
    'export async function login(user: string) {\n  const res = await fetch("/login", { method: "POST", body: user });\n  if (!res.ok) throw new Error("login failed");\n  return res;\n}\n',
  "src/math.ts": MAIN["src/utils.ts"],
  // Shown as copied only in the demo (see DEMO_COPIES).
  "tools/stats_v2.py": MAIN["tools/stats.py"],
  "docs/latest.md": { link: "v2.md" },
};

/** The agent's worktree: the commit plus uncommitted work. */
const AGENT_WORKTREE_FILES: Snapshot = {
  ...AGENT_COMMIT,
  "src/login.test.ts":
    'import { login } from "./login";\n\ntest("login", () => expect(login).toBeDefined());\n',
  "logo.png": { binary: 3072 },
  "README.md":
    "# Demo app\n\nA small app to try **ClueDiff**.\n\n## Run\n\nStart it with `npm run dev`, see [the docs](https://example.com/docs).\n",
  "package.json":
    '{\n  "name": "demo-app",\n  "private": true,\n  "version": "0.2.0",\n  "license": null\n}\n',
  "src/app.css": "/* Layout */\n.app {\n  display: grid;\n  gap: 8px;\n  color: #222;\n}\n",
  "src-tauri/src/main.rs":
    '/// Greets the user.\nfn main() {\n    let name: String = String::from("demo");\n    println!("hello, {}!", name);\n}\n',
  "tools/stats.py":
    '# Counts the lines of a file.\ndef count(path, encoding="utf-8"):\n    with open(path, encoding=encoding) as f:\n        return sum(1 for _ in f)\n',
  "src/routes.ts": largeFile(true),
};

const COMMITS: Record<string, Commit> = {
  base: {
    id: "1f3a9c0e5b7d2468ace13579bdf02468ace13579",
    shortId: "1f3a9c0",
    author: "Elisa",
    date: "2026-11-30T10:00:00+01:00",
    summary: "Add login",
    parents: [historyId(DEMO_HISTORY_LENGTH)],
    shallow: false,
  },
  agent: {
    id: "7b2e4d6f8a0c1e3579bdf2468ace0246813579bd",
    shortId: "7b2e4d6",
    author: "Coding agent",
    date: "2026-12-01T09:30:00+01:00",
    summary: "Fix login error handling",
    parents: ["1f3a9c0e5b7d2468ace13579bdf02468ace13579"],
    shallow: false,
  },
};

/** The generated history, oldest first: `HISTORY[n - 1]` is commit `n`. */
const HISTORY: Commit[] = (() => {
  const summaries: string[] = [];
  replayHistory(DEMO_HISTORY_LENGTH, APP_ORDER.length, (n, summary) => {
    summaries[n] = summary;
  });
  const newest = Date.parse(COMMITS.base.date) - 24 * 3_600_000;
  const { parents, merges } = historyShape(DEMO_HISTORY_LENGTH);
  return Array.from({ length: DEMO_HISTORY_LENGTH }, (_, i) =>
    historyCommit(i + 1, summaries[i + 1], newest, parents[i + 1], merges),
  );
})();

/** Each generated commit's parents, as numbers: `HISTORY_PARENTS[n]`. */
const HISTORY_PARENTS: number[][] = HISTORY.map((c) => c.parents.map((p) => Number.parseInt(p.slice(32), 16)));
HISTORY_PARENTS.unshift([]);

/** The generated commit number `rev` names (a full id or a prefix), or 0. */
function historyNumber(rev: string): number {
  if (rev.length < MIN_ID_PREFIX) return 0;
  const index = HISTORY.findIndex((c) => c.id.startsWith(rev));
  return index + 1;
}

/**
 * The generated commits reachable from commit `n`, newest first: a parent
 * always has a smaller number, so this is also `git log --topo-order`'s
 * rule (no commit before its children).
 */
function older(n: number): Commit[] {
  const reached = new Uint8Array(n + 1);
  reached[n] = 1;
  const out: Commit[] = [];
  for (let m = n; m >= 1; m--) {
    if (!reached[m]) continue;
    out.push(HISTORY[m - 1]);
    for (const p of HISTORY_PARENTS[m]) reached[p] = 1;
  }
  return out;
}

/** The commits reachable from `rev`, newest first, like `git log --topo-order`. */
function historyOf(rev: string): Commit[] {
  const snapshot = snapshotOf({ kind: "rev", rev });
  if (isNotes(rev)) return older(NOTES_COMMIT);
  if (snapshot === MAIN) return [COMMITS.base, ...older(DEMO_HISTORY_LENGTH)];
  if (snapshot === AGENT_COMMIT) return [COMMITS.agent, COMMITS.base, ...older(DEMO_HISTORY_LENGTH)];
  return older(historyNumber(rev));
}

/**
 * Branch `docs/notes`: a generated commit `main` already holds, so it shows
 * as merged (T191).
 */
const NOTES_COMMIT = DEMO_HISTORY_LENGTH - 10;

const isNotes = (rev: string) => rev === "docs/notes" || rev === "refs/heads/docs/notes";

const BRANCHES: Branch[] = [
  {
    name: "agent/fix-login",
    refname: "refs/heads/agent/fix-login",
    commit: COMMITS.agent.id,
    remote: false,
    current: false,
  },
  {
    name: "docs/notes",
    refname: "refs/heads/docs/notes",
    commit: historyId(NOTES_COMMIT),
    remote: false,
    current: false,
  },
  {
    name: "main",
    refname: "refs/heads/main",
    commit: COMMITS.base.id,
    remote: false,
    current: true,
  },
];

/** Branch names other branches are merged into, as in the desktop app. */
const TRUNKS = ["main", "master"];

/** `main` or `master`, local or of a remote (`origin/main`). */
const isTrunk = (b: Branch) => TRUNKS.includes(b.remote ? b.name.slice(b.name.indexOf("/") + 1) : b.name);

/** Where `rev` split off from the branch `base` (full ref), like the desktop app's `branch_base`. */
function forkFrom(rev: string, base: string): BranchBase | null {
  const mine = historyOf(rev);
  const theirs = new Set(historyOf(base).map((c) => c.id));
  const fork = mine.find((c) => theirs.has(c.id));
  if (!fork) return null;
  const only = mine.filter((c) => !theirs.has(c.id));
  return {
    base,
    fork: fork.id,
    synced: only.some((c) => c.parents.slice(1).includes(fork.id)),
    only: only.slice(0, 10_000).map((c) => c.id),
    more: only.length > 10_000,
  };
}

/** The demo's `branchBase`: the same rules as the desktop app, on its few branches. */
function demoBranchBase(rev: string, base?: string): BranchBase | null {
  if (base !== undefined) {
    if (!BRANCHES.some((b) => b.refname === base)) throw new Error(`not a branch: ${base}`);
    return forkFrom(rev, base);
  }
  const own = BRANCHES.find((b) => b.refname === rev);
  if (own && isTrunk(own)) return null;
  const mine = historyOf(rev);
  const others = BRANCHES.filter((b) => b !== own);
  const behind = (b: Branch) => {
    const theirs = new Set(historyOf(b.refname).map((c) => c.id));
    return mine.filter((c) => !theirs.has(c.id)).length;
  };
  if (others.some((b) => isTrunk(b) && behind(b) === 0)) return null;
  const nearest = others
    .filter((b) => behind(b) > 0)
    .sort(
      (x, y) =>
        behind(x) - behind(y) ||
        Number(isTrunk(y)) - Number(isTrunk(x)) ||
        Number(x.remote) - Number(y.remote) ||
        x.refname.localeCompare(y.refname),
    )[0];
  return nearest ? forkFrom(rev, nearest.refname) : null;
}

/** The demo's `mergedBranches`: by ancestry only (the demo has no squash merge). */
function demoMergedBranches(): MergedBranch[] {
  const trunks = BRANCHES.filter(isTrunk);
  const merged: MergedBranch[] = [];
  for (const b of BRANCHES.filter((x) => !isTrunk(x))) {
    if (trunks.some((t) => t.commit === b.commit)) continue;
    const into = trunks.find((t) => historyOf(t.refname).some((c) => c.id === b.commit));
    if (into) merged.push({ refname: b.refname, into: into.refname, squashed: false });
  }
  return merged;
}

/** Shortest commit id prefix accepted, like git's default abbreviation. */
const MIN_ID_PREFIX = 4;

const WORKTREES: Omit<Worktree, "opened">[] = [
  { path: DEMO_REPO, head: COMMITS.base.id, branch: "main", main: true },
  { path: AGENT_WORKTREE, head: COMMITS.agent.id, branch: "agent/fix-login", main: false },
];

/**
 * Ignored names of each demo worktree, as the backend lists them (a folder
 * ends in `/`): some shared, some only in the agent's worktree, one next to
 * changed files.
 */
const IGNORED: Record<string, readonly string[]> = {
  [DEMO_REPO]: ["dist/", "node_modules/"],
  [AGENT_WORKTREE]: [".env.local", "dist/", "node_modules/", "src/debug.log"],
};

function ignoredOf(side: Side): string[] {
  return side.kind === "worktree" ? [...(IGNORED[side.path] ?? [])] : [];
}

function withoutKeys(snapshot: Snapshot, keys: string[]): Snapshot {
  return Object.fromEntries(Object.entries(snapshot).filter(([k]) => !keys.includes(k)));
}

function snapshotOf(side: Side): Snapshot {
  if (side.kind === "empty") return {};
  if (side.kind === "worktree") {
    if (side.path === DEMO_REPO) return MAIN;
    if (side.path === AGENT_WORKTREE) return AGENT_WORKTREE_FILES;
    throw new Error(`${side.path} is not a worktree of this repository`);
  }
  const { rev } = side;
  // Same rule as the desktop app: never empty or option-like.
  if (rev === "" || rev.startsWith("-")) throw new Error(`invalid revision: ${rev}`);
  const isCommit = (id: string) => rev.length >= MIN_ID_PREFIX && id.startsWith(rev);
  const isBranch = (name: string) => rev === name || rev === `refs/heads/${name}`;
  if (isBranch("main") || isCommit(COMMITS.base.id)) return MAIN;
  if (isBranch("agent/fix-login") || isCommit(COMMITS.agent.id)) return AGENT_COMMIT;
  if (isNotes(rev)) return historySnapshot(NOTES_COMMIT);
  const n = historyNumber(rev);
  if (n > 0) return historySnapshot(n);
  throw new Error(`unknown revision: ${rev}`);
}

/** The snapshot's own entry: never an inherited property like `toString`. */
function entry(snapshot: Snapshot, path: string): Snapshot[string] | undefined {
  return Object.prototype.hasOwnProperty.call(snapshot, path) ? snapshot[path] : undefined;
}

function same(a: Snapshot[string], b: Snapshot[string]): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * A changed file, with its id as the desktop app makes it for these demo
 * paths (UTF-8, no `\\`): the path, or the old path and the path joined by a
 * NUL.
 */
function changed(kind: ChangeKind, path: string, oldPath: string | null = null): ChangedFile {
  const id = (oldPath === null ? path : `${oldPath}\u0000${path}`) as FileId;
  return { kind, id, path, oldPath };
}

function isLink(value: Snapshot[string]): boolean {
  return typeof value === "object" && "link" in value;
}

/**
 * Demo only: copies to show as copied (path in B: its source). The desktop
 * app pairs only renames (`git diff -M`), so it lists an exact copy as added
 * and never shows the C badge; the demo shows one so every badge can be seen.
 */
const DEMO_COPIES: Record<string, string> = {
  "tools/stats_v2.py": "tools/stats.py",
};

/** The source of `path` in `DEMO_COPIES`, if it is still on both sides with the same content. */
function copySource(a: Snapshot, b: Snapshot, path: string): string | undefined {
  if (!Object.prototype.hasOwnProperty.call(DEMO_COPIES, path)) return undefined;
  const source = DEMO_COPIES[path];
  const kept = entry(a, source) !== undefined && entry(b, source) !== undefined;
  return kept && same(a[source], b[path]) ? source : undefined;
}

/**
 * Like git: added, deleted, modified, exact renames and type changes (a file
 * that became a symlink or back); plus the demo-only copies above.
 */
function diffSnapshots(a: Snapshot, b: Snapshot): ChangedFile[] {
  const deleted = Object.keys(a).filter((p) => !(p in b));
  const added = Object.keys(b).filter((p) => !(p in a));
  const files: ChangedFile[] = [];
  for (const path of added) {
    const from = deleted.find((old) => same(a[old], b[path]));
    const source = copySource(a, b, path);
    if (from) {
      deleted.splice(deleted.indexOf(from), 1);
      files.push(changed("renamed", path, from));
    } else if (source) {
      files.push(changed("copied", path, source));
    } else {
      files.push(changed("added", path));
    }
  }
  for (const path of deleted) {
    files.push(changed("deleted", path));
  }
  for (const path of Object.keys(b)) {
    if (path in a && !same(a[path], b[path])) {
      files.push(changed(isLink(a[path]) === isLink(b[path]) ? "modified" : "typeChanged", path));
    }
  }
  return files.sort((x, y) => x.path.localeCompare(y.path));
}

function contentOf(snapshot: Snapshot, path: string): FileContent {
  const value = entry(snapshot, path);
  if (value === undefined) return { kind: "missing" };
  if (typeof value === "string") return { kind: "text", text: value };
  // Like git, a symlink's content is its target.
  if ("link" in value) return { kind: "text", text: value.link };
  return { kind: "binary", size: value.binary };
}

/** B's paths in the comparison's list: never listed or read as unchanged. */
function changedInB(files: readonly ChangedFile[]): Set<string> {
  return new Set(files.filter((f) => f.kind !== "deleted").map((f) => f.path));
}

/**
 * One folder of B, like the desktop app's `folder_entries`: its folders and
 * the files the comparison didn't list as changed. The demo's paths are
 * UTF-8 without `\\`, so an id is the path.
 */
function listFolder(b: Snapshot, changedPaths: Set<string>, folder: FolderId): FolderListing {
  const prefix = folder === "" ? "" : `${folder}/`;
  const folders = new Set<string>();
  const entries: FolderEntry[] = [];
  for (const path of Object.keys(b)) {
    if (!path.startsWith(prefix)) continue;
    const rest = path.slice(prefix.length);
    const cut = rest.indexOf("/");
    if (cut >= 0) {
      folders.add(prefix + rest.slice(0, cut));
    } else if (!changedPaths.has(path)) {
      entries.push({ kind: isLink(b[path]) ? "symlink" : "file", id: path as FileId, path });
    }
  }
  const missing = folder !== "" && !Object.keys(b).some((path) => path.startsWith(prefix));
  return {
    folder,
    entries: [
      ...[...folders].map((path): FolderEntry => ({ kind: "folder", id: path as FolderId, path })),
      ...entries,
    ],
    cutShort: false,
    missing,
    later: false,
  };
}

/** A comparison the demo keeps, like the desktop app's. */
interface Kept {
  id: ComparisonId;
  a: Snapshot;
  b: Snapshot;
  files: ChangedFile[];
}

/** How many comparisons are kept, as in the desktop app. */
const KEPT = 4;

/** How long the demo's "ask why" takes to answer, in ms. */
export const DEMO_ANSWER_MS = 700;

/** Backend with fake data, for the browser-only demo. No git, no network. */
export function createDemoBackend(): Backend {
  const kept: Kept[] = [];
  let next = 0;
  const keptComparison = (comparison: ComparisonId): Kept => {
    const found = kept.find((k) => k.id === comparison);
    if (!found) throw new Error("this comparison is out of date; press Refresh");
    return found;
  };
  /** The ask that is waiting for its answer, as in the desktop app: one at a time. */
  let asking: { ticket: number; stop: () => void } | null = null;
  return {
    kind: "demo",
    pickRepo: async (): Promise<PickedRepo> => ({ id: AGENT_REPO_ID, path: AGENT_WORKTREE }),
    gitVersion: async () => "git version 2.50.1 (demo)",
    listBranches: async (repo) => {
      pickedPath(repo);
      return BRANCHES;
    },
    listCommits: async (repo, rev, page) => {
      pickedPath(repo);
      // Same limits as the desktop app.
      const skip = Math.max(0, page?.skip ?? 0);
      if (skip > MAX_COMMIT_SKIP) throw new Error(`skip ${skip} is over ${MAX_COMMIT_SKIP}`);
      const limit = Math.min(1000, Math.max(1, page?.limit ?? 100));
      return historyOf(rev).slice(skip, skip + limit);
    },
    branchBase: async (repo, rev, base) => {
      pickedPath(repo);
      return demoBranchBase(rev, base);
    },
    mergedBranches: async (repo) => {
      pickedPath(repo);
      return demoMergedBranches();
    },
    listWorktrees: async (repo) => {
      const opened = pickedPath(repo);
      return WORKTREES.map((w) => ({ ...w, opened: w.path === opened }));
    },
    changedFiles: async (repo, a, b, options) => {
      pickedPath(repo);
      const [before, after] = [snapshotOf(a), snapshotOf(b)];
      const files = diffSnapshots(before, after);
      next += 1;
      const id = `comparison-${next}` as ComparisonId;
      // The kept list is the allowlist for previews: the caller gets copies,
      // so changing them can't unlock another file.
      kept.push({ id, a: before, b: after, files: files.map((f) => ({ ...f })) });
      if (kept.length > KEPT) kept.shift();
      const showIgnored = options?.showIgnored === true;
      return {
        comparison: id,
        files,
        nested: { a: [], b: [] },
        linked: { a: [], b: [] },
        ignored: showIgnored ? { a: ignoredOf(a), b: ignoredOf(b) } : { a: [], b: [] },
        // The demo's lists are short.
        ignoredCutShort: { a: null, b: null },
      };
    },
    fileContents: async (comparison, file) => {
      const found = keptComparison(comparison);
      const listed = found.files.find((f) => f.id === file);
      if (!listed) throw new Error(`"${file}" is not a changed file of this comparison`);
      return {
        old: contentOf(found.a, listed.oldPath ?? listed.path),
        new: contentOf(found.b, listed.path),
      };
    },
    lineCounts: async (comparison, files) => {
      const found = keptComparison(comparison);
      if (files.length > 50) throw new Error(`asked for ${files.length} files at once; at most 50`);
      return files.map((file) => {
        const listed = found.files.find((f) => f.id === file);
        if (!listed) throw new Error(`"${file}" is not a changed file of this comparison`);
        const text = (c: FileContent) =>
          c.kind === "missing" ? "" : c.kind === "text" ? c.text : null;
        const old = text(contentOf(found.a, listed.oldPath ?? listed.path));
        const next = text(contentOf(found.b, listed.path));
        return old === null || next === null ? null : countChangedLines(old, next);
      });
    },
    folderEntries: async (comparison, folders) => {
      const found = keptComparison(comparison);
      if (folders.length > 500) throw new Error(`asked for ${folders.length} folders at once; at most 500`);
      const changedPaths = changedInB(found.files);
      return folders.map((folder) => listFolder(found.b, changedPaths, folder));
    },
    unchangedFile: async (comparison, file) => {
      const found = keptComparison(comparison);
      if (entry(found.b, file) === undefined || changedInB(found.files).has(file)) {
        throw new Error(`"${file}" is not an unchanged file of this comparison`);
      }
      return contentOf(found.b, file);
    },
    // No agent in the demo: after the desktop app's checks, a fixed answer
    // that says what the app would send.
    askWhy: async (comparison, file, lines, question, ticket) => {
      const found = keptComparison(comparison);
      const listed = found.files.find((f) => f.id === file);
      if (!listed) throw new Error(`"${file}" is not a changed file of this comparison`);
      if (question.trim() === "") throw new Error("type a question to ask");
      if ([...question.trim()].length > 2000) {
        throw new Error("the question is longer than 2000 characters");
      }
      const content =
        lines.side === "a"
          ? contentOf(found.a, listed.oldPath ?? listed.path)
          : contentOf(found.b, listed.path);
      if (content.kind !== "text") throw new Error("this side of the file isn't shown as text");
      const count = content.text.split(/\r\n?|\n/).length;
      const { firstLine, lastLine } = lines;
      if (firstLine < 1 || lastLine < firstLine || lastLine > count) {
        throw new Error(
          `lines ${firstLine} to ${lastLine} are not in this side of the file (${count} lines); press Refresh`,
        );
      }
      if (lastLine - firstLine + 1 > 400) throw new Error("select at most 400 lines to ask about");
      asking?.stop();
      const which = firstLine === lastLine ? `line ${firstLine}` : `lines ${firstLine} to ${lastLine}`;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          if (asking?.ticket === ticket) asking = null;
          resolve({
            text:
              `This is the demo, so no agent was asked. In the desktop app, your own Claude Code ` +
              `answers here. It gets ${which} of ${listed.path} in side ${lines.side.toUpperCase()}, ` +
              `the file's diff, the file around those lines and side B's commit message, and ` +
              `answers from that alone.`,
            cutShort: false,
          });
        }, DEMO_ANSWER_MS);
        asking = {
          ticket,
          stop: () => {
            clearTimeout(timer);
            reject(new Error("stopped"));
          },
        };
      });
    },
    stopAsk: async (ticket) => {
      if (asking?.ticket !== ticket) return;
      asking.stop();
      asking = null;
    },
    // The demo's files never change.
    watch: async (repo) => {
      pickedPath(repo);
      return () => {};
    },
  };
}
