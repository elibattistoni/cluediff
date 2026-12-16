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
 * - A section's `## Steps` (README, "Steps") come first on the page, apart
 *   from the full text: the page's script shows them as side A.
 * - Links between files become links within the page. A link to a part
 *   that doesn't exist, two equal addresses, raw HTML, a link outside the
 *   guide that isn't https, or a picture without alt text stop the build.
 */
import { existsSync, lstatSync, readFileSync, readdirSync } from "node:fs";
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

/**
 * An attribute value as Markdown gives it (a link's address or title, a
 * picture's alt text), escaped as marked escapes it: an entity already
 * written (`&amp;`, `&#38;`, `&eacute;`) stays as it is, for the browser
 * to read; any other `&` is escaped.
 */
function escapeAttribute(text) {
  return text
    .replace(/&(?!#?\w+;)/g, "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

/** Inline tokens' text without Markdown or tags, entities as written. */
function rawText(tokens) {
  return tokens.map((token) => (token.tokens ? rawText(token.tokens) : token.type === "html" ? "" : token.text)).join("");
}

/** The text a reader sees of inline tokens, for an address or a label. */
function plainText(tokens) {
  return rawText(tokens).replace(
    /&(amp|lt|gt|quot|#39);/g,
    (_, name) => ({ amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" })[name],
  );
}

/**
 * A file's steps (README, "Steps"): the numbered list right under `## Steps`,
 * the file's first part. `null` without the heading. Each item is `**Title.** Text`,
 * and may end with a quote, `> **Question?** Answer`: the reason for the step.
 */
function readSteps(tokens, file, problems) {
  const heading = tokens.findIndex((t) => t.type === "heading" && t.depth > 1);
  const list = tokens.findIndex((t, i) => i > heading && t.type !== "space");
  const named = (t) => t?.type === "heading" && t.depth === 2 && t.text === "Steps";
  if (!named(tokens[heading]) || tokens[list]?.type !== "list" || !tokens[list].ordered) {
    if (tokens.some(named)) problems.push(`${file}: ## Steps is the file's first part, with a numbered list right under it`);
    return null;
  }
  /** `**Bold.** Rest` as its two halves, or null. */
  const halves = (block) => {
    const [bold, ...rest] = block?.tokens ?? [];
    return /^(text|paragraph)$/.test(block?.type) && bold?.type === "strong" && rawText(rest).trim() ? { bold, rest } : null;
  };
  const steps = tokens[list].items.map((item, i) => {
    const [text, quote, ...more] = item.tokens.filter((t) => t.type !== "space");
    const step = halves(text);
    const inside = quote?.type === "blockquote" ? quote.tokens.filter((t) => t.type !== "space") : [];
    const why = inside.length === 1 ? halves(inside[0]) : null;
    if (!step) problems.push(`${file}: step ${i + 1} isn't written as **Title.** Text`);
    if (item.tokens.some((t) => /!\[/.test(t.raw))) problems.push(`${file}: step ${i + 1} has a picture: put it in the full text`);
    if (more.length > 0 || (quote && !(why && /\?$/.test(rawText(why.bold.tokens))))) {
      problems.push(`${file}: after its text, step ${i + 1} can only have one quote, > **Question?** Answer`);
    }
    return step && { title: plainText(step.bold.tokens).replace(/\.$/, ""), ...step, why };
  });
  const titles = steps.map((step) => step?.title);
  titles.forEach((title, i) => {
    if (title && titles.indexOf(title) !== i) problems.push(`${file} has two steps "${title}"`);
  });
  return { heading, list, steps: steps.filter(Boolean) };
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
 * The outline README gives: the sections in order (anchor, title as written
 * and the group it is listed under), and the old anchors with the section
 * that now holds each.
 */
export function readOutline(readme) {
  const sections = tableRows(readme, "## The sections").map((cells) => {
    const anchor = anchorCell(cells[1], "The sections");
    // With a cell missing, the text of the next one would be the group.
    if (cells.length !== 6) throw new Error(`docs/guide/README.md, The sections: ${anchor}'s row has ${cells.length} cells, not 6`);
    return { anchor, title: cells[2], group: cells[3] };
  });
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
 * picture is served from, whether it exists and its size in pixels, if known:
 * `{ src(path), exists(path), size(path) }`, with `path` as written
 * (`images/x.png`).
 *
 * Returns the list of sections (`contents`, for the page's navigation),
 * their HTML (`sections`), every address on the page (`ids`) and the titles
 * of each section's steps (`steps`, by anchor). Throws
 * with every problem found, not only the first.
 */
export function renderGuide(readme, files, { src = (path) => path, exists = () => true, size = () => null } = {}) {
  const { sections, oldAnchors } = readOutline(readme);
  const problems = [];
  const ids = new Map(); // address → where it comes from
  const claim = (id, where) => {
    if (ids.has(id)) problems.push(`#${id} is both ${ids.get(id)} and ${where}`);
    else ids.set(id, where);
  };

  // A group is listed once, with all its sections: they follow each other.
  sections.forEach(({ anchor, group }, i) => {
    if (!group) problems.push(`README's table gives the section ${anchor} no group`);
    else if (group !== sections[i - 1]?.group && sections.slice(0, i).some((s) => s.group === group)) {
      problems.push(`README's table: ${anchor} is apart from the other sections of "${group}"`);
    }
  });

  const listed = new Set(sections.map((s) => `${s.anchor}.md`));
  for (const name of Object.keys(files)) {
    if (!listed.has(name)) problems.push(`${name} is not in README's table "The sections"`);
  }

  // First pass: every section's headings, so a link can be checked against
  // a part of a section further down.
  const lexer = new Marked({ gfm: true });
  const parsed = [];
  for (const { anchor, title, group } of sections) {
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
    // The list of sections links to the title: a link in it would be a
    // link inside a link.
    lexer.walkTokens(first.tokens, (t) => {
      if (t.type === "link") problems.push(`${file}: its title has a link (${t.href})`);
    });
    claim(anchor, `the section ${file}`);

    // GitHub's addresses within the file, as github-slugger gives them: the
    // title's counts too, a second equal heading gets -1, a third -2, and
    // an address already given (by a heading "Steps-1") is skipped.
    const given = new Map(); // address → how many times its base was numbered
    const githubSlug = (text) => {
      const base = slug(text);
      let result = base;
      while (given.has(result)) {
        given.set(base, given.get(base) + 1);
        result = `${base}-${given.get(base)}`;
      }
      given.set(result, 0);
      return result;
    };
    const titleSlug = githubSlug(plainText(first.tokens));
    const parts = new Map(); // GitHub address → page address
    const headings = new Map(); // heading token → page address
    // Every heading in the file's order, also one inside a list or a quote.
    const all = [];
    lexer.walkTokens(tokens, (t) => {
      if (t.type === "heading") all.push(t);
    });
    for (const token of all) {
      if (token === first) continue;
      if (token.depth === 1) problems.push(`${file} has a second # heading: "${token.text}"`);
      if (token.depth > 5) problems.push(`${file}: "${token.text}" is deeper than #####`);
      const part = githubSlug(plainText(token.tokens));
      const id = `${anchor}-${part}`;
      claim(id, `a part of ${file} ("${token.text}")`);
      parts.set(part, id);
      headings.set(token, id);
    }
    parsed.push({ anchor, group, file, tokens, first, titleSlug, parts, headings });
  }
  const byFile = new Map(parsed.map((p) => [p.file, p]));
  for (const { old, now } of oldAnchors) {
    if (!listed.has(`${now}.md`)) problems.push(`the old anchor ${old} points to ${now}, not a section`);
    claim(old, `an old anchor of ${now}`);
  }

  /** A link's target on the page, or null (and a problem). */
  const target = (href, file) => {
    if (/^https:\/\//.test(href)) {
      if (!URL.canParse(href)) problems.push(`${file} links to ${href}, which isn't a valid address`);
      return href;
    }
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
  const contents = []; // one per group: its name and its sections' links
  const html = [];
  const stepTitles = {};
  for (const { anchor, group, file, tokens, first, headings } of parsed) {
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
        const titleAttr = title ? ` title="${escapeAttribute(title)}"` : "";
        return `<a href="${escapeAttribute(to ?? "#")}"${titleAttr}>${this.parser.parseInline(inner)}</a>`;
      },
      // Only PNG pictures (docs/guide/README.md, "Pictures"): the build
      // publishes them, and an SVG opened at its own address could run code.
      image({ href, text, tokens: label }) {
        if (label) {
          lexer.walkTokens(label, (t) => {
            if (t.type === "html") problems.push(`${file} has raw HTML (${t.text.trim().slice(0, 40)}) in a picture's alt text`);
          });
        }
        const alt = label ? rawText(label) : text;
        if (!/^images\/[\w-][\w.-]*\.png$/.test(href)) {
          problems.push(`${file}: the picture ${href} isn't a .png in docs/guide/images/`);
        } else if (!exists(href)) problems.push(`${file}: the picture ${href} doesn't exist`);
        if (!alt.trim()) problems.push(`${file}: the picture ${href} has no alt text`);
        // The pictures are taken at 2×: shown at half their pixels. With the
        // size known, a picture that loads late doesn't move the text.
        const pixels = exists(href) ? size(href) : null;
        const sizeAttrs = pixels ? ` width="${Math.round(pixels.width / 2)}" height="${Math.round(pixels.height / 2)}"` : "";
        return `<img src="${escapeHtml(src(href))}" alt="${escapeAttribute(alt)}"${sizeAttrs} loading="lazy" />`;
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
    const steps = readSteps(tokens, file, problems);
    stepTitles[anchor] = steps?.steps.map((step) => step.title) ?? [];
    let body;
    if (steps) {
      const inline = (part) => marked.Parser.parseInline(part, marked.defaults).trim();
      const items = steps.steps.map(({ title, bold, rest, why }) => {
        const reason = why
          ? `<blockquote class="guide-why"><p><strong>${inline(why.bold.tokens)}</strong></p><p>${inline(why.rest)}</p></blockquote>\n`
          : "";
        return `<li class="guide-step" data-step="${escapeHtml(title)}">\n<p class="guide-step-title">${inline(bold.tokens).replace(/\.$/, "")}</p>\n<p>${inline(rest)}</p>\n${reason}</li>`;
      });
      body =
        `<div class="guide-do">\n${marked.parser(tokens.slice(0, steps.list))}<ol class="guide-steps">\n${items.join("\n")}\n</ol>\n</div>\n` +
        `<div class="guide-full">\n${marked.parser(tokens.slice(steps.list + 1))}</div>\n`;
    } else body = marked.parser(tokens);
    html.push(`<section class="guide-section" id="${anchor}">\n${oldHere.join("")}${body}</section>`);
    if (contents.at(-1)?.group !== group) contents.push({ group, links: [] });
    contents.at(-1).links.push(`<li><a href="#${anchor}"><span>${marked.parseInline(first.text)}</span></a></li>`);
  }

  if (problems.length > 0) throw new Error(`The guide (docs/guide/) can't be built:\n- ${problems.join("\n- ")}`);
  const list = contents.map(
    ({ group, links }) => `<li>\n<p class="guide-group">${escapeHtml(group)}</p>\n<ol>\n${links.join("\n")}\n</ol>\n</li>`,
  );
  return { contents: list.join("\n"), sections: html.join("\n\n"), ids: [...ids.keys()], steps: stepTitles };
}

/** A PNG's size in pixels, from its header; null when it has none. */
function pngSize(file) {
  const png = readFileSync(file);
  if (png.length < 24 || png.toString("latin1", 12, 16) !== "IHDR") return null;
  return { width: png.readUInt32BE(16), height: png.readUInt32BE(20) };
}

/** The guide in `dir` (docs/guide/): README and every section file. */
export function loadGuide(dir, images) {
  const files = {};
  for (const name of readdirSync(dir)) {
    if (name.endsWith(".md") && name !== "README.md") files[name] = readFileSync(join(dir, name), "utf8");
  }
  return renderGuide(readFileSync(join(dir, "README.md"), "utf8"), files, {
    // A plain file: not a folder, and not a link to a file elsewhere.
    exists: (path) => existsSync(join(dir, path)) && lstatSync(join(dir, path)).isFile(),
    size: (path) => pngSize(join(dir, path)),
    ...images,
  });
}
