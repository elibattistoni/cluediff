/*
 * Checks what GitHub Pages publishes (site/dist), after `npm run site:build`
 * and `npm run demo:build`: the product page at the root, the user guide
 * under /guide/ and the online demo under /demo/. Run by `npm run pages:build`; the deploy stops if it
 * fails. How it is built: docs/site.md, "The online demo".
 *
 * It reads the pages and styles with patterns, not an HTML parser: the
 * build writes that output, in a known shape. Scripts are read by Vite's
 * parser (page-parts.mjs). A change to the build that the
 * patterns no longer match makes the check fail, not pass.
 */
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { loadGuide } from "./guide/render.mjs";
import { addsInlineStyle, importsOf, tagsOf, withoutComments } from "./page-parts.mjs";

const dist = fileURLToPath(new URL("dist", import.meta.url));
const SITE = "https://cluediff.com";
const problems = [];

/**
 * Each page's policy, directive by directive, exactly. A second copy of
 * the ones in site/vite.config.ts and vite.demo.config.ts on purpose: a
 * change there fails here until it is made here too.
 */
const POLICIES = {
  "index.html": {
    "default-src": ["'none'"],
    "script-src": ["'self'"],
    "style-src": ["'self'"],
    "font-src": ["'self'"],
    "img-src": ["'self'"],
    "worker-src": ["'none'"],
    "base-uri": ["'none'"],
    "form-action": ["'none'"],
  },
  // The user guide (CD-413): the product page's policy.
  "guide/index.html": {
    "default-src": ["'none'"],
    "script-src": ["'self'"],
    "style-src": ["'self'"],
    "font-src": ["'self'"],
    "img-src": ["'self'"],
    "worker-src": ["'none'"],
    "base-uri": ["'none'"],
    "form-action": ["'none'"],
  },
  // The privacy page (CD-430): the same policy, though it runs no script.
  "privacy/index.html": {
    "default-src": ["'none'"],
    "script-src": ["'self'"],
    "style-src": ["'self'"],
    "font-src": ["'self'"],
    "img-src": ["'self'"],
    "worker-src": ["'none'"],
    "base-uri": ["'none'"],
    "form-action": ["'none'"],
  },
  "demo/index.html": {
    "default-src": ["'none'"],
    "script-src": ["'self'"],
    "style-src": ["'self'", "'unsafe-inline'"],
    "font-src": ["'self'"],
    "img-src": ["'self'"],
    "connect-src": ["'self'"],
    "base-uri": ["'none'"],
    "form-action": ["'none'"],
  },
};

/**
 * The page's file without its HTML comments (a tag in a comment does
 * nothing), or `null` (and a problem) if the build left it out.
 */
function page(path) {
  const file = join(dist, path);
  if (existsSync(file)) return withoutComments(readFileSync(file, "utf8"));
  problems.push(`${path} is missing`);
  return null;
}

/**
 * The page has exactly one policy, as the first element of its head (where
 * the build puts it), so it is in force before anything loads; with exactly
 * the expected directives: none missing, none added, none twice (a browser
 * keeps the first of two).
 */
function checkPolicy(path, html) {
  const tags = [...html.matchAll(/<meta\s+http-equiv=["']?Content-Security-Policy["']?\s+content=(["'])(.*?)\1/gi)];
  if (tags.length !== 1) {
    problems.push(`${path} has ${tags.length} Content Security Policies, not 1`);
    return;
  }
  const heads = [...html.matchAll(/<head>\s*/gi)];
  if (heads.length !== 1 || heads[0].index + heads[0][0].length !== tags[0].index) {
    problems.push(`${path}: the policy is not the first element of the page's one <head>`);
  }

  const expected = POLICIES[path];
  const seen = new Set();
  const text = tags[0][2].replaceAll("&#39;", "'").replaceAll("&quot;", '"');
  for (const part of text.split(";")) {
    const [name, ...sources] = part.trim().split(/\s+/);
    if (!name) continue;
    const directive = name.toLowerCase();
    if (seen.has(directive)) problems.push(`${path}: ${directive} appears twice`);
    seen.add(directive);
    if (!(directive in expected)) {
      problems.push(`${path}: unexpected directive ${directive} ${sources.join(" ")}`);
    } else if (sources.join(" ") !== expected[directive].join(" ")) {
      problems.push(`${path}: ${directive} is "${sources.join(" ")}", not "${expected[directive].join(" ")}"`);
    }
  }
  for (const directive of Object.keys(expected)) {
    if (!seen.has(directive)) problems.push(`${path}: ${directive} is missing`);
  }
}

