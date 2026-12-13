import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronRight, Database, Eraser, Plus, Search, Trash2 } from "lucide-react";
import {
  Button,
  ConfirmDialog,
  Dialog,
  EmptyState,
  Field,
  IconButton,
  Input,
  Skeleton,
  StatusDot,
  toast,
} from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import type { VolumeItem } from "@/types";

const COLS = "grid-cols-[18px_minmax(0,2fr)_90px_minmax(0,1.6fr)_120px_40px]";

function shortName(v: VolumeItem) {
  return v.anonymous ? `${v.name.slice(0, 12)}…` : v.name;
}

export function VolumesPage() {
  const qc = useQueryClient();
  const { data: status } = useEngineStatus();
  const connected = status?.state === "connected";
  const volumes = useQuery({ queryKey: qk.volumes, queryFn: api.volumes.list, enabled: connected, refetchInterval: 30_000 });
  const sizes = useQuery({ queryKey: qk.volumeSizes, queryFn: api.volumes.sizes, enabled: connected, staleTime: 30_000 });

  const [query, setQuery] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [toRemove, setToRemove] = useState<VolumeItem | null>(null);
  const [pruneOpen, setPruneOpen] = useState(false);

  const all = volumes.data ?? [];
  const unusedAnon = all.filter((v) => v.anonymous && v.usedBy.length === 0);
  const sizeOf = (name: string) => sizes.data?.[name];
  const totalSize = all.reduce((a, v) => a + (sizeOf(v.name) ?? 0), 0);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return all;
    return all.filter(
      (v) =>
        v.name.toLowerCase().includes(q) ||
        v.usedBy.some((u) => u.container.toLowerCase().includes(q)) ||
        (v.composeProject?.toLowerCase().includes(q) ?? false),
    );
  }, [all, query]);

  const invalidate = () => void qc.invalidateQueries({ queryKey: qk.docker });
  const prune = useMutation({
    mutationFn: api.volumes.prune,
    onSuccess: (r) => {
      toast.success(
        r.deleted ? `${r.deleted} volúmenes eliminados` : "No había nada que limpiar",
        r.spaceReclaimed ? `${formatBytes(r.spaceReclaimed)} liberados` : undefined,
      );
      invalidate();
    },
  });

  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-4 px-8 py-6">
      <div className="flex flex-wrap items-center gap-3">
        <div className="relative w-64">
          <Search size={14} className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-fg-faint" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filtrar por nombre o contenedor"
            className="pl-8"
            aria-label="Filtrar volúmenes"
          />
        </div>
        {volumes.data && (
          <span className="text-xs text-fg-faint">
            {all.length} {all.length === 1 ? "volumen" : "volúmenes"}{sizes.data ? ` · ${formatBytes(totalSize)}` : ""}
          </span>
        )}
        <div className="flex-1" />
        <Button
          icon={<Eraser size={14} />}
          disabled={unusedAnon.length === 0}
          title={unusedAnon.length === 0 ? "No hay volúmenes anónimos sin usar" : undefined}
          onClick={() => setPruneOpen(true)}
        >
          Limpiar{unusedAnon.length ? ` (${unusedAnon.length})` : ""}
        </Button>
        <Button variant="primary" icon={<Plus size={14} />} onClick={() => setCreating(true)}>
          Nuevo volumen
        </Button>
      </div>

      <div className="overflow-hidden rounded-lg border border-line bg-surface">
        <div className={cn("grid items-center gap-4 border-b border-line px-4 py-2 text-2xs font-medium tracking-wide text-fg-faint uppercase", COLS)}>
          <span />
          <span>Volumen</span>
          <span className="text-right">Tamaño</span>
          <span>Usado por</span>
          <span>Creado</span>
          <span />
        </div>
        {volumes.isPending ? (
          <div className="space-y-3 p-4">
            {[0, 1, 2].map((i) => (
              <Skeleton key={i} className="h-8 w-full" />
            ))}
          </div>
        ) : volumes.error ? (
          <EmptyState title="No se pudo cargar la lista" description={volumes.error.message} />
        ) : visible.length === 0 ? (
          <EmptyState
            icon={<Database size={18} />}
            title={all.length ? "Sin resultados" : "No hay volúmenes"}
            description={
              all.length
                ? "Ningún volumen coincide con el filtro."
                : "Los volúmenes guardan datos que sobreviven a los contenedores (bases de datos, modelos…)."
            }
          />
        ) : (
          <ul>
            {visible.map((v) => {
              const expanded = open === v.name;
              const size = sizeOf(v.name);
              return (
                <li key={v.name} className="border-b border-line last:border-b-0">
                  <div
                    onClick={() => setOpen(expanded ? null : v.name)}
                    className={cn("group grid cursor-pointer items-center gap-4 px-4 py-2.5 transition-colors hover:bg-surface-hover", COLS)}
                  >
                    <ChevronRight size={14} className={cn("text-fg-faint transition-transform", expanded && "rotate-90")} />
                    <div className="min-w-0">
                      <p className="flex items-center gap-2 truncate text-sm text-fg">
                        <span className={cn("truncate", v.anonymous && "font-mono text-fg-muted")} title={v.name}>
                          {shortName(v)}
                        </span>
                        {v.anonymous && <Badge>anónimo</Badge>}
                      </p>
                      {v.composeProject && <p className="truncate text-2xs text-fg-faint">{v.composeProject}</p>}
                    </div>
                    <span className="text-right font-mono text-xs text-fg-muted tabular">
                      {size != null ? formatBytes(size) : sizes.isPending ? "…" : "—"}
                    </span>
                    <span className="truncate text-xs text-fg-muted">
                      {v.usedBy.length ? (
                        <span className="inline-flex items-center gap-2">
                          <StatusDot state={v.usedBy.some((u) => u.running) ? "running" : "exited"} />
                          {v.usedBy.map((u) => u.container).join(", ")}
                        </span>
                      ) : (
                        <span className="text-fg-faint">Sin usar</span>
                      )}
                    </span>
                    <span className="text-xs text-fg-muted">{v.created ? new Date(v.created).toLocaleDateString() : "—"}</span>
                    <div className="flex justify-end" onClick={(e) => e.stopPropagation()}>
                      <IconButton
                        label={v.usedBy.length ? "En uso: elimina antes sus contenedores" : "Eliminar"}
                        disabled={v.usedBy.length > 0}
                        onClick={() => setToRemove(v)}
                        className="hover:text-danger"
                      >
                        <Trash2 size={14} />
                      </IconButton>
                    </div>
                  </div>
                  {expanded && <VolumeDetails v={v} />}
                </li>
              );
            })}
          </ul>
        )}
      </div>

      <CreateVolumeDialog open={creating} onOpenChange={setCreating} onCreated={invalidate} />

      <ConfirmDialog
        open={!!toRemove}
        onOpenChange={(o) => !o && setToRemove(null)}
        title="Eliminar volumen"
        resource={toRemove ? `${toRemove.name}${sizeOf(toRemove.name) != null ? ` · ${formatBytes(sizeOf(toRemove.name)!)}` : ""}` : ""}
        description="Se borrarán todos los datos que contiene. Esta acción no se puede deshacer."
        confirmLabel="Eliminar"
        onConfirm={async () => {
          if (!toRemove) return;
          await api.volumes.remove(toRemove.name);
          toast.success("Volumen eliminado", toRemove.name);
          invalidate();
        }}
      />

      <ConfirmDialog
        open={pruneOpen}
        onOpenChange={setPruneOpen}
        title="Limpiar volúmenes anónimos"
        resource={`${unusedAnon.length} volúmenes anónimos sin usar`}
        description="Son volúmenes que Docker creó automáticamente y que ya no usa ningún contenedor. Los volúmenes con nombre no se tocan. No se puede deshacer."
        confirmLabel="Limpiar"
        onConfirm={() => prune.mutateAsync()}
      />
    </div>
  );
}

