/*
 * The user guide's page (cluediff.com/guide/, CD-413): docs/guide/*.md
 * turned into one page's HTML when the site is built. Used by the site's
 * Vite config, which puts the result into site/guide/index.html, by
 * site/check-pages.mjs and by its tests. The rules it follows are in
 * docs/guide/README.md ("Files", "Anchors never change").
 *
 * - The sections come in the order of README's table "The sections"; every
 *   section file is in it, and every row has its file.
 * - A section's address is its anchor; a part's is the anchor, a dash and
 *   the heading's address on GitHub (`claude-code.md#install` becomes
 *   `#claude-code-install`). Every heading moves one level down.
 * - Links between files become links within the page. A link to a part
 *   that doesn't exist, two equal addresses, raw HTML, a link outside the
 *   guide that isn't https, or a picture without alt text stop the build.
 */
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { Marked, Renderer } from "marked";

/** Text that is safe inside HTML and in a double-quoted attribute. */
function escapeHtml(text) {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

/**
 * A heading's address as GitHub makes it (github-slugger): lowercase, every
 * character but letters, numbers, `_`, `-` and spaces dropped, each space a
 * dash. So "Open with → ClueDiff, in the ChatGPT app" becomes
 * "open-with--cluediff-in-the-chatgpt-app".
 */
export function slug(text) {
  return text
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, "")
    .replaceAll(" ", "-");
}

