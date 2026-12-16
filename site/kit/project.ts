/*
 * The made-up project the working copy of ClueDiff shows (docs/site.md, "The
 * working copy of the app"): notes-app, as in the online demo
 * (src/backend/demo.ts), with another change. A coding agent made a failed
 * sync try again, in its own worktree. Nothing here is real or sent.
 *
 * The page and the guide name files and lines through `STORY` and
 * `PULL_STORY`, so a change to the code below doesn't leave them pointing at
 * the wrong place. `kit.test.ts` checks that those lines are there.
 */

export type Kind = "added" | "deleted" | "modified";
export type SideName = "a" | "b";

/** One line of the diff: what each side has there, `null` for the empty side. */
export interface Row {
  a: string | null;
  b: string | null;
  changed: boolean;
}

/**
 * Lines with a prepared answer. Written as the app's agents answer: from this
 * file and its diff only (for a whole pull request, its description too), so
 * an answer never says what another file does, and says so when the diff
 * doesn't give the reason.
 */
export interface Example {
  side: SideName;
  from: number;
  to: number;
  answer: string;
  /** In a pull request, the answer on one commit: its message goes along, not the description. */
  commitAnswer?: string;
}

export interface SampleFile {
  path: string;
  kind: Kind;
  rows: Row[];
  added: number;
  removed: number;
  examples: Example[];
}

export interface SampleCommit {
  id: string;
  title: string;
  author: string;
  age: string;
  files: SampleFile[];
}

/** Around a changed word, in the diffs below. */
export const MARK = "¦";

/**
 * A diff as text, one line each: a space, `-` or `+`, then the line. Removed
 * lines stand next to the added ones that follow them, as in the app.
 */
export function parseDiff(text: string): Row[] {
  const rows: Row[] = [];
  let removed: string[] = [];
  let added: string[] = [];
  const flush = () => {
    for (let i = 0; i < Math.max(removed.length, added.length); i++) {
      rows.push({ a: removed[i] ?? null, b: added[i] ?? null, changed: true });
    }
    removed = [];
    added = [];
  };
  for (const line of text.replace(/^\n|\n$/g, "").split("\n")) {
    const code = line.slice(1);
    if (line.startsWith("-")) {
      if (added.length > 0) flush();
      removed.push(code);
    } else if (line.startsWith("+")) {
      added.push(code);
    } else if (line === "" || line.startsWith(" ")) {
      flush();
      rows.push({ a: code, b: code, changed: false });
    } else {
      throw new Error(`a diff line starts with a space, - or +: ${line}`);
    }
  }
  flush();
  return rows;
}

function file(path: string, kind: Kind, diff: string, examples: Example[] = []): SampleFile {
  const rows = parseDiff(diff);
  const count = (side: SideName) => rows.filter((row) => row.changed && row[side] !== null).length;
  return { path, kind, rows, added: count("b"), removed: count("a"), examples };
}

/** A whole file as a diff: every line added or removed. */
const whole = (sign: "+" | "-", text: string): string =>
  text
    .replace(/^\n|\n$/g, "")
    .split("\n")
    .map((line) => sign + line)
    .join("\n");

/* ---------- The agent's work: main → agent/retry ---------- */

const syncDocs = file(
  "docs/sync.md",
  "modified",
  `
 # Sync

 A note is sent to the server as soon as it is saved.
+
+## When it fails
+
+A failed sync is tried again, up to 3 times in all, with growing pauses.
+After the third, the app shows the error.

 ## Offline

 Notes saved offline wait on your computer until you are back online.
`,
  [
    {
      side: "b",
      from: 5,
      to: 8,
      answer:
        "The page said when a note is sent, but not what happens when that fails. Now it does: up to 3 tries " +
        "in all, then an error. This diff has only the text, so check the numbers against the code.",
    },
  ],
);

const backoff = file(
  "src/sync/backoff.ts",
  "added",
  whole(
    "+",
    `
/** Sends a request again after a growing pause, while the server answers with an error. */
export async function retry(
  send: () => Promise<Response>,
  { attempts = 3, pause = 200 } = {},
): Promise<Response> {
  let res = await send();
  for (let i = 0; i < attempts - 1 && !res.ok; i++) {
    await wait(pause * 2 ** i);
    res = await send();
  }
  return res;
}

const wait = (ms: number) =>
  new Promise((done) => setTimeout(done, ms));
`,
  ),
  [
    {
      side: "b",
      from: 7,
      to: 10,
      answer:
        "It waits longer after each failed answer, 200 ms and then 400 ms, so a busy server gets time to " +
        "recover.\n\nWorth checking: when the connection drops, `fetch` throws instead of answering, and " +
        "nothing here catches that. If `send` uses `fetch`, a lost connection isn't tried again.",
    },
  ],
);

