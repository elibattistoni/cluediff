/*
 * Writes site/public/og.png, the picture a chat or social site shows for a
 * link to cluediff.com, from site/og/image.html (docs/site.md, "Link
 * preview").
 *
 * Run with `npm run site:og` after changing that page. An installed Google
 * Chrome draws it, headless and with an empty profile of its own, so no
 * package is added and the user's browser isn't touched. CHROME names
 * another Chrome or Chromium.
 */
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const chrome = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const source = new URL("og/image.html", import.meta.url).href;
const out = join(root, "site", "public", "og.png");

const profile = mkdtempSync(join(tmpdir(), "cluediff-og-"));
// Drawn here first: if Chrome writes nothing, the copy fails, and the old
// picture isn't reported as new.
const shot = join(profile, "og.png");
try {
  execFileSync(
    chrome,
    [
      "--headless",
      `--user-data-dir=${profile}`,
      "--no-first-run",
      // The fonts are files next to the page: without this, Chrome refuses them.
      "--allow-file-access-from-files",
      "--hide-scrollbars",
      "--force-device-scale-factor=1",
      "--window-size=1200,630",
      "--virtual-time-budget=5000",
      `--screenshot=${shot}`,
      source,
    ],
    { stdio: "ignore", timeout: 60_000 },
  );
  copyFileSync(shot, out);
} finally {
  rmSync(profile, { recursive: true, force: true });
}

const png = readFileSync(out);
console.log(`Wrote ${out} (${png.readUInt32BE(16)} × ${png.readUInt32BE(20)}, ${png.length} bytes)`);
