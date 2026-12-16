import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { usePageVisible } from "@/hooks/usePageVisible";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import type { GpuModel } from "@/types";

const HISTORY = 60; // 60 muestras × 2 s = 2 minutos

/**
 * Estado de la gráfica (NVIDIA): se consulta cada `interval` ms mientras la
 * ventana está visible. Sin gráfica, `gpu` es undefined.
 */
export function useGpu(interval = 2000, enabled = true) {
  const visible = usePageVisible();
  const { data: status } = useEngineStatus();
  const connected = status?.state === "connected";
  const q = useQuery({
    queryKey: qk.gpu,
    queryFn: api.system.gpuStatus,
    enabled: connected && enabled,
    refetchInterval: visible && enabled ? interval : false,
    staleTime: 1000,
  });
  const gpu = q.data?.gpus[0];
  return { data: q.data, gpu, loading: q.isPending && connected, error: q.error };
}

/** Historial de uso (%) de la gráfica para la mini gráfica del dashboard. */
export function useGpuHistory(value: number | null | undefined) {
  const [history, setHistory] = useState<number[]>([]);
  const last = useRef<number | null | undefined>(undefined);
  useEffect(() => {
    if (value == null || value === last.current) return;
    last.current = value;
    setHistory((h) => [...h.slice(-(HISTORY - 1)), value]);
  }, [value]);
  return history;
}

/** Fracción (0–1) de un modelo de Ollama que está en la gráfica. */
export function vramShare(m: GpuModel): number {
  return m.size > 0 ? m.sizeVram / m.size : 0;
}

/** Imágenes que casi siempre quieren la gráfica: se marca la opción por defecto. */
export function imageWantsGpu(image: string): boolean {
  const repo = image.toLowerCase().split(/[@:]/)[0] ?? "";
  return /(^|\/)(ollama|vllm|llama[.-]?cpp|text-generation-inference|localai|comfyui|stable-diffusion|automatic1111|invokeai|whisper|pytorch|tensorflow|cuda|tritonserver|jupyter.*gpu)/.test(
    repo,
  ) || repo.startsWith("nvidia/") || repo.startsWith("nvcr.io/");
}
