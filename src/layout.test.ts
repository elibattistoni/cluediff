/**
 * The diff stays as wide as the window, with a long line and Wrap lines off
 * (T267): each flex item in a row between the window and the diff may be
 * narrower than its content. Without that, the longest line drawn set the
 * diff's width, B went off-screen and the divider's 50% was worked out on
 * the too-wide width. The layout itself was checked in Chromium and WebKit;
 * this keeps the rules that make it.
 *
 * The same for the stacking around the divider (CD-424): the Ask why card is
 * drawn over it, and it over the line numbers.
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// Read from disk: Vitest turns imported CSS into "".
const css: string = readFileSync(new URL("./App.css", import.meta.url), "utf8");
/** The CSS without its comments: a declaration in a comment sets nothing. */
const plain = css.replace(/\/\*[\s\S]*?\*\//g, "");

/**
 * The `min-width` that applies to exactly `selector`: the last one its rules
 * set, in a media query too (it applies at some widths), or `null`.
 */
function minWidth(selector: string): string | null {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const rules = new RegExp(`(?:^|[{}])\\s*${escaped}\\s*\\{([^}]*)\\}`, "g");
  let last: string | null = null;
  for (const [, declarations] of plain.matchAll(rules)) {
    for (const [, value] of declarations.matchAll(/(?:^|;)\s*min-width\s*:\s*([^;]*?)\s*(?=;|$)/g)) {
      last = value;
    }
  }
  return last;
}

/** The declarations of the rules for exactly `selector`, in one string. */
function declarations(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  // A lookbehind, so a rule right after another one is found too.
  const rules = new RegExp(`(?<=^|[{}])\\s*${escaped}\\s*\\{([^}]*)\\}`, "g");
  return [...plain.matchAll(rules)].map(([, body]) => body).join(";");
}

/** What `property` is set to for `selector`: the last declaration wins, as in the browser. */
function lastValue(selector: string, property: string): string | null {
  const found = [...declarations(selector).matchAll(new RegExp(`(?:^|;)\\s*${property}\\s*:\\s*([^;]*?)\\s*(?=;|$)`, "g"))];
  return found.length > 0 ? found[found.length - 1][1] : null;
}

function zIndex(selector: string): number {
  return Number(lastValue(selector, "z-index"));
}

describe("the app's layout", () => {
  it.each([
    [".body", "the sidebar and the viewer, in the workspace's row"],
    [".viewer", "the diff, next to the sidebar"],
  ])("%s (%s) can be narrower than its content", (selector) => {
    expect(minWidth(selector)).toBe("0");
  });
});

describe("the stacking around the divider between A and B", () => {
  it("puts Ask why over the divider, and the divider over the line numbers", () => {
    const divider = zIndex(".merge-area > .splitter");
    expect(divider).toBeGreaterThan(200); // CodeMirror's gutters
    expect(zIndex(".ask-host")).toBeGreaterThan(divider);
  });

  it("stacks both in one context, which keeps them under the menus", () => {
    expect(lastValue(".merge-area", "isolation")).toBe("isolate");
    // The merge view as a context of its own would keep the card under the divider.
    expect(declarations(".merge")).not.toMatch(/isolation|z-index/);
  });
});
