import { lazy, Suspense, useState, type ReactNode } from "react";
import {
  Check,
  Copy,
  Pause,
  Play,
  RotateCw,
  Square,
  Trash2,
  X,
} from "lucide-react";
import {
  Button,
  EmptyState,
  IconButton,
  Sheet,
  Skeleton,
  Spinner,
  StatusDot,
  stateLabel,
} from "@/components/ui";
import { cn } from "@/lib/cn";
import { shortId } from "@/lib/format";
import type { ContainerDetails, ContainerItem } from "@/types";
import { useContainerDetails, type useContainerActions } from "./hooks";

// Logs y shell (xterm.js) se cargan solo al abrir su pestaña.
const LogsView = lazy(() =>
  import("@/features/terminal/LogsView").then((m) => ({ default: m.LogsView })),
);
const ShellTerminal = lazy(() =>
  import("@/features/terminal/ShellTerminal").then((m) => ({
    default: m.ShellTerminal,
  })),
);

type Tab = "summary" | "logs" | "shell" | "env" | "network" | "inspect";

const TABS: { id: Tab; label: string }[] = [
  { id: "summary", label: "Resumen" },
  { id: "logs", label: "Logs" },
  { id: "shell", label: "Shell" },
  { id: "env", label: "Entorno" },
  { id: "network", label: "Red y almacenamiento" },
  { id: "inspect", label: "Inspeccionar" },
];

const RESTART_LABEL: Record<string, string> = {
  no: "Nunca",
  always: "Siempre",
  "unless-stopped": "Salvo si lo detengo yo",
  "on-failure": "Solo si falla",
};

function formatDate(iso?: string | null) {
  if (!iso) return "—";
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
}

export function ContainerDetailsSheet({
  id,
  onOpenChange,
  actions,
  onRemove,
}: {
  id: string | null;
  onOpenChange: (o: boolean) => void;
  actions: ReturnType<typeof useContainerActions>;
  onRemove: (c: ContainerItem) => void;
}) {
  const { data, isLoading, error } = useContainerDetails(id);
  const [tab, setTab] = useState<Tab>("summary");
  const pending = id ? actions.pending[id] : undefined;

  return (
    <Sheet
      open={!!id}
      onOpenChange={onOpenChange}
      title={data?.name ?? "Contenedor"}
      className={tab === "logs" || tab === "shell" ? "max-w-4xl" : undefined}
    >
      <header className="flex items-start gap-3 border-b border-line px-5 pt-4 pb-3">
        <div className="min-w-0 flex-1">
          {data ? (
            <>
              <div className="flex items-center gap-2.5">
                <StatusDot state={data.state} />
                <h2 className="truncate text-base font-semibold tracking-tight text-fg">
                  {data.name}
                </h2>
              </div>
              <p className="mt-0.5 truncate font-mono text-xs text-fg-faint">
                {shortId(data.id)} · {data.image}
              </p>
            </>
          ) : (
            <Skeleton className="h-10 w-60" />
          )}
        </div>
        <IconButton label="Cerrar" onClick={() => onOpenChange(false)}>
          <X size={15} />
        </IconButton>
      </header>

      {data && (
        <div className="flex flex-wrap items-center gap-2 border-b border-line px-5 py-2.5">
          <ActionBar data={data} pending={pending} actions={actions} />
          <div className="flex-1" />
          <Button
            size="sm"
            variant="danger"
            icon={<Trash2 size={13} />}
            disabled={!!pending}
            onClick={() =>
              onRemove({
                id: data.id,
                name: data.name,
                image: data.image,
                state: data.state,
                status: "",
                created: 0,
                ports: [],
                composeProject: null,
              })
            }
          >
            Eliminar
          </Button>
        </div>
      )}

      <nav className="flex gap-1 border-b border-line px-4" role="tablist">
        {TABS.map((t) => (
          <button
            key={t.id}
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => setTab(t.id)}
            className={cn(
              "-mb-px border-b-2 px-2.5 py-2 text-xs transition-colors",
              tab === t.id
                ? "border-accent text-fg"
                : "border-transparent text-fg-muted hover:text-fg",
            )}
          >
            {t.label}
          </button>
        ))}
      </nav>

      <div
        className={cn(
          "min-h-0 flex-1 px-5 py-4",
          tab === "logs" || tab === "shell"
            ? "flex flex-col overflow-hidden"
            : "overflow-y-auto",
        )}
      >
        {isLoading ? (
          <div className="space-y-3">
            {[0, 1, 2, 3].map((i) => (
              <Skeleton key={i} className="h-5 w-full" />
            ))}
          </div>
        ) : error ? (
          <EmptyState
            title="No se pudo inspeccionar"
            description={(error as Error).message}
          />
        ) : data ? (
          <>
            {tab === "summary" && <Summary d={data} />}
            <Suspense fallback={<Spinner size={14} />}>
              {tab === "logs" && (
                <LogsView
                  key={data.id}
                  containerId={data.id}
                  className="h-full"
                />
              )}
              {tab === "shell" &&
                (data.state === "running" ? (
                  <ShellTerminal
                    key={data.id}
                    containerId={data.id}
                    className="h-full"
                  />
                ) : (
                  <EmptyState
                    title="El contenedor no está en ejecución"
                    description="Inícialo para abrir una shell dentro de él."
                  />
                ))}
            </Suspense>
            {tab === "env" && <Env d={data} />}
            {tab === "network" && <Network d={data} />}
            {tab === "inspect" && <Raw raw={data.raw} />}
          </>
        ) : null}
      </div>
    </Sheet>
  );
}

