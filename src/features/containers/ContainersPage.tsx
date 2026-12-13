import { useMemo, useState } from "react";
import { Box, Pause, Play, Plus, RotateCw, Search, Square, Trash2 } from "lucide-react";
import {
  Button,
  Checkbox,
  ConfirmDialog,
  EmptyState,
  IconButton,
  Input,
  Skeleton,
  Spinner,
  StatusDot,
  stateLabel,
} from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes, formatPercent, formatRelative } from "@/lib/format";
import { useResourceStats } from "@/features/dashboard/useResourceStats";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import type { ContainerItem, ContainerUsage, PortBrief } from "@/types";
import { useContainerActions, useContainers } from "./hooks";
import { CreateContainerDialog } from "./CreateContainerDialog";
import { ContainerDetailsSheet } from "./ContainerDetailsSheet";

type Filter = "all" | "running" | "stopped";

const FILTERS: { id: Filter; label: string }[] = [
  { id: "all", label: "Todos" },
  { id: "running", label: "En ejecución" },
  { id: "stopped", label: "Detenidos" },
];

const isActive = (s: string) => s === "running" || s === "paused" || s === "restarting";

function portLabel(p: PortBrief) {
  return p.publicPort ? `${p.publicPort}→${p.privatePort}` : `${p.privatePort}/${p.protocol}`;
}

