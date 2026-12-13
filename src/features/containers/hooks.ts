import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "@/components/ui";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import type { ContainerAction } from "@/types";

export function useContainers() {
  const { data: status } = useEngineStatus();
  return useQuery({
    queryKey: qk.containers,
    queryFn: api.containers.list,
    enabled: status?.state === "connected",
    // Los eventos de Docker invalidan la lista; el intervalo es solo de respaldo.
    refetchInterval: 30_000,
  });
}

export function useContainerDetails(id: string | null) {
  return useQuery({
    queryKey: qk.container(id ?? ""),
    queryFn: () => api.containers.inspect(id!),
    enabled: !!id,
  });
}

const done: Record<ContainerAction, string> = {
  start: "iniciado",
  stop: "detenido",
  restart: "reiniciado",
  pause: "en pausa",
  unpause: "reanudado",
};

const failed: Record<ContainerAction, string> = {
  start: "No se pudo iniciar",
  stop: "No se pudo detener",
  restart: "No se pudo reiniciar",
  pause: "No se pudo pausar",
  unpause: "No se pudo reanudar",
};

/** Acciones sobre contenedores, con estado "en curso" por contenedor y avisos. */
export function useContainerActions() {
  const qc = useQueryClient();
  const [pending, setPending] = useState<Record<string, ContainerAction | "remove">>({});

  const mark = (id: string, a?: ContainerAction | "remove") =>
    setPending((p) => {
      const next = { ...p };
      if (a) next[id] = a;
      else delete next[id];
      return next;
    });

  const run = useMutation({
    mutationFn: ({ id, action }: { id: string; name: string; action: ContainerAction }) =>
      api.containers.action(id, action),
    onMutate: ({ id, action }) => mark(id, action),
    onSuccess: (_, { name, action }) => toast.success(`${name} ${done[action]}`),
    onError: (e, { name, action }) => toast.error(`${failed[action]} ${name}`, e.message),
    onSettled: (_, __, { id }) => {
      mark(id);
      void qc.invalidateQueries({ queryKey: qk.docker });
    },
  });

  const remove = async (id: string, name: string, force: boolean, removeVolumes: boolean) => {
    mark(id, "remove");
    try {
      await api.containers.remove(id, { force, removeVolumes });
      toast.success(`${name} eliminado`);
      void qc.invalidateQueries({ queryKey: qk.docker });
    } finally {
      mark(id);
    }
  };

  return {
    pending,
    action: (id: string, name: string, action: ContainerAction) => run.mutate({ id, name, action }),
    remove,
  };
}
