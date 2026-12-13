import { Outlet } from "react-router";
import { Download, RefreshCw } from "lucide-react";
import { nodexApi } from "@nodex/api";
import { Button, NodexMark, Spinner } from "@/components/ui";
import { useNodexApp } from "./store";

/**
 * El apartado NodeX solo funciona si la app NodeX está instalada: NodeX es la
 * dueña de tus notas y Dockly solo las muestra. Si no lo está, se explica cómo
 * conseguirla en vez de mostrar el apartado.
 */
export function NodexGate() {
  const app = useNodexApp((s) => s.app);
  if (!app) {
    return (
      <div className="flex h-full items-center justify-center gap-2 text-sm text-fg-muted">
        <Spinner /> Buscando NodeX…
      </div>
    );
  }
  return app.installed ? <Outlet /> : <NodexMissing />;
}

/** Página de descargas del proyecto (los instaladores de cada versión). */
export const RELEASES_URL = "https://github.com/130amx/Dockly/releases/latest";

const openDownload = () => nodexApi.openUrl(RELEASES_URL);

export function NodexMissing() {
  const checking = useNodexApp((s) => s.checking);
  const refresh = useNodexApp((s) => s.refresh);
  return (
    <div className="flex h-full items-center justify-center p-8">
      <div className="flex max-w-md flex-col items-center text-center">
        <span className="text-knowledge">
          <NodexMark size={40} />
        </span>
        <h1 className="mt-4 text-lg font-semibold tracking-tight">NodeX no está instalado</h1>
        <p className="mt-2 text-sm leading-relaxed text-fg-muted">
          NodeX es la app de notas que acompaña a Dockly: tus notas en Markdown, el grafo y el historial de tus chats con Claude y con Dockly. Este
          apartado muestra tus notas de NodeX dentro de Dockly, así que necesita tenerlo instalado.
        </p>
        <p className="mt-3 text-xs text-fg-faint">Descárgalo e instálalo; al volver aquí se detecta solo.</p>
        <div className="mt-5 flex gap-2">
          <Button size="sm" variant="primary" icon={<Download size={13} />} onClick={() => void openDownload()}>
            Descargar NodeX
          </Button>
          <Button size="sm" icon={<RefreshCw size={13} />} loading={checking} onClick={() => void refresh()}>
            Comprobar de nuevo
          </Button>
        </div>
      </div>
    </div>
  );
}
