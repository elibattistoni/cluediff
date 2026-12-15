/*
 * The online demo (cluediff.com/demo/): the app built for a plain browser,
 * with the demo backend's fake data. No Rust, no git, no network request.
 * Built after the product page, into its output: `npm run pages:build`.
 * How it is built and deployed: docs/site.md, "The online demo".
 */
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

/**
 * Only the demo's own files. Unlike the desktop app, a static page gets no
 * per-load nonce (src/cspNonce.ts), so styles allow 'unsafe-inline' for the
 * `<style>` tags CodeMirror adds; scripts still come only from the site.
 * Elisa's choice, 8 Dec 2026 (T220). Added at build time only.
 */
export const DEMO_CSP = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self' 'unsafe-inline'",
  "font-src 'self'",
  "img-src 'self'",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
].join("; ");

/**
 * The demo page's own tags: its policy, and, like the product page until
 * R1.0, a request to search engines not to index it (docs/site.md, "Before
 * launch").
 */
const demoPage: Plugin = {
  name: "cluediff-demo-page",
  apply: "build",
  transformIndexHtml: () => [
    { tag: "meta", attrs: { "http-equiv": "Content-Security-Policy", content: DEMO_CSP }, injectTo: "head-prepend" },
    { tag: "meta", attrs: { name: "robots", content: "noindex, nofollow" }, injectTo: "head" },
  ],
};

export default defineConfig({
  plugins: [react(), demoPage],
  // Served under cluediff.com/demo/.
  base: "/demo/",
  // The demo backend, chosen at build time: the Tauri adapter is left out.
  define: {
    "import.meta.env.VITE_BACKEND": JSON.stringify("demo"),
    // The public demo never shows a feature still being built.
    "import.meta.env.VITE_UNFINISHED": "false",
  },
  // Its own dependency cache, like the product page's (see site/vite.config.ts).
  cacheDir: "node_modules/.vite-demo",
  // Only the files the app imports: a root public/ folder (none today) would
  // be copied unchecked, and site.yml's path filters don't watch it.
  publicDir: false,
  build: {
    outDir: "site/dist/demo",
    // Fonts stay files (no data: URLs), which the CSP needs.
    assetsInlineLimit: 0,
  },
});
