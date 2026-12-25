/*
 * The product page (cluediff.com): a static page built with Vite from
 * site/index.html, so it can use the app's fonts and icon from one source;
 * and the user guide, site/guide/index.html at cluediff.com/guide/, with
 * its sections from docs/guide/ (CD-413).
 * Run with `npm run site:dev`; how it is built and deployed: docs/site.md.
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";
import { loadGuide } from "./guide/render.mjs";
import { sceneProblems } from "./guide/scenes.ts";

// Only the page's own files: no inline scripts or styles, no third-party
// requests. Scripts may run (CD-442) but not use fetch() or the like: there
// is no connect-src, so default-src's 'none' applies. Workers would follow
// script-src: no page needs one. Added at build time only, because the dev
// server injects its own script.
const csp = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self'",
  "font-src 'self'",
  "img-src 'self'",
  "worker-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
].join("; ");

const contentSecurityPolicy: Plugin = {
  name: "cluediff-site-csp",
  apply: "build",
  transformIndexHtml: () => [
    { tag: "meta", attrs: { "http-equiv": "Content-Security-Policy", content: csp }, injectTo: "head-prepend" },
  ],
};

const guideDir = fileURLToPath(new URL("../docs/guide/", import.meta.url));

/** Puts one piece of HTML where the page's `<!-- guide:name -->` marker is. */
function fill(html: string, name: string, content: string): string {
  const marker = `<!-- guide:${name} -->`;
  if (html.split(marker).length !== 2) throw new Error(`site/guide/index.html must hold ${marker} once`);
  return html.replace(marker, () => content);
}

// The guide's sections, from docs/guide/*.md (site/guide/render.mjs), into
// site/guide/index.html. Before Vite's own HTML step, so the pictures they
// show become files of the build. In dev, a change to the guide reloads
// the page.
const guidePage: Plugin = {
  name: "cluediff-guide",
  transformIndexHtml: {
    order: "pre",
    handler(html, ctx) {
      if (ctx.path !== "/guide/index.html") return html;
      const guide = loadGuide(guideDir, {
        // From site/guide/ in the build; in dev, the file itself (Vite
        // serves files outside site/ under /@fs/, but rewrites only the
        // build's relative paths).
        src: (path: string) => (ctx.server ? `/@fs${guideDir}${path}` : `../../docs/guide/${path}`),
      });
      const problems = sceneProblems(guide.steps);
      if (problems.length > 0) throw new Error(`The guide's steps and scenes differ:\n- ${problems.join("\n- ")}`);
      return fill(fill(html, "contents", guide.contents), "sections", guide.sections);
    },
  },
  configureServer(server) {
    server.watcher.add(guideDir);
    server.watcher.on("all", (_event, file) => {
      if (file.startsWith(guideDir)) server.ws.send({ type: "full-reload" });
    });
  },
};

// The app's licence notices, published with the site: it ships the same
// fonts, and the demo the same npm packages. Copied at build time, so there
// is no second copy to keep up to date.
const licenceNotices: Plugin = {
  name: "cluediff-licence-notices",
  apply: "build",
  generateBundle() {
    this.emitFile({
      type: "asset",
      fileName: "third-party-notices.txt",
      source: readFileSync(new URL("../src-tauri/resources/THIRD-PARTY-NOTICES.txt", import.meta.url)),
    });
  },
};

export default defineConfig({
  // Relative URLs: the page works at the root of cluediff.com and under a
  // sub-path too (site:preview, or elibattistoni.github.io/cluediff/ before).
  base: "./",
  // Its own dependency cache, relative to `site/`. The app's dev server
  // uses node_modules/.vite: sharing it, the server started second
  // overwrote the other's files, and the app loaded as a blank page.
  cacheDir: "../node_modules/.vite-site",
  plugins: [contentSecurityPolicy, guidePage, licenceNotices],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    // Fonts and icons stay files (no data: URLs), which the CSP needs.
    assetsInlineLimit: 0,
    // No preload helper in the pages' scripts: it calls fetch(), which the
    // CSP refuses, and only browsers without modulepreload would use it.
    modulePreload: { polyfill: false },
    rollupOptions: {
      input: {
        main: fileURLToPath(new URL("index.html", import.meta.url)),
        guide: fileURLToPath(new URL("guide/index.html", import.meta.url)),
        privacy: fileURLToPath(new URL("privacy/index.html", import.meta.url)),
      },
    },
  },
  server: { port: 1430, strictPort: true },
  preview: { port: 1431, strictPort: true },
});
