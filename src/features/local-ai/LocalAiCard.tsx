import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { BrainCircuit, Check, Cpu, Download, ExternalLink, MemoryStick, MonitorCog, Play, RefreshCw, Sparkles } from "lucide-react";
import { nodexApi } from "@nodex/api";
import { Button, Card, CardHeader, ConfirmDialog, IconButton, Skeleton, toast } from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { percentOf, useDownloads } from "@/features/huggingface/downloads";
import type { AiRecommendation, HardwareProfile, LocalAiTool } from "@/types";
import { createOllamaContainer } from "./ollama";

const MB = 1024 * 1024;
const gb = (mb: number) => `${(mb / 1024).toFixed(mb >= 10 * 1024 ? 0 : 1)} GB`;

export function useLocalAi() {
  return useQuery({ queryKey: qk.localAi, queryFn: api.system.localAi, staleTime: 60_000 });
}

const KIND: Record<LocalAiTool["kind"], string> = {
  container: "Docker",
  app: "Programa",
  docker: "Docker Desktop",
};

function Hardware({ hw }: { hw: HardwareProfile }) {
  const items = [
    hw.gpu && {
      icon: <MonitorCog size={12} />,
      text: hw.vramMb ? `${hw.gpu} · ${gb(hw.vramMb)}` : hw.gpu,
    },
    hw.ramMb && { icon: <MemoryStick size={12} />, text: `${gb(hw.ramMb)} de RAM` },
    { icon: <Cpu size={12} />, text: `${hw.cpu ?? "Procesador"} · ${hw.cpuThreads} hilos` },
  ].filter(Boolean) as { icon: React.ReactNode; text: string }[];
  return (
    <div className="flex flex-wrap gap-x-4 gap-y-1 px-4 pb-3 text-2xs text-fg-faint">
      {items.map((i) => (
        <span key={i.text} className="flex min-w-0 items-center gap-1.5" title={i.text}>
          {i.icon}
          <span className="truncate">{i.text}</span>
        </span>
      ))}
    </div>
  );
}

function ToolRow({ t }: { t: LocalAiTool }) {
  return (
    <li className="flex items-center gap-3 px-4 py-2">
      <span
        className={cn("size-1.5 shrink-0 rounded-full", t.running ? "bg-success" : "bg-fg-faint/50")}
        title={t.running ? "En marcha" : "Parado"}
      />
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2 text-sm text-fg">
          <span className="truncate">{t.name}</span>
          {t.inDockly && (
            <span className="shrink-0 rounded border border-accent/25 bg-accent/10 px-1.5 text-2xs text-accent">
              En el Chat
            </span>
          )}
          {t.uiOnly && (
            <span className="shrink-0 rounded border border-line px-1.5 text-2xs text-fg-faint">Solo interfaz</span>
          )}
        </p>
        <p className="truncate text-2xs text-fg-faint">
          {[KIND[t.kind], t.detail, t.models != null && `${t.models} ${t.models === 1 ? "modelo" : "modelos"}`]
            .filter(Boolean)
            .join(" · ")}
        </p>
      </div>
      <span className={cn("shrink-0 text-2xs", t.running ? "text-success" : "text-fg-faint")}>
        {t.running ? "En marcha" : "Parado"}
      </span>
    </li>
  );
}

