import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "react-router";
import { Boxes, Database, Download, Layers, Network, RefreshCw, SquareTerminal } from "lucide-react";
import { Button, IconButton } from "@/components/ui";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { formatBytes } from "@/lib/format";
import { cn } from "@/lib/cn";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import { useUi } from "@/stores/ui";
import type { ContainerCounts } from "@/types";
import { StatCard } from "./StatCard";
import { ResourcePanel } from "./ResourcePanel";
import { EngineCard } from "./EngineCard";
import { RecentContainers } from "./RecentContainers";
import { useResourceStats } from "./useResourceStats";
import { GpuCard } from "@/features/gpu/GpuCard";
import { LocalAiCard } from "@/features/local-ai/LocalAiCard";
import { DockerUpdateBanner } from "@/features/connection/DockerDesktopSetup";

/** Barra segmentada running / paused / stopped. */
function StateBar({ c }: { c: ContainerCounts }) {
  const total = Math.max(c.total, 1);
  const seg = [
    { n: c.running, cls: "bg-success" },
    { n: c.paused, cls: "bg-warning" },
    { n: c.stopped, cls: "bg-neutral/60" },
  ];
  return (
    <div className="flex flex-col gap-2">
      <div className="flex h-1 w-full gap-0.5 overflow-hidden rounded-full bg-surface-hover">
        {seg.map((s, i) =>
          s.n > 0 ? (
            <div key={i} className={cn("h-full transition-[width] duration-240", s.cls)} style={{ width: `${(s.n / total) * 100}%` }} />
          ) : null,
        )}
      </div>
      <div className="flex gap-3 tabular">
        <span><span className="text-success">●</span> {c.running} activos</span>
        {c.paused > 0 && <span><span className="text-warning">●</span> {c.paused} en pausa</span>}
        <span><span className="text-neutral">●</span> {c.stopped} detenidos</span>
      </div>
    </div>
  );
}

export function DashboardPage() {
  const navigate = useNavigate();
  const advanced = useUi((st) => st.advanced);
  const { data: status } = useEngineStatus();
  const connected = status?.state === "connected";

  const summary = useQuery({
    queryKey: qk.dashboard,
    queryFn: api.system.dashboardSummary,
    enabled: connected,
    // Los eventos de Docker invalidan esta consulta; el intervalo es solo de respaldo.
    refetchInterval: 30_000,
  });
  const stats = useResourceStats(connected);
  const s = summary.data;
  const loading = summary.isPending;

  return (
    <div className="mx-auto max-w-6xl px-6 py-6 lg:px-8">
      <header className="mb-6 flex flex-wrap items-end justify-between gap-4 animate-enter">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Dashboard</h1>
          <p className="mt-1 text-sm text-fg-muted">
            {status?.info
              ? `${status.info.hostName} · Docker ${status.info.version} · ${status.info.operatingSystem}`
              : "Resumen de tu entorno Docker"}
          </p>
        </div>
        <div className="flex items-center gap-2">
          {advanced && (
            <>
              <Button size="sm" icon={<Download size={14} />} onClick={() => navigate("/images")}>
                Descargar imagen
              </Button>
              <Button size="sm" icon={<SquareTerminal size={14} />} onClick={() => navigate("/terminal")}>
                Terminal
              </Button>
            </>
          )}
          <IconButton
            label="Actualizar"
            onClick={() => void summary.refetch()}
            disabled={summary.isFetching}
          >
            <RefreshCw size={14} className={cn(summary.isFetching && "animate-spin")} />
          </IconButton>
        </div>
      </header>

      {summary.error && (
        <div className="mb-4 rounded-lg border border-danger/30 bg-danger/10 px-4 py-3 text-sm text-danger">
          No se pudo obtener el resumen: {summary.error.message}
        </div>
      )}

      {/* Modo simple: solo contenedores e imágenes (sin enlace). Modo avanzado: las cuatro, con acceso a su sección. */}
      {connected && <DockerUpdateBanner />}

      <section
        className={cn(
          "grid grid-cols-1 gap-3 sm:grid-cols-2",
          advanced && "xl:grid-cols-4",
        )}
      >
        <StatCard
          to="/containers"
          icon={<Boxes size={14} strokeWidth={1.75} />}
          label="Contenedores"
          loading={loading}
          value={s?.containers.total}
          footer={s && <StateBar c={s.containers} />}
        />
        <StatCard
          to={advanced ? "/images" : undefined}
          icon={<Layers size={14} strokeWidth={1.75} />}
          label="Imágenes"
          loading={loading}
          value={s?.images.total}
          footer={s && `${formatBytes(s.images.size)} en total`}
        />
        {advanced && (
          <>
            <StatCard
              to="/volumes"
              icon={<Database size={14} strokeWidth={1.75} />}
              label="Volúmenes"
              loading={loading}
              value={s?.volumes}
              footer="Almacenamiento persistente"
            />
            <StatCard
              to="/networks"
              icon={<Network size={14} strokeWidth={1.75} />}
              label="Redes"
              loading={loading}
              value={s?.networks}
              footer="Incluye las redes del sistema"
            />
          </>
        )}
      </section>

      <section className="mt-3 grid grid-cols-1 gap-3 lg:grid-cols-[minmax(0,1fr)_320px]">
        <ResourcePanel
          history={stats.history}
          latest={stats.latest}
          paused={stats.paused}
          error={stats.error}
          hostCpus={status?.info?.cpus}
        />
        {status && <EngineCard status={status} />}
      </section>

      {connected && (
        <section className="mt-3">
          <GpuCard />
        </section>
      )}

      {connected && (
        <section className="mt-3">
          <LocalAiCard />
        </section>
      )}

      <section className="mt-3">
        <RecentContainers items={s?.recent} loading={loading} />
      </section>
    </div>
  );
}
