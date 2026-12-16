import { useState } from "react";
import { Link } from "react-router";
import { useQueryClient } from "@tanstack/react-query";
import { Cpu, MonitorCog, Thermometer, Zap } from "lucide-react";
import { Button, Card, CardHeader, ConfirmDialog, Skeleton, toast } from "@/components/ui";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { Sparkline } from "@/features/dashboard/Sparkline";
import type { GpuContainer, GpuModel } from "@/types";
import { useGpu, useGpuHistory, vramShare } from "./useGpu";

const MB = 1024 * 1024;

function Bar({ value, tone = "accent" }: { value: number; tone?: "accent" | "warning" | "danger" | "success" }) {
  const cls = { accent: "bg-accent", warning: "bg-warning", danger: "bg-danger", success: "bg-success" }[tone];
  return (
    <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface-hover">
      <div className={cn("h-full rounded-full transition-[width] duration-240", cls)} style={{ width: `${Math.min(100, Math.max(0, value * 100))}%` }} />
    </div>
  );
}

/** Un modelo de Ollama cargado: cuánto va en la gráfica y qué significa. */
function ModelRow({ m }: { m: GpuModel }) {
  const share = vramShare(m);
  const pct = Math.round(share * 100);
  const full = pct >= 99;
  return (
    <li className="py-2">
      <div className="flex items-baseline justify-between gap-3">
        <span className="min-w-0 truncate text-xs text-fg" title={m.name}>{m.name}</span>
        <span className={cn("shrink-0 text-2xs font-medium tabular", full ? "text-success" : share >= 0.5 ? "text-warning" : "text-danger")}>
          {pct}% en la gráfica
        </span>
      </div>
      <div className="mt-1.5">
        <Bar value={share} tone={full ? "success" : share >= 0.5 ? "warning" : "danger"} />
      </div>
      <p className="mt-1 text-2xs text-fg-faint">
        {full
          ? `Entero en la gráfica (${formatBytes(m.sizeVram)}): va a máxima velocidad.`
          : `${formatBytes(m.sizeVram)} en la gráfica y ${formatBytes(m.size - m.sizeVram)} en la RAM. No cabe entero, así que va más lento: una versión más pequeña del modelo (Q4, Q3) iría bastante más rápida.`}
      </p>
    </li>
  );
}

/** Contenedor de IA sin gráfica: ofrece activarla con un clic. */
function Suggestion({ c }: { c: GpuContainer }) {
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  return (
    <li className="flex items-center justify-between gap-3 py-2">
      <div className="min-w-0">
        <div className="truncate text-xs text-fg">{c.name}</div>
        <div className="text-2xs text-fg-faint">No usa la gráfica: funciona solo con el procesador.</div>
      </div>
      <Button size="sm" variant="primary" icon={<Zap size={13} />} onClick={() => setOpen(true)}>
        Usar la gráfica
      </Button>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title="Usar la gráfica"
        resource={c.name}
        description="Docker solo da la gráfica a un contenedor al crearlo, así que Dockly lo volverá a crear con la misma configuración, el mismo nombre y los mismos volúmenes: no se pierde nada (por ejemplo, tus modelos). Se reiniciará unos segundos."
        confirmLabel="Activar la gráfica"
        onConfirm={async () => {
          await api.system.enableGpu(c.id);
          toast.success("Gráfica activada", `${c.name} ya usa la gráfica.`);
          void qc.invalidateQueries({ queryKey: qk.docker });
        }}
      />
    </li>
  );
}

/**
 * Tarjeta de la gráfica en el dashboard: memoria, uso, qué contenedores la
 * tienen y cuánto de cada modelo cabe en ella. Sin gráfica NVIDIA, no aparece.
 */
