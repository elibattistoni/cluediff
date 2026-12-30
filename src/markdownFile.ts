import { visibleText } from "./compare";
import { languageOf } from "./syntax";

/** Helpers for a Markdown file shown formatted (CD-491): no React, so they are easy to test. */

/** The longest file shown formatted, in characters (docs/design.md, "Markdown files, formatted"). */
export const FORMATTED_FILE_LIMIT = 262_144;

/** Whether the file at `path` can be read formatted. */
export function isMarkdown(path: string): boolean {
  return languageOf(path)?.name === "Markdown";
}

/**
 * A file's text ready to show: line ends as "\n", no byte order mark, and
 * hidden characters made visible (see `visibleText`). Those of ordinary emoji
 * and scripts (variation selectors, joiners) stay, as in the diff.
 */
export function fileText(text: string): string {
  return text
    .replace(/^\ufeff/, "")
    .replace(/\r\n?/g, "\n")
    .replace(/[^\n\t\ufe00-\ufe0f\u200c\u200d]+/g, visibleText);
}

/**
 * The settings at the top of a file, between two "---" lines (e.g. in
 * SKILL.md), apart from the rest. Only when they start with a "name:" line:
 * a file can also start with a line drawn across the page.
 */
export function splitSettings(text: string): { settings: string | null; body: string } {
  const open = /^---[ \t]*\n(?=[\w"'][^\n:]*:(?:[ \t\n]))/.exec(text);
  const close = open && /\n(?:---|\.\.\.)[ \t]*(?:\n|$)/.exec(text.slice(open[0].length));
  if (!open || !close) return { settings: null, body: text };
  const rest = text.slice(open[0].length);
  return { settings: rest.slice(0, close.index), body: rest.slice(close.index + close[0].length) };
}