const client = file(
  "src/sync/client.ts",
  "modified",
  `
 const base = import.meta.env.VITE_SYNC_URL;

 export const client = {
   post: (url: string, body: unknown) =>
     fetch(base + url, {
       method: "POST",
+      signal: AbortSignal.timeout(10_000),
       body: JSON.stringify(body),
     }),
 };
`,
  [
    {
      side: "b",
      from: 7,
      to: 7,
      answer:
        "Without it, a request the server never answers could wait for minutes. Now it stops after 10 seconds, " +
        "with an error that whoever calls `post` has to handle. The diff doesn't say why 10.",
    },
  ],
);

const legacyRetry = file(
  "src/sync/legacy-retry.ts",
  "deleted",
  whole(
    "-",
    `
import { client } from "./client";

/** Tries twice, without a pause. */
export async function postTwice(url: string, body: unknown) {
  const first = await client.post(url, body);
  if (first.ok) return first;
  return client.post(url, body);
}
`,
  ),
  [
    {
      side: "a",
      from: 3,
      to: 8,
      answer:
        "The diff doesn't say. This was a small helper that sent a request a second time when the first one " +
        "failed, so perhaps something else does that job now.\n\nI can see only this file: search the " +
        "repository for `postTwice` before you merge.",
    },
  ],
);

const pushDiff = (pause: string) => `
 import { client } from "./client";
+import { retry } from "./backoff";
 import type { Note } from "./types";

 const url = "/v1/notes";

 /** Sends a new note to the server. */
 export async function pushNote(note: Note) {
   if (note.text === "") {
     throw new Error("nothing to sync");
   }

-  const res = await client.post(url, note);
+  const res = await retry(() => client.post(url, note), {
+    attempts: 3,
+    pause: ${pause},
+  });
   if (!res.ok) throw new Error("sync failed");
   return res.json();
 }

 /** Sends the notes saved while offline, oldest first. */
 export async function pushAll(notes: Note[]) {
   const sent: string[] = [];
   for (const note of notes) {
     const { id } = await pushNote(note);
     sent.push(id);
   }
   return sent;
 }
`;

const pushExamples: Example[] = [
  {
    side: "b",
    from: 13,
    to: 16,
    answer:
      "Before, one failed answer ended the sync with `sync failed`. Now the request goes through `retry`, set to " +
      "3 attempts and a pause, so a short failure may not stop it. How `retry` works isn't in this file." +
      "\n\nSending a `POST` again can save the " +
      "same note twice: check that the server recognises a repeated note, for example by its `id`.",
  },
];

const push = file("src/sync/push.ts", "modified", pushDiff("200"), pushExamples);
/** The same file after the agent saved it again, while it was being read. */
const pushSavedAgain = file("src/sync/push.ts", "modified", pushDiff("500"), pushExamples);

const types = file(
  "src/sync/types.ts",
  "modified",
  `
 export type Note = {
   id: string;
   text: string;
+  tries?: number;
 };
`,
);

const pushTest = file(
  "tests/push.test.ts",
  "modified",
  `
 import { pushNote } from "../src/sync/push";
 import { note, server } from "./fake-server";

-test("${MARK}throws when the sync fails${MARK}", async () => {
-  await expect(pushNote(note)).rejects.toThrow();
+test("${MARK}tries a failed sync again${MARK}", async () => {
+  server.failTimes(2);
+  await pushNote(note);
+  expect(server.requests).toBe(3);
 });
`,
  [
    {
      side: "b",
      from: 4,
      to: 7,
      answer:
        "The old test checked that a failed sync throws. The new one lets the server fail twice, then checks " +
        "that a third request was made.\n\nNo test in this file checks that error any more: worth adding one " +
        "where every try fails.",
    },
  ],
);

const packageJson = file(
  "package.json",
  "modified",
  `
 {
   "name": "notes-app",
   "scripts": {
-    "test": "vitest run"
+    "test": "vitest run${MARK} --retry=0${MARK}"
   }
 }
`,
);

