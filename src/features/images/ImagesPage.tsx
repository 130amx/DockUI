import { useMemo, useState } from "react";
import { useNavigate } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, Box, Download, Eraser, Layers, Plus, Search, Trash2, X } from "lucide-react";
import {
  Button,
  ConfirmDialog,
  EmptyState,
  IconButton,
  Input,
  Skeleton,
  Spinner,
  toast,
} from "@/components/ui";
import { formatBytes, formatRelative, shortId } from "@/lib/format";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import { CreateContainerDialog } from "@/features/containers/CreateContainerDialog";
import type { ImageItem } from "@/types";
import { ImageDetailsSheet } from "./ImageDetailsSheet";
import { PullImageDialog } from "./PullImageDialog";
import { pullPercent, pullStatus, usePulls } from "./pulls";

/** Nombre a mostrar: primera etiqueta o, si no tiene, el id corto. */
export function imageTitle(i: Pick<ImageItem, "tags" | "id">) {
  return i.tags[0] ?? `<sin etiqueta> ${shortId(i.id.replace("sha256:", ""))}`;
}

export function ImagesPage() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const { data: status } = useEngineStatus();
  const images = useQuery({
    queryKey: qk.images,
    queryFn: api.images.list,
    enabled: status?.state === "connected",
    refetchInterval: 30_000,
  });

  const [query, setQuery] = useState("");
  const [pulling, setPulling] = useState(false);
  const [detailsId, setDetailsId] = useState<string | null>(null);
  const [toRemove, setToRemove] = useState<ImageItem | null>(null);
  const [runImage, setRunImage] = useState<string | null>(null);
  const [pruneOpen, setPruneOpen] = useState(false);

  const all = images.data ?? [];
  const dangling = all.filter((i) => i.tags.length === 0 && i.usedBy.length === 0);
  const totalSize = all.reduce((a, i) => a + i.size, 0);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return all;
    return all.filter((i) => i.tags.some((t) => t.toLowerCase().includes(q)) || i.id.includes(q));
  }, [all, query]);

  const invalidate = () => void qc.invalidateQueries({ queryKey: qk.docker });

  const prune = useMutation({
    mutationFn: api.images.prune,
    onSuccess: (r) => {
      toast.success(
        r.deleted ? `${r.deleted} imágenes eliminadas` : "No había nada que limpiar",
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
            placeholder="Filtrar por nombre o ID"
            className="pl-8"
            aria-label="Filtrar imágenes"
          />
        </div>
        {images.data && (
          <span className="text-xs text-fg-faint">
            {all.length} {all.length === 1 ? "imagen" : "imágenes"} · {formatBytes(totalSize)}
          </span>
        )}
        <div className="flex-1" />
        <Button
          icon={<Eraser size={14} />}
          disabled={dangling.length === 0}
          title={dangling.length === 0 ? "No hay imágenes sin etiqueta" : undefined}
          onClick={() => setPruneOpen(true)}
        >
          Limpiar{dangling.length > 0 ? ` (${dangling.length})` : ""}
        </Button>
        <Button variant="primary" icon={<Download size={14} />} onClick={() => setPulling(true)}>
          Descargar imagen
        </Button>
      </div>

      <ActivePulls />

      <div className="overflow-hidden rounded-lg border border-line bg-surface">
        <div className="grid grid-cols-[minmax(0,2.4fr)_110px_90px_110px_minmax(0,1.2fr)_112px] items-center gap-4 border-b border-line px-4 py-2 text-2xs font-medium tracking-wide text-fg-faint uppercase">
          <span>Imagen</span>
          <span>ID</span>
          <span className="text-right">Tamaño</span>
          <span>Creada</span>
          <span>En uso por</span>
          <span />
        </div>

        {images.isPending ? (
          <div className="space-y-3 p-4">
            {[0, 1, 2].map((i) => (
              <Skeleton key={i} className="h-8 w-full" />
            ))}
          </div>
        ) : images.error ? (
          <EmptyState title="No se pudo cargar la lista" description={images.error.message} />
        ) : visible.length === 0 ? (
          all.length === 0 ? (
            <EmptyState
              icon={<Layers size={18} />}
              title="No hay imágenes"
              description="Descarga una desde Docker Hub para crear contenedores con ella."
              action={
                <Button icon={<Download size={14} />} onClick={() => setPulling(true)}>
                  Descargar imagen
                </Button>
              }
            />
          ) : (
            <EmptyState title="Sin resultados" description="Ninguna imagen coincide con el filtro." />
          )
        ) : (
          <ul>
            {visible.map((i) => (
              <li
                key={i.id}
                onClick={() => setDetailsId(i.id)}
                className="group grid cursor-pointer grid-cols-[minmax(0,2.4fr)_110px_90px_110px_minmax(0,1.2fr)_112px] items-center gap-4 border-b border-line px-4 py-2.5 transition-colors last:border-b-0 hover:bg-surface-hover"
              >
                <div className="min-w-0">
                  <p className={i.tags.length ? "truncate font-mono text-sm text-fg" : "truncate text-sm text-fg-faint italic"}>
                    {i.tags[0] ?? "Sin etiqueta"}
                  </p>
                  {i.tags.length > 1 && (
                    <p className="truncate font-mono text-2xs text-fg-faint">+ {i.tags.slice(1).join(", ")}</p>
                  )}
                </div>
                <span className="font-mono text-xs text-fg-muted">{shortId(i.id.replace("sha256:", ""))}</span>
                <span className="text-right font-mono text-xs text-fg-muted tabular">{formatBytes(i.size)}</span>
                <span className="text-xs text-fg-muted">{formatRelative(i.created)}</span>
                <span className="truncate text-xs text-fg-muted" title={i.usedBy.join(", ")}>
                  {i.usedBy.length ? (
                    <span className="inline-flex items-center gap-1.5">
                      <Box size={12} className="text-fg-faint" />
                      {i.usedBy.join(", ")}
                    </span>
                  ) : (
                    <span className="text-fg-faint">—</span>
                  )}
                </span>
                <div
                  className="flex justify-end gap-0.5 opacity-70 transition-opacity group-hover:opacity-100"
                  onClick={(e) => e.stopPropagation()}
                >
                  <IconButton
                    label="Crear contenedor"
                    disabled={!i.tags.length}
                    onClick={() => setRunImage(i.tags[0] ?? null)}
                  >
                    <Plus size={14} />
                  </IconButton>
                  <IconButton
                    label={i.usedBy.length ? "En uso: elimina antes sus contenedores" : "Eliminar"}
                    disabled={i.usedBy.length > 0}
                    onClick={() => setToRemove(i)}
                    className="hover:text-danger"
                  >
                    <Trash2 size={14} />
                  </IconButton>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>

      <PullImageDialog open={pulling} onOpenChange={setPulling} />

      <ImageDetailsSheet
        id={detailsId}
        onOpenChange={(o) => !o && setDetailsId(null)}
        onRun={(tag) => setRunImage(tag)}
        onRemove={(i) => setToRemove(i)}
      />

      <CreateContainerDialog
        open={!!runImage}
        initialImage={runImage ?? undefined}
        onOpenChange={(o) => !o && setRunImage(null)}
        onCreated={() => {
          setRunImage(null);
          setDetailsId(null);
          navigate("/containers");
        }}
      />

      <ConfirmDialog
        open={!!toRemove}
        onOpenChange={(o) => !o && setToRemove(null)}
        title="Eliminar imagen"
        resource={toRemove ? `${imageTitle(toRemove)} · ${formatBytes(toRemove.size)}` : ""}
        description={
          toRemove && toRemove.tags.length > 1
            ? `Se eliminará la imagen con todas sus etiquetas (${toRemove.tags.join(", ")}). Para volver a usarla tendrás que descargarla otra vez.`
            : "Se eliminará la imagen. Para volver a usarla tendrás que descargarla otra vez."
        }
        confirmLabel="Eliminar"
        onConfirm={async () => {
          if (!toRemove) return;
          await api.images.remove(toRemove.id);
          toast.success("Imagen eliminada", imageTitle(toRemove));
          if (detailsId === toRemove.id) setDetailsId(null);
          invalidate();
        }}
      />

      <ConfirmDialog
        open={pruneOpen}
        onOpenChange={setPruneOpen}
        title="Limpiar imágenes sin etiqueta"
        resource={`${dangling.length} imágenes · ${formatBytes(dangling.reduce((a, i) => a + i.size, 0))}`}
        description="Son restos de versiones anteriores que ya no usa ningún contenedor. No se toca ninguna imagen con nombre."
        confirmLabel="Limpiar"
        onConfirm={() => prune.mutateAsync()}
      />
    </div>
  );
}

function ActivePulls() {
  const items = usePulls((s) => s.items);
  const cancel = usePulls((s) => s.cancel);
  const dismiss = usePulls((s) => s.dismiss);
  if (items.length === 0) return null;
  return (
    <div className="space-y-2.5 rounded-lg border border-line bg-surface px-4 py-3">
      {items.map((p) => {
        const pct = pullPercent(p);
        return (
          <div key={p.key} className="flex items-center gap-3">
            {p.state === "running" ? (
              <Spinner size={13} className="text-accent" />
            ) : p.state === "done" ? (
              <Download size={13} className="text-success" />
            ) : (
              <AlertTriangle size={13} className={p.state === "error" ? "text-danger" : "text-fg-faint"} />
            )}
            <div className="min-w-0 flex-1">
              <div className="flex items-baseline justify-between gap-3">
                <p className="truncate font-mono text-xs text-fg">{p.reference}</p>
                <span className="shrink-0 text-2xs text-fg-faint tabular">
                  {p.state === "running" && pct != null
                    ? `${pct.toFixed(0)}% · ${formatBytes(p.completed ?? 0)} de ${formatBytes(p.total ?? 0)}`
                    : ""}
                </span>
              </div>
              {p.state === "running" ? (
                <div className="mt-1 flex items-center gap-2">
                  <div className="h-1 flex-1 overflow-hidden rounded-full bg-line">
                    <div
                      className="h-full rounded-full bg-accent transition-[width] duration-300"
                      style={{ width: `${pct ?? 3}%` }}
                    />
                  </div>
                  <span className="w-28 text-right text-2xs text-fg-faint">{pullStatus(p.status)}</span>
                </div>
              ) : (
                <p className={p.state === "error" ? "truncate text-2xs text-danger" : "text-2xs text-fg-faint"}>
                  {p.state === "done" ? "Descargada" : p.state === "cancelled" ? "Cancelada" : p.error}
                </p>
              )}
            </div>
            {p.state === "running" ? (
              <Button size="sm" variant="ghost" onClick={() => cancel(p.key)}>
                Cancelar
              </Button>
            ) : (
              <IconButton label="Quitar de la lista" onClick={() => dismiss(p.key)}>
                <X size={14} />
              </IconButton>
            )}
          </div>
        );
      })}
    </div>
  );
}
