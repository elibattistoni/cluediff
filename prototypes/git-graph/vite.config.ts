/*
 * The git graph prototype (T200): a page of its own, apart from the app.
 * It imports the app's list, styles and helpers from ../../src, so what it
 * measures is the real History list plus a graph column.
 *
 *   npx vite prototypes/git-graph            (development, port 1422)
 *   npx vite build prototypes/git-graph      (then `npx vite preview prototypes/git-graph`, port 1423)
 */
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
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
