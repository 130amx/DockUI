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
  { id: "g-claude", query: "path:Chats/Claude", color: "#e07a52" },
  { id: "g-dockly", query: "path:Chats/Dockly", color: "#8b7cf6" },
];

const DISPLAY = { nodeSize: 1, linkThickness: 1, textFade: 4 };
const FORCES = { centerForce: 0.6, repelForce: 8, linkForce: 1, animate: true };

const PALETTE = ["#5eead4", "#f472b6", "#60a5fa", "#a3e635", "#fb923c", "#c084fc", "#f87171", "#facc15"];

export const useGraphSettings = create<GraphStore>()(
  persist(
    (set, get) => ({
      showTags: true,
      showAttachments: true,
      showMissing: false,
      showOrphans: true,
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
      version: 1,
      // v0 tenía un umbral de nombres demasiado alto: casi no se veían.
      migrate: (old, version) => (version < 1 ? { ...(old as GraphSettings), textFade: DISPLAY.textFade } : old) as GraphStore,
    },
  ),
);
