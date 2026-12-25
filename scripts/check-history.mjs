// Optional browser check of A's label and the History view (CD-474). See
// docs/testing.md. Every case of the design (CD-473), on made-up commits:
// only the local test server replaces the backend. With a folder as its
// argument, it also saves a picture of each case there, dark and light.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { join } from "node:path";
import process from "node:process";
import { createServer } from "vite";

const { chromium } = createRequire(import.meta.url)("playwright");
const pictures = process.argv[2];

const HOUR = 3_600_000;
const MAIN = [
  ["4c1d9e2", "chore: bump version to 2.4.1", "Alex Kim", 25],
  ["a81f03b", "test(notes): cover empty titles", "Alex Kim", 30],
  ["77c2d10", "fix(editor): keep the cursor after paste", "Robin Chen", 73],
  ["9b03f7a", "docs: how to run the importer", "Sam Rivera", 170],
  ["e20c5aa", "fix(search): match accented letters", "Alex Kim", 180],
];
const TWO = [
  ["c07e11b", "fix(cards): wrap long titles", "Coding agent", 2],
  ["b2f9a40", "test(cards): cover long titles", "Coding agent", 3],
];
const id = (short) => short.padEnd(40, "0");
/** `[short, title, author, hours ago, parents?]`, newest first: each one's parent is the next. */
const commits = (...rows) =>
  rows.map(([short, summary, author, hours, parents], i) => ({
    id: id(short),
    shortId: short,
    author,
    date: new Date(Date.now() - hours * HOUR - 60_000).toISOString(),
    summary,
    parents: (parents ?? (rows[i + 1] ? [rows[i + 1][0]] : [])).map(id),
    shallow: false,
  }));
const local = (name, at) => ({ name, refname: `refs/heads/${name}`, commit: id(at), remote: false, current: false });
const remote = (name, at) => ({ name, refname: `refs/remotes/${name}`, commit: id(at), remote: true, current: false });
const base = (name, fork, only = [], synced = false) => ({
  base: name.startsWith("origin/") ? `refs/remotes/${name}` : `refs/heads/${name}`,
  fork: id(fork),
  synced,
  only: only.map(id),
  more: false,
});
const FIX = "fix/long-titles";
const LONG = "feat/cd-473-clearer-branch-start-labels";
const RELEASE = "origin/release/2026-12-winter-cleanup";
const at = "A stays at this commit as new commits are made.";
const mains = [local("main", "4c1d9e2"), remote("origin/main", "4c1d9e2")];

/**
 * `rows`: the first rows as the eye sees them: title, badges, then what the
 * second line shows (`[name]`, `*` for the shown branch, `☁` for the cloud).
 */
