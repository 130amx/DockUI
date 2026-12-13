import { create } from "zustand";
import { toast } from "@/components/ui";
import { api } from "@/lib/ipc";

export interface ImagePull {
  key: number;
  reference: string;
  status: string;
  completed: number | null;
  total: number | null;
  state: "running" | "done" | "error" | "cancelled";
  error?: string;
}

interface PullsState {
  items: ImagePull[];
  start: (reference: string, onDone: () => void) => Promise<void>;
  cancel: (key: number) => void;
  dismiss: (key: number) => void;
}

let nextKey = 0;
const cancels = new Map<number, () => Promise<void>>();

/** Descargas de imágenes en curso; sobreviven al cambiar de sección. */
export const usePulls = create<PullsState>((set, get) => {
  const patch = (key: number, p: Partial<ImagePull>) =>
    set((s) => ({ items: s.items.map((i) => (i.key === key ? { ...i, ...p } : i)) }));

  return {
    items: [],
    async start(reference, onDone) {
      const key = ++nextKey;
      set((s) => ({
        items: [
          ...s.items.filter((i) => i.state === "running"),
          { key, reference, status: "Preparando…", completed: null, total: null, state: "running" },
        ],
      }));
      try {
        const { reference: normalized, cancel } = await api.images.pull(reference, (e) => {
          if (e.type === "progress") {
            patch(key, { status: e.status, completed: e.completed, total: e.total });
          } else if (e.type === "done") {
            cancels.delete(key);
            patch(key, { state: "done" });
            toast.success("Imagen descargada", get().items.find((i) => i.key === key)?.reference);
            onDone();
            // Las completadas desaparecen solas.
            setTimeout(() => get().dismiss(key), 4000);
          } else {
            cancels.delete(key);
            patch(key, { state: "error", error: e.message });
            toast.error("No se pudo descargar la imagen", e.message);
          }
        });
        patch(key, { reference: normalized });
        cancels.set(key, cancel);
      } catch (e) {
        patch(key, { state: "error", error: (e as Error).message });
      }
    },
    cancel(key) {
      void cancels.get(key)?.();
      cancels.delete(key);
      patch(key, { state: "cancelled" });
    },
    dismiss(key) {
      set((s) => ({ items: s.items.filter((i) => i.key !== key) }));
    },
  };
});

export function pullPercent(p: ImagePull): number | null {
  return p.total && p.completed != null ? Math.min(100, (p.completed / p.total) * 100) : null;
}

export function pullStatus(status: string): string {
  if (status.startsWith("Pulling from") || status.startsWith("Pulling fs")) return "Preparando capas…";
  if (status.startsWith("Downloading")) return "Descargando…";
  if (status.startsWith("Download complete") || status.startsWith("Verifying")) return "Verificando…";
  if (status.startsWith("Extracting")) return "Descomprimiendo…";
  if (status.startsWith("Pull complete") || status.startsWith("Digest") || status.startsWith("Status")) return "Terminando…";
  if (status.startsWith("Waiting")) return "En espera…";
  return status;
}