/** El botón que lleva a cabo la recomendación. */
function Action({ r, gpuName }: { r: AiRecommendation; gpuName: string | null }) {
  const qc = useQueryClient();
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  const download = useDownloads((s) => s.items[r.model]);
  const start = useDownloads((s) => s.start);
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: qk.localAi });
    void qc.invalidateQueries({ queryKey: qk.docker });
  };

  switch (r.action) {
    case "createOllama": {
      const gpu = !!gpuName;
      return (
        <Button
          size="sm"
          variant="primary"
          icon={<Sparkles size={14} />}
          loading={busy !== null}
          onClick={async () => {
            setBusy("Preparando…");
            try {
              await createOllamaContainer(gpu, setBusy);
              toast.success("Ollama está listo", gpu ? `Usa tu gráfica (${gpuName}).` : undefined);
              refresh();
            } catch (e) {
              toast.error("No se pudo crear Ollama", (e as Error).message);
            } finally {
              setBusy(null);
            }
          }}
        >
          {busy ?? (gpu ? "Crear Ollama con la gráfica" : "Crear Ollama")}
        </Button>
      );
    }
    case "startOllama":
      return (
        <Button
          size="sm"
          variant="primary"
          icon={<Play size={14} />}
          loading={busy !== null}
          onClick={async () => {
            setBusy("Arrancando…");
            try {
              await api.containers.action(r.container ?? "ollama", "start");
              toast.success("Ollama en marcha", "Sus modelos ya salen en el Chat.");
              refresh();
            } catch (e) {
              toast.error("No se pudo arrancar Ollama", (e as Error).message);
            } finally {
              setBusy(null);
            }
          }}
        >
          Arrancar {r.container ?? "Ollama"}
        </Button>
      );
    case "enableGpu":
      return (
        <>
          <Button size="sm" variant="primary" icon={<MonitorCog size={14} />} onClick={() => setConfirm(true)}>
            Usar la gráfica
          </Button>
          <ConfirmDialog
            open={confirm}
            onOpenChange={setConfirm}
            title="Usar la gráfica"
            resource={r.container ?? "ollama"}
            description="Docker solo da la gráfica a un contenedor al crearlo, así que DockUI lo volverá a crear con la misma configuración, el mismo nombre y los mismos volúmenes: no se pierde nada (tus modelos tampoco). Se reiniciará unos segundos."
            confirmLabel="Activar la gráfica"
            onConfirm={async () => {
              await api.system.enableGpu(r.container ?? "ollama");
              toast.success("Gráfica activada", `${r.container} ya usa la gráfica.`);
              refresh();
            }}
          />
        </>
      );
    case "pullModel": {
      if (download?.state === "running") {
        const pct = percentOf(download);
        return (
          <span className="text-xs text-fg-muted">
            Descargando {r.model}… {pct != null ? `${Math.round(pct)}%` : ""}
          </span>
        );
      }
      return (
        <Button
          size="sm"
          variant="primary"
          icon={<Download size={14} />}
          onClick={() => void start(r.container ?? "ollama", r.model, refresh)}
        >
          Descargar {r.model} ({formatBytes(r.modelSizeMb * MB)})
        </Button>
      );
    }
    case "installApp":
      return (
        <Button size="sm" variant="primary" icon={<ExternalLink size={14} />} onClick={() => r.url && void nodexApi.openUrl(r.url)}>
          Descargar {r.toolName}
        </Button>
      );
    case "ready":
      return (
        <span className="flex items-center gap-1.5 text-xs text-success">
          <Check size={14} /> Ya lo tienes todo
        </span>
      );
  }
}

/**
 * Panel «IA local»: qué herramientas para modelos locales hay en el equipo
 * (Ollama, LM Studio, Jan, GPT4All, Model Runner…) y cuál conviene según la
 * gráfica, la RAM y el procesador, con el siguiente paso a un clic.
 */
export function LocalAiCard() {
  const { data, isLoading, error, refetch, isFetching } = useLocalAi();
  const r = data?.recommendation;
  const nvidia = data?.hardware.gpuVendor === "nvidia" ? data.hardware.gpu : null;

  return (
    <Card>
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <BrainCircuit size={14} strokeWidth={1.75} className="text-fg-muted" />
            IA local
          </span>
        }
        description="Herramientas para usar modelos de IA en tu equipo"
        action={
          <IconButton label="Volver a buscar" onClick={() => void refetch()}>
            <RefreshCw size={14} className={cn(isFetching && "animate-spin")} />
          </IconButton>
        }
      />
      {isLoading ? (
        <div className="space-y-2 px-4 pb-4">
          <Skeleton className="h-4 w-2/3" />
          <Skeleton className="h-16 w-full" />
        </div>
      ) : error || !data || !r ? (
        <p className="px-4 pb-4 text-xs text-danger">{(error as Error | null)?.message ?? "No se pudo analizar el equipo."}</p>
      ) : (
        <>
          <Hardware hw={data.hardware} />
          {data.tools.length > 0 ? (
            <ul className="divide-y divide-line border-y border-line">
              {data.tools.map((t) => (
                <ToolRow key={`${t.id}-${t.detail}`} t={t} />
              ))}
            </ul>
          ) : (
            <p className="border-y border-line px-4 py-3 text-xs text-fg-muted">
              No hay ninguna herramienta de IA local en este equipo (Ollama, LM Studio, Jan, GPT4All…).
            </p>
          )}
          <div className="space-y-3 p-4">
            <p className="text-2xs font-medium tracking-wide text-fg-faint uppercase">Recomendado para tu equipo</p>
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="rounded-lg border border-line bg-subtle p-3">
                <p className="text-sm font-medium text-fg">{r.toolName}</p>
                <p className="mt-1 text-xs leading-relaxed text-fg-muted">{r.toolReason}</p>
              </div>
              <div className="rounded-lg border border-line bg-subtle p-3">
                <p className="flex items-baseline gap-2 text-sm font-medium text-fg">
                  <span className="font-mono">{r.model}</span>
                  <span className="text-2xs font-normal text-fg-faint">{formatBytes(r.modelSizeMb * MB)}</span>
                </p>
                <p className="mt-1 text-xs leading-relaxed text-fg-muted">
                  {r.modelReason} Hasta modelos de unos <b className="font-medium text-fg">{r.maxParams}</b> de
                  parámetros.
                </p>
              </div>
            </div>
            <Action r={r} gpuName={nvidia} />
          </div>
        </>
      )}
    </Card>
  );
}
