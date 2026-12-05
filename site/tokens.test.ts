/**
 * The product page uses the app's dark tokens (site/tokens.css). These tests
 * keep the copy in step with src/styles/tokens.css, and check that the
 * site's own text colours reach 4.5 : 1 on every background they sit on.
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// Read from disk: Vitest turns imported CSS, `?raw` included, into "".
const read = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

/** `--name: value;` pairs of a block of CSS. */
function parse(block: string): Record<string, string> {
  const vars: Record<string, string> = {};
  for (const [, name, value] of block.matchAll(/--([\w-]+):\s*([^;]+);/g)) vars[name] = value.trim();
  return vars;
}

const app = read("../src/styles/tokens.css");
const darkStart = app.indexOf("@media (prefers-color-scheme: dark)");
const appDark = { ...parse(app.slice(0, darkStart)), ...parse(app.slice(darkStart)) };
const site = parse(read("./tokens.css"));

/** A token's colour as RGB 0–1, following `var(--other)` references. */
function color(name: string): number[] {
  const value = site[name];
  const ref = /^var\(--([\w-]+)\)$/.exec(value);
  if (ref) return color(ref[1]);
  const hex = /^#([0-9a-f]{6})$/i.exec(value);
  if (!hex) throw new Error(`--${name} is not a colour: ${value}`);
  return [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16) / 255);
}

function contrast(a: number[], b: number[]): number {
  const lum = (rgb: number[]) => {
    const [r, g, b] = rgb.map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

describe("site tokens", () => {
  it("found the app's dark tokens", () => {
    expect(darkStart).toBeGreaterThan(0);
    expect(Object.keys(site).length).toBeGreaterThan(20);
  });

  it.each(Object.keys(site).filter((name) => !name.startsWith("site-")))(
    "--%s has the app's dark value",
    (name) => {
      expect(appDark[name], `--${name} is not an app token: name site-only values --site-*`).toBeDefined();
      expect(site[name].toLowerCase()).toBe(appDark[name].toLowerCase());
    },
  );

  // Where text sits on the page: the background, the filler and section
  // bars, the removed and added lines, and the changed-word marks.
  const backgrounds = [
    "bg",
    "panel",
    "diff-added-line",
    "diff-deleted-line",
    "diff-added-word",
    "diff-deleted-word",
  ];
  it.each(["text", "muted", "site-text-soft", "syntax-comment"].flatMap((fg) => backgrounds.map((bg) => [fg, bg])))(
    "--%s on --%s reaches 4.5 : 1",
    (fg, bg) => {
      expect(contrast(color(fg), color(bg))).toBeGreaterThanOrEqual(4.5);
    },
  );

  it("links and their hover state reach 4.5 : 1 on every background", () => {
    for (const bg of backgrounds) {
      expect(contrast(color("accent"), color(bg))).toBeGreaterThanOrEqual(4.5);
      expect(contrast(color("site-accent-hover"), color(bg))).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("the download button's label reaches 4.5 : 1", () => {
    expect(contrast(color("accent-text"), color("accent"))).toBeGreaterThanOrEqual(4.5);
  });
});
