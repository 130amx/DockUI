import { cn } from "@/lib/cn";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import type { EngineState } from "@/types";

const meta: Record<EngineState, { label: string; tone: string }> = {
  connected: { label: "Engine conectado", tone: "text-success" },
  connecting: { label: "Conectando…", tone: "text-warning" },
  notRunning: { label: "Engine detenido", tone: "text-danger" },
  notInstalled: { label: "Docker no instalado", tone: "text-danger" },
  permissionDenied: { label: "Sin permisos", tone: "text-danger" },
  error: { label: "Error de conexión", tone: "text-danger" },
};

/** Indicador compacto del estado del Engine en la barra lateral. */
export function EngineIndicator({ collapsed }: { collapsed: boolean }) {
  const { data } = useEngineStatus();
  const state = data?.state ?? "connecting";
  const m = meta[state];
  const version = state === "connected" ? data?.info?.version : undefined;

  return (
    <div
      title={collapsed ? m.label : undefined}
      className={cn(
        "mb-1 flex h-8 items-center gap-2.5 rounded-md px-2.5 text-xs",
        collapsed && "justify-center px-0",
      )}
    >
      <span className={cn("relative flex size-4 items-center justify-center", m.tone)}>
        <span
          className={cn(
            "size-2 rounded-full bg-current",
            state === "connecting" && "animate-pulse",
          )}
        />
      </span>
      {!collapsed && (
        <span className="flex min-w-0 flex-1 items-baseline justify-between gap-2">
          <span className="truncate text-fg-muted">{m.label}</span>
          {version && <span className="font-mono text-2xs text-fg-faint">v{version}</span>}
        </span>
      )}
    </div>
  );
}
