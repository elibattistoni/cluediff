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
const siteCss = read("./site.css");
const pageCss = read("./page.css");
const guideCss = read("./guide/guide.css");
const drawingsCss = read("./guide/drawings.css");
const kitCss = read("./kit/kit.css");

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

  // Otherwise deleting a token from tokens.css would also delete its check.
  it.each([
    ["site.css", siteCss],
    ["page.css", pageCss],
    ["guide/guide.css", guideCss],
    ["guide/drawings.css", drawingsCss],
    ["kit/kit.css", kitCss],
  ])("every token %s uses is defined", (_name, css) => {
    const defined = new Set([...Object.keys(site), ...Object.keys(parse(siteCss)), ...Object.keys(parse(css))]);
    const used = new Set([...css.matchAll(/var\(--([\w-]+)\)/g)].map(([, name]) => name));
    expect([...used].filter((name) => !defined.has(name))).toEqual([]);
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

  // Labels on their own backgrounds: the download button, the navigation's
  // Download button and the A and B badges.
  it.each([
    ["accent-text", "accent"],
    ["text", "raised"],
    ["side-a-text", "side-a-bg"],
    ["side-b-text", "side-b-bg"],
    // The Ask why drawing's line numbers on its selected lines (step 1).
    ["muted", "site-selection"],
    // The working copy of the app: its code, a selected line included, and
    // its muted text and links on a raised or selected background.
    ["text", "site-selection"],
    ...["keyword", "string", "function", "type", "comment"].flatMap((name) =>
      ["panel", "diff-added-line", "diff-deleted-line", "site-selection"].map((bg) => [`syntax-${name}`, bg]),
    ),
    ["muted", "raised"],
    ["muted", "selected"],
    ["site-accent-hover", "selected"],
    ["modified", "raised"],
    ["added", "diff-added-line"],
    ["deleted", "diff-deleted-line"],
    ["added", "selected"],
    ["deleted", "selected"],
    // The guide: inline code in a link (plain inline code is text on raised).
    ["accent", "raised"],
  ])("--%s on --%s reaches 4.5 : 1", (fg, bg) => {
    expect(contrast(color(fg), color(bg))).toBeGreaterThanOrEqual(4.5);
  });
});