const CASES = {
  "1 no commits yet": {
    branch: FIX, commits: commits(...MAIN), branches: [local(FIX, "4c1d9e2"), ...mains], count: 1,
    a: "main · start of this branch · 4c1d9e2",
    tooltip: `Where ${FIX} starts: the newest commit of main it has. ${at}`,
    line: "Branched from main",
    rows: ["Uncommitted changes B | 1 file · not committed yet", `${MAIN[0][1]} A | [${FIX}*] [main☁] 4c1d9e2`],
  },
  "1b nothing yet": {
    branch: FIX, commits: commits(...MAIN), branches: [local(FIX, "4c1d9e2"), ...mains], count: 0,
    a: "main · start of this branch · 4c1d9e2",
    line: "Branched from main · no commits yet",
    rows: [`${MAIN[0][1]} A B | [${FIX}*] [main☁] 4c1d9e2`],
  },
  "2 two commits": {
    branch: FIX, commits: commits(...TWO, ...MAIN), branches: [local(FIX, "c07e11b"), ...mains], count: 3,
    base: base("main", "4c1d9e2", ["c07e11b", "b2f9a40"]),
    a: "main · start of this branch · 4c1d9e2",
    line: "Branched from main · 2 only here",
    rows: [
      "Uncommitted changes B | 3 files · not committed yet",
      `${TWO[0][1]} | [${FIX}*] c07e11b · 2 h ago`,
      `${TWO[1][1]} | b2f9a40 · Coding agent · 3 h ago`,
      `${MAIN[0][1]} A | [main☁] 4c1d9e2 · 1 day ago`,
    ],
  },
  "3 last synced": {
    branch: FIX,
    commits: commits(
      ["d41c9aa", `Merge branch 'main' into ${FIX}`, "Coding agent", 1, ["c07e11b", "8e3b7c1"]],
      ["8e3b7c1", "fix(sync): retry after a timeout", "Sam Rivera", 5, ["4c1d9e2"]],
      ...TWO, ...MAIN,
    ),
    branches: [local(FIX, "d41c9aa"), local("main", "8e3b7c1"), remote("origin/main", "8e3b7c1")], count: 0,
    base: base("main", "8e3b7c1", ["d41c9aa", "c07e11b", "b2f9a40"], true),
    a: "main · last synced · 8e3b7c1",
    tooltip: `The newest commit of main that was merged into ${FIX}. ${at}`,
    line: "Last synced with main · 3 only here",
    rows: [`Merge branch 'main' into ${FIX} B | [${FIX}*] d41c9aa · 1 h ago`, "fix(sync): retry after a timeout A | [main☁] 8e3b7c1 · 5 h ago"],
  },
  "4 merged": {
    branch: FIX, commits: commits(...TWO, ...MAIN), branches: [local(FIX, "c07e11b"), local("main", "fffffff")], count: 0,
    merged: [{ refname: `refs/heads/${FIX}`, into: "refs/heads/main", squashed: false, unclear: false }],
    a: `${FIX} · last commit · c07e11b`,
    tooltip: `The last commit of ${FIX} when this review started. ${at}`,
    line: "Merged into main: all its commits are there.",
    rows: [`${TWO[0][1]} A B | [${FIX}*] c07e11b · 2 h ago`],
  },
  "4b no commits, main moved on": {
    branch: FIX, commits: commits(...MAIN.slice(1)), branches: [local(FIX, MAIN[1][0]), ...mains], count: 0,
    base: base("main", MAIN[1][0]),
    a: `main · start of this branch · ${MAIN[1][0]}`,
    line: "Branched from main · no commits yet",
    rows: [`${MAIN[1][1]} A B | [${FIX}*] ${MAIN[1][0]} · 1 day ago`],
  },
  "4c maybe merged": {
    branch: FIX, commits: commits(...MAIN.slice(1)), branches: [local(FIX, MAIN[1][0]), ...mains], count: 0,
    merged: [{ refname: `refs/heads/${FIX}`, into: "refs/heads/main", squashed: false, unclear: true }],
    a: `${FIX} · last commit · ${MAIN[1][0]}`,
    line: "No commits that main doesn't have.",
    rows: [`${MAIN[1][1]} A B | [${FIX}*] ${MAIN[1][0]} · 1 day ago`],
  },
  "4d maybe merged, base known": {
    branch: FIX, commits: commits(...MAIN.slice(1)), branches: [local(FIX, MAIN[1][0]), ...mains], count: 0,
    merged: [{ refname: `refs/heads/${FIX}`, into: "refs/heads/main", squashed: false, unclear: true }],
    base: base("main", MAIN[1][0]),
    a: `main · start of this branch · ${MAIN[1][0]}`,
    line: "Branched from main · no commits yet",
    rows: [`${MAIN[1][1]} A B | [${FIX}*] ${MAIN[1][0]} · 1 day ago`],
  },
  "5 main itself": {
    branch: "main", commits: commits(...MAIN), branches: mains, count: 2,
    a: "main · last commit · 4c1d9e2",
    line: null,
    rows: ["Uncommitted changes B | 2 files · not committed yet", `${MAIN[0][1]} A | [main*☁] 4c1d9e2 · 1 day ago`],
  },
  "6 detached": {
    branch: null, commits: commits(...MAIN.slice(2)), branches: mains, count: 1,
    a: "77c2d10 · detached commit",
    tooltip: `The commit checked out in this folder when this review started. ${at}`,
    line: "No base found · Choose",
    rows: ["Uncommitted changes B | 1 file · not committed yet", `${MAIN[2][1]} A | 77c2d10 · Robin Chen · 3 days ago`],
  },
  "6b detached on main": {
    branch: null, commits: commits(...MAIN), branches: mains, count: 0,
    a: "main · start of these commits · 4c1d9e2",
    line: "Branched from main · no commits yet",
    rows: [`${MAIN[0][1]} A B | [main☁] 4c1d9e2 · 1 day ago`],
  },
  "7 main behind": {
    branch: FIX, commits: commits(...MAIN),
    branches: [local(FIX, "4c1d9e2"), local("main", "9b03f7a"), remote("origin/main", "4c1d9e2")], count: 1,
    a: "origin/main · start of this branch · 4c1d9e2",
    line: "Branched from origin/main",
    rows: [
      "Uncommitted changes B | 1 file · not committed yet",
      `${MAIN[0][1]} A | [${FIX}*] [origin/main]`,
      `${MAIN[1][1]} | a81f03b · Alex Kim · 1 day ago`,
      `${MAIN[2][1]} | 77c2d10 · Robin Chen · 3 days ago`,
      `${MAIN[3][1]} | [main] 9b03f7a · 1 week ago`,
    ],
  },
  "8 several branches": {
    branch: FIX, commits: commits(...MAIN),
    branches: [local("fix/short-titles", "4c1d9e2"), local(FIX, "4c1d9e2"), ...mains, remote("origin/release-2.4", "4c1d9e2")],
    count: 1,
    a: "main · start of this branch · 4c1d9e2",
    line: "Branched from main",
    rows: ["Uncommitted changes B | 1 file · not committed yet", `${MAIN[0][1]} A | [${FIX}*] [main☁] [+2]`],
    all: `Branches here: ${FIX} (shown), main, origin/main, fix/short-titles, origin/release-2.4`,
  },
  "9 long names": {
    branch: LONG, commits: commits(TWO[0], ...MAIN),
    branches: [local(LONG, "c07e11b"), remote(RELEASE, "4c1d9e2")], count: 0,
    base: base(RELEASE, "4c1d9e2", ["c07e11b"]),
    a: `${RELEASE} · start of this branch · 4c1d9e2`,
    tooltip: `${RELEASE} · start of this branch · 4c1d9e2\nWhere ${LONG} starts: the newest commit of ${RELEASE} it has. ${at}`,
    line: `Branched from ${RELEASE}`,
    rows: [`${TWO[0][1]} B | [${LONG}*]`, `${MAIN[0][1]} A | [${RELEASE}]`],
  },
  // 47 characters, the longest label that has no copy of itself in the tooltip: it isn't cut.
  "9b longer name": {
    branch: FIX, commits: commits(TWO[0], ...MAIN),
    branches: [local(FIX, "c07e11b"), remote("origin/release", "4c1d9e2")], count: 0,
    base: base("origin/release", "4c1d9e2", ["c07e11b"]),
    a: "origin/release · start of this branch · 4c1d9e2",
    line: "Branched from origin/release",
    rows: [`${TWO[0][1]} B | [${FIX}*] c07e11b · 2 h ago`],
  },
  "base moved on": {
    branch: FIX, commits: commits(TWO[0], ...MAIN), branches: [local(FIX, "c07e11b"), local("main", "fffffff")], count: 0,
    base: base("main", "4c1d9e2", ["c07e11b"]),
    a: "main · start of this branch · 4c1d9e2",
    line: "Branched from main · 1 only here",
    rows: [`${TWO[0][1]} B | [${FIX}*] c07e11b · 2 h ago`, `${MAIN[0][1]} A | 4c1d9e2 · Alex Kim · 1 day ago · branched from main`],
  },
  "base fails": {
    branch: FIX, commits: commits(...TWO, ...MAIN), branches: [local(FIX, "c07e11b"), ...mains], count: 1,
    baseError: "git stopped",
    // Without a starting commit, the usual A: the branch `main`.
    a: "main",
    line: "Base · Choose · Couldn't find where this branch split off",
    rows: ["Uncommitted changes B | 1 file · not committed yet"],
  },
  "count fails": {
    branch: FIX, commits: commits(...MAIN), branches: [local(FIX, "4c1d9e2"), ...mains], count: null,
    a: "main · start of this branch · 4c1d9e2",
    line: "Branched from main",
    rows: ["Uncommitted changes B | Couldn't check for changes", `${MAIN[0][1]} A | [${FIX}*] [main☁] 4c1d9e2`],
  },
};

