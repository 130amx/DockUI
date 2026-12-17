import { create } from "zustand";
import { persist } from "zustand/middleware";

export type NodexTheme = "system" | "light" | "dark";

interface NodexUi {
  /** Tema de la app NodeX (dentro de DockUI manda el de DockUI). */
  theme: NodexTheme;
  setTheme: (t: NodexTheme) => void;
  /** Panel del explorador visible. */
  explorerOpen: boolean;
  /** Carpetas desplegadas en el árbol (rutas relativas). */
  expanded: string[];
  /** Elemento que se está renombrando en el árbol (no se persiste). */
  renaming: string | null;
  toggleExplorer: () => void;
  setExpanded: (path: string, open: boolean) => void;
  collapseAll: () => void;
  /** Sustituye rutas tras renombrar o mover (la carpeta y su contenido). */
  relocate: (from: string, to: string | null) => void;
  setRenaming: (path: string | null) => void;
  /** Búsqueda global (Ctrl+K): abierta y texto inicial. No se persiste. */
  search: { open: boolean; query: string };
  openSearch: (query?: string) => void;
  closeSearch: () => void;
  /** Paleta de comandos (Ctrl+P). */
  palette: boolean;
  setPalette: (open: boolean) => void;
}

const under = (p: string, base: string) => p === base || p.startsWith(`${base}/`);

/** Estado de la interfaz de NodeX. Solo preferencias: las notas viven en disco. */
export const useNodexUi = create<NodexUi>()(
  persist(
    (set) => ({
      theme: "system",
      setTheme: (theme) => set({ theme }),
      explorerOpen: true,
      expanded: [],
      renaming: null,
      toggleExplorer: () => set((s) => ({ explorerOpen: !s.explorerOpen })),
      setExpanded: (path, open) =>
        set((s) => ({
          expanded: open ? [...new Set([...s.expanded, path])] : s.expanded.filter((p) => p !== path),
        })),
      collapseAll: () => set({ expanded: [] }),
      relocate: (from, to) =>
        set((s) => ({
          expanded: s.expanded.flatMap((p) => (under(p, from) ? (to ? [to + p.slice(from.length)] : []) : [p])),
        })),
      setRenaming: (renaming) => set({ renaming }),
      search: { open: false, query: "" },
      openSearch: (query = "") => set({ search: { open: true, query } }),
      closeSearch: () => set((s) => ({ search: { ...s.search, open: false } })),
      palette: false,
      setPalette: (palette) => set({ palette }),
    }),
    {
      name: "nodex-ui",
      version: 1,
      partialize: (s) => ({ explorerOpen: s.explorerOpen, expanded: s.expanded, theme: s.theme }),
    },
  ),
);

export { under };
