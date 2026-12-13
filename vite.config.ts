import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath, URL } from "node:url";

// Configuración recomendada por Tauri: puerto fijo y sin limpiar la consola.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@nodex": fileURLToPath(new URL("./nodex/ui/src", import.meta.url)),
      "@": fileURLToPath(new URL("./src", import.meta.url)),
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/nodex/app/**", "**/nodex/core/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    // App de escritorio: los trozos se leen del disco, no de la red. El editor
    // de notas (~730 kB) se carga aparte, solo al abrir una nota.
    chunkSizeWarningLimit: 800,
    target: "es2022",
    sourcemap: false,
    rolldownOptions: {
      output: {
        // Librerías aparte: cambian poco y no se mezclan con el código de la app.
        codeSplitting: {
          groups: [
            { name: "react", test: /node_modules[\\/](react|react-dom|scheduler|react-router)[\\/]/ },
            // El grafo de NodeX (WebGL) solo se descarga al abrirlo.
            { name: "graph", test: /node_modules[\\/](sigma|graphology[^\\/]*)[\\/]/ },
            // Editor y lector de notas de NodeX: solo al abrir una nota.
            {
              name: "editor",
              test: /node_modules[\\/](@codemirror|@lezer|@marijn|crelt|style-mod|w3c-keyname|react-markdown|remark-[^\\/]+|micromark[^\\/]*|mdast-[^\\/]+|unist-[^\\/]+|hast-[^\\/]+|unified|vfile[^\\/]*|bail|trough|devlop|decode-named-character-reference|character-entities[^\\/]*|property-information|space-separated-tokens|comma-separated-tokens|zwitch|longest-streak|markdown-table|ccount|escape-string-regexp|trim-lines|html-url-attributes|estree-util-is-identifier-name|is-plain-obj|inline-style-parser|style-to-[^\\/]+)[\\/]/,
            },
            { name: "vendor", test: /node_modules[\\/](?!@xterm|sigma|graphology)/ },
          ],
        },
      },
    },
  },
});
