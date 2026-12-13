import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "./styles/globals.css";
import { setNodexBase, setNodexHost } from "@nodex/base";
import { startAutoSync } from "@nodex/autosync";
import { nodexInstalled, openInNodex, watchNodexApp } from "@/features/nodex-app/store";
import { useUi } from "@/stores/ui";
import { App } from "./app/App";
// El Chat se carga al arrancar para que NodeX pueda importar sus conversaciones.
import "@/features/chat/store";

// El apartado NodeX vive en /nodex dentro de Dockly.
setNodexBase("/nodex");
// Botón «Abrir en NodeX»: lleva la nota (o la app) a NodeX instalado.
setNodexHost({ openInApp: (note) => openInNodex(note) });
// El apartado NodeX solo aparece si la app NodeX está instalada.
watchNodexApp();
// Claude Code y las exportaciones de claude.ai entran solas en NodeX.
startAutoSync(() => useUi.getState().nodex && nodexInstalled());

// Sin menú contextual del navegador: es una app de escritorio.
if (import.meta.env.PROD) {
  document.addEventListener("contextmenu", (e) => e.preventDefault());
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