/**
 * A URL a page or a script loads: on the site, under `folder`, and a file in
 * the output. `from` is the URL of the file that refers to it.
 */
function checkUrl(url, from, where, folder) {
  let target;
  try {
    target = new URL(url, from);
  } catch {
    problems.push(`${where} refers to ${url}, not a URL`);
    return;
  }
  if (target.origin !== SITE || !target.pathname.startsWith(folder)) {
    problems.push(`${where} loads ${url}, outside ${folder}`);
    return;
  }
  const file = join(dist, decodeURIComponent(target.pathname));
  if (!existsSync(file) || !statSync(file).isFile()) problems.push(`${where} loads ${url}, which is not in site/dist`);
}

const checkDemoUrl = (url, from, where) => checkUrl(url, from, where, "/demo/");

/** The files a script imports exist, under `folder`. `path` is the script's, in site/dist. */
function checkImports(code, path, folder) {
  for (const url of importsOf(code)) {
    if (url !== null) checkUrl(url, `${SITE}/${path.split("\\").join("/")}`, path, folder);
  }
}

/**
 * The scripts of a page whose policy allows only the site's own files
 * (CD-442): each `<script>` is a module with a `src` under /assets/ and
 * nothing inside, and each preloaded one is there too. Nothing inline: the
 * policy would refuse it, silently for a visitor. `&#…;` isn't decoded, so a
 * tag that loads something can't have one.
 */
function checkPageScripts(path, html) {
  const from = `${SITE}/${path}`;
  for (const { name, attributes, text, end } of tagsOf(html)) {
    const shown = text.slice(0, 60);
    if (name === "script") {
      const src = attributes.get("src");
      const inside = /^([\s\S]*?)<\/script/i.exec(html.slice(end));
      if (!inside) problems.push(`${path} has a <script> tag that isn't closed`);
      else if (!src || inside[1].trim() !== "") problems.push(`${path} has an inline script: ${shown}`);
      else {
        if (attributes.get("type")?.toLowerCase() !== "module") problems.push(`${path}: ${src} is not a module`);
        checkUrl(src, from, path, "/assets/");
      }
    }
    if (/^(script|link)$/.test(name) && ["src", "href", "rel", "as", "type"].some((a) => attributes.get(a)?.includes("&"))) {
      problems.push(`${path} has a character code in ${shown}`);
    }
    const rel = (attributes.get("rel") ?? "").toLowerCase().split(/\s+/);
    const preload = rel.includes("preload") && attributes.get("as")?.toLowerCase() === "script";
    if (name === "link" && (rel.includes("modulepreload") || preload)) {
      checkUrl(attributes.get("href") ?? "", from, path, "/assets/");
    }
    if (name === "style") problems.push(`${path} has a <style> tag: styles go in a CSS file`);
    for (const attribute of attributes.keys()) {
      if (/^(on.+|style)$/.test(attribute)) problems.push(`${path} has an inline ${attribute}: ${shown}`);
    }
  }
}

/** Every file under `dir` (relative to site/dist), in all its folders. */
function filesUnder(dir) {
  const root = join(dist, dir);
  if (!existsSync(root)) return [];
  return readdirSync(root, { recursive: true })
    .map((name) => join(dir, String(name)))
    .filter((path) => statSync(join(dist, path)).isFile());
}

// The product page, the user guide and the privacy page: their policy, and no inline code.
const pages = {};
for (const path of ["index.html", "guide/index.html", "privacy/index.html"]) {
  const html = page(path);
  if (html === null) continue;
  pages[path] = html;
  checkPolicy(path, html);
  checkPageScripts(path, html);
}
// Their scripts: the files they import, and no `style="…"` in the HTML they
// add, which the policy refuses without stopping the script.
const pageScripts = filesUnder("assets").filter((p) => /\.(m?js)$/.test(p));
for (const script of pageScripts) {
  const code = readFileSync(join(dist, script), "utf8");
  checkImports(code, script, "/assets/");
  if (addsInlineStyle(code)) problems.push(`${script} adds HTML with an inline style`);
}

