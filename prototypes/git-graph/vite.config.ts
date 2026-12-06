/*
 * The git graph prototype (T200): a page of its own, apart from the app.
 * It imports the app's list, styles and helpers from ../../src, so what it
 * measures is the real History list plus a graph column.
 *
 *   npx vite prototypes/git-graph            (development, port 1422)
 *   npx vite build prototypes/git-graph      (then `npx vite preview prototypes/git-graph`, port 1423)
 */
// @ts-expect-error no @types/node in this project (as in the app's vite.config.ts)
import process from "node:process";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";

// `PROTO_CSP=1 npx vite build prototypes/git-graph` adds the app's content
// security policy (src-tauri/tauri.conf.json: `default-src 'self'`), to see
// what a library's own <style> tags do under it.
const csp: Plugin = {
  name: "proto-csp",
  apply: "build",
  transformIndexHtml: () =>
    process.env.PROTO_CSP
      ? [
          {
            tag: "meta",
            attrs: { "http-equiv": "Content-Security-Policy", content: "default-src 'self'; connect-src 'self'" },
            injectTo: "head-prepend",
          },
        ]
      : [],
};

export default defineConfig({
  plugins: [react(), csp],
  // One React for the page: the app's source (../../src) and the libraries
  // here (node_modules, package.json) would each find their own copy.
  resolve: { dedupe: ["react", "react-dom"] },
  // Its own dependency cache, as the product page has (site/vite.config.ts):
  // sharing node_modules/.vite with the app's dev server breaks both.
  cacheDir: "../../node_modules/.vite-proto-git-graph",
  server: {
    port: 1422,
    strictPort: true,
    // The app's source, two folders up.
    fs: { allow: ["../.."] },
  },
  preview: { port: 1423, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true },
});
