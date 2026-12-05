/*
 * The product page (cluediff.com): a static page built with Vite from
 * site/index.html, so it can use the app's fonts and icon from one source.
 * Run with `npm run site:dev`; how it is built and deployed: docs/site.md.
 */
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
  // Relative URLs: the page works under elibattistoni.github.io/cluediff/
  // now and at the root of cluediff.com later.
  base: "./",
  plugins: [contentSecurityPolicy],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    // Fonts and icons stay files (no data: URLs), which the CSP needs.
    assetsInlineLimit: 0,
  },
  server: { port: 1430, strictPort: true },
  preview: { port: 1431, strictPort: true },
});
