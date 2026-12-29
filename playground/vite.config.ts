import { defineConfig } from "vite";

// Relative paths, so the build works under any path (GitHub Pages serves it under the repository name).
export default defineConfig({
  base: "./",
  build: { target: "es2022" },
  worker: { format: "es" },
  // The templates of `yomi new` (src/templates.ts) are read from the crate of the CLI.
  server: { fs: { allow: [".."] } },
});