/** The text a reader sees of inline tokens: no Markdown, no tags. */
function plainText(tokens) {
  return tokens
    .map((token) => (token.tokens ? plainText(token.tokens) : token.type === "html" ? "" : token.text))
    .join("")
    .replace(/&(amp|lt|gt|quot|#39);/g, (_, name) => ({ amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" })[name]);
}

/** A table's rows under `heading` in README: each row's cells, trimmed. */
function tableRows(readme, heading) {
  const start = readme.indexOf(`\n${heading}\n`);
  if (start < 0) throw new Error(`docs/guide/README.md has no "${heading}"`);
  const rows = [];
  let inTable = false;
  for (const line of readme.slice(start + heading.length + 2).split("\n")) {
    if (/^#{1,6} /.test(line)) break;
    if (!line.startsWith("|")) {
      if (inTable) break;
      continue;
    }
    inTable = true;
    rows.push(
      line
        .replace(/^\|/, "")
        .replace(/\|$/, "")
        .split(/(?<!\\)\|/)
        .map((cell) => cell.trim()),
    );
  }
  // The header row and the --- row.
  return rows.slice(2);
}

/** A cell holding one `anchor`, without the backticks. */
function anchorCell(cell, where) {
  const match = /^`([a-z0-9]+(?:-[a-z0-9]+)*)`$/.exec(cell);
  if (!match) throw new Error(`docs/guide/README.md, ${where}: "${cell}" is not an anchor in backticks`);
  return match[1];
}

/**
 * The outline README gives: the sections in order (anchor and title as
 * written), and the old anchors with the section that now holds each.
 */
export function readOutline(readme) {
  const sections = tableRows(readme, "## The sections").map((cells) => ({
    anchor: anchorCell(cells[1], "The sections"),
    title: cells[2],
  }));
  if (sections.length === 0) throw new Error('docs/guide/README.md: "The sections" lists no section');
  const oldAnchors = tableRows(readme, "### Old anchors").map((cells) => ({
    old: anchorCell(cells[0], "Old anchors"),
    now: anchorCell(cells[1], "Old anchors"),
  }));
  return { sections, oldAnchors };
}

/**
 * Builds the guide's page from README's text and the section files
 * (`{ "about.md": "# What ClueDiff does…" }`). `images` says where a
 * picture is served from, and whether it exists:
 * `{ src(path), exists(path) }`, with `path` as written (`images/x.png`).
 *
 * Returns the list of sections (`contents`, for the page's navigation),
 * their HTML (`sections`) and every address on the page (`ids`). Throws
 * with every problem found, not only the first.
 */
export function renderGuide(readme, files, images = { src: (path) => path, exists: () => true }) {
  const { sections, oldAnchors } = readOutline(readme);
  const problems = [];
  const ids = new Map(); // address → where it comes from
  const claim = (id, where) => {
    if (ids.has(id)) problems.push(`#${id} is both ${ids.get(id)} and ${where}`);
    else ids.set(id, where);
  };

  const listed = new Set(sections.map((s) => `${s.anchor}.md`));
  for (const name of Object.keys(files)) {
    if (!listed.has(name)) problems.push(`${name} is not in README's table "The sections"`);
  }

  // First pass: every section's headings, so a link can be checked against
  // a part of a section further down.
  const lexer = new Marked({ gfm: true });
  const parsed = [];
  for (const { anchor, title } of sections) {
    const file = `${anchor}.md`;
    if (!(file in files)) {
      problems.push(`${file} is missing: README's table lists the section ${anchor}`);
      continue;
    }
    const tokens = lexer.lexer(files[file]);
    const first = tokens.find((t) => t.type !== "space");
    if (first?.type !== "heading" || first.depth !== 1) {
      problems.push(`${file} doesn't start with a # heading`);
      continue;
    }
    if (first.text !== title) problems.push(`${file}: its title "${first.text}" is "${title}" in README's table`);
    claim(anchor, `the section ${file}`);

    // GitHub's addresses within the file: the title's counts too, and a
    // second equal heading gets -1, a third -2.
    const seen = new Map();
    const githubSlug = (text) => {
      const base = slug(text);
      const count = seen.get(base) ?? 0;
      seen.set(base, count + 1);
      return count === 0 ? base : `${base}-${count}`;
    };
    const titleSlug = githubSlug(plainText(first.tokens));
    const parts = new Map(); // GitHub address → page address
    const headings = new Map(); // heading token → page address
    for (const token of tokens) {
      if (token.type !== "heading" || token === first) continue;
      if (token.depth === 1) problems.push(`${file} has a second # heading: "${token.text}"`);
      if (token.depth > 5) problems.push(`${file}: "${token.text}" is deeper than #####`);
      const part = githubSlug(plainText(token.tokens));
      const id = `${anchor}-${part}`;
      claim(id, `a part of ${file} ("${token.text}")`);
      parts.set(part, id);
      headings.set(token, id);
    }
    parsed.push({ anchor, file, tokens, first, titleSlug, parts, headings });
  }
  const byFile = new Map(parsed.map((p) => [p.file, p]));
  for (const { old, now } of oldAnchors) {
    if (!listed.has(`${now}.md`)) problems.push(`the old anchor ${old} points to ${now}, not a section`);
    claim(old, `an old anchor of ${now}`);
  }

  /** A link's target on the page, or null (and a problem). */
  const target = (href, file) => {
    if (/^https:\/\//.test(href)) return href;
    const match = /^([a-z0-9-]+\.md)?(?:#(.*))?$/.exec(href);
    const to = match && byFile.get(match[1] ?? file);
    if (!to) {
      problems.push(`${file} links to ${href}: only https links and links to the guide's sections work`);
      return null;
    }
    const fragment = match[2];
    if (fragment === undefined || fragment === "" || fragment === to.titleSlug) return `#${to.anchor}`;
    const id = to.parts.get(fragment);
    if (!id) problems.push(`${file} links to ${href}, but ${to.file} has no part #${fragment}`);
    return id ? `#${id}` : null;
  };

  // Second pass: the HTML.
  const contents = [];
  const html = [];
  for (const { anchor, file, tokens, first, headings } of parsed) {
    const oldHere = oldAnchors.filter((o) => o.now === anchor).map((o) => `<span id="${o.old}"></span>`);
    const titleText = plainText(first.tokens);
    const renderer = {
      heading(token) {
        const inner = this.parser.parseInline(token.tokens);
        if (token === first) return `<h2>${inner}</h2>\n`;
        const level = token.depth + 1;
        return `<h${level} id="${headings.get(token)}">${inner}</h${level}>\n`;
      },
      link({ href, title, tokens: inner }) {
        const to = target(href, file);
        const titleAttr = title ? ` title="${escapeHtml(title)}"` : "";
        return `<a href="${escapeHtml(to ?? "#")}"${titleAttr}>${this.parser.parseInline(inner)}</a>`;
      },
      image({ href, text }) {
        if (!/^images\/[\w.-]+$/.test(href)) problems.push(`${file}: the picture ${href} isn't in docs/guide/images/`);
        else if (!images.exists(href)) problems.push(`${file}: the picture ${href} doesn't exist`);
        if (!text.trim()) problems.push(`${file}: the picture ${href} has no alt text`);
        return `<img src="${escapeHtml(images.src(href))}" alt="${escapeHtml(text)}" loading="lazy" />`;
      },
      html({ text }) {
        problems.push(`${file} has raw HTML (${text.trim().slice(0, 40)}): write \`<…>\` in backticks`);
        return "";
      },
      // Wide tables and code scroll sideways in their own box, which the
      // keyboard can reach and a screen reader can name.
      table(token) {
        const table = Renderer.prototype.table.call(this, token);
        const label = escapeHtml(`Table: ${titleText}`);
        return `<div class="guide-scroll" role="region" tabindex="0" aria-label="${label}">\n${table}</div>\n`;
      },
      code(token) {
        return Renderer.prototype.code.call(this, token).replace(/^<pre>/, '<pre tabindex="0">');
      },
    };
    const marked = new Marked({ gfm: true }).use({ renderer });
    const body = marked.parser(tokens);
    html.push(`<section class="guide-section" id="${anchor}">\n${oldHere.join("")}${body}</section>`);
    contents.push(`<li><a href="#${anchor}"><span>${marked.parseInline(first.text)}</span></a></li>`);
  }

  if (problems.length > 0) throw new Error(`The guide (docs/guide/) can't be built:\n- ${problems.join("\n- ")}`);
  return { contents: contents.join("\n"), sections: html.join("\n\n"), ids: [...ids.keys()] };
}

/** The guide in `dir` (docs/guide/): README and every section file. */
export function loadGuide(dir, images) {
  const files = {};
  for (const name of readdirSync(dir)) {
    if (name.endsWith(".md") && name !== "README.md") files[name] = readFileSync(join(dir, name), "utf8");
  }
  return renderGuide(readFileSync(join(dir, "README.md"), "utf8"), files, {
    exists: (path) => existsSync(join(dir, path)),
    ...images,
  });
}
