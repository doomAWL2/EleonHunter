import { defineConfig } from "vite";

// Vite only builds the local UI (sidebar + Hunter page).
// The Wiki page is the live eleonadventure.com webview, managed by src-tauri.
export default defineConfig({
  clearScreen: false,
  server: { port: 3000, strictPort: true },
  preview: { port: 3000, strictPort: true },
  build: { target: "es2021", outDir: "dist", emptyOutDir: true },
});