const server = await createServer({
  configFile: false,
  // Its own, so it can run next to check-worktree-picker.mjs.
  cacheDir: "node_modules/.vite-check-history",
  server: { host: "127.0.0.1", port: 0 },
  plugins: [{
    name: "history-test",
    enforce: "pre",
    resolveId(source, importer) {
      if (source === "./backend" && importer?.endsWith("/src/App.tsx")) return "\0history-backend";
    },
    load(name) {
      if (name !== "\0history-backend") return;
      return `
        import { createDemoBackend, AGENT_WORKTREE } from "/src/backend/demo.ts";
        export function createBackend() {
          const demo = createDemoBackend();
          const now = () => window.example;
          const sides = [{ kind: "rev", rev: "main" }, { kind: "worktree", path: AGENT_WORKTREE }];
          window.counted = 0;
          window.watched = [];
          return {
            ...demo,
            async listenOpens(fn) {
              window.outside = async () => fn({ kind: "repo", repo: await demo.pickRepo(), file: null });
              return () => {};
            },
            async listBranches() { return now().branches; },
            async listWorktrees() {
              if (window.holdList) await new Promise((go) => { window.finishList = go; });
              return [{ path: AGENT_WORKTREE, head: now().commits[0].id, branch: now().branch, main: false, opened: true }];
            },
            async listCommits(repo, rev, page) { return now().commits.slice(page?.skip ?? 0); },
            async branchBase() {
              if (now().baseError) throw new Error(now().baseError);
              return now().base ?? null;
            },
            async mergedBranches() { return now().merged ?? []; },
            async changeCount(repo, a) {
              window.counted++;
              window.countedFrom = a.rev;
              if (window.holdCount) await new Promise((go) => { window.finishCount = go; });
              if (now().count === null) throw new Error("git stopped");
              return now().count;
            },
            async changedFiles(repo, a, b) {
              window.compared = [a, b];
              return demo.changedFiles(repo, ...sides);
            },
            async watch(repo, sides, onSignal) {
              window.watched = sides.map((s) => s.path);
              window.signal = () => onSignal({ kind: "changed" });
              return () => {};
            },
          };
        }
      `;
    },
  }],
});

