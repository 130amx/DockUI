import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, Check, Download as DownloadIcon, Heart, Search, Star, Trash2, X } from "lucide-react";
import {
  Button,
  ConfirmDialog,
  EmptyState,
  IconButton,
  Input,
  Select,
  Skeleton,
  Spinner,
  toast,
} from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { api } from "@/lib/ipc";
import { useGpu } from "@/features/gpu/useGpu";
import { qk } from "@/lib/query-keys";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import { useAiModels } from "@/features/chat/useAiModels";
import type { AiModel, HfQuant, OllamaDownloads } from "@/types";
import { percentOf, statusLabel, useDownloads, type Download } from "./downloads";

function useDebounced<T>(value: T, ms: number) {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return v;
}

function compact(n: number) {
  return new Intl.NumberFormat("es", { notation: "compact", maximumFractionDigits: 1 }).format(n);
}

export function HuggingFacePage() {
  const qc = useQueryClient();
  const { data: status } = useEngineStatus();
  const connected = status?.state === "connected";
  const memory = status?.info?.memoryTotal ?? 0;

  const targets = useQuery({ queryKey: qk.hfTargets, queryFn: api.huggingFace.targets, enabled: connected });
  const usable = (targets.data ?? []).filter((t) => !t.issue);
  const [container, setContainer] = useState<string | null>(null);
  const target = container && usable.some((t) => t.container === container) ? container : usable[0]?.container;

  const [query, setQuery] = useState("");
  const q = useDebounced(query.trim(), 350);
  const search = useQuery({ queryKey: qk.hfSearch(q), queryFn: () => api.huggingFace.search(q), staleTime: 5 * 60_000 });

  const [repoId, setRepoId] = useState<string | null>(null);
  const repo = useQuery({
    queryKey: qk.hfRepo(repoId ?? ""),
    queryFn: () => api.huggingFace.repo(repoId!),
    enabled: !!repoId,
    staleTime: 5 * 60_000,
  });

  const models = useAiModels();
  const installed = useMemo(
    () => (models.data?.models ?? []).filter((m) => m.source === "ollama" && (!target || m.provider === target)),
    [models.data, target],
  );
  const installedRefs = useMemo(() => new Set(installed.map((m) => m.name.toLowerCase())), [installed]);

  const downloads = useDownloads((s) => s.items);
  const startDownload = useDownloads((s) => s.start);
  const refreshModels = () => void qc.invalidateQueries({ queryKey: qk.aiModels });

  // Sin Ollama no hay dónde descargar.
  if (connected && targets.isSuccess && usable.length === 0) {
    return <NoOllama issue={targets.data[0]?.issue ?? null} />;
  }

  return (
    <div className="mx-auto flex h-full max-w-6xl flex-col gap-4 px-8 py-6">
      <div className="flex flex-wrap items-center gap-3">
        <div className="relative w-80">
          <Search size={14} className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-fg-faint" />
          <Input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Buscar modelos GGUF (p. ej. qwen, llama, gemma)"
            className="pl-8"
            aria-label="Buscar en Hugging Face"
          />
        </div>
        {search.isFetching && <Spinner size={14} className="text-fg-faint" />}
        <div className="flex-1" />
        {usable.length > 1 ? (
          <label className="flex items-center gap-2 text-xs text-fg-muted">
            Descargar en
            <Select value={target} onChange={(e) => setContainer(e.target.value)} className="w-40">
              {usable.map((t) => (
                <option key={t.container}>{t.container}</option>
              ))}
            </Select>
          </label>
        ) : (
          target && (
            <span className="text-xs text-fg-faint">
              Se descarga en <span className="font-mono text-fg-muted">{target}</span>
            </span>
          )
        )}
      </div>

      <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_minmax(0,1.15fr)] gap-4">
        {/* Resultados */}
        <section className="flex min-h-0 flex-col overflow-hidden rounded-lg border border-line bg-surface">
          <header className="border-b border-line px-4 py-2 text-2xs font-medium tracking-wide text-fg-faint uppercase">
            {q ? "Resultados" : "Más descargados"}
          </header>
          <div className="min-h-0 flex-1 overflow-y-auto">
            {search.isLoading ? (
              <div className="space-y-3 p-4">
                {[0, 1, 2, 3, 4].map((i) => (
                  <Skeleton key={i} className="h-9 w-full" />
                ))}
              </div>
            ) : search.error ? (
              <EmptyState title="No se pudo buscar" description={search.error.message} />
            ) : search.data?.length === 0 ? (
              <EmptyState title="Sin resultados" description="Prueba con otro nombre o con menos palabras." />
            ) : (
              <ul>
                {search.data?.map((m) => {
                  const [author, name] = m.id.split("/");
                  return (
                    <li key={m.id}>
                      <button
                        aria-label={`Ver versiones de ${m.id}`}
                        aria-pressed={repoId === m.id}
                        onClick={() => setRepoId(m.id)}
                        className={cn(
                          "flex w-full items-center gap-3 border-b border-line px-4 py-2.5 text-left transition-colors last:border-b-0 hover:bg-surface-hover",
                          repoId === m.id && "bg-accent-muted",
                        )}
                      >
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-sm text-fg">{name}</p>
                          <p className="truncate text-2xs text-fg-faint">{author}</p>
                        </div>
                        <span className="flex items-center gap-1 text-2xs text-fg-faint tabular" title="Descargas">
                          <DownloadIcon size={11} />
                          {compact(m.downloads)}
                        </span>
                        <span className="flex w-12 items-center gap-1 text-2xs text-fg-faint tabular" title="Me gusta">
                          <Heart size={11} />
                          {compact(m.likes)}
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        </section>

        {/* Detalle del repositorio */}
        <section className="flex min-h-0 flex-col overflow-hidden rounded-lg border border-line bg-surface">
          {!repoId ? (
            <EmptyState
              className="flex-1"
              icon={<DownloadIcon size={18} />}
              title="Elige un modelo"
              description="Verás sus versiones (cuantizaciones) con el tamaño de cada una. Cuanto más pequeña, menos memoria usa y menos precisa es."
            />
          ) : (
            <>
              <header className="border-b border-line px-4 py-3">
                <p className="truncate text-sm font-medium text-fg">{repoId}</p>
                <p className="text-2xs text-fg-faint">
                  Memoria disponible para Docker: {memory ? formatBytes(memory) : "—"}
                </p>
              </header>
              <div className="min-h-0 flex-1 overflow-y-auto">
                {repo.isLoading ? (
                  <div className="space-y-3 p-4">
                    {[0, 1, 2, 3].map((i) => (
                      <Skeleton key={i} className="h-9 w-full" />
                    ))}
                  </div>
                ) : repo.error ? (
                  <EmptyState title="No se pudo abrir el repositorio" description={repo.error.message} />
                ) : repo.data && repo.data.quants.length === 0 ? (
                  <EmptyState
                    title="No hay versiones compatibles"
                    description={
                      repo.data.splitOnly.length
                        ? "Este repositorio solo tiene archivos partidos en varios trozos, que Ollama no admite."
                        : "No se encontraron archivos GGUF descargables."
                    }
                  />
                ) : (
                  <ul>
                    {repo.data?.quants.map((qt) => (
                      <QuantRow
                        key={qt.quant}
                        q={qt}
                        memory={memory}
                        installed={installedRefs.has(qt.ollamaRef.toLowerCase())}
                        download={downloads[qt.ollamaRef]}
                        disabled={!target}
                        onDownload={() => target && void startDownload(target, qt.ollamaRef, refreshModels)}
                      />
                    ))}
                  </ul>
                )}
                {repo.data && repo.data.splitOnly.length > 0 && repo.data.quants.length > 0 && (
                  <p className="px-4 py-3 text-2xs text-fg-faint">
                    No se muestran {repo.data.splitOnly.join(", ")}: están partidas en varios archivos y Ollama no las
                    admite.
                  </p>
                )}
              </div>
            </>
          )}
        </section>
      </div>

      <div className="grid grid-cols-2 gap-4">
        <Downloads container={target} onFinished={refreshModels} />
        <Installed models={installed} loading={models.isPending} onDeleted={refreshModels} />
      </div>
    </div>
  );
}

function QuantRow({
  q,
  memory,
  installed,
  download,
  disabled,
  onDownload,
}: {
  q: HfQuant;
  memory: number;
  installed: boolean;
  download?: Download;
  disabled: boolean;
  onDownload: () => void;
}) {
  // El modelo necesita algo más que su tamaño en memoria (contexto, sistema…).
  const tooBig = memory > 0 && q.size > memory * 0.85;
  const running = download?.state === "running";
  const pct = download ? percentOf(download) : null;

  return (
    <li className="flex items-center gap-3 border-b border-line px-4 py-2.5 last:border-b-0">
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className="font-mono text-sm text-fg">{q.quant}</span>
          {q.recommended && (
            <span className="flex items-center gap-1 rounded bg-accent-muted px-1.5 py-0.5 text-2xs text-accent">
              <Star size={10} /> Recomendada
            </span>
          )}
          {tooBig && (
            <span
              className="flex items-center gap-1 text-2xs text-warning"
              title="Puede no caber en la memoria asignada a Docker"
            >
              <AlertTriangle size={11} /> Puede no caber
            </span>
          )}
        </div>
        {running ? (
          <div className="mt-1.5 flex items-center gap-2">
            <div className="h-1 flex-1 overflow-hidden rounded-full bg-line">
              <div
                className="h-full rounded-full bg-accent transition-[width] duration-300"
                style={{ width: `${pct ?? 3}%` }}
              />
            </div>
            <span className="w-24 text-right text-2xs text-fg-faint tabular">
              {pct != null ? `${pct.toFixed(0)}% · ${formatBytes(download!.completed ?? 0)}` : statusLabel(download!.status)}
            </span>
          </div>
        ) : (
          <p className="truncate text-2xs text-fg-faint">{q.file}</p>
        )}
      </div>
      <span className="w-16 text-right font-mono text-xs text-fg-muted tabular">{formatBytes(q.size)}</span>
      {installed || download?.state === "done" ? (
        <span className="flex w-28 items-center justify-end gap-1 text-xs text-success">
          <Check size={13} /> Instalado
        </span>
      ) : running ? (
        <Button size="sm" variant="ghost" className="w-28" icon={<X size={12} />} onClick={() => useDownloads.getState().cancel(q.ollamaRef)}>
          Cancelar
        </Button>
      ) : (
        <Button size="sm" className="w-28" icon={<DownloadIcon size={12} />} disabled={disabled} onClick={onDownload}>
          {download?.state === "error" || download?.state === "cancelled" ? "Reintentar" : "Descargar"}
        </Button>
      )}
    </li>
  );
}

/** Una fila de descarga (de Dockly o del contenedor). */
function DownloadRow({
  name,
  state,
  detail,
  pct,
  action,
}: {
  name: string;
  state: "running" | "error" | "idle";
  detail: string;
  pct: number | null;
  action?: ReactNode;
}) {
  return (
    <li className="border-b border-line px-4 py-2 last:border-b-0">
      <div className="flex items-center gap-3">
        {state === "running" ? (
          <Spinner size={13} className="shrink-0 text-accent" />
        ) : (
          <AlertTriangle size={13} className={cn("shrink-0", state === "error" ? "text-danger" : "text-fg-faint")} />
        )}
        <div className="min-w-0 flex-1">
          <p className="truncate font-mono text-xs text-fg">{name}</p>
          <p className={cn("truncate text-2xs", state === "error" ? "text-danger" : "text-fg-faint")}>{detail}</p>
        </div>
        {action}
      </div>
      {state === "running" && pct != null && (
        <div className="mt-1.5 ml-[25px] h-1 overflow-hidden rounded-full bg-subtle">
          <div className="h-full rounded-full bg-accent transition-[width] duration-500" style={{ width: `${pct}%` }} />
        </div>
      )}
    </li>
  );
}

/**
 * Descargas en curso: las que lanza Dockly y las que hace el contenedor por su
 * cuenta (p. ej. `ollama pull` desde una terminal), que se consultan cada 2 s.
 */
function Downloads({ container, onFinished }: { container: string | undefined; onFinished: () => void }) {
  const items = Object.values(useDownloads((s) => s.items)).filter((d) => d.state !== "done");
  const clear = useDownloads((s) => s.clear);
  const cancel = useDownloads((s) => s.cancel);
  const ownRunning = items.some((d) => d.state === "running");

  const external = useQuery({
    queryKey: qk.hfDownloads(container ?? ""),
    queryFn: () => api.huggingFace.downloads(container!),
    enabled: !!container,
    refetchInterval: 2000,
    retry: false,
  });
  const ext = external.data;

  // Velocidad: diferencia entre dos consultas seguidas.
  const last = useRef<{ bytes: number; at: number } | null>(null);
  const [speed, setSpeed] = useState<number | null>(null);
  useEffect(() => {
    if (!ext) return;
    const now = Date.now();
    const prev = last.current;
    if (prev && ext.total > 0 && ext.completed >= prev.bytes && now > prev.at) {
      setSpeed(((ext.completed - prev.bytes) * 1000) / (now - prev.at));
    } else if (ext.total === 0) {
      setSpeed(null);
    }
    last.current = { bytes: ext.completed, at: now };
  }, [ext]);

  // Cuando termina una descarga externa, se actualiza la lista de modelos instalados.
  const wasActive = useRef(false);
  const extActive = !!ext && (ext.cliModels.length > 0 || ext.total > 0);
  useEffect(() => {
    if (wasActive.current && !extActive) onFinished();
    wasActive.current = extActive;
  }, [extActive, onFinished]);

  const extPct = ext && ext.total > 0 ? Math.min(100, (ext.completed / ext.total) * 100) : null;
  const extDetail = (d: OllamaDownloads) =>
    extPct != null
      ? `Descargando ${extPct.toFixed(0)}% · ${formatBytes(d.completed)} de ${formatBytes(d.total)}${speed ? ` · ${formatBytes(speed)}/s` : ""}`
      : "Preparando…";

  // Las descargas externas: por nombre si se lanzaron con `ollama pull`; si no, una genérica
  // (salvo que la esté haciendo Dockly, que ya sale arriba con su nombre).
  const externalRows: { name: string; note: string }[] = !ext
    ? []
    : ext.cliModels.length > 0
      ? ext.cliModels.map((m) => ({ name: m, note: "desde una terminal" }))
      : ext.total > 0 && !ownRunning
        ? [{ name: "Descarga sin nombre", note: "iniciada fuera de Dockly" }]
        : [];

  const empty = items.length === 0 && externalRows.length === 0;

  return (
    <section className="rounded-lg border border-line bg-surface">
      <header className="flex items-center gap-2 border-b border-line px-4 py-2 text-2xs font-medium tracking-wide text-fg-faint uppercase">
        Descargas
        {(ownRunning || extActive) && <Spinner size={11} className="text-accent" />}
      </header>
      {empty ? (
        <p className="px-4 py-3 text-xs text-fg-faint">
          No hay descargas en curso.
          {!!ext?.stalled &&
            ` Hay ${ext.stalled} ${ext.stalled === 1 ? "descarga cortada" : "descargas cortadas"} a medias: si la repites, continúa donde se quedó.`}
        </p>
      ) : (
        <ul className="max-h-48 overflow-y-auto">
          {items.map((d) => {
            const pct = percentOf(d);
            return (
              <DownloadRow
                key={d.ref}
                name={d.ref}
                state={d.state === "running" ? "running" : d.state === "error" ? "error" : "idle"}
                pct={pct}
                detail={
                  d.state === "error"
                    ? (d.error ?? "Error")
                    : d.state === "cancelled"
                      ? "Cancelada · si la repites, continúa donde se quedó"
                      : pct != null
                        ? `${statusLabel(d.status)} ${pct.toFixed(0)}% · ${formatBytes(d.completed ?? 0)} de ${formatBytes(d.total ?? 0)}`
                        : statusLabel(d.status)
                }
                action={
                  d.state === "running" ? (
                    <Button size="sm" variant="ghost" onClick={() => cancel(d.ref)}>
                      Cancelar
                    </Button>
                  ) : (
                    <IconButton label="Quitar de la lista" onClick={() => clear(d.ref)}>
                      <X size={14} />
                    </IconButton>
                  )
                }
              />
            );
          })}
          {ext &&
            externalRows.map((r) => (
              <DownloadRow
                key={`ext:${r.name}`}
                name={r.name}
                state="running"
                pct={extPct}
                detail={`${extDetail(ext)} · ${r.note}`}
              />
            ))}
        </ul>
      )}
    </section>
  );
}

function Installed({ models, loading, onDeleted }: { models: AiModel[]; loading: boolean; onDeleted: () => void }) {
  const [toDelete, setToDelete] = useState<AiModel | null>(null);
  return (
    <section className="rounded-lg border border-line bg-surface">
      <header className="border-b border-line px-4 py-2 text-2xs font-medium tracking-wide text-fg-faint uppercase">
        Modelos instalados
      </header>
      {loading ? (
        <div className="p-4">
          <Skeleton className="h-6 w-full" />
        </div>
      ) : models.length === 0 ? (
        <p className="px-4 py-3 text-xs text-fg-faint">Todavía no hay modelos en este Ollama.</p>
      ) : (
        <ul className="max-h-48 overflow-y-auto">
          {models.map((m) => (
            <li key={m.id} className="flex items-center gap-3 border-b border-line px-4 py-2 last:border-b-0">
              <span className="min-w-0 flex-1 truncate font-mono text-xs text-fg">{m.name}</span>
              <span className="text-2xs text-fg-faint">
                {[m.parameterSize, m.quantization].filter(Boolean).join(" · ")}
              </span>
              <span className="w-16 text-right font-mono text-xs text-fg-muted tabular">
                {m.size ? formatBytes(m.size) : "—"}
              </span>
              <IconButton label="Borrar modelo" className="hover:text-danger" onClick={() => setToDelete(m)}>
                <Trash2 size={14} />
              </IconButton>
            </li>
          ))}
        </ul>
      )}
      <ConfirmDialog
        open={!!toDelete}
        onOpenChange={(o) => !o && setToDelete(null)}
        title="Borrar modelo"
        resource={toDelete ? `${toDelete.name} · ${toDelete.provider}` : ""}
        description={`Se borrará del contenedor y liberará ${toDelete?.size ? formatBytes(toDelete.size) : "su espacio"}. Para volver a usarlo tendrás que descargarlo de nuevo.`}
        confirmLabel="Borrar"
        onConfirm={async () => {
          if (!toDelete) return;
          await api.huggingFace.deleteModel(toDelete.id);
          toast.success("Modelo borrado", toDelete.name);
          onDeleted();
        }}
      />
    </section>
  );
}

/** Sin contenedor Ollama: explica y ofrece crearlo con un clic. */
function NoOllama({ issue }: { issue: string | null }) {
  const qc = useQueryClient();
  // Con gráfica NVIDIA, Ollama se crea con ella: los modelos van mucho más rápido.
  const { data: gpuStatus } = useGpu(30_000);
  const withGpu = !!gpuStatus?.gpus.length && gpuStatus.dockerReady;
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<string | null>(null);

  const create = async () => {
    setBusy(true);
    try {
      await api.containers.create(
        {
          image: "ollama/ollama",
          name: "ollama",
          ports: [{ hostPort: 11434, containerPort: 11434, protocol: "tcp" }],
          env: [],
          volumes: [{ source: "ollama", target: "/root/.ollama", readOnly: false }],
          restartPolicy: "unless-stopped",
          command: null,
          start: true,
          gpu: withGpu,
        },
        (p) =>
          setProgress(
            p.stage === "pulling"
              ? `Descargando Ollama${p.percent != null ? ` · ${Math.round(p.percent)}%` : "…"}`
              : p.stage === "creating"
                ? "Creando contenedor…"
                : "Iniciando…",
          ),
      );
      toast.success("Ollama está listo", withGpu ? `Usa tu gráfica (${gpuStatus?.gpus[0]?.name}).` : undefined);
      void qc.invalidateQueries({ queryKey: qk.docker });
    } catch (e) {
      toast.error("No se pudo crear el contenedor Ollama", (e as Error).message);
    } finally {
      setBusy(false);
      setProgress(null);
    }
  };

  return (
    <EmptyState
      className="h-full"
      icon={<DownloadIcon size={18} />}
      title={issue ? "Tu contenedor Ollama no es accesible" : "Necesitas un contenedor Ollama"}
      description={
        issue
          ? `${issue}. Recréalo publicando el puerto 11434 para poder descargar modelos.`
          : "Los modelos de Hugging Face se descargan y ejecutan en Ollama. Dockly puede crearlo por ti (imagen oficial ollama/ollama, puerto 11434 y un volumen para los modelos)."
      }
      action={
        !issue && (
          <Button variant="primary" loading={busy} onClick={create}>
            {progress ?? "Crear contenedor Ollama"}
          </Button>
        )
      }
    />
  );
}
