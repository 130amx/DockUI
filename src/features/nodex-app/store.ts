import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import type { NodexApp } from "@/types/generated/NodexApp";

interface NodexAppState {
  /** null mientras se comprueba por primera vez. */
  app: NodexApp | null;
  checking: boolean;
  /** Vuelve a mirar si NodeX está instalado. */
  refresh: () => Promise<NodexApp>;
}

/**
 * ¿Está la app NodeX instalada? El apartado NodeX de Dockly y el guardado de
 * chats solo funcionan si lo está. Se comprueba al arrancar y cada vez que
 * Dockly vuelve a primer plano (por si lo acabas de instalar o desinstalar).
 */
export const useNodexApp = create<NodexAppState>((set, get) => ({
  app: null,
  checking: false,
  refresh: async () => {
    set({ checking: true });
    try {
      const app = await invoke<NodexApp>("nodex_app_status");
      set({ app });
      return app;
    } catch {
      const app = get().app ?? { installed: false, path: null };
      set({ app });
      return app;
    } finally {
      set({ checking: false });
    }
  },
}));

export const nodexInstalled = () => useNodexApp.getState().app?.installed === true;

/** Abre la app NodeX, opcionalmente en una nota. */
export const openInNodex = (note?: string | null) => invoke<void>("nodex_app_open", { note: note ?? null });

let watching = false;
/** Comprueba al arrancar y al volver a la ventana. */
export function watchNodexApp() {
  if (watching) return;
  watching = true;
  void useNodexApp.getState().refresh();
  window.addEventListener("focus", () => void useNodexApp.getState().refresh());
}