const backoffTest = file(
  "tests/backoff.test.ts",
  "added",
  whole(
    "+",
    `
import { retry } from "../src/sync/backoff";

test("gives up after 3 tries", async () => {
  const send = vi.fn(async () => new Response(null, { status: 503 }));
  await retry(send, { pause: 0 });
  expect(send).toHaveBeenCalledTimes(3);
});
`,
  ),
);

export const FILES: readonly SampleFile[] = [
  syncDocs,
  backoff,
  client,
  legacyRetry,
  push,
  types,
  pushTest,
  packageJson,
];

/** The files once the agent has saved again (`agentSaves` in window.ts): one more, and one changed. */
export const FILES_SAVED_AGAIN: readonly SampleFile[] = FILES.flatMap((f) =>
  f === push ? [pushSavedAgain] : f === pushTest ? [backoffTest, pushTest] : [f],
);

/** The two sides the window opens on. */
export const BASE = { branch: "main", id: "1f3a9c0" } as const;
export const WORKTREE = { branch: "agent/retry", folder: "notes-retry" } as const;

/* ---------- Other work, for History and the closed pull requests ---------- */

const search = file(
  "src/search.ts",
  "added",
  whole(
    "+",
    `
import type { Note } from "./sync/types";

/** The notes whose text has every word of the query. */
export function search(notes: Note[], query: string) {
  const words = query.toLowerCase().split(/\\s+/);
  return notes.filter((note) => {
    const text = note.text.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}
`,
  ),
);

const login = file(
  "src/login.ts",
  "added",
  whole(
    "+",
    `
export function login(user: string) {
  return fetch("/login", { method: "POST", body: user });
}
`,
  ),
);

const firstSyncDocs = file(
  "docs/sync.md",
  "added",
  whole(
    "+",
    `
# Sync

A note is sent to the server as soon as it is saved.

## Offline

Notes saved offline wait on your computer until you are back online.
`,
  ),
);

const count = file(
  "src/count.ts",
  "modified",
  `
 /** The words of a note, for the line under its title. */
 export function countWords(text: string) {
-  return text.split(" ").length;
+  const words = text.trim().split(/\\s+/);
+  return words[0] === "" ? 0 : words.length;
 }
`,
);

const tags = file(
  "src/tags.ts",
  "modified",
  `
+let cached: string[] | undefined;
+
 /** Every tag in use, in alphabetical order. */
 export async function tags() {
-  return (await readTags()).sort();
+  cached ??= (await readTags()).sort();
+  return cached;
 }
`,
);

const node = file(
  "package.json",
  "modified",
  `
 {
   "name": "notes-app",
   "engines": {
-    "node": "${MARK}22${MARK}"
+    "node": "${MARK}24${MARK}"
   }
 }
`,
);

export interface HistoryCommit extends SampleCommit {
  parent: string;
  /** Only on the agent's branch. */
  own?: boolean;
  /** The commit the branch split off from. */
  split?: boolean;
  merge?: boolean;
}

/** Newest first, as in History. */
export const HISTORY: readonly HistoryCommit[] = [
  { id: "a41f9c2", title: "Retry a failed sync", author: "you", age: "2 min ago", own: true, files: [push, pushTest], parent: "7d03e1b" },
  { id: "7d03e1b", title: "Add the backoff helper", author: "you", age: "6 min ago", own: true, files: [backoff, client], parent: "c95b02d" },
  { id: "c95b02d", title: "Remove the old retry", author: "you", age: "9 min ago", own: true, files: [legacyRetry], parent: BASE.id },
  { id: BASE.id, title: "Add login", author: "Alex Kim", age: "1 day ago", split: true, files: [login], parent: "0b771d3" },
  { id: "0b771d3", title: "Merge branch 'search'", author: "Alex Kim", age: "2 days ago", merge: true, files: [search], parent: "f3a90c1" },
  { id: "f3a90c1", title: "Write down how sync works", author: "Sam Rivera", age: "3 days ago", files: [firstSyncDocs], parent: "e0d1c22" },
];

/* ---------- Pull requests ---------- */

const exportDocs = file(
  "docs/export.md",
  "modified",
  `
 # Export

 An export holds every note, as Markdown files in one zip.
-It answers with ${MARK}ready${MARK}.
+It answers with ${MARK}pending${MARK}.
+The queue marks it ready when the zip can be downloaded.
`,
);

