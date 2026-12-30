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

/** A "name:" line of the settings, and the other lines they can have: indented, a list, a comment, a closing bracket. */
const SETTING = /^[\p{L}\p{N}_"'][^\n:]*:(?:\s|$)/u;
const OTHER_LINE = /^(?:\s|$|#|-(?:\s|$)|[\]}])/;

/**
 * The settings at the top of a file, between two "---" lines (e.g. in
 * SKILL.md), apart from the rest. Only when every line between them can be
 * one of the settings' (YAML) and the first isn't empty, without a parser for it: a file can also start
 * with a line drawn across the page.
 */
export function splitSettings(text: string): { settings: string | null; body: string } {
  const open = /^---[ \t]*\n(?=.*\S)/.exec(text);
  const rest = open ? text.slice(open[0].length) : "";
  const close = /\n(?:---|\.\.\.)[ \t]*(?:\n|$)/.exec(rest);
  if (!close) return { settings: null, body: text };
  const settings = rest.slice(0, close.index);
  const lines = settings.split("\n");
  if (!lines.some((line) => SETTING.test(line)) || !lines.every((line) => SETTING.test(line) || OTHER_LINE.test(line))) {
    return { settings: null, body: text };
  }
  return { settings, body: rest.slice(close.index + close[0].length) };
}
