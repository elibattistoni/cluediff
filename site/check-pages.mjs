/*
 * Checks what GitHub Pages publishes (site/dist), after `npm run site:build`
 * and `npm run demo:build`: the product page at the root and the online
 * demo under /demo/. Run by `npm run pages:build`; the deploy stops if it
 * fails. How it is built: docs/site.md, "The online demo".
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const dist = fileURLToPath(new URL("dist", import.meta.url));
const problems = [];

/** The page's file, or `null` (and a problem) if the build left it out. */
function page(path) {
  const file = join(dist, path);
  if (existsSync(file)) return readFileSync(file, "utf8");
  problems.push(`${path} is missing`);
  return null;
}

/** The value of the page's Content Security Policy, or `null`. */
function policy(html) {
  const tag = html.match(/<meta http-equiv="Content-Security-Policy" content="([^"]*)"/);
  return tag ? tag[1].replaceAll("&#39;", "'") : null;
}

// The product page: no scripts at all.
const site = page("index.html");
if (site !== null) {
  const csp = policy(site);
  if (csp === null) problems.push("index.html has no Content Security Policy");
  else if (/script-src/.test(csp)) problems.push(`index.html allows scripts: ${csp}`);
}

const demo = page("demo/index.html");
if (demo !== null) {
  // Its policy: scripts only from the site, nothing that runs text as code.
  const csp = policy(demo);
  if (csp === null) problems.push("demo/index.html has no Content Security Policy");
  else {
    if (!csp.split(";").some((d) => d.trim() === "script-src 'self'")) {
      problems.push(`demo/index.html must allow scripts only from 'self': ${csp}`);
    }
    if (/unsafe-eval|https?:|\*/.test(csp)) problems.push(`demo/index.html allows too much: ${csp}`);
  }
  // Every file it loads is under /demo/, on the site itself.
  for (const [, url] of demo.matchAll(/\s(?:src|href)="([^"]*)"/g)) {
    if (!url.startsWith("/demo/")) problems.push(`demo/index.html loads ${url}, outside /demo/`);
  }
}

// No code of the desktop app's bridge to Rust: the demo backend only.
const assets = join(dist, "demo", "assets");
if (existsSync(assets)) {
  for (const name of readdirSync(assets).filter((n) => n.endsWith(".js"))) {
    const code = readFileSync(join(assets, name), "utf8");
    for (const sign of ["__TAURI_INTERNALS__", "ipc.localhost", "pick_repo"]) {
      if (code.includes(sign)) problems.push(`demo/assets/${name} contains ${sign}: the Tauri adapter is in the demo`);
    }
  }
}

if (problems.length > 0) {
  console.error(`site/dist is not ready to publish:\n- ${problems.join("\n- ")}`);
  process.exit(1);
}
console.log("site/dist: the product page and the demo are ready to publish.");
