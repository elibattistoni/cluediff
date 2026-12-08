/*
 * Checks what GitHub Pages publishes (site/dist), after `npm run site:build`
 * and `npm run demo:build`: the product page at the root and the online
 * demo under /demo/. Run by `npm run pages:build`; the deploy stops if it
 * fails. How it is built: docs/site.md, "The online demo".
 *
 * It reads Vite's output with patterns, not an HTML parser: the build
 * writes that output, in a known shape. A change to the build that the
 * patterns no longer match makes the check fail, not pass.
 */
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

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
    "style-src": ["'self'"],
    "font-src": ["'self'"],
    "img-src": ["'self'"],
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

/** The page's file, or `null` (and a problem) if the build left it out. */
function page(path) {
  const file = join(dist, path);
  if (existsSync(file)) return readFileSync(file, "utf8");
  problems.push(`${path} is missing`);
  return null;
}

/**
 * The page has exactly one policy, in its head before anything it loads,
 * with exactly the expected directives: none missing, none added, none
 * twice (a browser keeps the first of two).
 */
function checkPolicy(path, html) {
  const tags = [...html.matchAll(/<meta\s+http-equiv=["']?Content-Security-Policy["']?\s+content=(["'])(.*?)\1/gi)];
  if (tags.length !== 1) {
    problems.push(`${path} has ${tags.length} Content Security Policies, not 1`);
    return;
  }
  const at = tags[0].index;
  const head = html.search(/<head[\s>]/i);
  const headEnd = html.search(/<\/head>/i);
  const firstLoad = html.search(/<(script|link|style|img|iframe|object|embed)[\s>]/i);
  if (head < 0 || at < head || at > headEnd) problems.push(`${path}: the policy is not in the head`);
  if (firstLoad >= 0 && firstLoad < at) problems.push(`${path}: the policy comes after something the page loads`);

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
 * A URL the demo loads: on the site, under /demo/, and a file in the
 * output. `from` is the URL of the file that refers to it.
 */
function checkDemoUrl(url, from, where) {
  let target;
  try {
    target = new URL(url, from);
  } catch {
    problems.push(`${where} refers to ${url}, not a URL`);
    return;
  }
  if (target.origin !== SITE || !target.pathname.startsWith("/demo/")) {
    problems.push(`${where} loads ${url}, outside /demo/`);
    return;
  }
  const file = join(dist, decodeURIComponent(target.pathname));
  if (!existsSync(file) || !statSync(file).isFile()) problems.push(`${where} loads ${url}, which is not in site/dist`);
}

/** Every file under `dir` (relative to site/dist), in all its folders. */
function filesUnder(dir) {
  const root = join(dist, dir);
  if (!existsSync(root)) return [];
  return readdirSync(root, { recursive: true })
    .map((name) => join(dir, String(name)))
    .filter((path) => statSync(join(dist, path)).isFile());
}

// The product page: its policy, and no scripts at all.
const site = page("index.html");
if (site !== null) {
  checkPolicy("index.html", site);
  if (/<script[\s>]/i.test(site)) problems.push("index.html has a <script> tag: the page has no scripts");
}

const demoBase = `${SITE}/demo/`;
const demo = page("demo/index.html");
if (demo !== null) {
  checkPolicy("demo/index.html", demo);
  // Every file the page loads, however its attribute is quoted.
  const urls = [...demo.matchAll(/\s(?:src|href|srcset)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi)];
  for (const match of urls) checkDemoUrl(match[1] ?? match[2] ?? match[3], demoBase, "demo/index.html");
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
  const from = `${SITE}/${script.split("\\").join("/")}`;
  // Static and dynamic imports ("./x.js"), and Vite's preload list ("assets/x.js", from the base).
  for (const [, url] of code.matchAll(/["'](\.\.?\/[^"']+\.m?js)["']/g)) checkDemoUrl(url, from, script);
  for (const [, url] of code.matchAll(/["'](assets\/[^"']+\.m?js)["']/g)) checkDemoUrl(url, demoBase, script);
  for (const sign of ["__TAURI_INTERNALS__", "ipc.localhost", "pick_repo"]) {
    if (code.includes(sign)) problems.push(`${script} contains ${sign}: the Tauri adapter is in the demo`);
  }
}

if (problems.length > 0) {
  console.error(`site/dist is not ready to publish:\n- ${problems.join("\n- ")}`);
  process.exit(1);
}
console.log(`site/dist: the product page and the demo (${scripts.length} scripts) are ready to publish.`);
