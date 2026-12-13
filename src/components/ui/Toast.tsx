import { create } from "zustand";
import { CircleAlert, CircleCheck, X } from "lucide-react";
import { cn } from "@/lib/cn";

type Tone = "success" | "error";

interface Toast {
  id: number;
  tone: Tone;
  title: string;
  detail?: string;
}

interface ToastState {
  toasts: Toast[];
  push: (t: Omit<Toast, "id">) => void;
  dismiss: (id: number) => void;
}

let next = 0;

const useToasts = create<ToastState>((set, get) => ({
  toasts: [],
  push: (t) => {
    const id = ++next;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { ...t, id }] }));
    setTimeout(() => get().dismiss(id), t.tone === "error" ? 7000 : 3500);
  },
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}));

/** Avisos breves: `toast.success("Contenedor iniciado")`. */
export const toast = {
  success: (title: string, detail?: string) => useToasts.getState().push({ tone: "success", title, detail }),
  error: (title: string, detail?: string) => useToasts.getState().push({ tone: "error", title, detail }),
};

export function Toaster() {
  const toasts = useToasts((s) => s.toasts);
  const dismiss = useToasts((s) => s.dismiss);
  return (
    <div className="pointer-events-none fixed right-4 bottom-4 z-[60] flex w-80 flex-col gap-2" aria-live="polite">
      {toasts.map((t) => (
        <div
          key={t.id}
          className="pointer-events-auto flex animate-enter items-start gap-3 rounded-lg border border-line-strong bg-surface px-3.5 py-3 shadow-pop"
        >
          {t.tone === "success" ? (
            <CircleCheck size={16} className="mt-px shrink-0 text-success" />
          ) : (
            <CircleAlert size={16} className="mt-px shrink-0 text-danger" />
          )}
          <div className="min-w-0 flex-1">
            <p className="text-sm text-fg">{t.title}</p>
            {t.detail && <p className={cn("selectable mt-0.5 text-xs break-words text-fg-muted")}>{t.detail}</p>}
          </div>
          <button onClick={() => dismiss(t.id)} className="text-fg-faint transition-colors hover:text-fg" aria-label="Cerrar">
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}
