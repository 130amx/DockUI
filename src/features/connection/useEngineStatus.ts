import { useEffect } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import type { EngineStatus } from "@/types";

export const ENGINE_STATUS_EVENT = "engine://status";
export const DOCKER_EVENT = "docker://event";

/** Estado actual del Engine (fuente: supervisor del backend). */
export function useEngineStatus() {
  return useQuery({
    queryKey: qk.engineStatus,
    queryFn: api.system.engineStatus,
    // El backend empuja los cambios; no hace falta sondear.
    staleTime: Infinity,
  });
}

/**
 * Puente único entre los eventos del backend y la caché de TanStack Query.
 * Se monta una sola vez en la raíz de la app.
 *  - engine://status  → actualiza el estado y, al reconectar, invalida todo.
 *  - docker://event   → invalida los datos de Docker (agrupado 250 ms).
 */
export function useBackendBridge() {
  const qc = useQueryClient();

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const unlisteners: Array<Promise<() => void>> = [];

    unlisteners.push(
      listen<EngineStatus>(ENGINE_STATUS_EVENT, ({ payload }) => {
        const prev = qc.getQueryData<EngineStatus>(qk.engineStatus);
        qc.setQueryData(qk.engineStatus, payload);
        if (payload.state === "connected" && prev?.state !== "connected") {
          void qc.invalidateQueries({ queryKey: qk.docker });
        }
      }),
    );

    unlisteners.push(
      listen(DOCKER_EVENT, () => {
        clearTimeout(timer);
        timer = setTimeout(() => void qc.invalidateQueries({ queryKey: qk.docker }), 250);
      }),
    );

    return () => {
      clearTimeout(timer);
      unlisteners.forEach((p) => void p.then((un) => un()));
    };
  }, [qc]);
}