function ActionBar({
  data,
  pending,
  actions,
}: {
  data: ContainerDetails;
  pending?: string;
  actions: ReturnType<typeof useContainerActions>;
}) {
  const running = data.state === "running";
  const paused = data.state === "paused";
  const busy = !!pending;
  const act = (a: "start" | "stop" | "restart" | "pause" | "unpause") =>
    actions.action(data.id, data.name, a);
  return (
    <>
      {running || paused ? (
        <Button
          size="sm"
          icon={<Square size={13} />}
          disabled={busy}
          onClick={() => act("stop")}
        >
          Detener
        </Button>
      ) : (
        <Button
          size="sm"
          icon={<Play size={13} />}
          disabled={busy}
          onClick={() => act("start")}
        >
          Iniciar
        </Button>
      )}
      {paused ? (
        <Button
          size="sm"
          icon={<Play size={13} />}
          disabled={busy}
          onClick={() => act("unpause")}
        >
          Reanudar
        </Button>
      ) : (
        <Button
          size="sm"
          icon={<Pause size={13} />}
          disabled={busy || !running}
          onClick={() => act("pause")}
        >
          Pausar
        </Button>
      )}
      <Button
        size="sm"
        icon={<RotateCw size={13} />}
        disabled={busy || !(running || paused)}
        onClick={() => act("restart")}
      >
        Reiniciar
      </Button>
      {busy && <Spinner size={13} className="text-fg-muted" />}
    </>
  );
}

function Row({
  label,
  children,
  mono,
}: {
  label: string;
  children: ReactNode;
  mono?: boolean;
}) {
  return (
    <div className="grid grid-cols-[150px_minmax(0,1fr)] gap-3 py-1.5 text-sm">
      <span className="text-fg-faint">{label}</span>
      <span
        className={cn(
          "selectable min-w-0 break-words text-fg",
          mono && "font-mono text-xs leading-5",
        )}
      >
        {children}
      </span>
    </div>
  );
}

