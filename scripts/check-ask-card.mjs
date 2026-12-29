// Optional browser check of moving the Ask why card (CD-477), in Chromium
// and in WebKit (the desktop app's engine on a Mac). See docs/testing.md.
// It runs the online demo as it is, with a card about lines the script selects.
// With a folder as its argument, it also saves pictures there.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { join } from "node:path";
import process from "node:process";
import { createServer } from "vite";

const playwright = createRequire(import.meta.url)("playwright");
const pictures = process.argv[2];
process.env.VITE_BACKEND = "demo";
const server = await createServer({ configFile: false, server: { host: "127.0.0.1", port: 0 } });
const GAP = 8;
/** With `CHECK_ALL=1`, goes on after a failed check of `soft`, to list them all. */
const failed = [];

async function check(name) {
  const browser = await playwright[name].launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    page.setDefaultTimeout(5000);
    await page.goto(server.resolvedUrls.local[0]);
    await page.locator(".demo-start").click();
    // The mouse's pointer id, for the events the script makes itself.
    await page.evaluate(() => {
      window.addEventListener("pointerdown", (event) => { window.pressed = event.pointerId; }, true);
    });

    const card = page.locator(".ask-card");
    const title = card.locator(".ask-card-title");
    const grip = card.locator(".ask-card-grip");
    const scroller = page.locator(".merge");
    const box = async () => {
      // A frame for a drag's last position, one for what is measured again.
      await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
      return card.boundingBox();
    };
    const near = (one, other, what) => {
      assert.ok(Math.abs(one.x - other.x) <= 1 && Math.abs(one.y - other.y) <= 1,
        `${name}: ${what}: ${JSON.stringify(one)}, not ${JSON.stringify(other)}`);
    };
    const inView = async (what) => {
      const now = await box();
      const area = await scroller.boundingBox();
      assert.ok(
        now.x >= area.x + GAP - 1 && now.y >= area.y + GAP - 1 &&
        now.x + now.width <= area.x + area.width - GAP + 1 &&
        now.y + now.height <= area.y + area.height - GAP + 1,
        `${name}: ${what}: ${JSON.stringify(now)} isn't inside ${JSON.stringify(area)}`,
      );
    };
    const soft = async (what, run) => {
      try {
        await run();
      } catch (error) {
        if (!process.env.CHECK_ALL) throw error;
        failed.push(`${name}: ${what}: ${error.message.split("\n")[0]}`);
      }
    };
    const headerInView = async (what) => {
      await box();
      const now = await title.boundingBox();
      const area = await scroller.boundingBox();
      assert.ok(now.y >= area.y && now.y + now.height <= area.y + area.height,
        `${what}: the header at ${JSON.stringify(now)} isn't inside ${JSON.stringify(area)}`);
    };
    const drag = async (from, dx, dy) => {
      const at = await from.boundingBox();
      const [x, y] = [at.x + at.width / 2, at.y + at.height / 2];
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + dx / 2, y + dy / 2, { steps: 4 });
      await page.mouse.move(x + dx, y + dy, { steps: 4 });
      await page.mouse.up();
    };
    /** Selects two lines of a side, and opens the card about them. */
    const open = async (side, line = 3) => {
      const text = page.locator(`.cm-merge-${side} .cm-line`);
      const first = await text.nth(line).boundingBox();
      const second = await text.nth(line + 1).boundingBox();
      await page.mouse.move(first.x + 10, first.y + 8);
      await page.mouse.down();
      await page.mouse.move(second.x + 60, second.y + 8, { steps: 4 });
      await page.mouse.up();
      await page.locator(".ask-button").click();
      await card.waitFor();
    };

    // A long file, so that there is something to scroll.
    await page.getByRole("treeitem", { name: /routes\.ts/ }).click();
    await page.locator(".cm-merge-b .cm-collapsedLines").click();
    await page.locator(".cm-merge-b .cm-line").nth(12).waitFor();
    await scroller.evaluate((element) => { element.scrollTop = 0; });
    await page.waitForTimeout(300);

    for (const side of ["a", "b"]) {
      await open(side);
      const start = await box();

      // A click on the header moves nothing: the card still scrolls with its lines.
      await title.click();
      near(await box(), start, "after a click on the header");
      await scroller.evaluate((element) => { element.scrollTop += 40; });
      near(await box(), { x: start.x, y: start.y - 40 }, "a card that wasn't moved scrolls with the lines");
      await scroller.evaluate((element) => { element.scrollTop -= 40; });
      await soft("the header of a card that wasn't moved leaves the view with it", async () => {
        const header = await title.boundingBox();
        await scroller.evaluate((element) => { element.scrollTop += 200; });
        await box();
        near(await title.boundingBox(), { x: header.x, y: header.y - 200 }, "the header, scrolled past the top");
      });
      await scroller.evaluate((element) => { element.scrollTop = 0; });

      // Dragged by the header: it goes with the pointer, stays open and keeps the focus.
      await card.locator("textarea").focus();
      const by = side === "a" ? 150 : -150;
      await drag(title, by, 90);
      near(await box(), { x: start.x + by, y: start.y + 90 }, "after a drag");
      assert.equal(await page.evaluate(() => document.activeElement?.className), "ask-card-question");
      if (pictures) await page.screenshot({ path: join(pictures, `${name}-${side}-moved.png`) });

      // It stays there while the diff scrolls.
      const put = await box();
      await scroller.evaluate((element) => { element.scrollTop += 300; });
      near(await box(), put, "while the diff scrolls");

      // Back by its lines with a double-click, and in view.
      await title.dblclick();
      await inView("after a double-click");
      await page.mouse.move(5, 5);
      await scroller.evaluate((element) => { element.scrollTop = 0; });
      near(await box(), start, "back by its lines");

      // Never out of the diff, whatever the drag.
      await drag(title, 3000, 3000);
      await inView("dragged past the bottom right");
      await drag(title, -3000, -3000);
      await inView("dragged past the top left");

      // The keyboard: the grip's arrows, then Enter.
      const corner = await box();
      await grip.focus();
      await page.keyboard.press("ArrowRight");
      await page.keyboard.press("Shift+ArrowDown");
      near(await box(), { x: corner.x + 16, y: corner.y + 64 }, "after two arrow keys");
      await page.keyboard.press("Enter");
      near(await box(), start, "after Enter on the grip");
      assert.ok(await grip.evaluate((element) => element === document.activeElement), "the grip lost the focus");

      // Enter during a drag puts the card back, and the drag ends there.
      await soft("Enter during a drag", async () => {
        const at = await title.boundingBox();
        await page.mouse.move(at.x + 5, at.y + 5);
        await page.mouse.down();
        await page.mouse.move(at.x + 60, at.y + 60, { steps: 4 });
        await page.keyboard.press("Enter");
        await page.mouse.move(at.x + 90, at.y + 90, { steps: 4 });
        await page.mouse.up();
        near(await box(), start, "after Enter during a drag");
      });

      // Also in the drag's first frame, before the card is drawn as moved.
      await soft("Enter in the first frame of a drag", async () => {
        const at = await title.boundingBox();
        await page.mouse.move(at.x + 5, at.y + 5);
        await page.mouse.down();
        await card.evaluate((element, [x, y]) => new Promise((done) => {
          const init = { bubbles: true, pointerId: window.pressed, clientX: x + 65, clientY: y + 65 };
          element.querySelector(".ask-card-title").dispatchEvent(new PointerEvent("pointermove", init));
          // After the drag's own callback in that frame. A click without a pointer is the keyboard's.
          requestAnimationFrame(() => {
            element.querySelector(".ask-card-grip").click();
            done();
          });
        }), [at.x, at.y]);
        await page.mouse.up();
        near(await box(), start, "after Enter in the first frame");
      });

      // A second finger's move or release doesn't make the first one's press a drag.
      await soft("a second pointer during a click", async () => {
        const at = await title.boundingBox();
        await page.mouse.move(at.x + 5, at.y + 5);
        await page.mouse.down();
        await title.evaluate((element, [x, y]) => {
          const init = { bubbles: true, pointerId: window.pressed + 50, clientX: x + 65, clientY: y + 65 };
          element.dispatchEvent(new PointerEvent("pointermove", init));
          element.dispatchEvent(new PointerEvent("pointerup", init));
        }, [at.x, at.y]);
        await page.mouse.move(at.x + 6, at.y + 5);
        await page.mouse.up();
        near(await box(), start, "after a click with a second pointer");
        assert.equal(await card.evaluate((element) => element.classList.contains("ask-card-moved")), false);
      });
      await grip.press("Enter");

      // At the bottom edge, a taller card moves up; a smaller window brings it back in.
      await drag(title, 0, 3000);
      await card.getByRole("button", { name: /^Ask (Claude Code|Codex)$/ }).click();
      await grip.focus();
      assert.equal(await card.locator(".ask-card-wait").count(), 1, "the answer came before the grip had the focus");
      await card.locator(".ask-card-answer").waitFor();
      await soft("the grip keeps the focus when the answer arrives", async () => {
        await box();
        assert.ok(await grip.evaluate((element) => element === document.activeElement), "the grip lost the focus");
      });
      await inView("with the answer");
      await page.setViewportSize({ width: 900, height: 520 });
      await inView("in a smaller window");
      await page.setViewportSize({ width: 900, height: 330 });
      await inView("in a window shorter than the card");
      const header = await title.boundingBox();
      await card.evaluate((element) => { element.scrollTop = element.scrollHeight; });
      near(await title.boundingBox(), header, "the header, with the card scrolled inside");
      await page.setViewportSize({ width: 1280, height: 720 });
      await inView("in the larger window again");

      // Selecting text in the answer doesn't move the card.
      const answered = await box();
      await drag(card.locator(".ask-card-answer"), 60, 0);
      near(await box(), answered, "after selecting in the answer");

      // The next card is by its own lines again.
      await card.getByRole("button", { name: "Close" }).click();
      await card.waitFor({ state: "detached" });
      await scroller.evaluate((element) => { element.scrollTop = 0; });
      await page.waitForTimeout(500);
      if (pictures) await page.screenshot({ path: join(pictures, `${name}-${side}-closed.png`) });
      await open(side);
      near(await box(), start, "the next card");
      await page.keyboard.press("Escape");
      await card.waitFor({ state: "detached" });
    }

    // Put back near the end of the diff, where a card that grows to its full
    // height goes above its lines: scrolled to where it ends up.
    await soft("a tall card put back near the end of the diff", async () => {
      await scroller.evaluate((element) => { element.scrollTop = element.scrollHeight; });
      await page.waitForTimeout(500);
      const lines = await page.locator(".cm-merge-b .cm-line").count();
      await open("b", lines - 12);
      await card.getByRole("button", { name: /^Ask (Claude Code|Codex)$/ }).click();
      await card.locator(".ask-card-answer").waitFor();
      await page.setViewportSize({ width: 1280, height: 330 });
      await drag(title, 0, 40);
      await headerInView("moved");
      await title.dblclick();
      await headerInView("put back");
    });
    assert.deepEqual(errors, []);
    console.log(`${name}: passed on side A and side B.`);
  } finally {
    await browser.close();
  }
}

try {
  await server.listen();
  await Promise.all(["chromium", "webkit"].map(check));
  assert.deepEqual(failed, []);
} finally {
  await server.close();
}
