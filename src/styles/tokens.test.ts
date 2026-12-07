/**
 * The contrast rules of docs/design.md, checked on the real token values:
 * every badge letter and change marker at least 4.5 : 1 on what it sits on,
 * in both themes.
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// Read from disk: Vitest turns imported CSS, `?raw` included, into "".
const css: string = readFileSync(new URL("./tokens.css", import.meta.url), "utf8");

const darkStart = css.indexOf("@media (prefers-color-scheme: dark)");
const light = parse(css.slice(0, darkStart));
const dark = { ...light, ...parse(css.slice(darkStart)) };

/** `--name: value;` pairs of a block of CSS. */
function parse(block: string): Record<string, string> {
  const vars: Record<string, string> = {};
  for (const [, name, value] of block.matchAll(/--([\w-]+):\s*([^;]+);/g)) vars[name] = value.trim();
  return vars;
}

/** A token's colour as RGB 0–1, following `var(--other)` references. */
function color(vars: Record<string, string>, name: string): number[] {
  const value = vars[name];
  const ref = /^var\(--([\w-]+)\)$/.exec(value);
  if (ref) return color(vars, ref[1]);
  const hex = /^#([0-9a-f]{6})$/i.exec(value);
  if (!hex) throw new Error(`--${name} is not a colour: ${value}`);
  return [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16) / 255);
}

function luminance(rgb: number[]): number {
  const [r, g, b] = rgb.map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: number[], b: number[]): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** `fg` at `alpha` over `bg`, like color-mix() over a row. */
function over(fg: number[], bg: number[], alpha: number): number[] {
  return fg.map((c, i) => c * alpha + bg[i] * (1 - alpha));
}

const themes = { light, dark };
const kinds = ["added", "deleted", "modified", "renamed"];

describe.each(Object.entries(themes))("%s theme", (_, vars) => {
  // The rows a badge can sit in: the sidebar, a selected row, a hovered row
  // (60 % selected tint), and a plain background.
  const rows = {
    panel: color(vars, "panel"),
    selected: color(vars, "selected"),
    hover: over(color(vars, "selected"), color(vars, "panel"), 0.6),
    bg: color(vars, "bg"),
    raised: color(vars, "raised"),
  };

  it.each(kinds)("the %s badge letter reaches 4.5 : 1 on its tint in every row", (kind) => {
    const text = color(vars, `${kind}-text`);
    for (const [row, bg] of Object.entries(rows)) {
      const tint = over(color(vars, kind), bg, 0.12);
      expect(contrast(text, tint), `${kind} on ${row}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("an unchanged file's name reaches 4.5 : 1 in its row", () => {
    for (const row of [rows.panel, rows.hover]) {
      expect(contrast(color(vars, "unchanged-text"), row)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("an unchanged file's name is between a changed one's and an ignored one's", () => {
    const on = (name: string) => contrast(color(vars, name), rows.panel);
    expect(on("unchanged-text")).toBeLessThan(on("text"));
    expect(on("unchanged-text")).toBeGreaterThan(on("muted"));
  });

  it.each(["added", "deleted"])("the %s change marker reaches 4.5 : 1 on its line tint", (kind) => {
    const ratio = contrast(color(vars, `${kind}-text`), color(vars, `diff-${kind}-line`));
    expect(ratio).toBeGreaterThanOrEqual(4.5);
  });

  // Lines and dots are graphics: 3 : 1 against every row they cross (WCAG 1.4.11).
  it.each([0, 1, 2, 3, 4])("git graph colour %i reaches 3 : 1 in every row", (lane) => {
    const line = color(vars, `graph-${lane}`);
    for (const [row, bg] of Object.entries(rows)) {
      expect(contrast(line, bg), `colour ${lane} on ${row}`).toBeGreaterThanOrEqual(3);
    }
  });

  it.each(["a", "b"])("the side %s badge reaches 4.5 : 1", (side) => {
    const ratio = contrast(color(vars, `side-${side}-text`), color(vars, `side-${side}-bg`));
    expect(ratio).toBeGreaterThanOrEqual(4.5);
  });
});
