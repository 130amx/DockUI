import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "@/styles/globals.css";
import { setNodexBase } from "@nodex/base";
import { App } from "./App";

// En la app NodeX, NodeX ocupa toda la ventana.
setNodexBase("");

// Sin menú contextual del navegador: es una app de escritorio.
if (import.meta.env.PROD) {
  document.addEventListener("contextmenu", (e) => e.preventDefault());
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
