import { Cpu, MemoryStick, Pause } from "lucide-react";
import { Card, CardHeader, Skeleton } from "@/components/ui";
import { formatBytes, formatPercent } from "@/lib/format";
import type { ResourceSample } from "@/types";
import { Sparkline } from "./Sparkline";

function Metric({
  icon,
  label,
  value,
  detail,
  values,
  max,
  loading,
}: {
  icon: React.ReactNode;
  label: string;
  value: string;
  detail: string;
  values: number[];
  max?: number;
  loading: boolean;
}) {
  return (
    <div className="min-w-0 flex-1">
      <div className="flex items-center gap-2 text-xs font-medium text-fg-muted">
        {icon}
        {label}
      </div>
      <div className="mt-2 flex items-baseline gap-2">
        {loading ? (
          <Skeleton className="h-7 w-20" />
        ) : (
          <>
            <span className="text-2xl font-semibold tracking-tight tabular">{value}</span>
            <span className="truncate text-xs text-fg-faint tabular">{detail}</span>
          </>
        )}
      </div>
      <div className="mt-3 h-14">
        <Sparkline values={values} max={max} />
      </div>
    </div>
  );
}

export function ResourcePanel({
  history,
  latest,
  paused,
  error,
  hostCpus,
}: {
  history: ResourceSample[];
  latest?: ResourceSample;
  paused: boolean;
  error: string | null;
  hostCpus?: number;
}) {
  const loading = !latest;
  const memTotal = latest?.memoryTotal ?? 0;

  return (
    <Card className="flex flex-col">
      <CardHeader
        title="Recursos"
        description={`Consumo agregado de los contenedores en ejecución${hostCpus ? ` · ${hostCpus} CPU` : ""}`}
        action={
          paused ? (
            <span className="flex items-center gap-1.5 text-xs text-fg-faint">
              <Pause size={12} /> En pausa
            </span>
          ) : (
            <span className="flex items-center gap-1.5 text-xs text-fg-faint">
              <span className="size-1.5 animate-pulse rounded-full bg-success" /> En vivo
            </span>
          )
        }
      />
      <div className="flex flex-col gap-6 px-4 pb-4 sm:flex-row">
        <Metric
          icon={<Cpu size={14} strokeWidth={1.75} />}
          label="CPU"
          value={formatPercent(latest?.cpuPercent ?? 0)}
          detail="del host"
          values={history.map((s) => s.cpuPercent)}
          loading={loading}
        />
        <Metric
          icon={<MemoryStick size={14} strokeWidth={1.75} />}
          label="Memoria"
          value={formatBytes(latest?.memoryUsed ?? 0)}
          detail={memTotal ? `de ${formatBytes(memTotal)}` : ""}
          values={history.map((s) => s.memoryUsed)}
          loading={loading}
        />
      </div>

      {error && <p className="px-4 pb-3 text-xs text-danger">{error}</p>}

      <div className="mt-auto border-t border-line px-4 py-3">
        <div className="mb-2 text-2xs font-medium tracking-wide text-fg-faint uppercase">Mayor consumo</div>
        {loading ? (
          <div className="space-y-2">
            <Skeleton className="h-4 w-full" />
            <Skeleton className="h-4 w-3/4" />
          </div>
        ) : latest.running === 0 ? (
          <p className="text-xs text-fg-faint">No hay contenedores en ejecución.</p>
        ) : (
          <ul className="space-y-1.5">
            {latest.containers.slice(0, 5).map((c) => (
              <li key={c.id} className="flex items-center gap-3 text-xs">
                <span className="min-w-0 flex-1 truncate text-fg">{c.name}</span>
                <span className="w-14 text-right font-mono text-fg-muted tabular">{formatPercent(c.cpuPercent)}</span>
                <span className="w-20 text-right font-mono text-fg-muted tabular">{formatBytes(c.memoryUsed)}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </Card>
  );
}
