import type { ReactNode } from "react";
import { useLocation } from "react-router";
import { Spinner } from "@/components/ui";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import { DisconnectedScreen } from "@/features/connection/DisconnectedScreen";

/**
 * Solo deja pasar a las secciones cuando el Engine está conectado.
 * Ajustes siempre es accesible (p. ej. para cambiar el tema) y NodeX no
 * depende de Docker: sus notas se usan aunque el Engine esté apagado.
 */
export function ConnectionGate({ children }: { children: ReactNode }) {
  const { pathname } = useLocation();
  const { data, isPending, error } = useEngineStatus();

  if (pathname.startsWith("/settings") || pathname.startsWith("/nodex")) return <>{children}</>;

  if (isPending || (data?.state === "connecting" && !data.message)) {
    return (
      <div className="flex h-full items-center justify-center gap-3 text-sm text-fg-muted">
        <Spinner /> Conectando con Docker Engine…
      </div>
    );
  }

  if (error || !data || data.state !== "connected") {
    return <DisconnectedScreen status={data} ipcError={error?.message} />;
  }

  return <>{children}</>;
}
