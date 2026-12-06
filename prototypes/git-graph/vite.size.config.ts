/*
 * Measures what the graph adds to the app's bundle: the lane layout and
 * the graph cell alone, minified, without React (the app has it already).
 *
 *   npx vite build prototypes/git-graph --config prototypes/git-graph/vite.size.config.ts
 *   gzip -9 -c prototypes/git-graph/dist-size/graph.js | wc -c
 */
import { defineConfig } from "vite";

export default defineConfig({
  logLevel: "warn",
  build: {
    outDir: "dist-size",
    emptyOutDir: true,
    copyPublicDir: false,
    lib: { entry: "src/size-entry.ts", formats: ["es"], fileName: "graph" },
    rollupOptions: { external: ["react", "react-dom", "react/jsx-runtime"] },
    minify: true,
  },
});
