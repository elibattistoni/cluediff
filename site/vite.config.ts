/*
 * The product page (cluediff.com): a static page built with Vite from
 * site/index.html, so it can use the app's fonts and icon from one source;
 * and site/guide/index.html, the placeholder at cluediff.com/guide/ until the
 * guide page (CD-413) replaces it.
 * Run with `npm run site:dev`; how it is built and deployed: docs/site.md.
 */
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";

// Only the page's own files: no scripts, no third-party requests. Added at
// build time only, because the dev server injects its own script.
const csp = [
  "default-src 'none'",
  "style-src 'self'",
  "font-src 'self'",
  "img-src 'self'",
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

export default defineConfig({
  // Relative URLs: the page works at the root of cluediff.com and under a
  // sub-path too (site:preview, or elibattistoni.github.io/cluediff/ before).
  base: "./",
  // Its own dependency cache, relative to `site/`. The app's dev server
  // uses node_modules/.vite: sharing it, the server started second
  // overwrote the other's files, and the app loaded as a blank page.
  cacheDir: "../node_modules/.vite-site",
  plugins: [contentSecurityPolicy],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    // Fonts and icons stay files (no data: URLs), which the CSP needs.
    assetsInlineLimit: 0,
    rollupOptions: {
      input: {
        main: fileURLToPath(new URL("index.html", import.meta.url)),
        guide: fileURLToPath(new URL("guide/index.html", import.meta.url)),
      },
    },
  },
  server: { port: 1430, strictPort: true },
  preview: { port: 1431, strictPort: true },
});
