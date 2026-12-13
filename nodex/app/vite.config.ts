import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath, URL } from "node:url";

// App NodeX. Comparte con Dockly la interfaz de NodeX (@nodex) y el kit de
// componentes y estilos (@ → src de Dockly), así las dos se ven y funcionan igual.
const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));

export default defineConfig({
  root: here("."),
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@nodex": here("../ui/src"),
      "@": here("../../src"),
    },
  },
  clearScreen: false,
  server: {
    port: 1430,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    // App de escritorio: los trozos se leen del disco, no de la red. El editor
    // de notas (~730 kB) se carga aparte, solo al abrir una nota.
    chunkSizeWarningLimit: 800,
    target: "es2022",
    outDir: here("dist"),
    emptyOutDir: true,
    sourcemap: false,
  },
});