export function GpuCard() {
  const { data, gpu, loading } = useGpu();
  const history = useGpuHistory(gpu?.utilization);

  if (loading) return <Skeleton className="h-40 w-full rounded-lg" />;
  if (!data || !gpu) return null;

  const memShare = gpu.memoryTotalMb ? gpu.memoryUsedMb / gpu.memoryTotalMb : 0;
  const memTone = memShare > 0.9 ? "danger" : memShare > 0.75 ? "warning" : "accent";

  return (
    <Card>
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <MonitorCog size={14} strokeWidth={1.75} className="text-fg-muted" />
            Gráfica
          </span>
        }
        description={`${gpu.name} · driver ${gpu.driver}${data.gpus.length > 1 ? ` · +${data.gpus.length - 1} más` : ""}`}
        action={
          data.dockerReady ? (
            <span className="flex items-center gap-1.5 rounded-full border border-success/25 bg-success/10 px-2 py-0.5 text-2xs font-medium text-success">
              <span className="size-1.5 rounded-full bg-current" />
              Lista para Docker
            </span>
          ) : (
            <span
              className="rounded-full border border-warning/25 bg-warning/10 px-2 py-0.5 text-2xs font-medium text-warning"
              title="Docker no puede pasar la gráfica a los contenedores. En Windows, usa Docker Desktop con WSL 2 y el driver NVIDIA actualizado."
            >
              Docker no la ve
            </span>
          )
        }
      />

      <div className="grid grid-cols-1 gap-6 px-4 pb-4 md:grid-cols-3">
        {/* Memoria de la gráfica */}
        <div className="min-w-0">
          <div className="text-xs font-medium text-fg-muted">Memoria de la gráfica (VRAM)</div>
          <div className="mt-2 flex items-baseline gap-2">
            <span className="text-2xl font-semibold tracking-tight tabular">{formatBytes(gpu.memoryUsedMb * MB)}</span>
            <span className="text-xs text-fg-faint tabular">de {formatBytes(gpu.memoryTotalMb * MB)}</span>
          </div>
          <div className="mt-3">
            <Bar value={memShare} tone={memTone} />
          </div>
          <p className="mt-2 text-2xs text-fg-faint">
            Libre: {formatBytes(Math.max(0, gpu.memoryTotalMb - gpu.memoryUsedMb) * MB)}. Un modelo va rápido si cabe entero aquí.
          </p>
        </div>

        {/* Uso */}
        <div className="min-w-0">
          <div className="flex items-center justify-between text-xs font-medium text-fg-muted">
            <span className="flex items-center gap-1.5"><Cpu size={13} strokeWidth={1.75} /> Uso</span>
            <span className="flex items-center gap-3 text-2xs font-normal text-fg-faint tabular">
              {gpu.temperature != null && <span className="flex items-center gap-1"><Thermometer size={12} />{gpu.temperature} °C</span>}
              {gpu.powerWatts != null && <span className="flex items-center gap-1"><Zap size={12} />{Math.round(gpu.powerWatts)} W</span>}
            </span>
          </div>
          <div className="mt-2 text-2xl font-semibold tracking-tight tabular">
            {gpu.utilization != null ? `${gpu.utilization}%` : "—"}
          </div>
          <div className="mt-3 h-12">
            <Sparkline values={history} max={100} height={48} />
          </div>
        </div>

        {/* Quién la usa */}
        <div className="min-w-0">
          <div className="text-xs font-medium text-fg-muted">Contenedores con la gráfica</div>
          {data.containers.length === 0 ? (
            <p className="mt-2 text-2xs text-fg-faint">
              Ninguno todavía. Al crear un contenedor, activa <span className="text-fg-muted">«Usar la gráfica»</span>.
            </p>
          ) : (
            <ul className="mt-2 flex flex-wrap gap-1.5">
              {data.containers.map((c) => (
                <li key={c.id}>
                  <Link
                    to="/containers"
                    className="flex items-center gap-1.5 rounded-md border border-line px-2 py-1 text-2xs text-fg-muted transition-colors hover:text-fg"
                  >
                    <span className={cn("size-1.5 rounded-full", c.running ? "bg-success" : "bg-neutral/60")} />
                    {c.name}
                  </Link>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      {(data.models.length > 0 || (data.dockerReady && data.suggested.length > 0)) && (
        <div className="grid grid-cols-1 gap-x-6 border-t border-line px-4 py-2 md:grid-cols-2">
          {data.models.length > 0 && (
            <div>
              <div className="pt-1 text-2xs font-medium tracking-wide text-fg-faint uppercase">Modelos cargados</div>
              <ul className="divide-y divide-line">
                {data.models.map((m) => <ModelRow key={m.name} m={m} />)}
              </ul>
            </div>
          )}
          {data.dockerReady && data.suggested.length > 0 && (
            <div>
              <div className="pt-1 text-2xs font-medium tracking-wide text-fg-faint uppercase">Pueden ir más rápido</div>
              <ul className="divide-y divide-line">
                {data.suggested.map((c) => <Suggestion key={c.id} c={c} />)}
              </ul>
            </div>
          )}
        </div>
      )}
    </Card>
  );
}
