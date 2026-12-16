import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowUpCircle, Download, RotateCcw, ShieldCheck } from "lucide-react";
import { Button, ConfirmDialog, Spinner, toast } from "@/components/ui";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { formatBytes } from "@/lib/format";
import type { DesktopInstallProgress } from "@/types";

/** Versión instalada y última de Docker Desktop (se consulta poco: cambia una vez al mes). */
export function useDockerDesktopInfo() {
  return useQuery({
    queryKey: qk.dockerDesktop,
    queryFn: api.system.dockerDesktopInfo,
    staleTime: 6 * 60 * 60 * 1000,
    retry: false,
  });
}

function stageText(p: DesktopInstallProgress | null): string {
  switch (p?.stage) {
    case "downloading":
      return p.total
        ? `Descargando Docker Desktop… ${formatBytes(p.downloaded)} de ${formatBytes(p.total)}`
        : `Descargando Docker Desktop… ${formatBytes(p.downloaded)}`;
    case "verifying":
      return "Comprobando que el instalador es el oficial de Docker…";
    case "installing":
      return "Instalando… Acepta el aviso de Windows para continuar. Tarda unos minutos.";
    case "done":
      return p.restart ? "Instalado. Reinicia Windows para terminar." : "Instalado. Iniciando Docker…";
    default:
      return "Preparando…";
  }
}

/** Descarga, comprobación e instalación, con barra de progreso. */
function useInstall() {
  const qc = useQueryClient();
  const [progress, setProgress] = useState<DesktopInstallProgress | null>(null);
  const mutation = useMutation({
    mutationFn: () => {
      setProgress(null);
      return api.system.installDockerDesktop(setProgress);
    },
    onSuccess: (restart) => {
      void qc.invalidateQueries({ queryKey: qk.dockerDesktop });
      void qc.invalidateQueries({ queryKey: qk.engineStatus });
      if (restart) toast.success("Docker Desktop instalado", "Reinicia Windows para terminar la instalación.");
      else toast.success("Docker Desktop listo", "Dockly se conectará en cuanto arranque.");
    },
  });
  return { ...mutation, progress };
}

function Progress({ progress }: { progress: DesktopInstallProgress | null }) {
  const pct =
    progress?.stage === "downloading" && progress.total
      ? Math.min(100, (progress.downloaded / progress.total) * 100)
      : null;
  return (
    <div className="mt-4 space-y-2">
      <div className="h-1.5 overflow-hidden rounded-full bg-surface-hover">
        {pct === null ? (
          <div className="h-full w-1/3 animate-pulse rounded-full bg-accent" />
        ) : (
          <div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${pct}%` }} />
        )}
      </div>
      <p className="flex items-center gap-2 text-xs text-fg-muted">
        <Spinner size={12} /> {stageText(progress)}
        {pct !== null && <span className="ml-auto font-mono text-fg-faint">{pct.toFixed(0)}%</span>}
      </p>
    </div>
  );
}

/** En la pantalla «Docker no está instalado»: instalarlo con un botón. */
export function InstallDockerPanel() {
  const { data: info, isLoading } = useDockerDesktopInfo();
  const install = useInstall();
  const restart = install.data === true;

  if (isLoading) {
    return (
      <p className="mt-6 flex items-center gap-2 text-xs text-fg-faint">
        <Spinner size={12} /> Buscando la última versión de Docker Desktop…
      </p>
    );
  }
  if (!info?.canInstall) return null;

  return (
    <div className="mt-6 rounded-lg border border-line bg-subtle p-4">
      <p className="text-sm font-medium text-fg">Dockly puede instalarlo por ti</p>
      <p className="mt-1 text-xs leading-relaxed text-fg-muted">
        Descarga Docker Desktop {info.latest ?? ""} desde la web oficial de Docker
        {info.downloadSize ? ` (${formatBytes(info.downloadSize)})` : ""}, comprueba que el instalador está firmado por
        Docker y lo instala con WSL 2. Windows te pedirá permiso de administrador. Al instalarlo aceptas{" "}
        <span className="text-fg">el acuerdo de licencia de Docker</span> (gratis para uso personal, educación y empresas
        pequeñas).
      </p>
      {install.isPending ? (
        <Progress progress={install.progress} />
      ) : restart ? (
        <p className="mt-4 flex items-center gap-2 text-sm text-success">
          <RotateCcw size={14} /> Instalado. Reinicia Windows y vuelve a abrir Dockly.
        </p>
      ) : (
        <div className="mt-4 flex items-center gap-3">
          <Button variant="primary" icon={<Download size={14} />} onClick={() => install.mutate()}>
            Descargar e instalar Docker
          </Button>
          <span className="flex items-center gap-1 text-2xs text-fg-faint">
            <ShieldCheck size={12} /> Instalador oficial y verificado
          </span>
        </div>
      )}
      {install.error && <p className="mt-3 text-xs text-danger">{install.error.message}</p>}
      {info.latest === null && (
        <p className="mt-3 text-xs text-warning">
          No se pudo consultar la web de Docker. Comprueba tu conexión a internet.
        </p>
      )}
    </div>
  );
}

/** En el panel: aviso cuando hay una versión más nueva de Docker Desktop. */
export function DockerUpdateBanner() {
  const { data: info } = useDockerDesktopInfo();
  const install = useInstall();
  const [open, setOpen] = useState(false);
  if (!info?.updateAvailable || !info.canInstall || install.data === false) return null;

  return (
    <div className="mb-4 rounded-lg border border-accent/25 bg-accent/5 px-4 py-3">
      <div className="flex flex-wrap items-center gap-3">
        <ArrowUpCircle size={16} className="shrink-0 text-accent" />
        <p className="min-w-0 flex-1 text-sm text-fg">
          Hay una versión nueva de Docker Desktop:{" "}
          <span className="font-mono">{info.installed}</span> → <span className="font-mono">{info.latest}</span>
        </p>
        {!install.isPending && install.data !== true && (
          <Button size="sm" variant="primary" icon={<Download size={14} />} onClick={() => setOpen(true)}>
            Actualizar
          </Button>
        )}
      </div>
      {install.isPending && <Progress progress={install.progress} />}
      {install.data === true && (
        <p className="mt-2 text-xs text-success">Actualizado. Reinicia Windows para terminar.</p>
      )}
      {install.error && <p className="mt-2 text-xs text-danger">{install.error.message}</p>}
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title="Actualizar Docker Desktop"
        resource={`${info.installed} → ${info.latest}`}
        description={`Dockly descargará el instalador oficial${
          info.downloadSize ? ` (${formatBytes(info.downloadSize)})` : ""
        } y lo ejecutará; Windows pedirá permiso de administrador. Durante la actualización Docker se cierra y tus contenedores se detienen unos minutos. Tus contenedores, imágenes y volúmenes se conservan.`}
        confirmLabel="Actualizar"
        onConfirm={async () => {
          install.mutate();
        }}
      />
    </div>
  );
}
