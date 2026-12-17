import { create } from "zustand";
import { persist } from "zustand/middleware";

export interface GraphGroup {
  id: string;
  query: string;
  color: string;
}

export interface GraphSettings {
  // Filtros
  showTags: boolean;
  showAttachments: boolean;
  showMissing: boolean;
  showOrphans: boolean;
  /** Separa en zonas propias los chats de claude.ai, Claude Code y DockUI. */
  separateSources: boolean;
  // Grupos (el primero que coincide decide el color)
  groups: GraphGroup[];
  // Visualización
  nodeSize: number;
  linkThickness: number;
  /** Zoom a partir del cual se ven los nombres (más alto = menos nombres). */
  textFade: number;
  // Fuerzas (ForceAtlas2)
  centerForce: number;
  repelForce: number;
  linkForce: number;
  animate: boolean;
  /** Secciones del panel desplegadas. */
  open: Record<string, boolean>;
  panel: boolean;
}

interface GraphStore extends GraphSettings {
  set: (patch: Partial<GraphSettings>) => void;
  addGroup: () => void;
  updateGroup: (id: string, patch: Partial<GraphGroup>) => void;
  removeGroup: (id: string) => void;
  reset: (section: "display" | "forces") => void;
}

export const DEFAULT_GROUPS: GraphGroup[] = [
  { id: "g-index", query: "tipo:índice", color: "#facc15" },
  { id: "g-claude-code", query: 'path:"Chats/Claude/Claude Code"', color: "#e07a52" },
  { id: "g-claude-ai", query: "path:Chats/Claude/claude.ai", color: "#f472b6" },
  { id: "g-dockly", query: "path:Chats/DockUI", color: "#8b7cf6" },
];

const DISPLAY = { nodeSize: 1, linkThickness: 1, textFade: 4 };
// Valores que dejan el grafo amplio y quieto (antes: 0.6, 8 y animando siempre).
const FORCES = { centerForce: 0.3, repelForce: 14, linkForce: 1, animate: false };

const PALETTE = ["#5eead4", "#f472b6", "#60a5fa", "#a3e635", "#fb923c", "#c084fc", "#f87171", "#facc15"];

export const useGraphSettings = create<GraphStore>()(
  persist(
    (set, get) => ({
      showTags: true,
      showAttachments: true,
      showMissing: false,
      showOrphans: true,
      separateSources: true,
      groups: DEFAULT_GROUPS,
      ...DISPLAY,
      ...FORCES,
      open: { filters: true, groups: true, display: false, forces: false },
      panel: true,
      set: (patch) => set(patch),
      addGroup: () =>
        set((s) => ({
          groups: [
            ...s.groups,
            { id: crypto.randomUUID(), query: "", color: PALETTE[s.groups.length % PALETTE.length]! },
          ],
        })),
      updateGroup: (id, patch) => set((s) => ({ groups: s.groups.map((g) => (g.id === id ? { ...g, ...patch } : g)) })),
      removeGroup: (id) => set((s) => ({ groups: s.groups.filter((g) => g.id !== id) })),
      reset: (section) => set(section === "display" ? DISPLAY : { ...FORCES, animate: get().animate }),
    }),
    {
      name: "nodex-graph",
      version: 4,
      migrate: (old, version) => {
        let s = old as GraphSettings;
        // v0 tenía un umbral de nombres demasiado alto: casi no se veían.
        if (version < 1) s = { ...s, textFade: DISPLAY.textFade };
        // v2: claude.ai y Claude Code tienen color propio (antes, uno para los dos).
        if (version < 2) {
          const groups = s.groups.flatMap((g) =>
            g.id === "g-claude" && g.query === "path:Chats/Claude" ? DEFAULT_GROUPS.filter((d) => d.id.startsWith("g-claude")) : [g],
          );
          s = { ...s, groups, separateSources: true };
        }
        // v3: grafo más amplio y quieto. Las fuerzas vuelven a los valores nuevos.
        if (version < 3) s = { ...s, ...FORCES };
        // v4: Dockly pasa a llamarse DockUI (y su carpeta de chats, Chats/DockUI).
        if (version < 4) {
          s = {
            ...s,
            groups: s.groups.map((g) =>
              g.query.includes("Chats/Dockly") ? { ...g, query: g.query.replace("Chats/Dockly", "Chats/DockUI") } : g,
            ),
          };
        }
        return s as GraphStore;
      },
    },
  ),
);