/** The first rows as `CASES` writes them: only what is inside its line, and on its first one. */
const readRows = (list) =>
  [...list.querySelectorAll("[role=option]")].map((row) => {
    const line = row.querySelector(".commit-meta");
    const box = line.getBoundingClientRect();
    const parts = line.classList.contains("commit-named")
      ? [...line.querySelectorAll(".branch-name"), ...[...line.children].slice(1)]
          .filter((el) => el.getBoundingClientRect().top < box.top + 9)
          .map((el) =>
            el.classList.contains("branch-name")
              ? `[${el.textContent.trim()}${el.classList.contains("shown") ? "*" : ""}${el.querySelector("svg") ? "☁" : ""}]`
              : el.textContent.trim(),
          )
      : [line.textContent.trim()];
    const badges = [...row.querySelectorAll(".side-badge")].map((b) => ` ${b.textContent}`).join("");
    return `${row.querySelector(".commit-summary").textContent}${badges} | ${parts.join(" ")}`;
  });

let browser;
try {
  await server.listen();
  browser = await chromium.launch();
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 }, colorScheme: "dark", deviceScaleFactor: 2 });
  const errors = [];
  /** A page on `example`, opened as an agent opens it, with History shown. */
  const open = async (example) => {
    const page = await context.newPage();
    page.on("pageerror", (e) => errors.push(e.message));
    page.setDefaultTimeout(5000);
    await page.addInitScript((value) => { window.example = value; }, example);
    await page.goto(server.resolvedUrls.local[0]);
    await page.waitForFunction(() => window.outside !== undefined);
    await page.evaluate(() => window.outside());
    await page.getByRole("combobox", { name: "Side A" }).filter({ hasText: example.a }).waitFor();
    await page.getByRole("tab", { name: "History" }).click();
    await page.locator(".history .virtual-row[role=option]").first().waitFor();
    // 272 px, the width the design was drawn at.
    await page.evaluate(() => { document.querySelector("aside.files").style.width = "272px"; });
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(50);
    return page;
  };
  const rowsOf = (page) => page.locator(".history .virtual-list").evaluate(readRows);
  const lineOf = (page) =>
    page.evaluate(() => {
      const line = document.querySelector(".history-line");
      if (!line) return null;
      const shown = (el) => el.getBoundingClientRect().top < line.getBoundingClientRect().top + 9;
      const parts = line.matches("p")
        ? [line]
        : [...line.children].map((c) => c.querySelector(".dropdown-value") ?? c.querySelector(":scope > span") ?? c);
      return parts.filter(shown).map((el) => el.textContent.trim()).join(" ");
    });
  const sideA = (page) => page.getByRole("combobox", { name: "Side A" });

  for (const [name, example] of Object.entries(CASES)) {
    const page = await open(example);
    assert.equal(await sideA(page).innerText(), example.a, name);
    if (example.tooltip) assert.equal(await sideA(page).getAttribute("title"), example.tooltip, name);
    const cut = await sideA(page).locator(".dropdown-value").evaluate((el) => el.scrollWidth > el.clientWidth);
    if (cut) assert.ok((await sideA(page).getAttribute("title")).startsWith(`${example.a}\n`), `${name}: cut, not in the tooltip`);
    assert.equal(await lineOf(page), example.line, name);
    const rows = await rowsOf(page);
    assert.deepEqual(rows.slice(0, example.rows.length), example.rows, name);
    if (example.count === 0) assert.ok(rows.every((r) => !r.startsWith("Uncommitted")), name);
    if (example.all) {
      const row = page.locator(".virtual-list").getByRole("option", { name: new RegExp(example.all.replace(/[().]/g, "\\$&")) });
      assert.ok((await row.getAttribute("title")).split("\n").includes(example.all), name);
      assert.equal(
        await page.locator(".branch-name.more").getAttribute("title"),
        "Also here: fix/short-titles, origin/release-2.4",
      );
    }
    if (example.baseError) {
      const choose = page.locator(".history-base .dropdown-value");
      assert.ok(await choose.evaluate((el) => el.scrollWidth <= el.clientWidth), "Choose is cut");
    }
    // Nothing reaches past its row, and every row keeps its height.
    const spills = await page.locator(".history .virtual-row[role=option]").evaluateAll((all) =>
      all.filter((row) => {
        const box = row.getBoundingClientRect();
        return box.height !== 48 || [...row.querySelectorAll(".branch-name, .side-badge")].some(
          (el) => el.getBoundingClientRect().right > box.right - 7,
        );
      }).length);
    assert.equal(spills, 0, `${name}: a row spills`);
    if (pictures) {
      for (const colorScheme of ["dark", "light"]) {
        await page.emulateMedia({ colorScheme });
        const file = `${name.replaceAll(" ", "-")}-${colorScheme}.png`;
        await page.screenshot({ path: join(pictures, file), clip: { x: 0, y: 0, width: 760, height: 420 } });
      }
    }
    await page.close();
  }

  // A click on "Uncommitted changes": the last commit against the folder, and back.
  const page = await open(CASES["2 two commits"]);
  const row = (text) => page.locator(".history .virtual-row[role=option]").filter({ hasText: text });
  await row("Uncommitted changes").click();
  await sideA(page).filter({ hasText: `${FIX} · last commit · c07e11b` }).waitFor();
  assert.deepEqual((await rowsOf(page)).slice(0, 2), [
    "Uncommitted changes B | 3 files · not committed yet",
    `${TWO[0][1]} A | [${FIX}*] c07e11b · 2 h ago`,
  ]);
  assert.equal(await row("Uncommitted changes").getAttribute("aria-selected"), "true");
  await page.waitForFunction((id) => window.compared[0].rev === id && window.compared[1].kind === "worktree", id("c07e11b"));

  // The arrow keys go on to the commits, whose folder stays watched.
  await page.keyboard.press("ArrowDown");
  await sideA(page).filter({ hasText: "b2f9a40" }).waitFor();
  assert.deepEqual((await rowsOf(page)).slice(0, 3), [
    "Uncommitted changes | 3 files · not committed yet",
    `${TWO[0][1]} B | [${FIX}*] c07e11b · 2 h ago`,
    `${TWO[1][1]} A | b2f9a40 · Coding agent · 3 h ago`,
  ]);
  assert.equal(await page.evaluate(() => window.watched.length), 1);
  await page.evaluate(() => { window.example.count = 4; window.signal(); });
  await row("4 files · not committed yet").waitFor();

  await page.getByRole("button", { name: /^Back to main · start of this branch → / }).click();
  await sideA(page).filter({ hasText: "main · start of this branch · 4c1d9e2" }).waitFor();

  // Once everything is committed the row goes, and A stays where it was.
  await page.evaluate(() => { window.example.count = 0; window.signal(); });
  await row("Uncommitted changes").waitFor({ state: "detached" });
  assert.equal(await sideA(page).innerText(), "main · start of this branch · 4c1d9e2");

  // The files are counted only while History is on screen, and again when it is opened.
  await page.getByRole("tab", { name: "Files" }).click();
  const counted = await page.evaluate(() => window.counted);
  await page.getByRole("button", { name: "Refresh", exact: true }).click();
  await page.waitForTimeout(300);
  assert.equal(await page.evaluate(() => window.counted), counted);
  await page.getByRole("tab", { name: "History" }).click();
  await page.waitForFunction((n) => window.counted > n, counted);

  // Picking a base with the keys keeps the focus on it.
  const picker = page.getByRole("combobox", { name: "Base branch: main. Change" });
  await picker.focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(100);
  assert.ok(await page.evaluate(() => document.activeElement.closest(".history-base") !== null), "focus left the base");

  // Files is showing: a checkout there doesn't start a count.
  await page.getByRole("tab", { name: "Files" }).click();
  const before = await page.evaluate(() => {
    window.example.branch = "fix/other";
    window.example.branches = [
      { ...window.example.branches[0], name: "fix/other", refname: "refs/heads/fix/other" },
      ...window.example.branches,
    ];
    return window.counted;
  });
  await page.getByRole("button", { name: "Refresh", exact: true }).click();
  await page.waitForTimeout(300);
  assert.equal(await page.evaluate(() => window.counted), before, "counted while Files is showing");
  await page.close();

  // A commit made meanwhile: the count is of the last commit listed, which a click compares.
  const moved = await open(CASES["2 two commits"]);
  await moved.evaluate((newer) => {
    window.example.commits = [{ ...window.example.commits[0], id: newer, shortId: newer.slice(0, 7) }, ...window.example.commits];
    window.example.branches[0].commit = newer;
    window.holdList = true;
    window.signal();
  }, id("aaaaaaa"));
  await moved.waitForFunction(() => window.finishList !== undefined);
  await moved.waitForTimeout(100);
  assert.equal(await moved.evaluate(() => window.countedFrom), id("c07e11b"));
  await moved.evaluate(() => { window.holdCount = true; window.holdList = false; window.finishList(); });
  await moved.waitForFunction((newer) => window.countedFrom === newer, id("aaaaaaa"));
  // Its number isn't known yet, and the last one was another commit's.
  await moved.waitForTimeout(100);
  const pending = moved.locator(".history .virtual-row").filter({ hasText: "Uncommitted changes" });
  assert.equal(await pending.count(), 0, "the last commit's count is shown for the new one");
  await moved.evaluate(() => { window.holdCount = false; window.finishCount(); });
  await pending.waitFor();
  await moved.close();

  // The row appears above the commit the keys are on: they stay on that commit.
  const late = await context.newPage();
  await late.addInitScript((value) => { window.example = value; window.holdCount = true; }, CASES["2 two commits"]);
  await late.goto(server.resolvedUrls.local[0]);
  await late.waitForFunction(() => window.outside !== undefined);
  await late.evaluate(() => window.outside());
  await late.getByRole("tab", { name: "History" }).click();
  await late.locator(".history .virtual-row[role=option]").first().waitFor();
  await late.getByRole("combobox", { name: /^Base branch/ }).focus();
  await late.keyboard.press("Tab");
  const activeRow = () => late.locator(".history .virtual-row.active .commit-summary").innerText();
  assert.equal(await activeRow(), TWO[0][1]);
  await late.evaluate(() => { window.holdCount = false; window.finishCount(); });
  await late.locator(".history .virtual-row").filter({ hasText: "Uncommitted changes" }).waitFor();
  assert.equal(await activeRow(), TWO[0][1], "the active row moved");

  assert.deepEqual(errors, []);
  console.log(`Passed ${Object.keys(CASES).length} cases of A's label and History, the uncommitted row, its count, and the base menu.`);
} finally {
  await browser?.close();
  await server.close();
}
