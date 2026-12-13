import { useEffect, useState } from "react";
import { api } from "@/lib/ipc";
import { usePageVisible } from "@/hooks/usePageVisible";
import type { ResourceSample } from "@/types";

const HISTORY = 60; // 60 muestras × 2 s = 2 minutos

/**
 * Suscripción a las métricas agregadas. Solo existe mientras el componente está
 * montado, la ventana es visible y el Engine está conectado: fuera de eso el
 * backend no recoge estadísticas.
 */
export function useResourceStats(enabled: boolean) {
  const visible = usePageVisible();
  const [history, setHistory] = useState<ResourceSample[]>([]);
  const [error, setError] = useState<string | null>(null);

  const active = enabled && visible;

  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    let unsubscribe: (() => void) | undefined;

    api.streams
      .resourceStats((sample) => {
        if (cancelled) return;
        setError(null);
        setHistory((h) => {
          const next = h.length >= HISTORY ? h.slice(h.length - HISTORY + 1) : h.slice();
          next.push(sample);
          return next;
        });
      })
      .then((un) => {
        if (cancelled) un();
        else unsubscribe = un;
      })
      .catch((e: Error) => !cancelled && setError(e.message));

    return () => {
      cancelled = true;
      unsubscribe?.();
    };
  }, [active]);

  // Al perder la conexión, el histórico deja de ser válido.
  useEffect(() => {
    if (!enabled) setHistory([]);
  }, [enabled]);

  return { history, latest: history.at(-1), error, paused: enabled && !visible };
}
