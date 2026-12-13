import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowDownToLine, Clock, Search, Trash2 } from "lucide-react";
import { Button, Input, Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";
import type { LogLine } from "@/types";

/** Máximo de líneas en memoria: las más antiguas se descartan. */
const MAX_LINES = 5000;
const TAIL = 500;

/** Logs en tiempo real de un contenedor, con filtro y seguimiento automático. */
export function LogsView({ containerId, className }: { containerId: string; className?: string }) {
  const [lines, setLines] = useState<LogLine[]>([]);
  const [state, setState] = useState<"loading" | "live" | "ended" | "error">("loading");
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [showTime, setShowTime] = useState(false);
  const [follow, setFollow] = useState(true);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let stop: (() => Promise<void>) | undefined;
    let cancelled = false;
    setLines([]);
    setState("loading");
    setError(null);
    api.terminal
      .logs(containerId, TAIL, (e) => {
        if (cancelled) return;
        if (e.type === "lines") {
          setState("live");
          setLines((prev) => {
            const next = prev.concat(e.lines);
            return next.length > MAX_LINES ? next.slice(next.length - MAX_LINES) : next;
          });
        } else if (e.type === "end") {
          setState("ended");
        } else {
          setState("error");
          setError(e.message);
        }
      })
      .then((s) => {
        if (cancelled) void s();
        else {
          stop = s;
          // Sin logs previos: no llega ningún lote, pero ya está escuchando.
          setTimeout(() => !cancelled && setState((st) => (st === "loading" ? "live" : st)), 800);
        }
      })
      .catch((e: Error) => {
        setState("error");
        setError(e.message);
      });
    return () => {
      cancelled = true;
      void stop?.();
    };
  }, [containerId]);

  const visible = useMemo(() => {
    const q = filter.trim().toLowerCase();
    return q ? lines.filter((l) => l.text.toLowerCase().includes(q)) : lines;
  }, [lines, filter]);

  // Seguir el final mientras el usuario no se haya desplazado hacia arriba.
  useEffect(() => {
    if (follow && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [visible, follow]);

  const onScroll = () => {
    const el = box.current;
    if (!el) return;
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
    if (atBottom !== follow) setFollow(atBottom);
  };

  return (
    <div className={cn("flex min-h-0 flex-col", className)}>
      <div className="flex items-center gap-2 pb-2">
        <div className="relative flex-1">
          <Search size={13} className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-fg-faint" />
          <Input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="Filtrar líneas"
            className="h-7 pl-7 text-xs"
            aria-label="Filtrar logs"
          />
        </div>
        <Button
          size="sm"
          variant={showTime ? "secondary" : "ghost"}
          icon={<Clock size={12} />}
          aria-pressed={showTime}
          onClick={() => setShowTime((v) => !v)}
        >
          Hora
        </Button>
        <Button
          size="sm"
          variant={follow ? "secondary" : "ghost"}
          icon={<ArrowDownToLine size={12} />}
          aria-pressed={follow}
          onClick={() => setFollow(true)}
        >
          Seguir
        </Button>
        <Button size="sm" variant="ghost" icon={<Trash2 size={12} />} onClick={() => setLines([])}>
          Limpiar
        </Button>
      </div>

      <div
        ref={box}
        onScroll={onScroll}
        className="selectable min-h-0 flex-1 overflow-auto rounded-md border border-line bg-[#0b0b0d] px-3 py-2 font-mono text-[11.5px] leading-[18px]"
      >
        {state === "loading" ? (
          <p className="flex items-center gap-2 text-fg-faint">
            <Spinner size={12} /> Cargando logs…
          </p>
        ) : visible.length === 0 ? (
          <p className="text-fg-faint">
            {filter ? "Ninguna línea coincide con el filtro." : "Este contenedor todavía no ha escrito nada."}
          </p>
        ) : (
          visible.map((l, i) => (
            <div key={i} className={cn("break-all whitespace-pre-wrap", l.stream === "err" ? "text-[#f87171]" : "text-[#d4d4d8]")}>
              {showTime && l.time && <span className="mr-3 text-[#71717a]">{new Date(l.time).toLocaleTimeString()}</span>}
              {l.text || " "}
            </div>
          ))
        )}
      </div>
      <p className="pt-1.5 text-2xs text-fg-faint">
        {state === "live" && "En directo · "}
        {state === "ended" && "El contenedor se detuvo · "}
        {state === "error" && <span className="text-danger">{error} · </span>}
        {lines.length} líneas{lines.length >= MAX_LINES ? ` (se muestran las últimas ${MAX_LINES})` : ""}
      </p>
    </div>
  );
}
