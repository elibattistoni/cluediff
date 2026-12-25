// Optional browser regression check. See docs/testing.md. Only the local
// test server replaces the backend. No delays or test hooks ship in the app.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { createServer } from "vite";

const { chromium } = createRequire(import.meta.url)("playwright");
const server = await createServer({
  configFile: false,
  server: { host: "127.0.0.1", port: 0 },
  plugins: [{
    name: "worktree-picker-test",
    enforce: "pre",
    resolveId(source, importer) {
      if (source === "./backend" && importer?.endsWith("/src/App.tsx")) return "\0picker-backend";
    },
    load(id) {
      if (id !== "\0picker-backend") return;
      return `
        import { createDemoBackend } from "/src/backend/demo.ts";
        export function createBackend() {
          const demo = createDemoBackend();
          window.compares = 0;
          return {
            ...demo,
            async listenMenu(fn) {
              window.menu = () => fn("reviewWorktree");
              return () => {};
            },
            async listenOpens(fn) {
              window.outside = async () => fn({ kind: "repo", repo: await demo.pickRepo(), file: null });
              return () => {};
            },
            async showRepo(repo) { window.shown = repo; },
            async branchBase(...args) {
              const base = await demo.branchBase(...args);
              return window.synced && base ? { ...base, synced: true } : base;
            },
            async listWorktrees(repo) {
              const rows = await demo.listWorktrees(repo);
              if (window.holdList) await new Promise(resolve => window.finishList = resolve);
              return window.single ? rows.filter(row => row.opened) : rows;
            },
            async reviewWorktree(repo, path) {
              if (window.delay) await new Promise(resolve => window.finishPick = resolve);
              const tab = await demo.reviewWorktree(repo, path);
              window.shown = tab.id;
              return tab;
            },
            async changedFiles(...args) {
              window.compares++;
              return demo.changedFiles(...args);
            },
          };
        }
      `;
    },
  }],
});