// The guide: every address its files make, the section anchors the app
// links to (src/guide.ts) among them, is on the page once; no address is
// there twice; and every link within the page leads to one of them.
const guide = pages["guide/index.html"];
if (guide !== undefined) {
  const onPage = [...guide.matchAll(/\sid="([^"]*)"/g)].map(([, id]) => id);
  const counts = new Map();
  for (const id of onPage) counts.set(id, (counts.get(id) ?? 0) + 1);
  for (const [id, count] of counts) if (count > 1) problems.push(`guide/index.html has #${id} ${count} times`);

  const expected = loadGuide(fileURLToPath(new URL("../docs/guide/", import.meta.url))).ids;
  const appLinks = readFileSync(new URL("../src/guide.ts", import.meta.url), "utf8");
  const listed = /GUIDE_SECTIONS[^=]*=\s*\[([^\]]*)\]/.exec(appLinks);
  const fromApp = listed ? [...listed[1].matchAll(/"([^"]+)"/g)].map(([, id]) => id) : [];
  if (fromApp.length === 0) problems.push("src/guide.ts: GUIDE_SECTIONS not found");
  for (const id of [...expected, ...fromApp]) {
    if (!counts.has(id)) problems.push(`guide/index.html has no #${id}`);
  }
  for (const [, id] of guide.matchAll(/\shref="#([^"]*)"/g)) {
    if (!counts.has(id)) problems.push(`guide/index.html links to #${id}, which isn't on the page`);
  }
  if (expected.length < 20) problems.push(`guide/index.html has ${expected.length} addresses: the sections are missing`);
}

// The link-preview image the product page names (docs/site.md, "Link preview").
if (!existsSync(join(dist, "og.png"))) problems.push("og.png, the link-preview image, is missing");
const home = join(dist, "index.html");
if (existsSync(home) && !/<meta\s+property="og:image"\s+content="https:\/\/cluediff\.com\/og\.png"/.test(readFileSync(home, "utf8"))) {
  problems.push("index.html doesn't name https://cluediff.com/og.png as its og:image");
}

// The notices of the fonts and packages the site and the demo ship (docs/site.md, "Icons").
const notices = join(dist, "third-party-notices.txt");
if (!existsSync(notices) || !/SIL OPEN FONT LICENSE/i.test(readFileSync(notices, "utf8"))) {
  problems.push("third-party-notices.txt is missing, or lacks the fonts' licence");
}

const demoBase = `${SITE}/demo/`;
const demo = page("demo/index.html");
if (demo !== null) {
  checkPolicy("demo/index.html", demo);
  // Every file the page loads, however its attribute is quoted; a srcset
  // is a list of "URL [size]" candidates, each checked.
  const attributes = demo.matchAll(/\s(src|href|srcset|imagesrcset)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi);
  for (const [, name, ...values] of attributes) {
    const value = values.find((v) => v !== undefined);
    const urls = /srcset$/i.test(name) ? value.split(",").map((c) => c.trim().split(/\s+/)[0]) : [value];
    for (const url of urls.filter(Boolean)) checkDemoUrl(url, demoBase, "demo/index.html");
  }
  if (!/<script\s[^>]*type="module"[^>]*\ssrc=/i.test(demo)) problems.push("demo/index.html loads no script");
}

const demoFiles = filesUnder("demo");
// Fonts and images the demo's styles load.
for (const css of demoFiles.filter((p) => p.endsWith(".css"))) {
  const text = readFileSync(join(dist, css), "utf8");
  const from = `${SITE}/${css.split("\\").join("/")}`;
  for (const [, , url] of text.matchAll(/url\(\s*(["']?)([^"')]*)\1\s*\)/g)) checkDemoUrl(url, from, css);
}

// Every script of the demo, in any folder: the chunks it imports exist,
// and none holds the desktop app's bridge to Rust.
const scripts = demoFiles.filter((p) => /\.(m?js)$/.test(p));
if (scripts.length === 0) problems.push("demo/ has no scripts");
for (const script of scripts) {
  const code = readFileSync(join(dist, script), "utf8");
  checkImports(code, script, "/demo/");
  // Vite's preload list (`m.f=["assets/x.js",…]`), relative to the base.
  for (const [, list] of code.matchAll(/__vite__mapDeps[\s\S]*?m\.f=\[([^\]]*)\]/g)) {
    for (const [, url] of list.matchAll(/["']([^"']+)["']/g)) checkDemoUrl(url, demoBase, script);
  }
  for (const sign of ["__TAURI_INTERNALS__", "ipc.localhost", "pick_repo"]) {
    if (code.includes(sign)) problems.push(`${script} contains ${sign}: the Tauri adapter is in the demo`);
  }
}

if (problems.length > 0) {
  console.error(`site/dist is not ready to publish:\n- ${problems.join("\n- ")}`);
  process.exit(1);
}
console.log(
  `site/dist: the product page, the guide and the privacy page (${pageScripts.length} scripts), and the demo (${scripts.length} scripts) are ready to publish.`,
);
