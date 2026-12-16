/*
 * Reads the built pages for site/check-pages.mjs: the files a script imports
 * and the tags of a page. Apart from it so it can be tested
 * (page-parts.test.ts): check-pages.mjs runs as soon as it is loaded.
 */
import { parseAst } from "vite";

/**
 * What a script imports, as written in it: `import`, `export … from` and
 * `import()`. Read by Vite's parser, so code shown as text doesn't count and
 * no spelling is missed. `null` for an `import()` whose file is worked out
 * while the script runs.
 */
export function importsOf(code) {
  const found = [];
  const add = (source) => {
    if (source.type === "Literal") found.push(String(source.value));
    else if (source.type === "TemplateLiteral" && source.expressions.length === 0) found.push(source.quasis[0].value.cooked);
    else found.push(null);
  };
  const walk = (node) => {
    if (node === null || typeof node !== "object") return;
    if (/^(Import|Export(Named|All))Declaration$|^ImportExpression$/.test(node.type) && node.source) add(node.source);
    for (const part of Object.values(node)) walk(part);
  };
  walk(parseAst(code));
  return found;
}

const TAG = /<([a-z][^\s/>]*)((?:[^>"']|"[^"]*"|'[^']*')*)>/gi;
const COMMENT_OR_TAG = new RegExp(`<!--[\\s\\S]*?-->|${TAG.source}`, "gi");
const ATTRIBUTE = /([^\s=/"'<>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+)))?/g;

/** The page without its comments. Comment marks in a tag's quoted text are text. */
export const withoutComments = (html) =>
  html.replace(COMMENT_OR_TAG, (found) => (found.startsWith("<!--") ? "" : found));

/**
 * The opening tags of a page without its comments: name, attributes (in
 * lower case; the first of two equal ones, as in a browser), the tag as
 * written, and where it ends. A `>` inside quotes doesn't end a tag. Not a
 * full HTML parser: it reads what Vite writes from our own pages.
 */
export function tagsOf(html) {
  return [...html.matchAll(TAG)].map((match) => {
    const attributes = new Map();
    for (const [, name, double, single, bare] of match[2].matchAll(ATTRIBUTE)) {
      const key = name.toLowerCase();
      if (!attributes.has(key)) attributes.set(key, double ?? single ?? bare ?? "");
    }
    return { name: match[1].toLowerCase(), attributes, text: match[0], end: match.index + match[0].length };
  });
}

/** A script that adds HTML with a `style="…"`, which the pages' policy refuses. */
export const addsInlineStyle = (code) => /\sstyle\s*=\s*\\?["']/i.test(code);