let browser;
try {
  await server.listen();
  browser = await chromium.launch();
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.setDefaultTimeout(5000);
  await page.goto(server.resolvedUrls.local[0]);
  await page.locator(".demo-start").click();
  const side = (name) => page.getByRole("combobox", { name: "Side " + name });
  const splitTooltip = "Where agent/fix-login starts: the newest commit of main it has. A stays at this commit as new commits are made.";
  const latestTooltip = "The last commit of main when this review started. A stays at this commit as new commits are made.";
  const waitForStart = async (tooltip) => {
    const start = side("A").and(page.getByTitle(tooltip, { exact: true }));
    await start.waitFor();
    assert.match(await start.innerText(), /^main · (start of this branch|last synced|last commit) · [0-9a-f]{7}$/);
  };
  // A text match alone passes when the bar hides the end of the label.
  const checkBar = async (tooltipA) => {
    const original = page.viewportSize();
    await page.evaluate(() => document.fonts.ready);
    for (const width of [800, 1024, 1440]) {
      await page.setViewportSize({ width, height: original.height });
      for (const name of ["A", "B"]) {
        const picker = side(name);
        const value = picker.locator(".dropdown-value");
        assert.ok(await value.evaluate(el => el.scrollWidth <= el.clientWidth), `Side ${name} clipped at ${width}px`);
        const expected = name === "A" && tooltipA ? tooltipA : await value.textContent();
        assert.equal(await picker.getAttribute("title"), expected);
      }
      const refresh = page.getByRole("button", { name: "Refresh", exact: true });
      const bar = await side("A").boundingBox();
      const button = await refresh.boundingBox();
      assert.ok(button.x + button.width <= width && button.y === bar.y, `Refresh displaced at ${width}px`);
    }
    await page.setViewportSize(original);
  };
  const selectedTab = page.locator('.repo-tabs [role=tab][aria-selected=true]');
  const pick = async () => {
    await side("B").click();
    const group = page.getByRole("group", { name: "Worktrees", exact: true });
    await group.getByRole("option", { name: /Review a worktree….*Automatically set A and B/ }).click();
    await page.locator(".review-list button:focus").waitFor();
  };
  await side("A").filter({ hasText: "main" }).waitFor();
  const desktop = page.viewportSize();
  await page.setViewportSize({ width: 320, height: 640 });
  await page.getByRole("button", { name: "Continue anyway" }).click();
  await side("B").click();
  const command = page.getByRole("option", { name: /Review a worktree/ });
  assert.ok(await command.locator(".dropdown-option-label").evaluate(el => el.scrollWidth <= el.clientWidth));
  await page.keyboard.press("Escape");
  await page.setViewportSize(desktop);
  await pick();
  const dialog = page.locator(".worktree-picker");
  const rows = dialog.locator(".review-list button");
  const current = dialog.locator("button[aria-current=true]");
  assert.match(await page.locator(".review-list button:focus").innerText(), /agent\/fix-login/);
  assert.equal(await rows.count(), 2);
  await rows.last().locator(".review-detail").filter({ hasText: "start of this branch" }).waitFor();
  assert.match(await rows.first().locator(".review-detail").innerText(), /^main · last commit · [0-9a-f]{7}$/);
  assert.match(await rows.last().locator(".review-detail").innerText(), /^main · start of this branch · [0-9a-f]{7}$/);
  for (const row of await rows.all()) {
    assert.deepEqual(await row.locator(".side-badge").allTextContents(), ["A", "B"]);
    const order = await row.evaluate(el =>
      ["strong", ".side-a", ".side-b", ".review-count"].map(selector =>
        el.querySelector(selector).getBoundingClientRect().top));
    assert.ok(order.every((y, i) => i === 0 || y > order[i - 1]), "heading, A, B, count");
  }
  const title = await dialog.locator("h2").innerText();
  const background = (row) => row.evaluate(el => getComputedStyle(el).backgroundColor);
  await page.mouse.move(0, 0);
  const normal = await background(rows.first());
  assert.equal(await background(current), normal);
  await current.hover();
  assert.notEqual(await background(current), normal);
  await page.keyboard.press("ArrowUp");
  assert.notEqual(await background(rows.first()), normal);
  assert.equal(await background(current), normal);
  await page.keyboard.press("Escape");
  assert.equal(await side("A").innerText(), "main");

  // A slow listing keeps the same dialog. Enter while waiting does nothing.
  // With just one worktree, the user can still inspect the preview and cancel.
  await page.evaluate(() => {
    window.single = window.holdList = true;
    window.menu();
  });
  await page.waitForFunction(() => window.finishList !== undefined);
  const loadingSize = await dialog.boundingBox();
  assert.equal(await dialog.locator("h2").innerText(), title);
  await page.keyboard.press("Enter");
  await dialog.locator(".review-loading").waitFor();
  await page.evaluate(() => {
    window.holdList = false;
    window.finishList();
  });
  await current.waitFor();
  assert.equal(await rows.count(), 1);
  assert.deepEqual(await dialog.boundingBox(), loadingSize);
  assert.doesNotMatch(await dialog.innerText(), /to move/);
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "hidden" });
  assert.equal(await side("A").innerText(), "main");

  // Confirm the only choice, then repeat with both worktrees available.
  for (let i = 0; i < 2; i++) {
    await pick();
    const before = await page.evaluate(() => window.compares);
    assert.ok(before > 0, "The demo test backend must have compared the initial worktree");
    await page.keyboard.press("Enter");
    await page.waitForFunction((n) => window.compares > n, before);
    await waitForStart(splitTooltip);
    assert.ok(await selectedTab.evaluate((el) => el === document.activeElement));
    await page.evaluate(() => window.single = false);
  }

  // A merge can change the reason without changing the displayed commit.
  await page.evaluate(() => window.synced = true);
  await pick();
  await current.locator(".review-detail").filter({ hasText: /^main · last synced · [0-9a-f]{7}$/ }).waitFor();
  await page.keyboard.press("Enter");
  await waitForStart("The newest commit of main that was merged into agent/fix-login. A stays at this commit as new commits are made.");
  await page.evaluate(() => window.synced = false);

  await side("A").click();
  await page.getByRole("group", { name: "Local branches" }).getByRole("option", { name: /^main/ }).click();
  await side("B").click();
  await page.getByRole("group", { name: "Worktrees (change B only)", exact: true }).getByRole("option", { name: /^main/ }).click();
  assert.equal(await side("A").innerText(), "main");
  assert.match(await side("B").innerText(), /^main/);

  // The new tab finishes saving after the external open of the agent's
  // worktree. Both tabs must exist and the later request must be shown.
  await pick();
  const agent = await page.evaluate(() => {
    window.delay = true;
    return window.shown;
  });
  await page.locator(".review-list button").first().click();
  await page.waitForFunction(() => window.finishPick !== undefined);
  await page.evaluate(() => window.outside());
  await page.evaluate(() => window.finishPick());
  await page.locator(".repo-tabs [role=tab]").nth(1).waitFor();
  await waitForStart(splitTooltip);
  await checkBar(splitTooltip);
  assert.equal(await selectedTab.innerText(), "notes-app-agent");
  assert.equal(await page.evaluate(() => window.shown), agent);
  assert.equal(await page.locator(".repo-tabs [role=tab]").count(), 2);
  assert.ok(await selectedTab.evaluate((el) => el === document.activeElement));

  // An outside open can also dismiss the picker before anyone chooses a row.
  // Escape returns to the opener, but a successful open must focus the new tab.
  await page.evaluate(() => {
    window.delay = false;
    window.menu();
  });
  await page.locator(".review-list button:focus").waitFor();
  await page.locator(".review-list button").first().click();
  await waitForStart(latestTooltip);
  await checkBar(latestTooltip);
  await page.evaluate(() => window.menu());
  await page.locator(".review-list button:focus").waitFor();
  await page.keyboard.press("Escape");
  assert.ok(await selectedTab.evaluate((el) => el === document.activeElement));
  await page.evaluate(() => window.menu());
  await page.locator(".review-list button:focus").waitFor();
  await page.evaluate(() => window.outside());
  await page.locator(".worktree-picker").waitFor({ state: "hidden" });
  assert.equal(await selectedTab.innerText(), "notes-app-agent");
  assert.ok(await selectedTab.evaluate((el) => el === document.activeElement), "outside open left focus behind");
  assert.equal(await page.locator(".repo-tabs [role=tab]").count(), 2);
  // Stress the layout with two names longer than the demo's. Only the
  // labels should shrink, even at the minimum desktop window width.
  await waitForStart(splitTooltip);
  await page.setViewportSize({ width: 800, height: 720 });
  const labels = page.locator(".repo-view:visible .side-picker .dropdown-value");
  assert.equal(await labels.count(), 2);
  await labels.evaluateAll(values => {
    for (const value of values) value.textContent = "long-branch-name".repeat(8);
  });
  const refresh = await page.getByRole("button", { name: "Refresh", exact: true }).boundingBox();
  assert.deepEqual([refresh.width, refresh.height], [30, 30], "Refresh size with long labels");
  assert.deepEqual(errors, []);
  console.log("Passed toolbar sizing, picker loading, badges, highlighting, single choice, Escape, focus, manual B and overlapping opens.");
} finally {
  await browser?.close();
  await server.close();
}
