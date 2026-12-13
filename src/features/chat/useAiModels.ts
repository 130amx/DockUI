import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { useEngineStatus } from "@/features/connection/useEngineStatus";

/**
 * Modelos de IA detectados en Docker. Se vuelve a consultar cuando cambia algún
 * contenedor (evento de Docker) o al pulsar "Actualizar".
 */
export function useAiModels() {
  const { data: status } = useEngineStatus();
  return useQuery({
    queryKey: qk.aiModels,
    queryFn: api.ai.discover,
    enabled: status?.state === "connected",
    staleTime: 30_000,
  });
}