function Summary({ d }: { d: ContainerDetails }) {
  const stopped = d.state === "exited" || d.state === "dead";
  return (
    <div className="divide-y divide-line">
      <div className="pb-2">
        <Row label="Estado">
          {stateLabel(d.state)}
          {d.health ? ` · ${d.health}` : ""}
        </Row>
        {stopped && d.exitCode != null && (
          <Row label="Código de salida">{d.exitCode}</Row>
        )}
        {d.error && <Row label="Error">{d.error}</Row>}
        <Row label="Creado">{formatDate(d.created)}</Row>
        <Row label={stopped ? "Última ejecución" : "Iniciado"}>
          {formatDate(d.startedAt)}
        </Row>
        {stopped && <Row label="Detenido">{formatDate(d.finishedAt)}</Row>}
      </div>
      <div className="py-2">
        <Row label="Imagen" mono>
          {d.image}
        </Row>
        <Row label="ID" mono>
          {d.id}
        </Row>
        <Row label="Comando" mono>
          {d.command || "—"}
        </Row>
        {d.workingDir && (
          <Row label="Directorio" mono>
            {d.workingDir}
          </Row>
        )}
      </div>
      <div className="pt-2">
        <Row label="Reinicio automático">
          {RESTART_LABEL[d.restartPolicy] ?? d.restartPolicy}
        </Row>
        <Row label="Reinicios">{d.restartCount}</Row>
        <Row label="Gráfica">{d.gpu ? "Sí, tiene acceso a la gráfica" : "No"}</Row>
      </div>
    </div>
  );
}

function KvTable({
  rows,
  empty,
}: {
  rows: { key: string; value: string }[];
  empty: string;
}) {
  if (rows.length === 0)
    return <p className="text-xs text-fg-faint">{empty}</p>;
  return (
    <div className="selectable overflow-hidden rounded-md border border-line">
      {rows.map((r, i) => (
        <div
          key={`${r.key}-${i}`}
          className="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)] gap-3 border-b border-line px-3 py-1.5 font-mono text-xs last:border-b-0"
        >
          <span className="truncate text-fg-muted" title={r.key}>
            {r.key}
          </span>
          <span className="break-all text-fg">{r.value}</span>
        </div>
      ))}
    </div>
  );
}

function Heading({ children }: { children: ReactNode }) {
  return (
    <h3 className="mb-2 text-2xs font-medium tracking-wide text-fg-faint uppercase">
      {children}
    </h3>
  );
}

function Env({ d }: { d: ContainerDetails }) {
  return (
    <div className="space-y-6">
      <section>
        <Heading>Variables de entorno</Heading>
        <KvTable rows={d.env} empty="Sin variables de entorno." />
      </section>
      <section>
        <Heading>Etiquetas</Heading>
        <KvTable rows={d.labels} empty="Sin etiquetas." />
      </section>
    </div>
  );
}

function Network({ d }: { d: ContainerDetails }) {
  return (
    <div className="space-y-6">
      <section>
        <Heading>Puertos</Heading>
        <KvTable
          rows={d.ports.map((p) => ({
            key: `${p.privatePort}/${p.protocol}`,
            value: p.publicPort
              ? `${p.ip && p.ip !== "0.0.0.0" ? p.ip : "localhost"}:${p.publicPort}`
              : "No publicado",
          }))}
          empty="No expone puertos."
        />
      </section>
      <section>
        <Heading>Redes</Heading>
        <KvTable
          rows={d.networks.map((n) => ({
            key: n.name,
            value:
              [n.ipAddress, n.gateway && `puerta de enlace ${n.gateway}`]
                .filter(Boolean)
                .join(" · ") || "—",
          }))}
          empty="No está conectado a ninguna red."
        />
      </section>
      <section>
        <Heading>Almacenamiento</Heading>
        <KvTable
          rows={d.mounts.map((m) => ({
            key: m.destination,
            value: `${m.kind === "volume" ? `volumen ${m.name ?? ""}` : m.source}${m.readOnly ? " (solo lectura)" : ""}`,
          }))}
          empty="Sin volúmenes ni carpetas montadas."
        />
      </section>
    </div>
  );
}

function Raw({ raw }: { raw: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="relative">
      <Button
        size="sm"
        variant="secondary"
        className="absolute top-2 right-2"
        icon={copied ? <Check size={12} /> : <Copy size={12} />}
        onClick={() => {
          void navigator.clipboard.writeText(raw);
          setCopied(true);
          setTimeout(() => setCopied(false), 1500);
        }}
      >
        {copied ? "Copiado" : "Copiar"}
      </Button>
      <pre className="selectable overflow-x-auto rounded-md border border-line bg-subtle p-3 font-mono text-2xs leading-5 text-fg-muted">
        {raw}
      </pre>
    </div>
  );
}