const exportQueue = file(
  "src/export/queue.ts",
  "added",
  whole(
    "+",
    `
import { Queue } from "../jobs";
import { zip } from "./zip";

export const queue = new Queue("export", async (job) => {
  const file = await zip(job.notes);
  await job.done({ status: "ready", file });
});
`,
  ),
);

const exportNotes = file(
  "src/export/export.ts",
  "modified",
  `
-import { ${MARK}zip${MARK} } from "${MARK}./zip${MARK}";
+import { ${MARK}queue${MARK} } from "${MARK}./queue${MARK}";
 import type { Export } from "./types";

 /** Answers a request for all the notes in one file. */
 export async function exportNotes(request: Export) {
-  const file = await zip(request.notes);
-  return { status: "ready", file };
+  await queue.add(request);
+  return { status: "pending" };
 }
`,
  [
    {
      side: "b",
      from: 6,
      to: 7,
      answer:
        "The description says exports time out when someone has a lot of notes. Now the request only adds a job " +
        "to the queue and answers at once.\n\nThe status is `pending`, no longer `ready`, and the answer has no " +
        "`file`: check that the screens that read it know both.",
      commitAnswer:
        "The commit's message says exports now go to the queue: the request only adds a job and answers at once, " +
        "instead of making the zip itself. Neither the message nor the diff says why.\n\nThe status is " +
        "`pending`, no longer `ready`, and the answer has no `file`: check that the screens that read it know both.",
    },
  ],
);

export type PullState = "open" | "draft" | "merged" | "closed";

export interface SamplePull {
  number: number;
  title: string;
  author: string;
  age: string;
  head: string;
  state: PullState;
  /** The description's paragraphs; `code` between backticks. */
  description: string[];
  files: SampleFile[];
  /** Oldest first, as in the app's menu. */
  commits: SampleCommit[];
}

/** A pull request of one commit. */
function small(pull: Omit<SamplePull, "commits">, id: string): SamplePull {
  const { title, author, age, files } = pull;
  return { ...pull, commits: [{ id, title, author, age, files }] };
}

export const PULLS: readonly SamplePull[] = [
  {
    number: 46,
    title: "Export notes in the background",
    author: "sam-writes",
    age: "3 hours ago",
    head: "export-queue",
    state: "open",
    description: [
      "Exports time out when someone has a lot of notes. This moves the work to the queue, so the request answers at once.",
      "The answer is now `pending`. The queue sets `ready` when the zip can be downloaded.",
    ],
    files: [exportDocs, exportNotes, exportQueue],
    commits: [
      { id: "5b8005c", title: "Add a queue for exports", author: "sam-writes", age: "1 day ago", files: [exportQueue] },
      { id: "e19d7f4", title: "Send exports to the queue", author: "sam-writes", age: "5 hours ago", files: [exportNotes] },
      { id: "0c44ab9", title: "Document the pending status", author: "sam-writes", age: "3 hours ago", files: [exportDocs] },
    ],
  },
  small(
    {
      number: 45,
      title: "Run on Node 24",
      author: "notes-agent",
      age: "1 day ago",
      head: "node-24",
      state: "draft",
      description: ["Moves the project to Node 24. Still to check: the build on the server."],
      files: [node],
    },
    "91ce003",
  ),
  small(
    {
      number: 44,
      title: "Count no words in an empty note",
      author: "notes-agent",
      age: "6 days ago",
      head: "count-words",
      state: "merged",
      description: ["An empty note said it had 1 word."],
      files: [count],
    },
    "77ab310",
  ),
  small(
    {
      number: 43,
      title: "Keep the list of tags in memory",
      author: "sam-writes",
      age: "9 days ago",
      head: "cache-tags",
      state: "closed",
      description: ["Closed: a new tag didn't show until the app was started again."],
      files: [tags],
    },
    "d20c6e8",
  ),
];

/** The made-up repository on GitHub, as the demo names it. */
export const GITHUB = "demo/notes-app";

/* ---------- The places the page and the guide point at ---------- */

/** The agent's change the story is about, and the other files worth opening. */
export const STORY = {
  file: push.path,
  lines: { side: "b", from: 13, to: 16 },
  addedFile: backoff.path,
  deletedFile: legacyRetry.path,
  docsFile: syncDocs.path,
  /** A commit of the agent's, and its first file. */
  commit: "7d03e1b",
  commitFile: backoff.path,
} as const;

/** The pull request the story is about. */
export const PULL_STORY = {
  pull: 46,
  file: exportNotes.path,
  lines: { side: "b", from: 6, to: 7 },
} as const;
