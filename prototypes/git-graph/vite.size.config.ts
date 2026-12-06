/*
 * Measures what a graph adds to the app's bundle, minified, without React
 * (the app has it already): our own lane layout and graph cell, or one of
 * the two libraries with everything it brings along.
 *
 *   npx vite build prototypes/git-graph --config prototypes/git-graph/vite.size.config.ts
 *   SIZE_ENTRY=commit-graph npx vite build prototypes/git-graph --config prototypes/git-graph/vite.size.config.ts
 *   SIZE_ENTRY=react-git-log npx vite build prototypes/git-graph --config prototypes/git-graph/vite.size.config.ts
 *   gzip -9 -c prototypes/git-graph/dist-size/graph.js | wc -c      (and graph.css, if there is one)
 */
// @ts-expect-error no @types/node in this project (as in the app's vite.config.ts)
import process from "node:process";
import { defineConfig } from "vite";

const entry = process.env.SIZE_ENTRY ? `src/size-${process.env.SIZE_ENTRY}.ts` : "src/size-entry.ts";

export default defineConfig({
  logLevel: "warn",
  build: {
    outDir: "dist-size",
    emptyOutDir: true,
    copyPublicDir: false,
    lib: { entry, formats: ["es"], fileName: "graph", cssFileName: "graph" },
    rollupOptions: { external: ["react", "react-dom", "react/jsx-runtime"] },
    minify: true,
  },
});
