/**
 * The browser-tab icon (site/public/favicon.ico, made by site/make-favicon.mjs)
 * must hold the two small drawings: a 16 px and a 32 px image, each a PNG.
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const ico = new Uint8Array(readFileSync(new URL("./public/favicon.ico", import.meta.url)));
const view = new DataView(ico.buffer, ico.byteOffset, ico.byteLength);
const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

/** The ICO's entries: size in the directory, and the PNG's own width and height. */
const images = Array.from({ length: view.getUint16(4, true) }, (_, i) => {
  const entry = 6 + 16 * i;
  const length = view.getUint32(entry + 8, true);
  const offset = view.getUint32(entry + 12, true);
  return {
    size: [view.getUint8(entry), view.getUint8(entry + 1)],
    bits: view.getUint16(entry + 6, true),
    end: offset + length,
    signature: Array.from(ico.slice(offset, offset + 8)),
    // A PNG's first chunk is IHDR: width and height at bytes 16 and 20.
    pngSize: [view.getUint32(offset + 16), view.getUint32(offset + 20)],
  };
});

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
      expect(image.signature).toEqual(PNG_SIGNATURE);
      expect(image.pngSize).toEqual(image.size);
      expect(image.bits).toBe(32);
      expect(image.end).toBeLessThanOrEqual(ico.length);
    }
  });
});