function Badge({ children }: { children: string }) {
  return <span className="shrink-0 rounded bg-subtle px-1.5 py-0.5 font-sans text-2xs text-fg-faint">{children}</span>;
}

function VolumeDetails({ v }: { v: VolumeItem }) {
  return (
    <div className="selectable grid grid-cols-[140px_minmax(0,1fr)] gap-x-4 gap-y-1.5 border-t border-line bg-subtle/60 px-11 py-3 text-xs">
      <span className="text-fg-faint">Nombre</span>
      <span className="font-mono break-all text-fg">{v.name}</span>
      <span className="text-fg-faint">Driver</span>
      <span className="text-fg">{v.driver}</span>
      <span className="text-fg-faint">Ubicación</span>
      <span className="font-mono break-all text-fg-muted">{v.mountpoint}</span>
      <span className="text-fg-faint">Montado en</span>
      <span className="text-fg">
        {v.usedBy.length
          ? v.usedBy.map((u) => (
              <span key={u.container + u.destination} className="block">
                {u.container} → <span className="font-mono">{u.destination}</span>
                {u.running ? "" : " (detenido)"}
              </span>
            ))
          : "Ningún contenedor"}
      </span>
      {v.labels.length > 0 && (
        <>
          <span className="text-fg-faint">Etiquetas</span>
          <span className="font-mono text-fg-muted">
            {v.labels.map((l) => (
              <span key={l.key} className="block break-all">
                {l.key}={l.value}
              </span>
            ))}
          </span>
        </>
      )}
    </div>
  );
}

function CreateVolumeDialog({
  open,
  onOpenChange,
  onCreated,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onCreated: () => void;
}) {
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const create = useMutation({
    mutationFn: () => api.volumes.create({ name: name.trim(), labels: [] }),
    onSuccess: (n) => {
      toast.success("Volumen creado", n);
      onCreated();
      onOpenChange(false);
      setName("");
    },
    onError: (e) => setError(e.message),
  });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        onOpenChange(o);
        if (!o) {
          setName("");
          setError(null);
        }
      }}
      dismissable={!create.isPending}
      title="Nuevo volumen"
      description="Después podrás usarlo al crear un contenedor (sección Volúmenes del formulario)."
      footer={
        <>
          <Button variant="ghost" disabled={create.isPending} onClick={() => onOpenChange(false)}>
            Cancelar
          </Button>
          <Button variant="primary" loading={create.isPending} disabled={!name.trim()} onClick={() => create.mutate()}>
            Crear
          </Button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) create.mutate();
        }}
      >
        <Field label="Nombre" hint="Letras, números, '_', '.' y '-'.">
          <Input autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder="datos-postgres" />
        </Field>
        {error && <p className="mt-3 text-xs text-danger">{error}</p>}
      </form>
    </Dialog>
  );
}
