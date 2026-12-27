import { defineConfig } from "vite";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));

// Vite builds the local UI (sidebar + Hunter page) and the small hunt-stats
// overlay that sits over the game. The Wiki page is the live
// eleonadventure.com webview, managed by src-tauri.
export default defineConfig({
  clearScreen: false,
  server: { port: 3000, strictPort: true },
  preview: { port: 3000, strictPort: true },
  build: {
    target: "es2021",
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: resolve(here, "index.html"),
        overlay: resolve(here, "overlay.html"),
      },
    },
  },
});
