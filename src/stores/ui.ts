import { create } from "zustand";
import { persist } from "zustand/middleware";

export type ThemePreference = "dark" | "light" | "system";

interface UiState {
  theme: ThemePreference;
  sidebarCollapsed: boolean;
  /** Muestra Imágenes, Volúmenes, Redes y Terminal. Desactivado por defecto: interfaz simple. */
  advanced: boolean;
  /** Extensión Hugging Face (descargar modelos GGUF a Ollama). */
  huggingFace: boolean;
  /** Extensión NodeX (notas y conocimiento). */
  nodex: boolean;
  /** Guardar las conversaciones del Chat en NodeX (Chats/DockUI). */
  saveChatsToNodex: boolean;
  /** El Chat consulta NodeX antes de responder (le pasa al modelo las notas relacionadas). */
  chatReadsNodex: boolean;
  setChatReadsNodex: (v: boolean) => void;
  setTheme: (t: ThemePreference) => void;
  setAdvanced: (v: boolean) => void;
  setHuggingFace: (v: boolean) => void;
  setNodex: (v: boolean) => void;
  setSaveChatsToNodex: (v: boolean) => void;
  toggleSidebar: () => void;
}

/** Preferencias de interfaz. No contiene datos sensibles: se guarda en localStorage. */
export const useUi = create<UiState>()(
  persist(
    (set) => ({
      theme: "dark",
      sidebarCollapsed: false,
      advanced: false,
      huggingFace: false,
      nodex: false,
      saveChatsToNodex: true,
      chatReadsNodex: true,
      setChatReadsNodex: (chatReadsNodex) => set({ chatReadsNodex }),
      setTheme: (theme) => set({ theme }),
      setAdvanced: (advanced) => set({ advanced }),
      setHuggingFace: (huggingFace) => set({ huggingFace }),
      setNodex: (nodex) => set({ nodex }),
      setSaveChatsToNodex: (saveChatsToNodex) => set({ saveChatsToNodex }),
      toggleSidebar: () => set((s) => ({ sidebarCollapsed: !s.sidebarCollapsed })),
    }),
    { name: "dockly-ui", version: 1 },
  ),
);

export function resolveTheme(pref: ThemePreference): "dark" | "light" {
  if (pref !== "system") return pref;
  return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}
