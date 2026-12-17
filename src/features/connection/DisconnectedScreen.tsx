import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Check, Copy, ExternalLink, PlugZap, RotateCw, ShieldAlert, Download, TriangleAlert } from "lucide-react";
import { Button, Spinner } from "@/components/ui";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import type { EngineState, EngineStatus } from "@/types";
import { InstallDockerPanel } from "./DockerDesktopSetup";

interface Guide {
  icon: React.ReactNode;
  title: string;
  description: string;
  steps: React.ReactNode[];
}

const code = (s: string) => (
  <code className="selectable rounded bg-surface-hover px-1.5 py-0.5 font-mono text-2xs text-fg">{s}</code>
);

const guides: Record<Exclude<EngineState, "connected">, Guide> = {
  notRunning: {
    icon: <PlugZap size={18} strokeWidth={1.75} />,
    title: "Docker Engine no está en ejecución",
    description: "Docker está instalado, pero DockUI no puede comunicarse con el Engine.",
    steps: [
      <>Abre <b className="font-medium text-fg">Docker Desktop</b> y espera a que indique <i>Engine running</i>.</>,
      <>Si usas Docker sin Docker Desktop, comprueba que el servicio está iniciado: {code("Get-Service docker")}</>,
      <>DockUI se reconectará automáticamente en cuanto el Engine responda.</>,
    ],
  },
  notInstalled: {
    icon: <Download size={18} strokeWidth={1.75} />,
    title: "Docker no está instalado",
    description: "DockUI necesita Docker para gestionar contenedores. Puedes instalarlo desde aquí mismo.",
    steps: [],
  },
  permissionDenied: {
    icon: <ShieldAlert size={18} strokeWidth={1.75} />,
    title: "Sin permiso para acceder a Docker",
    description: "Tu usuario de Windows no tiene acceso al Engine.",
    steps: [
      <>Añade tu usuario al grupo {code("docker-users")}: {code("net localgroup docker-users %USERNAME% /add")} (como administrador).</>,
      <>Cierra la sesión de Windows y vuelve a entrar para aplicar el cambio.</>,
    ],
  },
  error: {
    icon: <TriangleAlert size={18} strokeWidth={1.75} />,
    title: "No se pudo conectar con Docker",
    description: "Se produjo un error inesperado al hablar con el Engine.",
    steps: [
      <>Reinicia Docker Desktop.</>,
      <>Si usas {code("DOCKER_HOST")}, comprueba que apunta a un Engine accesible.</>,
      <>Copia los detalles técnicos si necesitas reportar el problema.</>,
    ],
  },
  connecting: {
    icon: <Spinner size={18} />,
    title: "Conectando con Docker Engine…",
    description: "Esperando respuesta del Engine.",
    steps: [],
  },
};

const launchingGuide: Guide = {
  icon: <Spinner size={18} />,
  title: "Iniciando Docker Desktop…",
  description: "DockUI lo ha abierto por ti. Suele tardar entre 10 y 30 segundos; la conexión será automática.",
  steps: [],
};

export function DisconnectedScreen({
  status,
  ipcError,
}: {
  status?: EngineStatus;
  ipcError?: string;
}) {
  const qc = useQueryClient();
  const [copied, setCopied] = useState(false);
  const state = status?.state && status.state !== "connected" ? status.state : "error";
  const g = status?.launching ? launchingGuide : guides[state];

  const retry = useMutation({
    mutationFn: api.system.retryConnection,
    onSuccess: (s) => qc.setQueryData(qk.engineStatus, s),
  });
  const launch = useMutation({ mutationFn: api.system.launchDockerDesktop });

  const details = [
    `Estado: ${status?.state ?? "desconocido"}`,
    `Endpoint: ${status?.endpoint ?? "—"}`,
    `Mensaje: ${status?.message ?? ipcError ?? "—"}`,
  ].join("\n");

  const copy = async () => {
    await navigator.clipboard.writeText(details);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div className="flex min-h-full items-center justify-center p-8">
      <div className="w-full max-w-lg animate-enter">
        <div className="mb-5 flex size-10 items-center justify-center rounded-lg border border-line bg-subtle text-fg-muted">
          {g.icon}
        </div>
        <h1 className="text-xl font-semibold tracking-tight">{g.title}</h1>
        <p className="mt-1.5 text-sm text-fg-muted">{g.description}</p>

        {g.steps.length > 0 && (
          <ol className="mt-6 space-y-3">
            {g.steps.map((s, i) => (
              <li key={i} className="flex gap-3 text-sm text-fg-muted">
                <span className="flex size-5 shrink-0 items-center justify-center rounded-full border border-line-strong font-mono text-2xs text-fg-faint">
                  {i + 1}
                </span>
                <span className="leading-relaxed">{s}</span>
              </li>
            ))}
          </ol>
        )}

        {state === "notInstalled" && !status?.launching && (
          <>
            <InstallDockerPanel />
            <p className="mt-3 text-xs text-fg-faint">
              ¿Prefieres hacerlo tú? Descárgalo de {code("docs.docker.com/desktop/setup/install/windows-install")}, actívale{" "}
              WSL 2 y vuelve a DockUI: se conectará solo.
            </p>
          </>
        )}

        <div className="mt-8 flex flex-wrap items-center gap-2">
          <Button
            variant={state === "notInstalled" ? "secondary" : "primary"}
            icon={<RotateCw size={14} />}
            loading={retry.isPending}
            onClick={() => retry.mutate()}
          >
            Reintentar
          </Button>
          {status?.dockerDesktopAvailable && state !== "notInstalled" && !status.launching && (
            <Button
              icon={<ExternalLink size={14} />}
              loading={launch.isPending}
              onClick={() => launch.mutate()}
            >
              Abrir Docker Desktop
            </Button>
          )}
          <Button variant="ghost" icon={copied ? <Check size={14} /> : <Copy size={14} />} onClick={copy}>
            {copied ? "Copiado" : "Copiar detalles"}
          </Button>
        </div>

        {launch.isSuccess && !status?.launching && (
          <p className="mt-3 text-xs text-fg-faint">
            Docker Desktop se está iniciando. Puede tardar unos segundos; DockUI se conectará solo.
          </p>
        )}
        {launch.error && <p className="mt-3 text-xs text-danger">{launch.error.message}</p>}

        <div className="mt-8 flex items-center gap-2 border-t border-line pt-4 text-xs text-fg-faint">
          <Spinner size={12} />
          Reintentando automáticamente · <span className="font-mono">{status?.endpoint ?? "—"}</span>
        </div>
        {(status?.message || ipcError) && (
          <p className="selectable mt-2 font-mono text-2xs break-all text-fg-faint">{status?.message ?? ipcError}</p>
        )}
      </div>
    </div>
  );
}
