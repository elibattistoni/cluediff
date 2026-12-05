/**
 * The browser-tab icon (site/public/favicon.ico, made by site/make-favicon.mjs)
 * must hold the two small drawings: a 16 px and a 32 px image, each a whole PNG.
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const ico = new Uint8Array(readFileSync(new URL("./public/favicon.ico", import.meta.url)));
const view = new DataView(ico.buffer, ico.byteOffset, ico.byteLength);
const count = view.getUint16(4, true);
const directoryEnd = 6 + 16 * count;
const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const IEND = [0x49, 0x45, 0x4e, 0x44];

/** The ICO's entries, each read only from the bytes its directory entry declares. */
const images = Array.from({ length: count }, (_, i) => {
  const entry = 6 + 16 * i;
  const length = view.getUint32(entry + 8, true);
  const offset = view.getUint32(entry + 12, true);
  const png = ico.slice(offset, offset + length);
  const pngView = new DataView(png.buffer, png.byteOffset, png.byteLength);
  return {
    size: [view.getUint8(entry), view.getUint8(entry + 1)],
    bits: view.getUint16(entry + 6, true),
    offset,
    end: offset + length,
    png,
    // A PNG's first chunk is IHDR: width and height at bytes 16 and 20.
    pngSize: png.length >= 24 ? [pngView.getUint32(16), pngView.getUint32(20)] : null,
  };
});

/** True if the PNG's chunks run whole to an IEND chunk at its very end. */
function endsWithIend(png: Uint8Array): boolean {
  const pngView = new DataView(png.buffer, png.byteOffset, png.byteLength);
  let at = 8;
  while (at + 12 <= png.length) {
    const type = Array.from(png.slice(at + 4, at + 8));
    const next = at + 12 + pngView.getUint32(at);
    if (type.every((byte, i) => byte === IEND[i])) return next === png.length;
    at = next;
  }
  return false;
}

describe("favicon.ico", () => {
  it("is an icon file with two images", () => {
    expect([view.getUint16(0, true), view.getUint16(2, true)]).toEqual([0, 1]);
    expect(images).toHaveLength(2);
  });

  it("holds the 16 px and the 32 px drawing, as 32-bit PNGs", () => {
    expect(images.map((image) => image.size)).toEqual([
      [16, 16],
      [32, 32],
    ]);
    for (const image of images) {
      expect(image.offset).toBeGreaterThanOrEqual(directoryEnd);
      expect(image.end).toBeLessThanOrEqual(ico.length);
      expect(Array.from(image.png.slice(0, 8))).toEqual(PNG_SIGNATURE);
      expect(image.pngSize).toEqual(image.size);
      expect(image.bits).toBe(32);
      expect(endsWithIend(image.png)).toBe(true);
    }
  });
});
