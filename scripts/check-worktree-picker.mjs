// Optional browser regression check. See README, "Test". Only the local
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
  const selectedTab = page.locator('.repo-tabs [role=tab][aria-selected=true]');
  const pick = async () => {
    await side("B").click();
    await page.getByRole("option", { name: /Review a worktree/ }).click();
    await page.locator(".review-list button:focus").waitFor();
  };
  await side("A").filter({ hasText: "main" }).waitFor();
  await pick();
  assert.match(await page.locator(".review-list button:focus").innerText(), /agent\/fix-login/);
  await page.keyboard.press("Escape");
  assert.equal(await side("A").innerText(), "main");

  // A second review of the same tab still needs a fresh comparison.
  for (let i = 0; i < 2; i++) {
    await pick();
    const before = await page.evaluate(() => window.compares);
    assert.ok(before > 0, "The demo test backend must have compared the initial worktree");
    await page.keyboard.press("Enter");
    await page.waitForFunction((n) => window.compares > n, before);
    await side("A").filter({ hasText: "split off" }).waitFor();
    assert.ok(await selectedTab.evaluate((el) => el === document.activeElement));
  }

  await side("A").click();
  await page.getByRole("group", { name: "Local branches" }).getByRole("option", { name: /^main/ }).click();
  await side("B").click();
  await page.getByRole("group", { name: "Worktrees" }).getByRole("option", { name: /^main/ }).click();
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
  await side("A").filter({ hasText: "split off" }).waitFor();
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
  await side("A").filter({ hasText: "when opened" }).waitFor();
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
  assert.deepEqual(errors, []);
  console.log("Passed worktree picker focus, Escape, repeated review, manual B and overlapping opens.");
} finally {
  await browser?.close();
  await server.close();
}