export function ContainersPage() {
  const { data: status } = useEngineStatus();
  const { data, isPending: isLoading, error } = useContainers();
  const { latest } = useResourceStats(status?.state === "connected");
  const actions = useContainerActions();

  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [creating, setCreating] = useState(false);
  const [detailsId, setDetailsId] = useState<string | null>(null);
  const [toRemove, setToRemove] = useState<ContainerItem | null>(null);
  const [removeVolumes, setRemoveVolumes] = useState(false);

  const usage = useMemo(() => {
    const m = new Map<string, ContainerUsage>();
    latest?.containers.forEach((c) => m.set(c.id, c));
    return m;
  }, [latest]);

  const counts = useMemo(() => {
    const all = data ?? [];
    const running = all.filter((c) => isActive(c.state)).length;
    return { all: all.length, running, stopped: all.length - running };
  }, [data]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data ?? []).filter((c) => {
      if (filter === "running" && !isActive(c.state)) return false;
      if (filter === "stopped" && isActive(c.state)) return false;
      if (!q) return true;
      return (
        c.name.toLowerCase().includes(q) ||
        c.image.toLowerCase().includes(q) ||
        c.id.startsWith(q) ||
        (c.composeProject?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [data, filter, query]);

  const removeTarget = toRemove;

  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-4 px-8 py-6">
      {/* Barra superior */}
      <div className="flex flex-wrap items-center gap-3">
        <div className="relative w-64">
          <Search size={14} className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-fg-faint" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Buscar por nombre, imagen o ID"
            className="pl-8"
            aria-label="Buscar contenedores"
          />
        </div>
        <div className="flex rounded-md border border-line bg-subtle p-0.5" role="tablist">
          {FILTERS.map((f) => (
            <button
              key={f.id}
              role="tab"
              aria-selected={filter === f.id}
              onClick={() => setFilter(f.id)}
              className={cn(
                "h-7 rounded px-2.5 text-xs transition-colors",
                filter === f.id ? "bg-surface text-fg shadow-sm" : "text-fg-muted hover:text-fg",
              )}
            >
              {f.label}
              <span className="ml-1.5 text-fg-faint tabular">{counts[f.id]}</span>
            </button>
          ))}
        </div>
        <div className="flex-1" />
        <Button variant="primary" icon={<Plus size={14} />} onClick={() => setCreating(true)}>
          Nuevo contenedor
        </Button>
      </div>

      {/* Lista */}
      <div className="overflow-hidden rounded-lg border border-line bg-surface">
        <div className="grid grid-cols-[minmax(0,2fr)_minmax(0,1.6fr)_110px_72px_80px_128px] items-center gap-4 border-b border-line px-4 py-2 text-2xs font-medium tracking-wide text-fg-faint uppercase">
          <span>Nombre</span>
          <span>Imagen · Puertos</span>
          <span>Estado</span>
          <span className="text-right">CPU</span>
          <span className="text-right">Memoria</span>
          <span />
        </div>

        {isLoading ? (
          <div className="space-y-3 p-4">
            {[0, 1, 2].map((i) => (
              <Skeleton key={i} className="h-8 w-full" />
            ))}
          </div>
        ) : error ? (
          <EmptyState title="No se pudo cargar la lista" description={(error as Error).message} />
        ) : visible.length === 0 ? (
          counts.all === 0 ? (
            <EmptyState
              icon={<Box size={18} />}
              title="Todavía no hay contenedores"
              description="Crea uno a partir de una imagen; si no la tienes, Dockly la descarga."
              action={
                <Button icon={<Plus size={14} />} onClick={() => setCreating(true)}>
                  Nuevo contenedor
                </Button>
              }
            />
          ) : (
            <EmptyState title="Sin resultados" description="Ningún contenedor coincide con la búsqueda o el filtro." />
          )
        ) : (
          <ul>
            {visible.map((c) => (
              <ContainerRow
                key={c.id}
                c={c}
                usage={usage.get(c.id)}
                pending={actions.pending[c.id]}
                onOpen={() => setDetailsId(c.id)}
                onAction={(a) => actions.action(c.id, c.name, a)}
                onRemove={() => {
                  setRemoveVolumes(false);
                  setToRemove(c);
                }}
              />
            ))}
          </ul>
        )}
      </div>

      <CreateContainerDialog
        open={creating}
        onOpenChange={setCreating}
        onCreated={(id) => setDetailsId(id)}
      />

      <ContainerDetailsSheet
        id={detailsId}
        onOpenChange={(o) => !o && setDetailsId(null)}
        actions={actions}
        onRemove={(c) => {
          setRemoveVolumes(false);
          setToRemove(c);
        }}
      />

      <ConfirmDialog
        open={!!removeTarget}
        onOpenChange={(o) => !o && setToRemove(null)}
        title="Eliminar contenedor"
        resource={removeTarget ? `${removeTarget.name} · ${removeTarget.image}` : ""}
        description={
          removeTarget && isActive(removeTarget.state)
            ? "Está en ejecución: se detendrá y se eliminará. Esta acción no se puede deshacer."
            : "Se eliminará el contenedor y su sistema de archivos. Esta acción no se puede deshacer."
        }
        confirmLabel="Eliminar"
        onConfirm={async () => {
          if (!removeTarget) return;
          await actions.remove(removeTarget.id, removeTarget.name, true, removeVolumes);
          if (detailsId === removeTarget.id) setDetailsId(null);
        }}
      >
        <Checkbox
          checked={removeVolumes}
          onChange={setRemoveVolumes}
          label="Eliminar también sus volúmenes anónimos"
          description="Los volúmenes con nombre no se tocan."
        />
      </ConfirmDialog>
    </div>
  );
}

function ContainerRow({
  c,
  usage,
  pending,
  onOpen,
  onAction,
  onRemove,
}: {
  c: ContainerItem;
  usage?: ContainerUsage;
  pending?: string;
  onOpen: () => void;
  onAction: (a: "start" | "stop" | "restart" | "pause" | "unpause") => void;
  onRemove: () => void;
}) {
  const running = c.state === "running";
  const paused = c.state === "paused";
  const ports = c.ports.slice(0, 3);
  const busy = !!pending;

  return (
    <li
      className="group grid cursor-pointer grid-cols-[minmax(0,2fr)_minmax(0,1.6fr)_110px_72px_80px_128px] items-center gap-4 border-b border-line px-4 py-2.5 transition-colors last:border-b-0 hover:bg-surface-hover"
      onClick={onOpen}
    >
      <div className="min-w-0">
        <p className="truncate text-sm text-fg">{c.name}</p>
        <p className="truncate text-2xs text-fg-faint">
          {c.composeProject ? `${c.composeProject} · ` : ""}creado {formatRelative(c.created)}
        </p>
      </div>
      <div className="min-w-0">
        <p className="truncate font-mono text-xs text-fg-muted">{c.image}</p>
        {ports.length > 0 && (
          <p className="truncate font-mono text-2xs text-fg-faint">
            {ports.map(portLabel).join("  ")}
            {c.ports.length > 3 ? `  +${c.ports.length - 3}` : ""}
          </p>
        )}
      </div>
      <div className="flex items-center gap-2" title={c.status}>
        {busy ? <Spinner size={12} /> : <StatusDot state={c.state} />}
        <span className="truncate text-xs text-fg-muted">{busy ? "Aplicando…" : stateLabel(c.state)}</span>
      </div>
      <span className="text-right font-mono text-xs text-fg-muted tabular">
        {running && usage ? formatPercent(usage.cpuPercent) : "—"}
      </span>
      <span className="text-right font-mono text-xs text-fg-muted tabular">
        {running && usage ? formatBytes(usage.memoryUsed) : "—"}
      </span>
      <div
        className="flex justify-end gap-0.5 opacity-70 transition-opacity group-hover:opacity-100"
        onClick={(e) => e.stopPropagation()}
      >
        {running || paused ? (
          <IconButton label="Detener" disabled={busy} onClick={() => onAction("stop")}>
            <Square size={14} />
          </IconButton>
        ) : (
          <IconButton label="Iniciar" disabled={busy} onClick={() => onAction("start")}>
            <Play size={14} />
          </IconButton>
        )}
        {paused ? (
          <IconButton label="Reanudar" disabled={busy} onClick={() => onAction("unpause")}>
            <Play size={14} />
          </IconButton>
        ) : (
          <IconButton label="Pausar" disabled={busy || !running} onClick={() => onAction("pause")}>
            <Pause size={14} />
          </IconButton>
        )}
        <IconButton label="Reiniciar" disabled={busy || !(running || paused)} onClick={() => onAction("restart")}>
          <RotateCw size={14} />
        </IconButton>
        <IconButton label="Eliminar" disabled={busy} onClick={onRemove} className="hover:text-danger">
          <Trash2 size={14} />
        </IconButton>
      </div>
    </li>
  );
}
