import { create } from "zustand";
import { toast } from "@/components/ui";
import { api } from "@/lib/ipc";

export interface Download {
  ref: string;
  container: string;
  status: string;
  completed: number | null;
  total: number | null;
  state: "running" | "done" | "error" | "cancelled";
  error?: string;
}

interface DownloadsState {
  items: Record<string, Download>;
  start: (container: string, ref: string, onDone: () => void) => Promise<void>;
  cancel: (ref: string) => void;
  clear: (ref: string) => void;
}

/** Funciones de cancelación por referencia (fuera del estado: no son serializables). */
const cancels = new Map<string, () => Promise<void>>();

/**
 * Descargas en curso. Vive fuera de la página para que el progreso no se pierda
 * al cambiar de sección. No se persiste: al cerrar la app, la descarga se corta
 * (Ollama conserva lo descargado y continúa si se repite).
 */
export const useDownloads = create<DownloadsState>((set, get) => {
  const patch = (ref: string, p: Partial<Download>) =>
    set((s) => (s.items[ref] ? { items: { ...s.items, [ref]: { ...s.items[ref], ...p } } } : s));

  return {
    items: {},
    async start(container, ref, onDone) {
      if (get().items[ref]?.state === "running") return;
      set((s) => ({
        items: {
          ...s.items,
          [ref]: { ref, container, status: "Preparando…", completed: null, total: null, state: "running" },
        },
      }));
      try {
        const cancel = await api.huggingFace.pull(container, ref, (e) => {
          if (e.type === "progress") {
            patch(ref, { status: e.status, completed: e.completed, total: e.total });
          } else if (e.type === "done") {
            cancels.delete(ref);
            patch(ref, { state: "done", status: "Instalado" });
            toast.success("Modelo descargado", `${ref} ya está disponible en el Chat`);
            onDone();
          } else {
            cancels.delete(ref);
            patch(ref, { state: "error", error: e.message });
            toast.error("No se pudo descargar el modelo", e.message);
          }
        });
        cancels.set(ref, cancel);
      } catch (e) {
        patch(ref, { state: "error", error: (e as Error).message });
        toast.error("No se pudo iniciar la descarga", (e as Error).message);
      }
    },
    cancel(ref) {
      void cancels.get(ref)?.();
      cancels.delete(ref);
      patch(ref, { state: "cancelled", status: "Cancelada" });
    },
    clear(ref) {
      set((s) => {
        const items = { ...s.items };
        delete items[ref];
        return { items };
      });
    },
  };
});

export function percentOf(d: Pick<Download, "completed" | "total">): number | null {
  return d.total && d.completed != null ? Math.min(100, (d.completed / d.total) * 100) : null;
}

/** Traduce los estados de Ollama más habituales. */
export function statusLabel(status: string): string {
  if (status.startsWith("pulling manifest")) return "Obteniendo manifiesto…";
  if (status.startsWith("pulling")) return "Descargando…";
  if (status.startsWith("verifying")) return "Verificando…";
  if (status.startsWith("writing")) return "Guardando…";
  if (status === "success") return "Instalado";
  return status;
}
