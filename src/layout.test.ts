/**
 * The diff stays as wide as the window, with a long line and Wrap lines off
 * (T267): each flex item in a row between the window and the diff may be
 * narrower than its content. Without that, the longest line drawn set the
 * diff's width, B went off-screen and the divider's 50% was worked out on
 * the too-wide width. The layout itself was checked in Chromium and WebKit;
 * this keeps the rules that make it.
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

describe("the app's layout", () => {
  it.each([
    [".body", "the sidebar and the viewer, in the workspace's row"],
    [".viewer", "the diff, next to the sidebar"],
  ])("%s (%s) can be narrower than its content", (selector) => {
    expect(minWidth(selector)).toBe("0");
  });
});
