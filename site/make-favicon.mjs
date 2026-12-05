/*
 * Writes site/public/favicon.ico, the page's browser-tab icon, from the app
 * icon's small drawings: a 16 px image from src-tauri/icons/app-icon-16.svg
 * and a 32 px image from app-icon-32.svg. The browser picks the one that fits
 * the screen (a 16 px tab has 32 pixels on a Retina screen). Why an .ico and
 * not an SVG favicon: docs/design.md, "App icon".
 *
 * Run with `npm run site:favicon` after changing either drawing. The Tauri
 * CLI (already in the repo) renders each SVG; this script packs the two PNGs
 * into one .ico file, with no other package.
 */
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const tauri = join(root, "node_modules", ".bin", "tauri");
const out = join(root, "site", "public", "favicon.ico");
const sizes = [16, 32];

const tmp = mkdtempSync(join(tmpdir(), "cluediff-favicon-"));
let pngs;
try {
  pngs = sizes.map((size) => {
    const svg = join(root, "src-tauri", "icons", `app-icon-${size}.svg`);
    execFileSync(tauri, ["icon", svg, "--output", tmp, "--png", String(size)], {
      // Quiet on success, but show Tauri's own error (e.g. where an SVG fails to parse).
      stdio: ["ignore", "ignore", "inherit"],
    });
    return readFileSync(join(tmp, `${size}x${size}.png`));
  });
} finally {
  rmSync(tmp, { recursive: true, force: true });
}

// ICO layout: a 6-byte header, one 16-byte entry per image, then the images.
// Each image is a whole PNG file, which every current browser reads.
const header = Buffer.alloc(6);
header.writeUInt16LE(0, 0); // reserved
header.writeUInt16LE(1, 2); // type: icon
header.writeUInt16LE(pngs.length, 4);

let offset = header.length + 16 * pngs.length;
const entries = pngs.map((png, i) => {
  const entry = Buffer.alloc(16);
  entry.writeUInt8(sizes[i], 0); // width
  entry.writeUInt8(sizes[i], 1); // height
  entry.writeUInt8(0, 2); // no colour palette
  entry.writeUInt8(0, 3); // reserved
  entry.writeUInt16LE(1, 4); // colour planes
  entry.writeUInt16LE(32, 6); // bits per pixel
  entry.writeUInt32LE(png.length, 8);
  entry.writeUInt32LE(offset, 12);
  offset += png.length;
  return entry;
});

writeFileSync(out, Buffer.concat([header, ...entries, ...pngs]));
console.log(`Wrote ${out} (${offset} bytes: ${sizes.map((s) => `${s} px`).join(", ")})`);
